//! Diagnóstico de rota (traceroute) e comparador de ping com/sem Cloudflare WARP.
use crate::models::TargetConfig;
use crate::ping;
use std::net::IpAddr;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct Hop {
    pub n: u32,
    pub ip: Option<String>,
    pub rtt_ms: Option<f64>,
}

/// Interpreta uma linha de saída de `tracert` (Windows) ou `traceroute -n` (Linux/macOS).
pub fn parse_hop_line(line: &str) -> Option<Hop> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let n: u32 = tokens.first()?.parse().ok()?;
    let mut rtts = Vec::new();
    let mut ip = None;
    for (i, tok) in tokens.iter().enumerate().skip(1) {
        let clean = tok.trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')');
        if let Ok(a) = clean.parse::<IpAddr>() {
            ip = Some(a.to_string());
        } else if *tok == "ms" || *tok == "ms," {
            if let Some(prev) = tokens.get(i - 1) {
                if let Ok(v) = prev.trim_start_matches('<').parse::<f64>() {
                    rtts.push(v);
                }
            }
        } else if let Some(num) = tok.strip_suffix("ms") {
            if let Ok(v) = num.trim_start_matches('<').parse::<f64>() {
                rtts.push(v);
            }
        }
    }
    let rtt_ms = if rtts.is_empty() {
        None
    } else {
        Some(rtts.iter().sum::<f64>() / rtts.len() as f64)
    };
    Some(Hop { n, ip, rtt_ms })
}

/// Executa o traceroute nativo enviando cada salto assim que ele aparece.
pub async fn trace<F: FnMut(Hop)>(host: &str, mut on_hop: F) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("tracert");
        c.args(["-d", "-h", "20", "-w", "1200", host]);
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd = {
        let mut c = Command::new("traceroute");
        c.args(["-n", "-m", "20", "-w", "1", "-q", "2", host]);
        c
    };
    cmd.stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Não foi possível executar o traceroute: {e}"))?;
    let stdout = child.stdout.take().ok_or("Sem saída do traceroute")?;
    // O tracert do Windows usa codepage OEM (não-UTF8): ler bytes e converter com perda.
    let mut reader = BufReader::new(stdout);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf);
                if let Some(hop) = parse_hop_line(&line) {
                    on_hop(hop);
                }
            }
        }
    }
    let _ = child.wait().await;
    Ok(())
}

/// Gera conclusões em português a partir dos saltos coletados.
pub fn analyze(hops: &[Hop]) -> Vec<String> {
    let mut out = Vec::new();
    if hops.is_empty() {
        return out;
    }
    if let Some(first) = hops.iter().find(|h| h.ip.is_some()) {
        if let Some(ms) = first.rtt_ms {
            if ms > 10.0 {
                out.push(format!(
                    "Salto 1 (seu roteador) com {ms:.0} ms: isso indica Wi-Fi ruim ou roteador sobrecarregado. Prefira cabo Ethernet."
                ));
            } else {
                out.push(format!("Rede local OK: roteador responde em {ms:.0} ms."));
            }
        }
    }
    let mut prev: Option<&Hop> = None;
    let mut worst: Option<(&Hop, f64)> = None;
    for h in hops {
        if let (Some(p), Some(cur)) = (prev.and_then(|p| p.rtt_ms), h.rtt_ms) {
            let jump = cur - p;
            if jump > worst.map(|w| w.1).unwrap_or(0.0) {
                worst = Some((h, jump));
            }
        }
        if h.rtt_ms.is_some() {
            prev = Some(h);
        }
    }
    if let Some((h, jump)) = worst {
        if jump >= 12.0 {
            out.push(format!(
                "Maior salto de latência: +{jump:.0} ms no salto {} ({}). É onde a rota da operadora perde mais tempo.",
                h.n,
                h.ip.as_deref().unwrap_or("?")
            ));
        } else {
            out.push("Nenhum salto isolado com aumento grande: a latência cresce de forma gradual (típico de distância física).".into());
        }
    }
    let timeouts = hops.iter().filter(|h| h.ip.is_none()).count();
    if timeouts > 0 {
        out.push(format!(
            "{timeouts} salto(s) sem resposta. É comum, pois muitos roteadores bloqueiam ICMP; só preocupa se o destino final também falhar."
        ));
    }
    if let Some(last) = hops.iter().rev().find(|h| h.rtt_ms.is_some()) {
        out.push(format!(
            "Último salto que respondeu: {} ms (salto {}).",
            last.rtt_ms.map(|v| format!("{v:.0}")).unwrap_or_default(),
            last.n
        ));
    }
    out
}

// ---------------------------------------------------------------- WARP

#[derive(Debug, Clone, PartialEq)]
pub struct WarpComparison {
    pub without_ms: Option<f64>,
    pub with_ms: Option<f64>,
    pub without_loss: f64,
    pub with_loss: f64,
}

impl WarpComparison {
    pub fn verdict(&self) -> String {
        match (self.without_ms, self.with_ms) {
            (Some(a), Some(b)) => {
                let diff = a - b;
                if diff >= 3.0 {
                    format!("Com WARP o ping caiu {diff:.0} ms ({a:.0} → {b:.0} ms). A rota padrão da sua operadora está pior para este servidor.")
                } else if diff <= -3.0 {
                    format!("WARP piorou {:.0} ms ({a:.0} → {b:.0} ms). Sua rota normal já é a melhor.", -diff)
                } else {
                    format!("Sem diferença relevante ({a:.0} vs {b:.0} ms). Você provavelmente já está no limite físico da região.")
                }
            }
            _ => "Não foi possível medir um dos lados (servidor não respondeu).".into(),
        }
    }
}

fn warp_cli_path() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        let p = r"C:\Program Files\Cloudflare\Cloudflare WARP\warp-cli.exe";
        if std::path::Path::new(p).exists() {
            return Some(p.to_string());
        }
    }
    let probe = if cfg!(target_os = "windows") { "where" } else { "which" };
    let out = std::process::Command::new(probe).arg("warp-cli").output().ok()?;
    if out.status.success() {
        return Some("warp-cli".into());
    }
    None
}

pub fn warp_installed() -> bool {
    warp_cli_path().is_some()
}

async fn warp_cmd(args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(warp_cli_path()?);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = tokio::time::timeout(Duration::from_secs(15), cmd.output())
        .await
        .ok()?
        .ok()?;
    Some(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

async fn warp_connected() -> bool {
    warp_cmd(&["status"])
        .await
        .map(|s| s.to_lowercase().contains("status update: connected"))
        .unwrap_or(false)
}

async fn measure(target: &TargetConfig, samples: usize) -> (Option<f64>, f64) {
    let mut ok = Vec::new();
    for _ in 0..samples {
        if let Some(ms) = ping::probe_target(target, 1500).await.rtt_ms {
            ok.push(ms);
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    let loss = (samples - ok.len()) as f64 / samples as f64 * 100.0;
    let avg = (!ok.is_empty()).then(|| ok.iter().sum::<f64>() / ok.len() as f64);
    (avg, loss)
}

/// Mede o ping sem e com WARP e restaura o estado original do WARP.
pub async fn compare_warp(target: &TargetConfig, samples: usize) -> Result<WarpComparison, String> {
    if !warp_installed() {
        return Err("Cloudflare WARP não está instalado (baixe em one.one.one.one).".into());
    }
    let was_connected = warp_connected().await;
    if was_connected {
        warp_cmd(&["disconnect"]).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    let (without_ms, without_loss) = measure(target, samples).await;

    warp_cmd(&["connect"]).await;
    let mut up = false;
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(750)).await;
        if warp_connected().await {
            up = true;
            break;
        }
    }
    if !up {
        return Err("O WARP não conectou a tempo. Abra o app do WARP e tente novamente.".into());
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    let (with_ms, with_loss) = measure(target, samples).await;

    if !was_connected {
        warp_cmd(&["disconnect"]).await;
    }
    Ok(WarpComparison {
        without_ms,
        with_ms,
        without_loss,
        with_loss,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_hop() {
        let h = parse_hop_line("  2    <1 ms     2 ms     3 ms  10.0.0.1").unwrap();
        assert_eq!(h.n, 2);
        assert_eq!(h.ip.as_deref(), Some("10.0.0.1"));
        assert!((h.rtt_ms.unwrap() - 2.0).abs() < 0.01);
    }

    #[test]
    fn parses_timeout_hop() {
        let h = parse_hop_line("  3     *        *        *     Request timed out.").unwrap();
        assert!(h.ip.is_none() && h.rtt_ms.is_none());
    }

    #[test]
    fn parses_linux_hop() {
        let h = parse_hop_line(" 1  192.168.0.1  1.2 ms  1.0 ms").unwrap();
        assert_eq!(h.ip.as_deref(), Some("192.168.0.1"));
        assert!((h.rtt_ms.unwrap() - 1.1).abs() < 0.01);
    }

    #[test]
    fn parses_lossy_oem_line() {
        let raw = b"  4    12 ms    11 ms    12 ms  200.1.2.3\r\n";
        let h = parse_hop_line(&String::from_utf8_lossy(raw)).unwrap();
        assert_eq!(h.ip.as_deref(), Some("200.1.2.3"));
    }

    #[test]
    fn ignores_header() {
        assert!(parse_hop_line("Tracing route to 8.8.8.8").is_none());
    }

    #[test]
    fn analysis_flags_big_jump() {
        let hops = vec![
            Hop { n: 1, ip: Some("192.168.0.1".into()), rtt_ms: Some(1.0) },
            Hop { n: 2, ip: Some("10.1.1.1".into()), rtt_ms: Some(8.0) },
            Hop { n: 3, ip: Some("200.1.1.1".into()), rtt_ms: Some(45.0) },
        ];
        assert!(analyze(&hops).iter().any(|s| s.contains("+37 ms")));
    }
}
