use crate::models::{ProbeMode, TargetConfig};
use std::time::{Duration, Instant};
use tokio::net::{lookup_host, TcpStream};
use tokio::process::Command;
use tokio::time::timeout;

#[derive(Debug, Clone)]
pub struct ProbeOutcome {
    pub rtt_ms: Option<f64>,
    pub protocol: String,
}

/// Probes a target once using its configured protocol (ICMP, TCP, or ICMP with TCP fallback).
pub async fn probe_target(target: &TargetConfig, timeout_ms: u64) -> ProbeOutcome {
    match target.mode {
        ProbeMode::Icmp => ProbeOutcome {
            rtt_ms: probe_icmp(&target.host, timeout_ms).await,
            protocol: "ICMP".to_string(),
        },
        ProbeMode::Tcp(port) => ProbeOutcome {
            rtt_ms: probe_tcp(&target.host, port, timeout_ms).await,
            protocol: format!("TCP:{port}"),
        },
        ProbeMode::IcmpWithTcpFallback(port) => {
            if let Some(ms) = probe_icmp(&target.host, timeout_ms).await {
                ProbeOutcome {
                    rtt_ms: Some(ms),
                    protocol: "ICMP".to_string(),
                }
            } else {
                let tcp = probe_tcp(&target.host, port, timeout_ms).await;
                ProbeOutcome {
                    rtt_ms: tcp,
                    protocol: if tcp.is_some() {
                        format!("TCP:{port}")
                    } else {
                        "ICMP/TCP".to_string()
                    },
                }
            }
        }
    }
}

/// Runs a single ICMP echo probe via the OS native `ping` tool.
/// Using the native utility avoids requiring raw-socket admin/root privileges
/// and stays 100% compatible with anti-cheat software (Vanguard / GCAC).
pub async fn probe_icmp(host: &str, timeout_ms: u64) -> Option<f64> {
    let mut cmd = Command::new("ping");
    #[cfg(target_os = "windows")]
    {
        cmd.args(["-n", "1", "-w", &timeout_ms.to_string(), host]);
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(target_os = "linux")]
    {
        let secs = ((timeout_ms as f64) / 1000.0).ceil().max(1.0) as u64;
        cmd.args(["-c", "1", "-W", &secs.to_string(), host]);
    }
    #[cfg(target_os = "macos")]
    {
        cmd.args(["-c", "1", "-W", &timeout_ms.to_string(), host]);
    }

    let wall_start = Instant::now();
    let hard_timeout = Duration::from_millis(timeout_ms + 800);
    let output = timeout(hard_timeout, cmd.output()).await.ok()?.ok()?;

    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    if let Some(parsed) = parse_ping_rtt_ms(&stdout) {
        return Some(parsed);
    }

    // Fallback: if ping exited 0 and received a reply line we couldn't parse due to locale,
    // check that 0% loss or TTL appears before falling back to wall time.
    let lower = stdout.to_lowercase();
    if lower.contains("ttl=") || lower.contains("0% loss") || lower.contains("0% de perda") {
        return Some(wall_start.elapsed().as_secs_f64() * 1000.0);
    }

    None
}

/// Measures TCP handshake RTT to `host:port`.
pub async fn probe_tcp(host: &str, port: u16, timeout_ms: u64) -> Option<f64> {
    let addr = format!("{host}:{port}");
    let dur = Duration::from_millis(timeout_ms);

    // Resolve first so DNS overhead doesn't skew TCP handshake RTT.
    let resolved = timeout(dur, lookup_host(&addr)).await.ok()?.ok()?.next()?;

    let start = Instant::now();
    match timeout(dur, TcpStream::connect(resolved)).await {
        Ok(Ok(_stream)) => Some(start.elapsed().as_secs_f64() * 1000.0),
        _ => None,
    }
}

/// Measures how long the system's currently configured DNS resolver takes to resolve a domain.
pub async fn measure_system_dns_latency() -> Option<f64> {
    let start = Instant::now();
    let res = timeout(
        Duration::from_millis(2500),
        lookup_host("teste.gamersclub.com.br:443"),
    )
    .await;
    match res {
        Ok(Ok(mut iter)) => {
            if iter.next().is_some() {
                Some(start.elapsed().as_secs_f64() * 1000.0)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Parses ICMP RTT in milliseconds from Linux, macOS, and Windows (EN / PT-BR / ES) `ping` output.
pub fn parse_ping_rtt_ms(output: &str) -> Option<f64> {
    let lower = output.to_lowercase();

    // Common reply tokens across locales:
    // EN Linux/macOS/Windows: "time=12.4 ms", "time=12ms", "time<1ms"
    // PT-BR Windows: "tempo=12ms", "tempo<1ms"
    // ES Windows: "tiempo=12ms", "tiempo<1ms"
    // DE Windows: "zeit=12ms", "zeit<1ms"
    // FR Windows: "temps=12ms", "temps<1ms"
    let markers = [
        "time=", "time<", "tempo=", "tempo<", "tiempo=", "tiempo<", "zeit=", "zeit<", "temps=",
        "temps<",
    ];

    for line in lower.lines() {
        for marker in &markers {
            if let Some(idx) = line.find(marker) {
                let after = &line[idx + marker.len()..];
                let num_str: String = after
                    .trim_start()
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
                    .map(|c| if c == ',' { '.' } else { c })
                    .collect();

                if let Ok(val) = num_str.parse::<f64>() {
                    if marker.ends_with('<') && val <= 1.0 {
                        return Some(0.5);
                    }
                    return Some(val);
                }
            }
        }
    }

    // Fallback: parse Linux/macOS summary line `min/avg/max/... = 12.1/12.1/12.1/...`
    for line in lower.lines() {
        if line.contains("min/avg/max") {
            if let Some(eq_idx) = line.find('=') {
                let stats = line[eq_idx + 1..].trim();
                let parts: Vec<&str> = stats.split('/').collect();
                if parts.len() >= 2 {
                    if let Ok(avg) = parts[1].trim().parse::<f64>() {
                        return Some(avg);
                    }
                }
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::parse_ping_rtt_ms;

    #[test]
    fn parses_linux_ping_output() {
        let sample = "\
PING 1.1.1.1 (1.1.1.1) 56(84) bytes of data.
64 bytes from 1.1.1.1: icmp_seq=1 ttl=57 time=12.4 ms

--- 1.1.1.1 ping statistics ---
1 packets transmitted, 1 received, 0% packet loss, time 0ms
rtt min/avg/max/mdev = 12.400/12.400/12.400/0.000 ms";
        assert_eq!(parse_ping_rtt_ms(sample), Some(12.4));
    }

    #[test]
    fn parses_windows_ptbr_ping_output() {
        let sample = "\
Disparando teste.gamersclub.com.br [45.164.124.10] com 32 bytes de dados:
Resposta de 45.164.124.10: bytes=32 tempo=18ms TTL=56

Estatísticas do Ping para 45.164.124.10:
    Pacotes: Enviados = 1, Recebidos = 1, Perdidos = 0 (0% de perda)";
        assert_eq!(parse_ping_rtt_ms(sample), Some(18.0));
    }

    #[test]
    fn parses_windows_ptbr_sub_millisecond_ping() {
        let sample = "Resposta de 192.168.1.1: bytes=32 tempo<1ms TTL=64";
        assert_eq!(parse_ping_rtt_ms(sample), Some(0.5));
    }

    #[test]
    fn parses_windows_en_ping_output() {
        let sample = "Reply from 155.133.227.35: bytes=32 time=27ms TTL=54";
        assert_eq!(parse_ping_rtt_ms(sample), Some(27.0));
    }

    #[test]
    fn returns_none_on_timeout() {
        let sample = "Esgotado o tempo limite do pedido.";
        assert_eq!(parse_ping_rtt_ms(sample), None);
    }
}
