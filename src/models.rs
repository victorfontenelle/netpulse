use serde::Serialize;
use std::collections::VecDeque;

pub const HISTORY_CAPACITY: usize = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ProbeMode {
    Icmp,
    Tcp(u16),
    IcmpWithTcpFallback(u16),
}

impl ProbeMode {
    pub fn label(&self) -> String {
        match self {
            ProbeMode::Icmp => "ICMP".to_string(),
            ProbeMode::Tcp(port) => format!("TCP:{port}"),
            ProbeMode::IcmpWithTcpFallback(port) => format!("ICMP/TCP:{port}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TargetCategory {
    Game,
    Internet,
    Local,
    Custom,
}

impl TargetCategory {
    pub fn label(&self) -> &'static str {
        match self {
            TargetCategory::Game => "JOGO",
            TargetCategory::Internet => "NET",
            TargetCategory::Local => "LOCAL",
            TargetCategory::Custom => "CUSTOM",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetConfig {
    pub id: String,
    pub name: String,
    pub host: String,
    pub region: String,
    pub category: TargetCategory,
    pub mode: ProbeMode,
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PingQuality {
    Waiting,
    Excellent,
    Good,
    Fair,
    Poor,
    Offline,
}

impl PingQuality {
    pub fn label(&self) -> &'static str {
        match self {
            PingQuality::Waiting => "Aguardando",
            PingQuality::Excellent => "Excelente",
            PingQuality::Good => "Bom",
            PingQuality::Fair => "Oscilando",
            PingQuality::Poor => "Ruim",
            PingQuality::Offline => "Offline",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetStats {
    pub config: TargetConfig,
    pub sent: u64,
    pub received: u64,
    pub lost: u64,
    pub consecutive_losses: u64,
    pub last_ms: Option<f64>,
    pub min_ms: Option<f64>,
    pub max_ms: Option<f64>,
    pub sum_ms: f64,
    pub jitter_ms: f64,
    pub last_used_protocol: String,
    /// Rolling window of recent samples (None = packet lost)
    pub history: VecDeque<Option<f64>>,
    prev_success_ms: Option<f64>,
    jitter_samples: u64,
    jitter_sum: f64,
}

impl TargetStats {
    pub fn new(config: TargetConfig) -> Self {
        let proto = config.mode.label();
        Self {
            config,
            sent: 0,
            received: 0,
            lost: 0,
            consecutive_losses: 0,
            last_ms: None,
            min_ms: None,
            max_ms: None,
            sum_ms: 0.0,
            jitter_ms: 0.0,
            last_used_protocol: proto,
            history: VecDeque::with_capacity(HISTORY_CAPACITY),
            prev_success_ms: None,
            jitter_samples: 0,
            jitter_sum: 0.0,
        }
    }

    pub fn record_sample(&mut self, rtt_ms: Option<f64>, protocol_used: &str) {
        self.sent += 1;
        self.last_used_protocol = protocol_used.to_string();

        if self.history.len() == HISTORY_CAPACITY {
            self.history.pop_front();
        }
        self.history.push_back(rtt_ms);

        match rtt_ms {
            Some(ms) => {
                self.received += 1;
                self.consecutive_losses = 0;
                self.last_ms = Some(ms);
                self.sum_ms += ms;
                self.min_ms = Some(match self.min_ms {
                    Some(prev) => prev.min(ms),
                    None => ms,
                });
                self.max_ms = Some(match self.max_ms {
                    Some(prev) => prev.max(ms),
                    None => ms,
                });
                if let Some(prev) = self.prev_success_ms {
                    let diff = (ms - prev).abs();
                    self.jitter_samples += 1;
                    self.jitter_sum += diff;
                    // Exponentially smoothed jitter (RFC 3550 style) blended with recent variation
                    if self.jitter_samples == 1 {
                        self.jitter_ms = diff;
                    } else {
                        self.jitter_ms += (diff - self.jitter_ms) / 8.0;
                    }
                }
                self.prev_success_ms = Some(ms);
            }
            None => {
                self.lost += 1;
                self.consecutive_losses += 1;
                self.last_ms = None;
            }
        }
    }

    pub fn reset(&mut self) {
        self.sent = 0;
        self.received = 0;
        self.lost = 0;
        self.consecutive_losses = 0;
        self.last_ms = None;
        self.min_ms = None;
        self.max_ms = None;
        self.sum_ms = 0.0;
        self.jitter_ms = 0.0;
        self.history.clear();
        self.prev_success_ms = None;
        self.jitter_samples = 0;
        self.jitter_sum = 0.0;
    }

    pub fn avg_ms(&self) -> Option<f64> {
        if self.received == 0 {
            None
        } else {
            Some(self.sum_ms / self.received as f64)
        }
    }

    pub fn loss_pct(&self) -> f64 {
        if self.sent == 0 {
            0.0
        } else {
            (self.lost as f64 / self.sent as f64) * 100.0
        }
    }

    pub fn recent_loss_pct(&self) -> f64 {
        if self.history.is_empty() {
            return 0.0;
        }
        let losses = self.history.iter().filter(|s| s.is_none()).count();
        (losses as f64 / self.history.len() as f64) * 100.0
    }

    pub fn quality(&self) -> PingQuality {
        if self.sent == 0 {
            return PingQuality::Waiting;
        }
        if self.consecutive_losses >= 3 || (self.received == 0 && self.sent >= 2) {
            return PingQuality::Offline;
        }
        let loss = self.recent_loss_pct();
        let avg = self.avg_ms().unwrap_or(999.0);

        if loss >= 5.0 || avg >= 140.0 || self.jitter_ms >= 30.0 {
            PingQuality::Poor
        } else if loss > 0.0 || avg >= 75.0 || self.jitter_ms >= 15.0 {
            PingQuality::Fair
        } else if avg <= 35.0 && self.jitter_ms <= 6.0 {
            PingQuality::Excellent
        } else {
            PingQuality::Good
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum InternetStatus {
    Checking,
    OnlineExcellent,
    OnlineGood,
    Unstable,
    Offline,
}

impl InternetStatus {
    pub fn label(&self) -> &'static str {
        match self {
            InternetStatus::Checking => "VERIFICANDO...",
            InternetStatus::OnlineExcellent => "ONLINE • EXCELENTE",
            InternetStatus::OnlineGood => "ONLINE • ESTÁVEL",
            InternetStatus::Unstable => "ONLINE • INSTÁVEL",
            InternetStatus::Offline => "SEM CONEXÃO",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct InternetDiagnostic {
    pub status: InternetStatus,
    pub summary: String,
    pub tip: String,
}

impl InternetDiagnostic {
    pub fn evaluate(targets: &[TargetStats]) -> Self {
        let internet_targets: Vec<&TargetStats> = targets
            .iter()
            .filter(|t| t.config.category == TargetCategory::Internet)
            .collect();
        let game_targets: Vec<&TargetStats> = targets
            .iter()
            .filter(|t| t.config.category == TargetCategory::Game)
            .collect();
        let local_target = targets
            .iter()
            .find(|t| t.config.category == TargetCategory::Local);

        let any_sent = targets.iter().any(|t| t.sent > 0);
        if !any_sent {
            return Self {
                status: InternetStatus::Checking,
                summary: "Coletando primeiras amostras de rede...".to_string(),
                tip: "Aguarde alguns segundos para o diagnóstico completo.".to_string(),
            };
        }

        let internet_online = internet_targets
            .iter()
            .any(|t| t.received > 0 && t.consecutive_losses < 3);

        if !internet_online && internet_targets.iter().all(|t| t.sent >= 2) {
            let local_ok = local_target.map(|l| l.received > 0 && l.consecutive_losses < 2).unwrap_or(false);
            let tip = if local_ok {
                "Seu roteador responde, mas não há saída para a internet. Verifique o modem/provedor ou troque o DNS."
            } else {
                "Sem resposta do roteador nem da internet. Verifique o cabo de rede ou Wi-Fi."
            };
            return Self {
                status: InternetStatus::Offline,
                summary: "Sem conectividade externa detectada.".to_string(),
                tip: tip.to_string(),
            };
        }

        if let Some(local) = local_target {
            if local.sent >= 3 && (local.recent_loss_pct() > 1.0 || local.avg_ms().unwrap_or(0.0) > 15.0) {
                return Self {
                    status: InternetStatus::Unstable,
                    summary: format!(
                        "Instabilidade na rede local (roteador {:.1}ms / {:.1}% loss).",
                        local.avg_ms().unwrap_or(0.0),
                        local.recent_loss_pct()
                    ),
                    tip: "O problema começa antes do provedor! Prefira cabo Ethernet e reinicie o roteador.".to_string(),
                };
            }
        }

        let max_net_loss = internet_targets
            .iter()
            .map(|t| t.recent_loss_pct())
            .fold(0.0_f64, f64::max);
        let max_game_loss = game_targets
            .iter()
            .map(|t| t.recent_loss_pct())
            .fold(0.0_f64, f64::max);
        let avg_game_ping: Option<f64> = {
            let vals: Vec<f64> = game_targets.iter().filter_map(|t| t.avg_ms()).collect();
            if vals.is_empty() {
                None
            } else {
                Some(vals.iter().sum::<f64>() / vals.len() as f64)
            }
        };
        let max_game_jitter = game_targets
            .iter()
            .map(|t| t.jitter_ms)
            .fold(0.0_f64, f64::max);

        if max_net_loss >= 2.0 {
            return Self {
                status: InternetStatus::Unstable,
                summary: format!("Perda de pacotes geral na internet ({:.1}%).", max_net_loss),
                tip: "Perda geral indica saturação local (downloads/uploads) ou problema no link do provedor.".to_string(),
            };
        }

        if max_game_loss >= 2.0 {
            return Self {
                status: InternetStatus::Unstable,
                summary: format!("Internet ok, mas há perda nos servidores de jogo ({:.1}%).", max_game_loss),
                tip: "Possível problema de rota do provedor até São Paulo. Teste outro DNS ou peça revisão de rota.".to_string(),
            };
        }

        if max_game_jitter >= 15.0 {
            return Self {
                status: InternetStatus::Unstable,
                summary: format!("Jitter elevado nos jogos ({:.1}ms de oscilação).", max_game_jitter),
                tip: "Oscilação de ping atrapalha registros de tiro. Feche downloads/streams e use cabo de rede.".to_string(),
            };
        }

        match avg_game_ping {
            Some(ping) if ping <= 45.0 => Self {
                status: InternetStatus::OnlineExcellent,
                summary: format!("Conexão pronta para competitivo (média jogos {:.1}ms, 0% loss).", ping),
                tip: "Latência e estabilidade ótimas para Gamers Club, CS2 e Valorant.".to_string(),
            },
            Some(ping) if ping <= 85.0 => Self {
                status: InternetStatus::OnlineGood,
                summary: format!("Conexão estável (média jogos {:.1}ms, {:.1}% loss).", ping, max_game_loss),
                tip: "Conexão estável. Você pode rodar o Benchmark de DNS (aba 3) para otimizar resoluções.".to_string(),
            },
            Some(ping) => Self {
                status: InternetStatus::Unstable,
                summary: format!("Latência alta para jogos ({:.1}ms médio).", ping),
                tip: "Ping acima do ideal para São Paulo. Verifique se há VPN ativa ou rota longa do provedor.".to_string(),
            },
            None => Self {
                status: InternetStatus::OnlineGood,
                summary: "Internet online. Aguardando resposta dos servidores de jogo...".to_string(),
                tip: "Pressione 'r' para reiniciar estatísticas ou '2' para teste intensivo de perda.".to_string(),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BurstResult {
    pub target_name: String,
    pub target_host: String,
    pub total_packets: usize,
    pub completed: usize,
    pub samples: Vec<Option<f64>>,
    pub protocol_used: String,
    pub finished: bool,
}

impl BurstResult {
    pub fn new(target: &TargetConfig, total_packets: usize) -> Self {
        Self {
            target_name: target.name.clone(),
            target_host: target.host.clone(),
            total_packets,
            completed: 0,
            samples: Vec::with_capacity(total_packets),
            protocol_used: target.mode.label(),
            finished: false,
        }
    }

    pub fn received(&self) -> usize {
        self.samples.iter().filter(|s| s.is_some()).count()
    }

    pub fn lost(&self) -> usize {
        self.samples.iter().filter(|s| s.is_none()).count()
    }

    pub fn loss_pct(&self) -> f64 {
        if self.samples.is_empty() {
            0.0
        } else {
            (self.lost() as f64 / self.samples.len() as f64) * 100.0
        }
    }

    pub fn avg_ms(&self) -> Option<f64> {
        let vals: Vec<f64> = self.samples.iter().filter_map(|s| *s).collect();
        if vals.is_empty() {
            None
        } else {
            Some(vals.iter().sum::<f64>() / vals.len() as f64)
        }
    }

    pub fn min_ms(&self) -> Option<f64> {
        self.samples
            .iter()
            .filter_map(|s| *s)
            .reduce(f64::min)
    }

    pub fn max_ms(&self) -> Option<f64> {
        self.samples
            .iter()
            .filter_map(|s| *s)
            .reduce(f64::max)
    }

    pub fn jitter_ms(&self) -> f64 {
        let vals: Vec<f64> = self.samples.iter().filter_map(|s| *s).collect();
        if vals.len() < 2 {
            return 0.0;
        }
        let sum_diff: f64 = vals.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
        sum_diff / (vals.len() - 1) as f64
    }

    pub fn spikes_count(&self) -> usize {
        let Some(avg) = self.avg_ms() else {
            return 0;
        };
        let threshold = (avg * 1.5).max(avg + 20.0);
        self.samples
            .iter()
            .filter_map(|s| *s)
            .filter(|&ms| ms > threshold)
            .count()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DnsPreset {
    pub id: String,
    pub name: String,
    pub primary: String,
    pub secondary: String,
    pub description: String,
    pub is_dhcp: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DnsBenchResult {
    pub preset_id: String,
    pub latency_ms: Option<f64>,
    pub success_rate: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkInterface {
    pub name: String,
    pub current_dns: Vec<String>,
    pub is_dhcp: bool,
}
