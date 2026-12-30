//! Modo Gamer: ajustes de estabilidade do Windows com backup e restauração.
//! Importante: melhora estabilidade/jitter, não reduz o ping bruto em ms.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Backup {
    pub power_scheme: Option<String>,
    pub network_throttling: Option<u32>,
    pub system_responsiveness: Option<u32>,
}

pub const SYSTEM_PROFILE: &str =
    r"HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";
pub const HIGH_PERF_GUID: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

pub fn backup_path() -> std::path::PathBuf {
    crate::history::data_dir().join("gamer_backup.json")
}

/// O modo está ativo enquanto existir um backup salvo.
pub fn is_active() -> bool {
    backup_path().exists()
}

/// Descreve o que o modo altera (exibido na interface).
pub fn describe() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Plano de energia Alto Desempenho", "evita que a CPU reduza o clock no meio do round"),
        ("NetworkThrottlingIndex desligado", "o Windows para de limitar pacotes de rede para mídia"),
        ("SystemResponsiveness = 0", "mais tempo de CPU para o jogo em primeiro plano"),
        ("Prioridade de jogos (MMCSS)", "tarefas de jogo com prioridade alta de CPU/GPU"),
        ("Limpar cache DNS", "começa a sessão sem entradas antigas"),
    ]
}

pub fn parse_scheme_guid(powercfg_output: &str) -> Option<String> {
    powercfg_output
        .split_whitespace()
        .find(|t| t.len() == 36 && t.matches('-').count() == 4)
        .map(|s| s.to_lowercase())
}

pub fn apply_script() -> String {
    format!(
        "$guid = '{HIGH_PERF_GUID}'\n\
         $list = powercfg /list | Out-String\n\
         if ($list -notmatch $guid) {{ powercfg -duplicatescheme $guid | Out-Null }}\n\
         powercfg /setactive $guid\n\
         $sp = '{SYSTEM_PROFILE}'\n\
         Set-ItemProperty -Path $sp -Name NetworkThrottlingIndex -Value 4294967295 -Type DWord\n\
         Set-ItemProperty -Path $sp -Name SystemResponsiveness -Value 0 -Type DWord\n\
         $g = Join-Path $sp 'Tasks\\Games'\n\
         if (Test-Path $g) {{\n\
         Set-ItemProperty -Path $g -Name 'GPU Priority' -Value 8 -Type DWord\n\
         Set-ItemProperty -Path $g -Name 'Priority' -Value 6 -Type DWord\n\
         Set-ItemProperty -Path $g -Name 'Scheduling Category' -Value 'High' -Type String\n\
         Set-ItemProperty -Path $g -Name 'SFIO Priority' -Value 'High' -Type String\n\
         }}\n\
         ipconfig /flushdns | Out-Null"
    )
}

pub fn restore_script(b: &Backup) -> String {
    let mut s = format!("$sp = '{SYSTEM_PROFILE}'\n");
    if let Some(g) = &b.power_scheme {
        s.push_str(&format!("powercfg /setactive {g}\n"));
    }
    match b.network_throttling {
        Some(v) => s.push_str(&format!(
            "Set-ItemProperty -Path $sp -Name NetworkThrottlingIndex -Value {v} -Type DWord\n"
        )),
        None => s.push_str("Remove-ItemProperty -Path $sp -Name NetworkThrottlingIndex -ErrorAction SilentlyContinue\n"),
    }
    match b.system_responsiveness {
        Some(v) => s.push_str(&format!(
            "Set-ItemProperty -Path $sp -Name SystemResponsiveness -Value {v} -Type DWord\n"
        )),
        None => s.push_str("Remove-ItemProperty -Path $sp -Name SystemResponsiveness -ErrorAction SilentlyContinue\n"),
    }
    s.push_str("$g = Join-Path $sp 'Tasks\\Games'\nif (Test-Path $g) {\nSet-ItemProperty -Path $g -Name 'GPU Priority' -Value 8 -Type DWord\nSet-ItemProperty -Path $g -Name 'Priority' -Value 2 -Type DWord\nSet-ItemProperty -Path $g -Name 'Scheduling Category' -Value 'Medium' -Type String\nSet-ItemProperty -Path $g -Name 'SFIO Priority' -Value 'Normal' -Type String\n}\n");
    s
}

#[cfg(target_os = "windows")]
async fn read_backup() -> Backup {
    let script = format!(
        "$sp='{SYSTEM_PROFILE}'; \
         $a=(powercfg /getactivescheme | Out-String); \
         $n=(Get-ItemProperty -Path $sp -ErrorAction SilentlyContinue).NetworkThrottlingIndex; \
         $r=(Get-ItemProperty -Path $sp -ErrorAction SilentlyContinue).SystemResponsiveness; \
         Write-Output \"A=$a\"; Write-Output \"N=$n\"; Write-Output \"R=$r\""
    );
    let out = crate::dns::run_hidden(
        "powershell.exe",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script],
    )
    .await
    .ok();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let mut b = Backup::default();
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("A=") {
            b.power_scheme = parse_scheme_guid(v);
        } else if let Some(v) = line.strip_prefix("N=") {
            // O registro guarda DWORD com sinal; converte para u32.
            b.network_throttling = v.parse::<i64>().ok().map(|x| x as u32);
        } else if let Some(v) = line.strip_prefix("R=") {
            b.system_responsiveness = v.parse::<i64>().ok().map(|x| x as u32);
        }
    }
    b
}

pub async fn enable() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        if is_active() {
            return Err("O Modo Gamer já está ativo. Restaure antes de aplicar de novo.".into());
        }
        let backup = read_backup().await;
        let json = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
        std::fs::write(backup_path(), json).map_err(|e| format!("Falha ao salvar backup: {e}"))?;
        match crate::dns::run_admin_powershell_windows(&apply_script(), "aplicar o Modo Gamer").await {
            Ok(()) => Ok("Modo Gamer ativado. Reinicie o jogo para o efeito completo.".into()),
            Err(e) => {
                let _ = std::fs::remove_file(backup_path());
                Err(e)
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("O Modo Gamer está disponível apenas no Windows.".into())
    }
}

pub async fn disable() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let text = std::fs::read_to_string(backup_path())
            .map_err(|_| "Nenhum backup encontrado: o Modo Gamer não está ativo.".to_string())?;
        let backup: Backup = serde_json::from_str(&text).map_err(|e| format!("Backup inválido: {e}"))?;
        crate::dns::run_admin_powershell_windows(&restore_script(&backup), "restaurar configurações").await?;
        let _ = std::fs::remove_file(backup_path());
        Ok("Configurações originais restauradas.".into())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("O Modo Gamer está disponível apenas no Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_guid() {
        let s = "GUID do Esquema de Energia: 381b4222-f694-41f0-9685-ff5bb260df2e  (Equilibrado)";
        assert_eq!(parse_scheme_guid(s).as_deref(), Some("381b4222-f694-41f0-9685-ff5bb260df2e"));
    }

    #[test]
    fn restore_uses_backup_values() {
        let b = Backup { power_scheme: Some("abc".into()), network_throttling: Some(10), system_responsiveness: None };
        let s = restore_script(&b);
        assert!(s.contains("powercfg /setactive abc"));
        assert!(s.contains("NetworkThrottlingIndex -Value 10"));
        assert!(s.contains("Remove-ItemProperty -Path $sp -Name SystemResponsiveness"));
    }

    #[test]
    fn backup_serializes() {
        let b = Backup { power_scheme: None, network_throttling: Some(1), system_responsiveness: Some(20) };
        let j = serde_json::to_string(&b).unwrap();
        assert_eq!(serde_json::from_str::<Backup>(&j).unwrap(), b);
    }
}
