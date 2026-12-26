use netpulse::dns;
use netpulse::models::{
    BurstResult, DnsBenchResult, DnsPreset, InternetDiagnostic, NetworkInterface, ProbeMode,
    TargetCategory, TargetConfig, TargetStats,
};
use netpulse::ping;
use netpulse::servers;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Monitor,
    Burst,
    Dns,
}

impl ActiveTab {
    pub fn next(self) -> Self {
        match self {
            ActiveTab::Monitor => ActiveTab::Burst,
            ActiveTab::Burst => ActiveTab::Dns,
            ActiveTab::Dns => ActiveTab::Monitor,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            ActiveTab::Monitor => ActiveTab::Dns,
            ActiveTab::Burst => ActiveTab::Monitor,
            ActiveTab::Dns => ActiveTab::Burst,
        }
    }

    pub fn index(self) -> usize {
        match self {
            ActiveTab::Monitor => 0,
            ActiveTab::Burst => 1,
            ActiveTab::Dns => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeLevel {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone)]
pub struct Notice {
    pub message: String,
    pub level: NoticeLevel,
    pub created_at: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputModal {
    None,
    AddTarget {
        name: String,
        host: String,
        focus_host: bool,
    },
    CustomDns {
        primary: String,
        secondary: String,
        focus_secondary: bool,
    },
}

#[derive(Debug)]
pub enum AppEvent {
    PingSample {
        target_id: String,
        rtt_ms: Option<f64>,
        protocol: String,
    },
    SystemDnsLatency(Option<f64>),
    ValveRelaysUpdated(Vec<String>),
    InterfacesLoaded(Vec<NetworkInterface>),
    DnsBenchSingle(DnsBenchResult),
    DnsBenchFinished,
    DnsActionResult(Result<String, String>),
    BurstSample {
        rtt_ms: Option<f64>,
        protocol: String,
    },
    BurstFinished,
}

pub struct App {
    pub tab: ActiveTab,
    pub targets: Vec<TargetStats>,
    pub selected_target: usize,
    pub paused: bool,
    pub system_dns_ms: Option<f64>,

    // Burst test state
    pub burst_selected_target: usize,
    pub burst_running: bool,
    pub burst_result: Option<BurstResult>,
    pub burst_packet_count: usize,

    // DNS state
    pub interfaces: Vec<NetworkInterface>,
    pub selected_interface: usize,
    pub dns_presets: Vec<DnsPreset>,
    pub selected_dns: usize,
    pub dns_bench_results: HashMap<String, DnsBenchResult>,
    pub dns_bench_running: bool,
    pub dns_applying: bool,

    // UI overlays & feedback
    pub modal: InputModal,
    pub notice: Option<Notice>,
    pub should_quit: bool,
    pub tick_count: u64,

    pub tx: mpsc::UnboundedSender<AppEvent>,
}

impl App {
    pub fn new(tx: mpsc::UnboundedSender<AppEvent>) -> Self {
        let gateway = servers::detect_local_gateway();
        let targets = servers::default_targets(gateway)
            .into_iter()
            .map(TargetStats::new)
            .collect();

        Self {
            tab: ActiveTab::Monitor,
            targets,
            selected_target: 0,
            paused: false,
            system_dns_ms: None,
            burst_selected_target: 0,
            burst_running: false,
            burst_result: None,
            burst_packet_count: 25,
            interfaces: vec![NetworkInterface {
                name: "Detectando...".to_string(),
                current_dns: vec![],
                is_dhcp: true,
            }],
            selected_interface: 0,
            dns_presets: dns::presets(),
            selected_dns: 0,
            dns_bench_results: HashMap::new(),
            dns_bench_running: false,
            dns_applying: false,
            modal: InputModal::None,
            notice: None,
            should_quit: false,
            tick_count: 0,
            tx,
        }
    }

    pub fn set_notice(&mut self, level: NoticeLevel, message: impl Into<String>) {
        self.notice = Some(Notice {
            message: message.into(),
            level,
            created_at: Instant::now(),
        });
    }

    pub fn clear_expired_notice(&mut self) {
        if let Some(ref n) = self.notice {
            if n.created_at.elapsed() > Duration::from_secs(7) {
                self.notice = None;
            }
        }
    }

    pub fn diagnostic(&self) -> InternetDiagnostic {
        InternetDiagnostic::evaluate(&self.targets)
    }

    pub fn current_interface(&self) -> Option<&NetworkInterface> {
        self.interfaces.get(self.selected_interface)
    }

    pub fn current_dns_summary(&self) -> String {
        match self.current_interface() {
            Some(iface) if !iface.current_dns.is_empty() => iface.current_dns.join(", "),
            Some(iface) if iface.is_dhcp => "Automático (DHCP)".to_string(),
            _ => "Desconhecido".to_string(),
        }
    }

    pub fn fastest_dns_preset_id(&self) -> Option<String> {
        self.dns_bench_results
            .values()
            .filter_map(|r| r.latency_ms.map(|ms| (r.preset_id.clone(), ms)))
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(id, _)| id)
    }

    pub fn trigger_startup_tasks(&self) {
        let tx_relays = self.tx.clone();
        tokio::spawn(async move {
            if let Some(ips) = servers::fetch_valve_gru_relays().await {
                let _ = tx_relays.send(AppEvent::ValveRelaysUpdated(ips));
            }
        });

        self.refresh_interfaces();
        self.refresh_system_dns_latency();
    }

    pub fn refresh_interfaces(&self) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let ifaces = dns::list_interfaces().await;
            let _ = tx.send(AppEvent::InterfacesLoaded(ifaces));
        });
    }

    pub fn refresh_system_dns_latency(&self) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let ms = ping::measure_system_dns_latency().await;
            let _ = tx.send(AppEvent::SystemDnsLatency(ms));
        });
    }

    pub fn spawn_ping_round(&self) {
        if self.paused {
            return;
        }
        for target in &self.targets {
            let cfg = target.config.clone();
            let tx = self.tx.clone();
            tokio::spawn(async move {
                let outcome = ping::probe_target(&cfg, 1800).await;
                let _ = tx.send(AppEvent::PingSample {
                    target_id: cfg.id,
                    rtt_ms: outcome.rtt_ms,
                    protocol: outcome.protocol,
                });
            });
        }
    }

    pub fn start_burst_test(&mut self) {
        if self.burst_running {
            return;
        }
        let Some(target) = self.targets.get(self.burst_selected_target) else {
            return;
        };
        let cfg = target.config.clone();
        let total = self.burst_packet_count;
        self.burst_running = true;
        self.burst_result = Some(BurstResult::new(&cfg, total));
        self.set_notice(
            NoticeLevel::Info,
            format!("Rodando teste de perda ({total} pacotes) em {}...", cfg.name),
        );

        let tx = self.tx.clone();
        tokio::spawn(async move {
            for _ in 0..total {
                let outcome = ping::probe_target(&cfg, 1500).await;
                let _ = tx.send(AppEvent::BurstSample {
                    rtt_ms: outcome.rtt_ms,
                    protocol: outcome.protocol,
                });
                tokio::time::sleep(Duration::from_millis(180)).await;
            }
            let _ = tx.send(AppEvent::BurstFinished);
        });
    }

    pub fn start_dns_benchmark(&mut self) {
        if self.dns_bench_running {
            return;
        }
        self.dns_bench_running = true;
        self.dns_bench_results.clear();
        self.set_notice(
            NoticeLevel::Info,
            "Testando velocidade real (UDP:53) de todos os servidores DNS...",
        );

        let presets = self.dns_presets.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let mut handles = Vec::new();
            for preset in presets {
                if preset.is_dhcp {
                    continue;
                }
                let tx_i = tx.clone();
                handles.push(tokio::spawn(async move {
                    let res = dns::benchmark_preset(&preset).await;
                    let _ = tx_i.send(AppEvent::DnsBenchSingle(res));
                }));
            }
            for h in handles {
                let _ = h.await;
            }
            let _ = tx.send(AppEvent::DnsBenchFinished);
        });
    }

    pub fn apply_selected_dns(&mut self) {
        if self.dns_applying {
            return;
        }
        let Some(iface) = self.current_interface().cloned() else {
            self.set_notice(NoticeLevel::Error, "Nenhuma interface de rede selecionada.");
            return;
        };
        let Some(preset) = self.dns_presets.get(self.selected_dns).cloned() else {
            return;
        };

        self.dns_applying = true;
        self.set_notice(
            NoticeLevel::Info,
            format!("Aplicando DNS '{}' em '{}'...", preset.name, iface.name),
        );

        let tx = self.tx.clone();
        tokio::spawn(async move {
            let res = if preset.is_dhcp {
                dns::reset_dns_dhcp(&iface.name).await
            } else {
                dns::apply_dns(&iface.name, &preset.primary, Some(&preset.secondary)).await
            };
            let _ = tx.send(AppEvent::DnsActionResult(res));
        });
    }

    pub fn apply_custom_dns(&mut self, primary: String, secondary: String) {
        if self.dns_applying {
            return;
        }
        let Some(iface) = self.current_interface().cloned() else {
            self.set_notice(NoticeLevel::Error, "Nenhuma interface de rede selecionada.");
            return;
        };
        if let Err(err) = dns::validate_ipv4(&primary) {
            self.set_notice(NoticeLevel::Error, err);
            return;
        }
        let sec = if secondary.trim().is_empty() {
            None
        } else {
            match dns::validate_ipv4(&secondary) {
                Ok(ip) => Some(ip.to_string()),
                Err(err) => {
                    self.set_notice(NoticeLevel::Error, err);
                    return;
                }
            }
        };

        self.dns_applying = true;
        self.set_notice(
            NoticeLevel::Info,
            format!("Aplicando DNS personalizado {} em '{}'...", primary.trim(), iface.name),
        );

        let tx = self.tx.clone();
        tokio::spawn(async move {
            let res = dns::apply_dns(&iface.name, &primary, sec.as_deref()).await;
            let _ = tx.send(AppEvent::DnsActionResult(res));
        });
    }

    pub fn apply_dhcp_shortcut(&mut self) {
        if self.dns_applying {
            return;
        }
        let Some(iface) = self.current_interface().cloned() else {
            return;
        };
        self.dns_applying = true;
        self.set_notice(
            NoticeLevel::Info,
            format!("Restaurando DNS automático (DHCP) em '{}'...", iface.name),
        );
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let res = dns::reset_dns_dhcp(&iface.name).await;
            let _ = tx.send(AppEvent::DnsActionResult(res));
        });
    }

    pub fn flush_dns_shortcut(&mut self) {
        if self.dns_applying {
            return;
        }
        self.dns_applying = true;
        let tx = self.tx.clone();
        self.set_notice(NoticeLevel::Info, "Limpando cache DNS do sistema...");
        tokio::spawn(async move {
            let res = dns::flush_dns_cache().await;
            let _ = tx.send(AppEvent::DnsActionResult(res));
        });
    }

    pub fn add_custom_target(&mut self, raw_name: String, raw_host: String) {
        let host_trimmed = raw_host.trim().to_string();
        if host_trimmed.is_empty() {
            self.set_notice(NoticeLevel::Error, "Informe um IP ou domínio válido.");
            return;
        }
        let (host, mode) = if let Some((h, port_str)) = host_trimmed.rsplit_once(':') {
            if let Ok(port) = port_str.parse::<u16>() {
                (h.to_string(), ProbeMode::Tcp(port))
            } else {
                (host_trimmed.clone(), ProbeMode::Icmp)
            }
        } else {
            (host_trimmed.clone(), ProbeMode::Icmp)
        };

        let name = if raw_name.trim().is_empty() {
            host.clone()
        } else {
            raw_name.trim().to_string()
        };

        let id = format!("custom_{}", self.targets.len() + 1);
        let cfg = TargetConfig {
            id,
            name: name.clone(),
            host: host.clone(),
            region: "Custom".to_string(),
            category: TargetCategory::Custom,
            mode,
            note: format!("Alvo personalizado adicionado pelo usuário ({host})."),
        };
        self.targets.push(TargetStats::new(cfg));
        self.selected_target = self.targets.len() - 1;
        self.set_notice(NoticeLevel::Success, format!("Alvo '{name}' ({host}) adicionado!"));
    }

    pub fn remove_selected_custom_target(&mut self) {
        if let Some(t) = self.targets.get(self.selected_target) {
            if t.config.category == TargetCategory::Custom {
                let removed = self.targets.remove(self.selected_target);
                if self.selected_target >= self.targets.len() && !self.targets.is_empty() {
                    self.selected_target = self.targets.len() - 1;
                }
                if self.burst_selected_target >= self.targets.len() && !self.targets.is_empty() {
                    self.burst_selected_target = self.targets.len() - 1;
                }
                self.set_notice(
                    NoticeLevel::Info,
                    format!("Alvo personalizado '{}' removido.", removed.config.name),
                );
            } else {
                self.set_notice(
                    NoticeLevel::Info,
                    "Apenas alvos personalizados podem ser removidos.",
                );
            }
        }
    }

    pub fn reset_all_stats(&mut self) {
        for t in &mut self.targets {
            t.reset();
        }
        self.set_notice(NoticeLevel::Info, "Estatísticas de ping e perda reiniciadas.");
    }

    pub fn handle_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::PingSample {
                target_id,
                rtt_ms,
                protocol,
            } => {
                if let Some(target) = self.targets.iter_mut().find(|t| t.config.id == target_id) {
                    target.record_sample(rtt_ms, &protocol);
                }
            }
            AppEvent::SystemDnsLatency(ms) => {
                self.system_dns_ms = ms;
            }
            AppEvent::ValveRelaysUpdated(ips) => {
                let mut updated = 0;
                if let Some(ip1) = ips.first() {
                    if let Some(t) = self.targets.iter_mut().find(|t| t.config.id == "cs2_gru_1") {
                        if t.config.host != *ip1 {
                            t.config.host = ip1.clone();
                            t.reset();
                            updated += 1;
                        }
                    }
                }
                if let Some(ip2) = ips.get(1) {
                    if let Some(t) = self.targets.iter_mut().find(|t| t.config.id == "cs2_gru_2") {
                        if t.config.host != *ip2 {
                            t.config.host = ip2.clone();
                            t.reset();
                            updated += 1;
                        }
                    }
                }
                if updated > 0 {
                    self.set_notice(
                        NoticeLevel::Info,
                        "IPs dos relays CS2 São Paulo (GRU) sincronizados com a Valve.",
                    );
                }
            }
            AppEvent::InterfacesLoaded(ifaces) => {
                if !ifaces.is_empty() {
                    self.interfaces = ifaces;
                    if self.selected_interface >= self.interfaces.len() {
                        self.selected_interface = 0;
                    }
                }
            }
            AppEvent::DnsBenchSingle(res) => {
                self.dns_bench_results.insert(res.preset_id.clone(), res);
            }
            AppEvent::DnsBenchFinished => {
                self.dns_bench_running = false;
                if let Some(best_id) = self.fastest_dns_preset_id() {
                    if let Some(preset) = self.dns_presets.iter().find(|p| p.id == best_id) {
                        let ms = self
                            .dns_bench_results
                            .get(&best_id)
                            .and_then(|r| r.latency_ms)
                            .unwrap_or(0.0);
                        self.set_notice(
                            NoticeLevel::Success,
                            format!(
                                "Benchmark concluído! Mais rápido agora: {} ({:.1} ms).",
                                preset.name, ms
                            ),
                        );
                    }
                } else {
                    self.set_notice(
                        NoticeLevel::Error,
                        "Nenhum servidor DNS respondeu ao benchmark UDP:53.",
                    );
                }
            }
            AppEvent::DnsActionResult(res) => {
                self.dns_applying = false;
                match res {
                    Ok(msg) => {
                        self.set_notice(NoticeLevel::Success, msg);
                        self.refresh_interfaces();
                        self.refresh_system_dns_latency();
                    }
                    Err(err) => {
                        self.set_notice(NoticeLevel::Error, err);
                    }
                }
            }
            AppEvent::BurstSample { rtt_ms, protocol } => {
                if let Some(ref mut burst) = self.burst_result {
                    burst.completed += 1;
                    burst.samples.push(rtt_ms);
                    burst.protocol_used = protocol;
                }
            }
            AppEvent::BurstFinished => {
                self.burst_running = false;
                let summary = if let Some(ref mut burst) = self.burst_result {
                    burst.finished = true;
                    let loss = burst.loss_pct();
                    let avg = burst
                        .avg_ms()
                        .map(|v| format!("{v:.1}ms"))
                        .unwrap_or_else(|| "---".to_string());
                    let level = if loss == 0.0 {
                        NoticeLevel::Success
                    } else {
                        NoticeLevel::Error
                    };
                    Some((
                        level,
                        format!(
                            "Teste concluído em {}: média {}, perda {:.1}%, jitter {:.1}ms.",
                            burst.target_name,
                            avg,
                            loss,
                            burst.jitter_ms()
                        ),
                    ))
                } else {
                    None
                };
                if let Some((level, msg)) = summary {
                    self.set_notice(level, msg);
                }
            }
        }
    }
}
