//! Histórico de sessões: grava um resumo por minuto e alvo em CSV local.
use chrono::{Local, TimeZone, Timelike};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Pasta de dados do NetPulse (AppData no Windows, ~/.local/share no Linux).
pub fn data_dir() -> PathBuf {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    };
    let dir = base.unwrap_or_else(std::env::temp_dir).join("NetPulse");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn history_path() -> PathBuf {
    data_dir().join("history.csv")
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub ts: u64,
    pub target_id: String,
    pub sent: u32,
    pub lost: u32,
    pub avg_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
}

impl Row {
    pub fn to_csv(&self) -> String {
        format!(
            "{},{},{},{},{:.1},{:.1},{:.1}",
            self.ts, self.target_id, self.sent, self.lost, self.avg_ms, self.min_ms, self.max_ms
        )
    }

    pub fn from_csv(line: &str) -> Option<Row> {
        let f: Vec<&str> = line.trim().split(',').collect();
        if f.len() != 7 {
            return None;
        }
        Some(Row {
            ts: f[0].parse().ok()?,
            target_id: f[1].to_string(),
            sent: f[2].parse().ok()?,
            lost: f[3].parse().ok()?,
            avg_ms: f[4].parse().ok()?,
            min_ms: f[5].parse().ok()?,
            max_ms: f[6].parse().ok()?,
        })
    }
}

#[derive(Default)]
struct Bucket {
    minute: u64,
    sent: u32,
    lost: u32,
    sum: f64,
    ok: u32,
    min: f64,
    max: f64,
}

/// Acumula amostras e grava uma linha por minuto/alvo.
#[derive(Default)]
pub struct Recorder {
    buckets: HashMap<String, Bucket>,
}

impl Recorder {
    pub fn record(&mut self, target_id: &str, rtt_ms: Option<f64>) {
        self.record_at(target_id, rtt_ms, now_unix());
    }

    pub fn record_at(&mut self, target_id: &str, rtt_ms: Option<f64>, ts: u64) {
        let minute = ts / 60;
        let b = self.buckets.entry(target_id.to_string()).or_default();
        if b.sent > 0 && b.minute != minute {
            if let Some(row) = Self::finish(target_id, b) {
                append_row(&row);
            }
            *b = Bucket::default();
        }
        b.minute = minute;
        b.sent += 1;
        match rtt_ms {
            Some(ms) => {
                b.sum += ms;
                b.ok += 1;
                b.min = if b.ok == 1 { ms } else { b.min.min(ms) };
                b.max = b.max.max(ms);
            }
            None => b.lost += 1,
        }
    }

    fn finish(id: &str, b: &Bucket) -> Option<Row> {
        if b.sent == 0 {
            return None;
        }
        let avg = if b.ok > 0 { b.sum / b.ok as f64 } else { 0.0 };
        Some(Row {
            ts: b.minute * 60,
            target_id: id.to_string(),
            sent: b.sent,
            lost: b.lost,
            avg_ms: avg,
            min_ms: b.min,
            max_ms: b.max,
        })
    }

    /// Grava os minutos pendentes (chamar ao sair do app).
    pub fn flush(&mut self) {
        for (id, b) in self.buckets.drain() {
            if let Some(row) = Self::finish(&id, &b) {
                append_row(&row);
            }
        }
    }
}

fn append_row(row: &Row) {
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(history_path())
    {
        let _ = writeln!(f, "{}", row.to_csv());
    }
}

/// Carrega as linhas dos últimos `days` dias.
pub fn load_rows(days: u64) -> Vec<Row> {
    let cutoff = now_unix().saturating_sub(days * 86_400);
    std::fs::read_to_string(history_path())
        .unwrap_or_default()
        .lines()
        .filter_map(Row::from_csv)
        .filter(|r| r.ts >= cutoff)
        .collect()
}

pub fn clear_history() {
    let _ = std::fs::remove_file(history_path());
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HourStat {
    pub samples: u32,
    pub avg_ms: f64,
    pub loss_pct: f64,
}

/// Média de ping e perda por hora do dia (horário local) para um alvo.
pub fn hourly(rows: &[Row], target_id: &str) -> [HourStat; 24] {
    let mut sent = [0u32; 24];
    let mut lost = [0u32; 24];
    let mut wsum = [0f64; 24];
    let mut wcnt = [0u32; 24];
    for r in rows.iter().filter(|r| r.target_id == target_id) {
        let Some(dt) = Local.timestamp_opt(r.ts as i64, 0).single() else {
            continue;
        };
        let h = dt.hour() as usize;
        sent[h] += r.sent;
        lost[h] += r.lost;
        let ok = r.sent.saturating_sub(r.lost);
        wsum[h] += r.avg_ms * ok as f64;
        wcnt[h] += ok;
    }
    let mut out = [HourStat::default(); 24];
    for h in 0..24 {
        out[h] = HourStat {
            samples: sent[h],
            avg_ms: if wcnt[h] > 0 { wsum[h] / wcnt[h] as f64 } else { 0.0 },
            loss_pct: if sent[h] > 0 { lost[h] as f64 / sent[h] as f64 * 100.0 } else { 0.0 },
        };
    }
    out
}

/// Frase com a melhor e a pior hora do dia.
pub fn insight(stats: &[HourStat; 24]) -> Option<String> {
    let valid: Vec<(usize, &HourStat)> = stats
        .iter()
        .enumerate()
        .filter(|(_, s)| s.samples >= 5 && s.avg_ms > 0.0)
        .collect();
    if valid.len() < 2 {
        return None;
    }
    let best = valid.iter().min_by(|a, b| a.1.avg_ms.total_cmp(&b.1.avg_ms))?;
    let worst = valid.iter().max_by(|a, b| a.1.avg_ms.total_cmp(&b.1.avg_ms))?;
    Some(format!(
        "Melhor horário: {:02}h ({:.0} ms). Pior: {:02}h ({:.0} ms), +{:.0} ms.",
        best.0, best.1.avg_ms, worst.0, worst.1.avg_ms, worst.1.avg_ms - best.1.avg_ms
    ))
}

/// Exporta o histórico filtrado para um CSV legível (com cabeçalho).
pub fn export_csv(rows: &[Row], dest: &std::path::Path) -> std::io::Result<()> {
    let mut out = String::from("timestamp_unix,alvo,enviados,perdidos,media_ms,min_ms,max_ms\n");
    for r in rows {
        out.push_str(&r.to_csv());
        out.push('\n');
    }
    std::fs::write(dest, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_roundtrip() {
        let r = Row { ts: 600, target_id: "gc".into(), sent: 30, lost: 1, avg_ms: 42.5, min_ms: 40.0, max_ms: 60.0 };
        assert_eq!(Row::from_csv(&r.to_csv()), Some(r));
        assert!(Row::from_csv("lixo").is_none());
    }

    #[test]
    fn insight_picks_best_and_worst() {
        let mut s = [HourStat::default(); 24];
        s[3] = HourStat { samples: 50, avg_ms: 30.0, loss_pct: 0.0 };
        s[21] = HourStat { samples: 50, avg_ms: 70.0, loss_pct: 1.0 };
        let t = insight(&s).unwrap();
        assert!(t.contains("03h") && t.contains("21h") && t.contains("+40"));
    }
}
