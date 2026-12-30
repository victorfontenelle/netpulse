//! Lista quais programas mantêm conexões de rede ativas (candidatos a roubar banda).
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct ProcNet {
    pub pid: u32,
    pub name: String,
    pub tcp: u32,
    pub udp: u32,
}

impl ProcNet {
    pub fn total(&self) -> u32 {
        self.tcp + self.udp
    }
}

const PROTECTED: &[&str] = &[
    "system", "idle", "svchost", "csrss", "wininit", "winlogon", "services", "lsass", "smss",
    "explorer", "dwm", "netpulse", "netpulse-gui", "cs2", "valorant", "valorant-win64-shipping",
    "vgc", "vgtray", "gamersclub", "systemd", "init", "sshd", "dbus-daemon",
];

/// Programas que costumam consumir banda em segundo plano.
const HEAVY_HINTS: &[&str] = &[
    "steam", "steamwebhelper", "chrome", "msedge", "firefox", "onedrive", "dropbox", "utorrent",
    "qbittorrent", "bittorrent", "epicgameslauncher", "battle.net", "origin", "discord", "spotify",
    "googledrivefs", "teams", "wuauclt", "tiworker", "mpdefendercoreservice",
];

pub fn is_protected(name: &str) -> bool {
    let n = name.to_lowercase();
    let n = n.trim_end_matches(".exe");
    PROTECTED.contains(&n)
}

pub fn is_heavy_hint(name: &str) -> bool {
    let n = name.to_lowercase();
    let n = n.trim_end_matches(".exe");
    HEAVY_HINTS.contains(&n)
}

/// Interpreta linhas `pid|nome|tcp|udp` geradas pelo script do Windows.
pub fn parse_pipe_lines(text: &str) -> Vec<ProcNet> {
    let mut v: Vec<ProcNet> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.trim().split('|').collect();
            if f.len() != 4 {
                return None;
            }
            Some(ProcNet {
                pid: f[0].parse().ok()?,
                name: f[1].to_string(),
                tcp: f[2].parse().ok()?,
                udp: f[3].parse().ok()?,
            })
        })
        .filter(|p| p.pid > 4)
        .collect();
    v.sort_by(|a, b| b.total().cmp(&a.total()));
    v
}

/// Interpreta a saída de `ss -tunp` (Linux).
pub fn parse_ss(text: &str) -> Vec<ProcNet> {
    let mut map: HashMap<u32, ProcNet> = HashMap::new();
    for line in text.lines().skip(1) {
        let proto = line.split_whitespace().next().unwrap_or("");
        let Some(start) = line.find("((\"") else { continue };
        let rest = &line[start + 3..];
        let Some(end) = rest.find('"') else { continue };
        let name = rest[..end].to_string();
        let Some(pidpos) = rest.find("pid=") else { continue };
        let pid: u32 = rest[pidpos + 4..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap_or(0);
        let e = map.entry(pid).or_insert(ProcNet { pid, name, tcp: 0, udp: 0 });
        if proto.starts_with("tcp") {
            e.tcp += 1;
        } else {
            e.udp += 1;
        }
    }
    let mut v: Vec<ProcNet> = map.into_values().collect();
    v.sort_by(|a, b| b.total().cmp(&a.total()));
    v
}

pub async fn scan() -> Result<Vec<ProcNet>, String> {
    #[cfg(target_os = "windows")]
    {
        let script = "$ErrorActionPreference='SilentlyContinue';\
$t = Get-NetTCPConnection -State Established | Where-Object { $_.RemoteAddress -notin '127.0.0.1','::1' } | Group-Object OwningProcess;\
$u = Get-NetUDPEndpoint | Group-Object OwningProcess;\
$ids = @(); $ids += $t.Name; $ids += $u.Name; $ids = $ids | Sort-Object -Unique;\
foreach ($i in $ids) { $p = Get-Process -Id $i; if ($p) { \
$tc = ($t | Where-Object Name -eq $i).Count; $uc = ($u | Where-Object Name -eq $i).Count; \
Write-Output \"$i|$($p.ProcessName)|$tc|$uc\" } }";
        let out = crate::dns::run_hidden(
            "powershell.exe",
            &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script],
        )
        .await?;
        Ok(parse_pipe_lines(&String::from_utf8_lossy(&out.stdout)))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let out = tokio::process::Command::new("ss")
            .args(["-tunp"])
            .output()
            .await
            .map_err(|e| format!("Falha ao executar ss: {e}"))?;
        Ok(parse_ss(&String::from_utf8_lossy(&out.stdout)))
    }
}

/// Encerra um processo (recusa processos protegidos).
pub async fn kill(p: &ProcNet) -> Result<(), String> {
    if is_protected(&p.name) {
        return Err(format!("'{}' é um processo protegido e não será encerrado.", p.name));
    }
    #[cfg(target_os = "windows")]
    {
        let out = crate::dns::run_hidden("taskkill", &["/PID", &p.pid.to_string(), "/F"]).await?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!("Não foi possível encerrar '{}' (pode exigir administrador).", p.name))
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let st = tokio::process::Command::new("kill")
            .arg(p.pid.to_string())
            .status()
            .await
            .map_err(|e| e.to_string())?;
        if st.success() { Ok(()) } else { Err("Falha ao encerrar o processo.".into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_lines() {
        let v = parse_pipe_lines("1234|chrome|20|3\n4|System|1|0\n999|steam|4|1\n");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].name, "chrome");
    }

    #[test]
    fn parses_ss() {
        let t = "Netid State Recv-Q Send-Q Local Peer Process\ntcp ESTAB 0 0 1.1.1.1:1 2.2.2.2:443 users:((\"firefox\",pid=77,fd=5))\nudp UNCONN 0 0 0.0.0.0:68 0.0.0.0:* users:((\"firefox\",pid=77,fd=9))\n";
        let v = parse_ss(t);
        assert_eq!((v[0].pid, v[0].tcp, v[0].udp), (77, 1, 1));
    }

    #[test]
    fn protects_system() {
        assert!(is_protected("svchost.exe"));
        assert!(!is_protected("chrome.exe"));
        assert!(is_heavy_hint("Steam.exe"));
    }
}
