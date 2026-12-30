use crate::models::{DnsBenchResult, DnsPreset, NetworkInterface};
use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::process::Command;
use tokio::time::timeout;

/// Returns curated DNS presets popular with gamers in Brazil.
pub fn presets() -> Vec<DnsPreset> {
    vec![
        DnsPreset {
            id: "cloudflare".to_string(),
            name: "Cloudflare".to_string(),
            primary: "1.1.1.1".to_string(),
            secondary: "1.0.0.1".to_string(),
            description: "Baixíssima latência no Brasil (PTT/IX.br) e foco em privacidade.".to_string(),
            is_dhcp: false,
        },
        DnsPreset {
            id: "google".to_string(),
            name: "Google Public DNS".to_string(),
            primary: "8.8.8.8".to_string(),
            secondary: "8.8.4.4".to_string(),
            description: "Altíssima estabilidade e ótima distribuição global.".to_string(),
            is_dhcp: false,
        },
        DnsPreset {
            id: "quad9".to_string(),
            name: "Quad9".to_string(),
            primary: "9.9.9.9".to_string(),
            secondary: "149.112.112.112".to_string(),
            description: "Proteção contra domínios maliciosos com presença em São Paulo.".to_string(),
            is_dhcp: false,
        },
        DnsPreset {
            id: "cloudflare_sec".to_string(),
            name: "Cloudflare Security".to_string(),
            primary: "1.1.1.2".to_string(),
            secondary: "1.0.0.2".to_string(),
            description: "Velocidade da Cloudflare com bloqueio de malware.".to_string(),
            is_dhcp: false,
        },
        DnsPreset {
            id: "opendns".to_string(),
            name: "OpenDNS (Cisco)".to_string(),
            primary: "208.67.222.222".to_string(),
            secondary: "208.67.220.220".to_string(),
            description: "DNS tradicional da Cisco com boa estabilidade.".to_string(),
            is_dhcp: false,
        },
        DnsPreset {
            id: "adguard".to_string(),
            name: "AdGuard DNS".to_string(),
            primary: "94.140.14.14".to_string(),
            secondary: "94.140.15.15".to_string(),
            description: "Bloqueio de anúncios e rastreadores em nível de DNS.".to_string(),
            is_dhcp: false,
        },
        DnsPreset {
            id: "dhcp".to_string(),
            name: "Automático (DHCP / Provedor)".to_string(),
            primary: "Automático".to_string(),
            secondary: "Automático".to_string(),
            description: "Restaura o DNS padrão fornecido pelo seu roteador/provedor.".to_string(),
            is_dhcp: true,
        },
    ]
}

/// Validates an IPv4 address string.
pub fn validate_ipv4(ip: &str) -> Result<Ipv4Addr, String> {
    ip.trim()
        .parse::<Ipv4Addr>()
        .map_err(|_| format!("Endereço IPv4 inválido: '{}'", ip.trim()))
}

/// Builds a minimal RFC 1035 DNS A-record query packet for `domain`.
pub fn build_dns_query(tx_id: u16, domain: &str) -> Vec<u8> {
    let mut packet = Vec::with_capacity(64);
    // Header: ID, Flags (0x0100 = standard query, RD=1), QDCOUNT=1, AN/NS/AR=0
    packet.extend_from_slice(&tx_id.to_be_bytes());
    packet.extend_from_slice(&0x0100u16.to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());

    // QNAME
    for label in domain.split('.') {
        let bytes = label.as_bytes();
        packet.push(bytes.len() as u8);
        packet.extend_from_slice(bytes);
    }
    packet.push(0); // root terminator

    // QTYPE = A (1), QCLASS = IN (1)
    packet.extend_from_slice(&1u16.to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes());
    packet
}

/// Sends a real UDP DNS query directly to `dns_ip:53` and returns RTT in milliseconds.
pub async fn probe_dns_udp(dns_ip: &str, domain: &str, timeout_ms: u64, tx_id: u16) -> Option<f64> {
    let ip: Ipv4Addr = dns_ip.parse().ok()?;
    let target = SocketAddr::from((ip, 53));
    let socket = UdpSocket::bind("0.0.0.0:0").await.ok()?;
    let query = build_dns_query(tx_id, domain);

    let start = Instant::now();
    socket.send_to(&query, target).await.ok()?;

    let mut buf = [0u8; 512];
    let recv = timeout(Duration::from_millis(timeout_ms), socket.recv_from(&mut buf)).await;
    match recv {
        Ok(Ok((len, _))) if len >= 12 => {
            let resp_id = u16::from_be_bytes([buf[0], buf[1]]);
            if resp_id == tx_id {
                Some(start.elapsed().as_secs_f64() * 1000.0)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Benchmarks a DNS preset with 3 live UDP queries and returns average latency and success rate.
pub async fn benchmark_preset(preset: &DnsPreset) -> DnsBenchResult {
    if preset.is_dhcp {
        return DnsBenchResult {
            preset_id: preset.id.clone(),
            latency_ms: None,
            success_rate: 0.0,
        };
    }

    let domains = [
        "teste.gamersclub.com.br",
        "steampowered.com",
        "riotgames.com",
    ];
    let mut times = Vec::new();
    for (idx, domain) in domains.iter().enumerate() {
        let tx_id = 0x4E50u16.wrapping_add(idx as u16 * 17);
        if let Some(ms) = probe_dns_udp(&preset.primary, domain, 1500, tx_id).await {
            times.push(ms);
        }
    }

    let success_rate = (times.len() as f64 / domains.len() as f64) * 100.0;
    let latency_ms = if times.is_empty() {
        None
    } else {
        Some(times.iter().sum::<f64>() / times.len() as f64)
    };

    DnsBenchResult {
        preset_id: preset.id.clone(),
        latency_ms,
        success_rate,
    }
}

/// Lists active network interfaces and their currently configured DNS servers.
pub async fn list_interfaces() -> Vec<NetworkInterface> {
    #[cfg(target_os = "windows")]
    {
        list_interfaces_windows().await
    }
    #[cfg(target_os = "linux")]
    {
        list_interfaces_linux().await
    }
    #[cfg(target_os = "macos")]
    {
        list_interfaces_macos().await
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        vec![NetworkInterface {
            name: "Padrão".to_string(),
            current_dns: vec![],
            is_dhcp: true,
        }]
    }
}

/// Applies static primary (and optional secondary) IPv4 DNS to the selected network interface.
pub async fn apply_dns(
    interface_name: &str,
    primary: &str,
    secondary: Option<&str>,
) -> Result<String, String> {
    let p_ip = validate_ipv4(primary)?.to_string();
    let s_ip = match secondary {
        Some(s) if !s.trim().is_empty() => Some(validate_ipv4(s)?.to_string()),
        _ => None,
    };

    #[cfg(target_os = "windows")]
    {
        apply_dns_windows(interface_name, &p_ip, s_ip.as_deref()).await
    }
    #[cfg(target_os = "linux")]
    {
        apply_dns_linux(interface_name, &p_ip, s_ip.as_deref()).await
    }
    #[cfg(target_os = "macos")]
    {
        apply_dns_macos(interface_name, &p_ip, s_ip.as_deref()).await
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = (interface_name, p_ip, s_ip);
        Err("Alteração automática de DNS não suportada neste sistema operacional.".to_string())
    }
}

/// Restores automatic DNS (DHCP) on the selected network interface.
pub async fn reset_dns_dhcp(interface_name: &str) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        reset_dns_windows(interface_name).await
    }
    #[cfg(target_os = "linux")]
    {
        reset_dns_linux(interface_name).await
    }
    #[cfg(target_os = "macos")]
    {
        reset_dns_macos(interface_name).await
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = interface_name;
        Err("Restauração automática de DNS não suportada neste sistema operacional.".to_string())
    }
}

/// Flushes the OS local DNS resolver cache.
pub async fn flush_dns_cache() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        flush_dns_windows().await
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = Command::new("resolvectl").arg("flush-caches").output().await {
            if out.status.success() {
                return Ok("Cache DNS limpo (resolvectl flush-caches).".to_string());
            }
        }
        Ok("No Linux sem systemd-resolved, as alterações entram em vigor imediatamente.".to_string())
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("dscacheutil").arg("-flushcache").output().await;
        Ok("Cache DNS limpo (dscacheutil -flushcache).".to_string())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        Ok("Limpeza de cache DNS não necessária nesta plataforma.".to_string())
    }
}

/// Combines trimmed `stderr` and `stdout` bytes into a single readable diagnostic message.
/// Useful on Windows where tools like `ipconfig` write error details to `stdout`.
pub fn combine_process_output(stdout: &[u8], stderr: &[u8]) -> String {
    let err_txt = String::from_utf8_lossy(stderr).trim().to_string();
    let out_txt = String::from_utf8_lossy(stdout).trim().to_string();
    match (err_txt.is_empty(), out_txt.is_empty()) {
        (false, false) => format!("{err_txt} | {out_txt}"),
        (false, true) => err_txt,
        (true, false) => out_txt,
        (true, true) => String::new(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowsFlushProbe {
    Ok,
    ServiceStopped(String),
    NeedsAdmin(String),
}

/// Parses the stdout emitted by the non-elevated Windows DNS cache flush probe script.
pub fn parse_windows_flush_probe(stdout: &str) -> WindowsFlushProbe {
    for line in stdout.lines() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed == "OK" {
            return WindowsFlushProbe::Ok;
        }
        if let Some(status) = trimmed.strip_prefix("STOPPED|") {
            return WindowsFlushProbe::ServiceStopped(status.trim().to_string());
        }
        if let Some(err) = trimmed.strip_prefix("NEED_ADMIN|") {
            return WindowsFlushProbe::NeedsAdmin(err.trim().to_string());
        }
    }
    WindowsFlushProbe::NeedsAdmin(stdout.trim().trim_start_matches('\u{feff}').to_string())
}

// ============================================================================
// PowerShell UTF-16LE Base64 encoder (eliminates all quote/encoding bugs)
// ============================================================================

/// Encodes a PowerShell script as UTF-16LE Base64 for `powershell -EncodedCommand`.
/// This avoids every Windows nested-quote and OEM codepage (CP850) bug.
pub fn encode_powershell_utf16le_base64(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }

    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Returns matching IPv6 DNS servers for well-known IPv4 DNS providers
/// so Brazilian IPv6 ISPs (Vivo, Claro, TIM, Oi) don't bypass the chosen DNS.
pub fn matching_ipv6_dns(primary_v4: &str) -> Option<(&'static str, &'static str)> {
    match primary_v4.trim() {
        "1.1.1.1" => Some(("2606:4700:4700::1111", "2606:4700:4700::1001")),
        "1.1.1.2" => Some(("2606:4700:4700::1112", "2606:4700:4700::1002")),
        "8.8.8.8" => Some(("2001:4860:4860::8888", "2001:4860:4860::8844")),
        "9.9.9.9" => Some(("2620:fe::fe", "2620:fe::9")),
        "208.67.222.222" => Some(("2620:119:35::35", "2620:119:53::53")),
        "94.140.14.14" => Some(("2a10:50c0::ad1:ff", "2a10:50c0::ad2:ff")),
        _ => None,
    }
}

// ============================================================================
// Windows implementation
// ============================================================================

#[cfg(target_os = "windows")]
pub(crate) async fn run_hidden(program: &str, args: &[&str]) -> Result<std::process::Output, String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .await
        .map_err(|e| format!("Erro ao executar {program}: {e}"))
}

#[cfg(target_os = "windows")]
fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(target_os = "windows")]
async fn is_windows_admin() -> bool {
    let script = "[bool]([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)";
    let encoded = encode_powershell_utf16le_base64(script);
    if let Ok(out) = run_hidden(
        "powershell.exe",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &encoded],
    )
    .await
    {
        if out.status.success() {
            return String::from_utf8_lossy(&out.stdout)
                .trim()
                .eq_ignore_ascii_case("true");
        }
    }
    false
}

#[cfg(target_os = "windows")]
async fn list_interfaces_windows() -> Vec<NetworkInterface> {
    // Emit UTF-8 and prioritize adapters that have an active default IPv4 route (real internet adapter first)
    let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$defaultIfs = @(Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Sort-Object RouteMetric, InterfaceMetric | Select-Object -ExpandProperty InterfaceIndex -Unique)
$adapters = @(Get-NetAdapter | Where-Object { $_.Status -eq 'Up' })
$ordered = @()
foreach ($idx in $defaultIfs) {
    $ordered += $adapters | Where-Object { $_.ifIndex -eq $idx }
}
$ordered += $adapters | Where-Object { $defaultIfs -notcontains $_.ifIndex }
foreach ($a in $ordered) {
    $dns = (Get-DnsClientServerAddress -InterfaceIndex $a.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses
    $dnsStr = if ($dns) { $dns -join ',' } else { '' }
    Write-Output ($a.Name + '|' + $dnsStr)
}
"#;
    let encoded = encode_powershell_utf16le_base64(script);
    let mut interfaces = Vec::new();
    if let Ok(out) = run_hidden(
        "powershell.exe",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &encoded],
    )
    .await
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let trimmed = line.trim().trim_start_matches('\u{feff}');
                if let Some((name, dns_csv)) = trimmed.split_once('|') {
                    let clean_name = name.trim().to_string();
                    if clean_name.is_empty() || interfaces.iter().any(|i: &NetworkInterface| i.name == clean_name) {
                        continue;
                    }
                    let dns_list: Vec<String> = dns_csv
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    interfaces.push(NetworkInterface {
                        name: clean_name,
                        is_dhcp: dns_list.is_empty(),
                        current_dns: dns_list,
                    });
                }
            }
        }
    }

    if interfaces.is_empty() {
        if let Ok(out) = run_hidden("netsh", &["interface", "ip", "show", "dnsservers"]).await {
            let text = String::from_utf8_lossy(&out.stdout);
            interfaces = parse_windows_netsh_dns(&text);
        }
    }

    if interfaces.is_empty() {
        interfaces.push(NetworkInterface {
            name: "Ethernet".to_string(),
            current_dns: vec![],
            is_dhcp: true,
        });
    }

    interfaces
}

/// Runs a PowerShell script directly if already elevated, or via Windows UAC
/// (`Start-Process -Verb RunAs -PassThru -Wait`) using `-EncodedCommand` (UTF-16LE Base64)
/// so quotes, spaces, and accented interface names (e.g. "Conexão Local") never break.
#[cfg(target_os = "windows")]
pub(crate) async fn run_admin_powershell_windows(action_script: &str, action_label: &str) -> Result<(), String> {
    let err_path = std::env::temp_dir().join(format!("netpulse_dns_err_{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&err_path);
    let q_err = ps_single_quote(&err_path.to_string_lossy());

    let wrapped_inner = format!(
        "$ErrorActionPreference = 'Stop'\n\
         [Console]::OutputEncoding = [System.Text.Encoding]::UTF8\n\
         try {{\n\
         {action_script}\n\
         exit 0\n\
         }} catch {{\n\
         $_.Exception.Message | Out-File -FilePath {q_err} -Encoding UTF8\n\
         exit 1\n\
         }}"
    );
    let inner_b64 = encode_powershell_utf16le_base64(&wrapped_inner);

    let out = if is_windows_admin().await {
        run_hidden(
            "powershell.exe",
            &[
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-EncodedCommand",
                &inner_b64,
            ],
        )
        .await?
    } else {
        // Launch elevated PowerShell via UAC using pure-ASCII Base64 -EncodedCommand (zero nested quote bugs!)
        let launcher = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8\n\
             try {{\n\
                 $p = Start-Process -FilePath 'powershell.exe' -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-WindowStyle','Hidden','-EncodedCommand','{inner_b64}') -Verb RunAs -PassThru -Wait\n\
                 exit $p.ExitCode\n\
             }} catch {{\n\
                 Write-Error $_.Exception.Message\n\
                 exit 1223\n\
             }}"
        );
        let launcher_b64 = encode_powershell_utf16le_base64(&launcher);
        run_hidden(
            "powershell.exe",
            &[
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                &launcher_b64,
            ],
        )
        .await?
    };

    let captured_err = std::fs::read_to_string(&err_path)
        .ok()
        .map(|s| s.trim().trim_start_matches('\u{feff}').to_string())
        .filter(|s| !s.is_empty());
    let _ = std::fs::remove_file(&err_path);

    if out.status.success() {
        return Ok(());
    }

    if let Some(detail) = captured_err {
        return Err(format!("Falha ao {action_label} no Windows: {detail}"));
    }

    let code = out.status.code().unwrap_or(-1);
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let lower = stderr.to_lowercase();
    if code == 1223 || lower.contains("cancel") || lower.contains("cancelada") {
        Err(format!(
            "Operação para {action_label} cancelada na janela de permissão (UAC) do Windows."
        ))
    } else if !stderr.is_empty() {
        Err(format!(
            "Erro ao elevar permissão para {action_label}: {stderr}"
        ))
    } else {
        Err(format!(
            "Não foi possível {action_label} (código {code}). Execute o NetPulse como Administrador."
        ))
    }
}

#[cfg(target_os = "windows")]
async fn flush_dns_windows() -> Result<String, String> {
    let ipconfig_detail = match run_hidden("ipconfig", &["/flushdns"]).await {
        Ok(out) if out.status.success() => {
            return Ok("Cache DNS do Windows limpo com sucesso!".to_string());
        }
        Ok(out) => combine_process_output(&out.stdout, &out.stderr),
        Err(err) => err,
    };

    let probe_script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$errMsg = ''
try {
    Clear-DnsClientCache -ErrorAction Stop
    Write-Output 'OK'
    exit 0
} catch {
    $errMsg = $_.Exception.Message
}
$svc = Get-Service -Name Dnscache -ErrorAction SilentlyContinue
if ($null -ne $svc -and $svc.Status -ne 'Running') {
    Write-Output ('STOPPED|' + $svc.Status)
    exit 0
}
Write-Output ('NEED_ADMIN|' + $errMsg)
exit 1
"#;
    let probe_b64 = encode_powershell_utf16le_base64(probe_script);
    let probe_out = match run_hidden(
        "powershell.exe",
        &[
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &probe_b64,
        ],
    )
    .await
    {
        Ok(out) => out,
        Err(ps_err) => {
            let detail = if !ipconfig_detail.is_empty() {
                ipconfig_detail
            } else {
                ps_err
            };
            return Err(format!("Falha ao limpar cache DNS: {detail}"));
        }
    };

    match parse_windows_flush_probe(&String::from_utf8_lossy(&probe_out.stdout)) {
        WindowsFlushProbe::Ok => Ok("Cache DNS do Windows limpo com sucesso!".to_string()),
        WindowsFlushProbe::ServiceStopped(_) => Ok(
            "O serviço 'Cliente DNS' (Dnscache) está desativado no Windows — já não há cache DNS local ativo."
                .to_string(),
        ),
        WindowsFlushProbe::NeedsAdmin(non_admin_err) => {
            if is_windows_admin().await {
                let detail = if !non_admin_err.is_empty() {
                    non_admin_err
                } else if !ipconfig_detail.is_empty() {
                    ipconfig_detail
                } else {
                    "Verifique se o serviço 'Cliente DNS' (Dnscache) está em execução.".to_string()
                };
                return Err(format!("Falha ao limpar cache DNS: {detail}"));
            }

            let elevated_script = r#"
$svc = Get-Service -Name Dnscache -ErrorAction SilentlyContinue
if ($null -ne $svc -and $svc.Status -ne 'Running') {
    exit 0
}
$flushed = $false
try {
    Clear-DnsClientCache -ErrorAction Stop
    $flushed = $true
} catch {}
$out = (& ipconfig /flushdns 2>&1 | Out-String).Trim()
if ($LASTEXITCODE -eq 0) {
    $flushed = $true
}
if (-not $flushed) {
    if ($out) { throw $out } else { throw 'Clear-DnsClientCache e ipconfig /flushdns falharam.' }
}
"#;
            run_admin_powershell_windows(elevated_script, "limpar o cache DNS").await?;
            Ok("Cache DNS do Windows limpo com sucesso (via Administrador)!".to_string())
        }
    }
}

#[cfg(target_os = "windows")]
async fn apply_dns_windows(
    interface_name: &str,
    primary: &str,
    secondary: Option<&str>,
) -> Result<String, String> {
    let q_iface = ps_single_quote(interface_name);
    let dns_v4_array = match secondary {
        Some(sec) => format!("@('{primary}','{sec}')"),
        None => format!("@('{primary}')"),
    };
    let netsh_v4_sec = match secondary {
        Some(sec) => format!(
            "netsh interface ipv4 add dnsservers name=$idx address={sec} index=2 validate=no | Out-Null"
        ),
        None => String::new(),
    };
    let ipv6_block = match matching_ipv6_dns(primary) {
        Some((v6_1, v6_2)) => format!(
            "try {{\n\
             netsh interface ipv6 set dnsservers name=$idx source=static address={v6_1} validate=no | Out-Null\n\
             netsh interface ipv6 add dnsservers name=$idx address={v6_2} index=2 validate=no | Out-Null\n\
             }} catch {{}}"
        ),
        None => String::new(),
    };

    let action = format!(
        "$alias = {q_iface}\n\
         $adapter = Get-NetAdapter -Name $alias -ErrorAction Stop\n\
         $idx = $adapter.ifIndex\n\
         Set-DnsClientServerAddress -InterfaceIndex $idx -ServerAddresses {dns_v4_array}\n\
         $check = (Get-DnsClientServerAddress -InterfaceIndex $idx -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses\n\
         if (-not ($check -contains '{primary}')) {{\n\
             netsh interface ipv4 set dnsservers name=$idx source=static address={primary} validate=no | Out-Null\n\
             {netsh_v4_sec}\n\
         }}\n\
         {ipv6_block}\n\
         Clear-DnsClientCache -ErrorAction SilentlyContinue\n\
         ipconfig /flushdns | Out-Null"
    );

    run_admin_powershell_windows(&action, "alterar o DNS").await?;

    let sec_label = secondary.map(|s| format!(" / {s}")).unwrap_or_default();
    Ok(format!(
        "DNS da placa '{interface_name}' alterado para {primary}{sec_label} e cache limpo!"
    ))
}

#[cfg(target_os = "windows")]
async fn reset_dns_windows(interface_name: &str) -> Result<String, String> {
    let q_iface = ps_single_quote(interface_name);
    let action = format!(
        "$alias = {q_iface}\n\
         $adapter = Get-NetAdapter -Name $alias -ErrorAction Stop\n\
         $idx = $adapter.ifIndex\n\
         Set-DnsClientServerAddress -InterfaceIndex $idx -ResetServerAddresses\n\
         try {{ netsh interface ipv6 set dnsservers name=$idx source=dhcp | Out-Null }} catch {{}}\n\
         Clear-DnsClientCache -ErrorAction SilentlyContinue\n\
         ipconfig /flushdns | Out-Null"
    );

    run_admin_powershell_windows(&action, "restaurar o DNS").await?;

    Ok(format!(
        "DNS da placa '{interface_name}' restaurado para Automático (DHCP)!"
    ))
}

/// Parses `netsh interface ip show dnsservers` output (EN & PT-BR).
#[allow(dead_code)]
pub fn parse_windows_netsh_dns(text: &str) -> Vec<NetworkInterface> {
    let mut result = Vec::new();
    let mut current: Option<NetworkInterface> = None;

    for line in text.lines() {
        let trimmed = line.trim();
        if let (Some(start), Some(end)) = (trimmed.find('"'), trimmed.rfind('"')) {
            if end > start {
                if let Some(prev) = current.take() {
                    result.push(prev);
                }
                let name = trimmed[start + 1..end].to_string();
                current = Some(NetworkInterface {
                    name,
                    current_dns: Vec::new(),
                    is_dhcp: false,
                });
                continue;
            }
        }

        if let Some(ref mut iface) = current {
            let lower = trimmed.to_lowercase();
            if lower.contains("dhcp") {
                iface.is_dhcp = true;
            }
            for token in trimmed.split_whitespace() {
                if token.parse::<Ipv4Addr>().is_ok() {
                    iface.current_dns.push(token.to_string());
                }
            }
        }
    }

    if let Some(last) = current {
        result.push(last);
    }
    result
}

// ============================================================================
// Linux implementation
// ============================================================================

#[cfg(target_os = "linux")]
async fn list_interfaces_linux() -> Vec<NetworkInterface> {
    let mut interfaces = Vec::new();

    // Try NetworkManager first (most desktop Linux distros)
    if let Ok(out) = Command::new("nmcli")
        .args(["-t", "-f", "NAME,DEVICE", "connection", "show", "--active"])
        .output()
        .await
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let Some((conn_name, device)) = line.split_once(':') else {
                    continue;
                };
                if device == "lo" || conn_name.is_empty() {
                    continue;
                }
                let mut dns_list = Vec::new();
                if let Ok(d_out) = Command::new("nmcli")
                    .args(["-g", "IP4.DNS", "connection", "show", conn_name])
                    .output()
                    .await
                {
                    let d_text = String::from_utf8_lossy(&d_out.stdout);
                    for part in d_text.split(['|', '\n', ',', ' ']) {
                        let p = part.trim();
                        if p.parse::<Ipv4Addr>().is_ok() {
                            dns_list.push(p.to_string());
                        }
                    }
                }
                interfaces.push(NetworkInterface {
                    name: conn_name.to_string(),
                    is_dhcp: dns_list.is_empty(),
                    current_dns: dns_list,
                });
            }
        }
    }

    // Fallback: inspect /etc/resolv.conf
    if interfaces.is_empty() {
        let mut dns_list = Vec::new();
        if let Ok(content) = std::fs::read_to_string("/etc/resolv.conf") {
            for line in content.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("nameserver") {
                    let ip = rest.trim();
                    if !ip.is_empty() {
                        dns_list.push(ip.to_string());
                    }
                }
            }
        }
        interfaces.push(NetworkInterface {
            name: "/etc/resolv.conf".to_string(),
            is_dhcp: false,
            current_dns: dns_list,
        });
    }

    interfaces
}

#[cfg(target_os = "linux")]
async fn apply_dns_linux(
    interface_name: &str,
    primary: &str,
    secondary: Option<&str>,
) -> Result<String, String> {
    if interface_name != "/etc/resolv.conf" {
        let dns_val = match secondary {
            Some(s) => format!("{primary} {s}"),
            None => primary.to_string(),
        };
        let mod_out = Command::new("nmcli")
            .args([
                "connection",
                "modify",
                interface_name,
                "ipv4.dns",
                &dns_val,
                "ipv4.ignore-auto-dns",
                "yes",
            ])
            .output()
            .await
            .map_err(|e| format!("Erro ao executar nmcli: {e}"))?;

        if mod_out.status.success() {
            let _ = Command::new("nmcli")
                .args(["connection", "up", interface_name])
                .output()
                .await;
            return Ok(format!(
                "DNS da conexão '{interface_name}' alterado para {dns_val} via NetworkManager!"
            ));
        }
        let err = String::from_utf8_lossy(&mod_out.stderr);
        return Err(format!(
            "Permissão necessária ou falha no nmcli ({}). Tente executar com `sudo`.",
            err.trim()
        ));
    }

    let mut content = format!("# Gerenciado pelo NetPulse\nnameserver {primary}\n");
    if let Some(sec) = secondary {
        content.push_str(&format!("nameserver {sec}\n"));
    }

    match std::fs::write("/etc/resolv.conf", content) {
        Ok(_) => Ok(format!(
            "DNS atualizado em /etc/resolv.conf para {primary}{}!",
            secondary.map(|s| format!(" / {s}")).unwrap_or_default()
        )),
        Err(e) => Err(format!(
            "Sem permissão para editar /etc/resolv.conf ({e}). Rode com `sudo netpulse`."
        )),
    }
}

#[cfg(target_os = "linux")]
async fn reset_dns_linux(interface_name: &str) -> Result<String, String> {
    if interface_name != "/etc/resolv.conf" {
        let mod_out = Command::new("nmcli")
            .args([
                "connection",
                "modify",
                interface_name,
                "ipv4.dns",
                "",
                "ipv4.ignore-auto-dns",
                "no",
            ])
            .output()
            .await
            .map_err(|e| format!("Erro ao executar nmcli: {e}"))?;

        if mod_out.status.success() {
            let _ = Command::new("nmcli")
                .args(["connection", "up", interface_name])
                .output()
                .await;
            return Ok(format!(
                "DNS da conexão '{interface_name}' restaurado para Automático (DHCP)!"
            ));
        }
        return Err(format!(
            "Falha ao restaurar DHCP via nmcli: {}",
            String::from_utf8_lossy(&mod_out.stderr).trim()
        ));
    }

    Err("No modo /etc/resolv.conf direto, reinicie o NetworkManager/DHCP ou rode com nmcli.".to_string())
}

// ============================================================================
// macOS implementation
// ============================================================================

#[cfg(target_os = "macos")]
async fn list_interfaces_macos() -> Vec<NetworkInterface> {
    let mut interfaces = Vec::new();
    if let Ok(out) = Command::new("networksetup")
        .arg("-listallnetworkservices")
        .output()
        .await
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines().skip(1) {
                let svc = line.trim();
                if svc.is_empty() || svc.starts_with('*') {
                    continue;
                }
                let mut dns_list = Vec::new();
                let mut is_dhcp = false;
                if let Ok(d_out) = Command::new("networksetup")
                    .args(["-getdnsservers", svc])
                    .output()
                    .await
                {
                    let d_text = String::from_utf8_lossy(&d_out.stdout);
                    if d_text.contains("There aren't any DNS Servers") {
                        is_dhcp = true;
                    } else {
                        for dline in d_text.lines() {
                            let ip = dline.trim();
                            if ip.parse::<Ipv4Addr>().is_ok() {
                                dns_list.push(ip.to_string());
                            }
                        }
                    }
                }
                interfaces.push(NetworkInterface {
                    name: svc.to_string(),
                    current_dns: dns_list,
                    is_dhcp,
                });
            }
        }
    }
    if interfaces.is_empty() {
        interfaces.push(NetworkInterface {
            name: "Wi-Fi".to_string(),
            current_dns: vec![],
            is_dhcp: true,
        });
    }
    interfaces
}

#[cfg(target_os = "macos")]
async fn apply_dns_macos(
    interface_name: &str,
    primary: &str,
    secondary: Option<&str>,
) -> Result<String, String> {
    let mut args = vec!["-setdnsservers", interface_name, primary];
    if let Some(sec) = secondary {
        args.push(sec);
    }
    let out = Command::new("networksetup")
        .args(&args)
        .output()
        .await
        .map_err(|e| format!("Erro ao executar networksetup: {e}"))?;
    if out.status.success() {
        let _ = flush_dns_cache().await;
        Ok(format!("DNS de '{interface_name}' atualizado com sucesso!"))
    } else {
        Err(format!(
            "Falha ao alterar DNS (tente com sudo): {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(target_os = "macos")]
async fn reset_dns_macos(interface_name: &str) -> Result<String, String> {
    let out = Command::new("networksetup")
        .args(["-setdnsservers", interface_name, "Empty"])
        .output()
        .await
        .map_err(|e| format!("Erro ao executar networksetup: {e}"))?;
    if out.status.success() {
        let _ = flush_dns_cache().await;
        Ok(format!("DNS de '{interface_name}' restaurado para Automático (DHCP)!"))
    } else {
        Err(format!(
            "Falha ao restaurar DNS: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_dns_query, combine_process_output, encode_powershell_utf16le_base64,
        matching_ipv6_dns, parse_windows_flush_probe, parse_windows_netsh_dns, validate_ipv4,
        WindowsFlushProbe,
    };

    #[test]
    fn combines_process_output_streams() {
        assert_eq!(combine_process_output(b"  erro stdout\r\n", b""), "erro stdout");
        assert_eq!(combine_process_output(b"", b"  erro stderr\n"), "erro stderr");
        assert_eq!(
            combine_process_output(b"detalhe stdout", b"detalhe stderr"),
            "detalhe stderr | detalhe stdout"
        );
        assert_eq!(combine_process_output(b"   ", b"\n"), "");
    }

    #[test]
    fn parses_windows_flush_probe_variants() {
        assert_eq!(parse_windows_flush_probe("\u{feff}OK\r\n"), WindowsFlushProbe::Ok);
        assert_eq!(
            parse_windows_flush_probe("STOPPED|Stopped\n"),
            WindowsFlushProbe::ServiceStopped("Stopped".to_string())
        );
        assert_eq!(
            parse_windows_flush_probe("NEED_ADMIN|Acesso negado\r\n"),
            WindowsFlushProbe::NeedsAdmin("Acesso negado".to_string())
        );
        assert_eq!(
            parse_windows_flush_probe("saída inesperada\n"),
            WindowsFlushProbe::NeedsAdmin("saída inesperada".to_string())
        );
    }

    #[test]
    fn encodes_powershell_utf16le_base64_correctly() {
        // Known reference: "hi" in UTF-16LE is [0x68, 0x00, 0x69, 0x00] -> Base64 "aABpAA=="
        assert_eq!(encode_powershell_utf16le_base64("hi"), "aABpAA==");
        // Accented Brazilian Portuguese interface name encodes without error to pure ASCII Base64
        let b64 = encode_powershell_utf16le_base64("Conexão Local");
        assert!(b64
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '='));
    }

    #[test]
    fn maps_known_ipv6_dns_servers() {
        assert_eq!(
            matching_ipv6_dns("8.8.8.8"),
            Some(("2001:4860:4860::8888", "2001:4860:4860::8844"))
        );
        assert_eq!(
            matching_ipv6_dns("1.1.1.1"),
            Some(("2606:4700:4700::1111", "2606:4700:4700::1001"))
        );
        assert_eq!(matching_ipv6_dns("192.168.1.1"), None);
    }

    #[test]
    fn validates_ipv4_addresses() {
        assert!(validate_ipv4("1.1.1.1").is_ok());
        assert!(validate_ipv4(" 8.8.8.8 ").is_ok());
        assert!(validate_ipv4("999.1.1.1").is_err());
        assert!(validate_ipv4("1.1.1.1; rm -rf /").is_err());
    }

    #[test]
    fn builds_valid_rfc1035_dns_packet() {
        let pkt = build_dns_query(0x1234, "teste.gamersclub.com.br");
        assert_eq!(pkt[0], 0x12);
        assert_eq!(pkt[1], 0x34);
        assert_eq!(pkt[2], 0x01); // RD=1
        assert_eq!(pkt[5], 1); // QDCOUNT=1
        // Ends with root 0 + QTYPE=1 + QCLASS=1
        let tail = &pkt[pkt.len() - 5..];
        assert_eq!(tail, &[0, 0, 1, 0, 1]);
    }

    #[test]
    fn parses_windows_ptbr_netsh_output() {
        let sample = r#"
Configuração da interface "Ethernet"
    Servidores DNS configurados estaticamente:    1.1.1.1
                                                  1.0.0.1
    Registrar com qual sufixo:                    Somente primário

Configuração da interface "Wi-Fi"
    Servidores DNS configurados por meio de DHCP: 192.168.1.1
"#;
        let ifaces = parse_windows_netsh_dns(sample);
        assert_eq!(ifaces.len(), 2);
        assert_eq!(ifaces[0].name, "Ethernet");
        assert_eq!(ifaces[0].current_dns, vec!["1.1.1.1", "1.0.0.1"]);
        assert!(!ifaces[0].is_dhcp);
        assert_eq!(ifaces[1].name, "Wi-Fi");
        assert_eq!(ifaces[1].current_dns, vec!["192.168.1.1"]);
        assert!(ifaces[1].is_dhcp);
    }
}
