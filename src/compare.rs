//! Comparador de operadoras: exporta um "cartão de resultado" em JSON que amigos
//! trocam entre si; todos os cartões ficam numa pasta e são comparados lado a lado.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TargetResult {
    pub target_id: String,
    pub name: String,
    pub avg_ms: f64,
    pub loss_pct: f64,
    pub jitter_ms: f64,
    pub samples: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Card {
    pub version: u32,
    /// Apelido escolhido pelo usuário (ex.: "Victor").
    pub owner: String,
    /// Operadora detectada (nunca inclui o IP).
    pub isp: String,
    pub city: String,
    pub created_unix: u64,
    pub results: Vec<TargetResult>,
    pub down_mbps: Option<f64>,
    pub up_mbps: Option<f64>,
    pub bloat_grade: Option<String>,
}

pub fn cards_dir() -> PathBuf {
    let d = crate::history::data_dir().join("comparar");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

pub fn save_card(card: &Card) -> Result<PathBuf, String> {
    let path = cards_dir().join(format!(
        "{}_{}_{}.json",
        sanitize(&card.owner),
        sanitize(&card.isp),
        card.created_unix
    ));
    let json = serde_json::to_string_pretty(card).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| format!("Falha ao salvar: {e}"))?;
    Ok(path)
}

pub fn load_cards() -> Vec<Card> {
    let mut v: Vec<Card> = std::fs::read_dir(cards_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
                .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                .filter_map(|t| serde_json::from_str::<Card>(&t).ok())
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| a.owner.cmp(&b.owner).then(a.created_unix.cmp(&b.created_unix)));
    v
}

/// Índice do cartão com o menor ping para um alvo (ignora quem não mediu).
pub fn best_for(cards: &[Card], target_id: &str) -> Option<usize> {
    cards
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            c.results
                .iter()
                .find(|r| r.target_id == target_id && r.samples >= 5 && r.avg_ms > 0.0)
                .map(|r| (i, r.avg_ms))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|x| x.0)
}

/// IDs de alvos presentes em pelo menos um cartão, na ordem do primeiro cartão.
pub fn all_targets(cards: &[Card]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for c in cards {
        for r in &c.results {
            if !out.iter().any(|(id, _)| *id == r.target_id) {
                out.push((r.target_id.clone(), r.name.clone()));
            }
        }
    }
    out
}

/// Descobre operadora e cidade via ipinfo.io (o IP não é salvo).
pub async fn detect_isp() -> (String, String) {
    tokio::task::spawn_blocking(|| {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(4))
            .timeout_read(std::time::Duration::from_secs(4))
            .build();
        let v: serde_json::Value = agent.get("https://ipinfo.io/json").call().ok()?.into_json().ok()?;
        let org = v.get("org")?.as_str()?.to_string();
        // "AS28573 CLARO S.A." -> "CLARO S.A."
        let isp = org.split_once(' ').map(|x| x.1.to_string()).unwrap_or(org);
        let city = v.get("city").and_then(|c| c.as_str()).unwrap_or("").to_string();
        Some((isp, city))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_else(|| ("Operadora desconhecida".into(), String::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(owner: &str, ms: f64) -> Card {
        Card {
            version: 1,
            owner: owner.into(),
            isp: "X".into(),
            city: "".into(),
            created_unix: 1,
            results: vec![TargetResult { target_id: "gc".into(), name: "GC".into(), avg_ms: ms, loss_pct: 0.0, jitter_ms: 1.0, samples: 20 }],
            down_mbps: None,
            up_mbps: None,
            bloat_grade: None,
        }
    }

    #[test]
    fn picks_lowest_ping() {
        let cards = vec![card("a", 50.0), card("b", 36.0), card("c", 44.0)];
        assert_eq!(best_for(&cards, "gc"), Some(1));
        assert_eq!(best_for(&cards, "nada"), None);
    }

    #[test]
    fn card_roundtrip() {
        let c = card("a", 10.0);
        let j = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Card>(&j).unwrap(), c);
    }
}
