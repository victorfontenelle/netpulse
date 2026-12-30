//! Teste de velocidade e de bufferbloat (ping sob carga) usando a rede da Cloudflare.
use crate::ping;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DOWN_URL: &str = "https://speed.cloudflare.com/__down?bytes=50000000";
const UP_URL: &str = "https://speed.cloudflare.com/__up";
const PING_HOST: &str = "1.1.1.1";
const PHASE_SECS: u64 = 8;
const STREAMS: usize = 4;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpeedResult {
    pub down_mbps: f64,
    pub up_mbps: f64,
    pub idle_ms: Option<f64>,
    pub down_loaded_ms: Option<f64>,
    pub up_loaded_ms: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Idle,
    Download,
    Upload,
}

impl SpeedResult {
    /// Pior aumento de ping sob carga, em ms.
    pub fn bloat_ms(&self) -> Option<f64> {
        let idle = self.idle_ms?;
        let worst = [self.down_loaded_ms, self.up_loaded_ms]
            .into_iter()
            .flatten()
            .fold(f64::MIN, f64::max);
        (worst > f64::MIN).then(|| (worst - idle).max(0.0))
    }

    pub fn grade(&self) -> Option<&'static str> {
        self.bloat_ms().map(grade_for)
    }
}

pub fn grade_for(increase_ms: f64) -> &'static str {
    match increase_ms {
        x if x < 5.0 => "A+",
        x if x < 30.0 => "A",
        x if x < 60.0 => "B",
        x if x < 200.0 => "C",
        x if x < 400.0 => "D",
        _ => "F",
    }
}

pub fn grade_advice(grade: &str) -> &'static str {
    match grade {
        "A+" | "A" => "Ótimo: sua conexão aguenta carga sem aumentar o ping.",
        "B" => "Aceitável: o ping sobe um pouco quando alguém baixa ou envia algo.",
        _ => "Bufferbloat alto: o ping dispara quando a rede está ocupada. Ative SQM / Smart Queue / QoS no roteador e limite a banda a ~90% da contratada.",
    }
}

fn mbps(bytes: u64, secs: f64) -> f64 {
    bytes as f64 * 8.0 / 1_000_000.0 / secs.max(0.001)
}

fn load_streams(download: bool, stop: Arc<AtomicBool>, bytes: Arc<AtomicU64>) -> Vec<std::thread::JoinHandle<()>> {
    (0..STREAMS)
        .map(|_| {
            let stop = stop.clone();
            let bytes = bytes.clone();
            std::thread::spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .timeout_connect(Duration::from_secs(5))
                    .timeout_read(Duration::from_secs(5))
                    .timeout_write(Duration::from_secs(5))
                    .build();
                while !stop.load(Ordering::Relaxed) {
                    if download {
                        let Ok(resp) = agent.get(DOWN_URL).call() else { return };
                        let mut r = resp.into_reader();
                        let mut buf = [0u8; 64 * 1024];
                        while !stop.load(Ordering::Relaxed) {
                            match r.read(&mut buf) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => {
                                    bytes.fetch_add(n as u64, Ordering::Relaxed);
                                }
                            }
                        }
                    } else {
                        let chunk = vec![0u8; 2_000_000];
                        if agent.post(UP_URL).send_bytes(&chunk).is_err() {
                            return;
                        }
                        bytes.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                    }
                }
            })
        })
        .collect()
}

async fn avg_ping_for(duration: Duration) -> Option<f64> {
    let end = Instant::now() + duration;
    let mut v = Vec::new();
    while Instant::now() < end {
        if let Some(ms) = ping::probe_icmp(PING_HOST, 1500).await {
            v.push(ms);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
}

async fn loaded_phase(download: bool) -> (f64, Option<f64>) {
    let stop = Arc::new(AtomicBool::new(false));
    let bytes = Arc::new(AtomicU64::new(0));
    let start = Instant::now();
    let handles = load_streams(download, stop.clone(), bytes.clone());
    // Ignora 1,5 s de aquecimento (TCP slow-start) antes de medir o ping sob carga.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let ping = avg_ping_for(Duration::from_secs(PHASE_SECS - 2)).await;
    stop.store(true, Ordering::Relaxed);
    let secs = start.elapsed().as_secs_f64();
    let total = bytes.load(Ordering::Relaxed);
    let _ = tokio::task::spawn_blocking(move || {
        for h in handles {
            let _ = h.join();
        }
    })
    .await;
    (mbps(total, secs), ping)
}

/// Executa ping ocioso, download e upload (com ping sob carga em cada fase).
pub async fn run<F: FnMut(Phase)>(mut on_phase: F) -> Result<SpeedResult, String> {
    on_phase(Phase::Idle);
    let idle = avg_ping_for(Duration::from_secs(3)).await;
    if idle.is_none() {
        return Err("Sem resposta de 1.1.1.1. Verifique sua conexão.".into());
    }
    on_phase(Phase::Download);
    let (down, down_ping) = loaded_phase(true).await;
    on_phase(Phase::Upload);
    let (up, up_ping) = loaded_phase(false).await;
    Ok(SpeedResult {
        down_mbps: down,
        up_mbps: up,
        idle_ms: idle,
        down_loaded_ms: down_ping,
        up_loaded_ms: up_ping,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grades() {
        assert_eq!(grade_for(2.0), "A+");
        assert_eq!(grade_for(45.0), "B");
        assert_eq!(grade_for(500.0), "F");
    }

    #[test]
    fn bloat_uses_worst_direction() {
        let r = SpeedResult {
            idle_ms: Some(10.0),
            down_loaded_ms: Some(25.0),
            up_loaded_ms: Some(110.0),
            ..Default::default()
        };
        assert_eq!(r.bloat_ms(), Some(100.0));
        assert_eq!(r.grade(), Some("C"));
    }

    #[test]
    fn mbps_math() {
        assert!((mbps(12_500_000, 1.0) - 100.0).abs() < 0.001);
    }
}
