use crate::models::{ProbeMode, TargetCategory, TargetConfig};
use serde::Deserialize;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct SdrConfig {
    pops: HashMap<String, SdrPop>,
}

#[derive(Debug, Deserialize)]
struct SdrPop {
    #[serde(default)]
    relays: Vec<SdrRelay>,
}

#[derive(Debug, Deserialize)]
struct SdrRelay {
    ipv4: String,
}

/// Returns the default set of monitoring targets focused on Brazilian FPS players
/// (Gamers Club, Counter-Strike 2 São Paulo, Valorant BR, general internet, and local gateway).
pub fn default_targets(gateway_ip: Option<String>) -> Vec<TargetConfig> {
    let mut targets = vec![
        TargetConfig {
            id: "gamersclub".to_string(),
            name: "Gamers Club".to_string(),
            host: "teste.gamersclub.com.br".to_string(),
            region: "São Paulo (AS268624)".to_string(),
            category: TargetCategory::Game,
            mode: ProbeMode::IcmpWithTcpFallback(443),
            note: "Servidor oficial de diagnóstico de rota e perda da Gamers Club.".to_string(),
        },
        TargetConfig {
            id: "cs2_gru_1".to_string(),
            name: "CS2 Valve (SP #1)".to_string(),
            host: "155.133.227.35".to_string(),
            region: "São Paulo (GRU)".to_string(),
            category: TargetCategory::Game,
            mode: ProbeMode::Icmp,
            note: "Relay Steam Datagram (SDR) da Valve em São Paulo para Counter-Strike 2.".to_string(),
        },
        TargetConfig {
            id: "cs2_gru_2".to_string(),
            name: "CS2 Valve (SP #2)".to_string(),
            host: "155.133.227.40".to_string(),
            region: "São Paulo (GRU)".to_string(),
            category: TargetCategory::Game,
            mode: ProbeMode::Icmp,
            note: "Segundo relay Valve SDR (GRU) para confirmar se há perda em rota específica.".to_string(),
        },
        TargetConfig {
            id: "valorant_sp".to_string(),
            name: "Valorant BR (SP)".to_string(),
            host: "dynamodb.sa-east-1.amazonaws.com".to_string(),
            region: "São Paulo (sa-east-1)".to_string(),
            category: TargetCategory::Game,
            mode: ProbeMode::IcmpWithTcpFallback(443),
            note: "Rota datacenter São Paulo (a Riot bloqueia ICMP nos IPs 45.7.36.0/22).".to_string(),
        },
        TargetConfig {
            id: "valorant_riot_api".to_string(),
            name: "Valorant Lobby/Riot".to_string(),
            host: "glz-br-1.na.a.pvp.net".to_string(),
            region: "Riot Edge BR".to_string(),
            category: TargetCategory::Game,
            mode: ProbeMode::Tcp(443),
            note: "Endpoint de sessão/lobby do Valorant BR (teste TCP:443).".to_string(),
        },
        TargetConfig {
            id: "faceit".to_string(),
            name: "Faceit".to_string(),
            host: "api.faceit.com".to_string(),
            region: "Matchmaking / API".to_string(),
            category: TargetCategory::Game,
            mode: ProbeMode::Tcp(443),
            note: "API de matchmaking da Faceit (TCP:443). Mede a rota até a plataforma, não o servidor da partida.".to_string(),
        },
        TargetConfig {
            id: "steam".to_string(),
            name: "Steam".to_string(),
            host: "steamcommunity.com".to_string(),
            region: "Steam Community".to_string(),
            category: TargetCategory::Game,
            mode: ProbeMode::Tcp(443),
            note: "Login, inventário e lobby do CS2 dependem da Steam (TCP:443).".to_string(),
        },
        TargetConfig {
            id: "discord".to_string(),
            name: "Discord".to_string(),
            host: "gateway.discord.gg".to_string(),
            region: "Voz / Chat".to_string(),
            category: TargetCategory::Internet,
            mode: ProbeMode::Tcp(443),
            note: "Gateway do Discord. Útil para saber se o lag no voice é da sua rede (TCP:443).".to_string(),
        },
        TargetConfig {
            id: "cloudflare".to_string(),
            name: "Cloudflare".to_string(),
            host: "1.1.1.1".to_string(),
            region: "Anycast BR".to_string(),
            category: TargetCategory::Internet,
            mode: ProbeMode::Icmp,
            note: "Referência global de baixa latência para verificar saúde geral da internet.".to_string(),
        },
        TargetConfig {
            id: "google".to_string(),
            name: "Google DNS".to_string(),
            host: "8.8.8.8".to_string(),
            region: "Anycast BR".to_string(),
            category: TargetCategory::Internet,
            mode: ProbeMode::Icmp,
            note: "Segunda referência de conectividade e estabilidade geral da internet.".to_string(),
        },
    ];

    if let Some(gw) = gateway_ip {
        targets.push(TargetConfig {
            id: "local_gateway".to_string(),
            name: "Roteador Local".to_string(),
            host: gw,
            region: "LAN / Wi-Fi".to_string(),
            category: TargetCategory::Local,
            mode: ProbeMode::Icmp,
            note: "Gateway local. Perda ou ping alto aqui indica problema no Wi-Fi/cabo/roteador.".to_string(),
        });
    }

    targets
}

/// Fetches the latest active Valve CS2 São Paulo (`gru`) relay IPv4 addresses
/// directly from Valve's public Steam Datagram Relay configuration API.
pub async fn fetch_valve_gru_relays() -> Option<Vec<String>> {
    tokio::task::spawn_blocking(|| {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(3))
            .timeout_read(Duration::from_secs(4))
            .build();

        let resp = agent
            .get("https://api.steampowered.com/ISteamApps/GetSDRConfig/v1?appid=730")
            .call()
            .ok()?;

        let config: SdrConfig = resp.into_json().ok()?;
        let gru = config.pops.get("gru")?;
        let ips: Vec<String> = gru
            .relays
            .iter()
            .map(|r| r.ipv4.clone())
            .filter(|ip| ip.parse::<Ipv4Addr>().is_ok())
            .take(2)
            .collect();

        if ips.is_empty() {
            None
        } else {
            Some(ips)
        }
    })
    .await
    .ok()
    .flatten()
}

/// Automatically detects the default local router/gateway IPv4 address.
pub fn detect_local_gateway() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        detect_gateway_linux()
    }
    #[cfg(target_os = "windows")]
    {
        detect_gateway_windows()
    }
    #[cfg(target_os = "macos")]
    {
        detect_gateway_macos()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

#[cfg(target_os = "linux")]
fn detect_gateway_linux() -> Option<String> {
    if let Ok(content) = std::fs::read_to_string("/proc/net/route") {
        for line in content.lines().skip(1) {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() >= 3 && fields[1] == "00000000" {
                if let Ok(raw) = u32::from_str_radix(fields[2], 16) {
                    let bytes = raw.to_le_bytes();
                    let ip = Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3]);
                    if !ip.is_unspecified() {
                        return Some(ip.to_string());
                    }
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn detect_gateway_windows() -> Option<String> {
    use std::process::Command;
    let output = Command::new("route")
        .args(["print", "0.0.0.0"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 3 && parts[0] == "0.0.0.0" && parts[1] == "0.0.0.0" {
            if let Ok(ip) = parts[2].parse::<Ipv4Addr>() {
                if !ip.is_unspecified() {
                    return Some(ip.to_string());
                }
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn detect_gateway_macos() -> Option<String> {
    use std::process::Command;
    let output = Command::new("route")
        .args(["-n", "get", "default"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("gateway:") {
            let candidate = rest.trim();
            if candidate.parse::<Ipv4Addr>().is_ok() {
                return Some(candidate.to_string());
            }
        }
    }
    None
}
