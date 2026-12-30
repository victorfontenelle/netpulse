#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Frame, Image, Layout, Margin, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, TextureHandle, TextureOptions, TextWrapMode, Ui, Vec2,
};
use netpulse::dns;
use netpulse::models::{
    BurstResult, DnsBenchResult, DnsPreset, InternetDiagnostic, InternetStatus, NetworkInterface,
    PingQuality, ProbeMode, TargetCategory, TargetConfig, TargetStats,
};
use netpulse::ping;
use netpulse::bandwidth;
use netpulse::compare;
use netpulse::gamer;
use netpulse::history;
use netpulse::route;
use netpulse::speed;
use netpulse::servers;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

// ============================================================================
// Embedded Studio Typography (Inter 4.0 + JetBrains Mono)
// ============================================================================
const FONT_INTER_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.otf");
const FONT_INTER_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.otf");
const FONT_JB_MONO_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMono-Medium.ttf");
const FONT_JB_MONO_BOLD: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMono-Bold.ttf");

// ============================================================================
// Embedded Official Game & Platform Icons (PNG -> GPU Textures at startup)
// ============================================================================
const ICON_GAMERSCLUB: &[u8] = include_bytes!("../../assets/icons/gamersclub.png");
const ICON_CS2: &[u8] = include_bytes!("../../assets/icons/cs2.png");
const ICON_VALORANT: &[u8] = include_bytes!("../../assets/icons/valorant.png");
const ICON_FACEIT: &[u8] = include_bytes!("../../assets/icons/faceit.png");
const ICON_STEAM: &[u8] = include_bytes!("../../assets/icons/steam.png");
const ICON_DISCORD: &[u8] = include_bytes!("../../assets/icons/discord.png");
const ICON_CLOUDFLARE: &[u8] = include_bytes!("../../assets/icons/cloudflare.png");
const ICON_GOOGLE: &[u8] = include_bytes!("../../assets/icons/google.png");
const ICON_QUAD9: &[u8] = include_bytes!("../../assets/icons/quad9.png");
const ICON_OPENDNS: &[u8] = include_bytes!("../../assets/icons/opendns.png");
const ICON_ADGUARD: &[u8] = include_bytes!("../../assets/icons/adguard.png");

// ============================================================================
// Design System — Obsidian Carbon + Electric Telemetry Palette
// ============================================================================
const BG_CANVAS: Color32 = Color32::from_rgb(7, 10, 19);
const BG_SIDEBAR: Color32 = Color32::from_rgb(10, 14, 26);
const BG_CARD_SOLID: Color32 = Color32::from_rgb(15, 21, 36);
const BG_CARD_ELEVATED: Color32 = Color32::from_rgb(19, 28, 48);
const BG_CARD_ALT: Color32 = Color32::from_rgb(23, 33, 55);
const BG_ROW_ALT: Color32 = Color32::from_rgb(12, 18, 31);
const BG_INPUT: Color32 = Color32::from_rgb(9, 13, 24);

const BORDER_SUBTLE: Color32 = Color32::from_rgb(31, 44, 71);
const BORDER_BRIGHT: Color32 = Color32::from_rgb(52, 72, 110);

const TEXT_PRIMARY: Color32 = Color32::from_rgb(244, 247, 252);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184);
const TEXT_MUTED: Color32 = Color32::from_rgb(100, 116, 139);

const ACCENT_CYAN: Color32 = Color32::from_rgb(34, 211, 238);
const ACCENT_CYAN_DIM: Color32 = Color32::from_rgb(12, 43, 58);
const GAME_GC: Color32 = Color32::from_rgb(56, 189, 248);
const GAME_CS2: Color32 = Color32::from_rgb(245, 158, 11);
const GAME_VAL: Color32 = Color32::from_rgb(251, 113, 133);

const EMERALD: Color32 = Color32::from_rgb(16, 185, 129);
const EMERALD_BG: Color32 = Color32::from_rgb(11, 43, 38);
const AMBER: Color32 = Color32::from_rgb(245, 158, 11);
const AMBER_BG: Color32 = Color32::from_rgb(50, 35, 14);
const ROSE: Color32 = Color32::from_rgb(244, 63, 94);
const ROSE_BG: Color32 = Color32::from_rgb(54, 17, 29);
const INDIGO: Color32 = Color32::from_rgb(129, 140, 248);

fn font_semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn font_mono_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono_bold".into()))
}

struct IconBank {
    textures: HashMap<&'static str, TextureHandle>,
}

impl IconBank {
    fn load(ctx: &egui::Context) -> Self {
        let mut textures = HashMap::new();
        let entries: [(&'static str, &[u8]); 11] = [
            ("gamersclub", ICON_GAMERSCLUB),
            ("cs2", ICON_CS2),
            ("valorant", ICON_VALORANT),
            ("faceit", ICON_FACEIT),
            ("steam", ICON_STEAM),
            ("discord", ICON_DISCORD),
            ("cloudflare", ICON_CLOUDFLARE),
            ("google", ICON_GOOGLE),
            ("quad9", ICON_QUAD9),
            ("opendns", ICON_OPENDNS),
            ("adguard", ICON_ADGUARD),
        ];

        for (key, bytes) in entries {
            if let Ok(img) = image::load_from_memory(bytes) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_image = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                let handle = ctx.load_texture(
                    format!("icon_{key}"),
                    color_image,
                    TextureOptions::LINEAR,
                );
                textures.insert(key, handle);
            }
        }
        Self { textures }
    }

    fn key_for_target(target_id: &str) -> Option<&'static str> {
        match target_id {
            "gamersclub" => Some("gamersclub"),
            "cs2_gru_1" | "cs2_gru_2" => Some("cs2"),
            "valorant_sp" | "valorant_riot_api" => Some("valorant"),
            "faceit" => Some("faceit"),
            "steam" => Some("steam"),
            "discord" => Some("discord"),
            "cloudflare" => Some("cloudflare"),
            "google" => Some("google"),
            _ => None,
        }
    }

    fn key_for_dns(preset_id: &str) -> Option<&'static str> {
        match preset_id {
            "cloudflare" | "cloudflare_sec" => Some("cloudflare"),
            "google" => Some("google"),
            "quad9" => Some("quad9"),
            "opendns" => Some("opendns"),
            "adguard" => Some("adguard"),
            _ => None,
        }
    }

    fn draw(&self, ui: &mut Ui, key: &str, size: f32) -> bool {
        if let Some(tex) = self.textures.get(key) {
            ui.add(
                Image::new(tex)
                    .fit_to_exact_size(Vec2::splat(size))
                    .corner_radius(CornerRadius::same(5)),
            );
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Burst,
    Route,
    Speed,
    History,
    Gamer,
    Compare,
    Dns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToastKind {
    Info,
    Success,
    Error,
}

struct Toast {
    kind: ToastKind,
    text: String,
    created_at: Instant,
}

enum GuiEvent {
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
    DnsSingleFinished {
        name: String,
        latency_ms: Option<f64>,
    },
    DnsActionResult(Result<String, String>),
    BurstSample {
        rtt_ms: Option<f64>,
        protocol: String,
    },
    BurstFinished,
    RouteHop(route::Hop),
    RouteFinished(Option<String>),
    WarpResult(Result<route::WarpComparison, String>),
    SpeedPhase(speed::Phase),
    SpeedFinished(Result<speed::SpeedResult, String>),
    BandwidthScanned(Result<Vec<bandwidth::ProcNet>, String>),
    ProcessKilled(Result<String, String>),
    GamerToggled(Result<(bool, String), String>),
    IspDetected { isp: String, city: String },
}

struct NetPulseGui {
    rt: Arc<Runtime>,
    tx: mpsc::UnboundedSender<GuiEvent>,
    rx: mpsc::UnboundedReceiver<GuiEvent>,
    icons: IconBank,

    page: Page,
    targets: Vec<TargetStats>,
    selected_target_idx: usize,
    paused: bool,
    last_ping_round: Instant,
    last_dns_check: Instant,
    system_dns_ms: Option<f64>,

    // Add custom target modal
    show_add_modal: bool,
    new_target_name: String,
    new_target_host: String,

    // Burst test state
    burst_target_idx: usize,
    burst_packet_count: usize,
    burst_running: bool,
    burst_result: Option<BurstResult>,
    // Route diagnostic + WARP comparison state
    route_target_idx: usize,
    route_hops: Vec<route::Hop>,
    route_running: bool,
    warp_running: bool,
    warp_result: Option<route::WarpComparison>,
    warp_installed: bool,
    // Speedtest & Bufferbloat state
    speed_running: bool,
    speed_phase: Option<speed::Phase>,
    speed_result: Option<speed::SpeedResult>,
    // Session history state
    recorder: history::Recorder,
    history_target_idx: usize,
    history_days: u64,
    history_rows: Vec<history::Row>,
    // Gamer mode & bandwidth state
    gamer_active: bool,
    gamer_busy: bool,
    bw_scanning: bool,
    bw_procs: Vec<bandwidth::ProcNet>,
    // ISP comparator state
    compare_owner: String,
    compare_isp: String,
    compare_city: String,
    compare_cards: Vec<compare::Card>,

    // DNS manager state
    interfaces: Vec<NetworkInterface>,
    selected_interface_idx: usize,
    dns_presets: Vec<DnsPreset>,
    dns_bench_results: HashMap<String, DnsBenchResult>,
    dns_bench_running: bool,
    dns_single_testing: Option<String>,
    dns_applying: bool,
    custom_dns_primary: String,
    custom_dns_secondary: String,

    toast: Option<Toast>,
    started_at: Instant,
}

impl NetPulseGui {
    fn new(cc: &eframe::CreationContext<'_>, rt: Arc<Runtime>) -> Self {
        install_studio_fonts(&cc.egui_ctx);
        apply_premium_theme(&cc.egui_ctx);
        let icons = IconBank::load(&cc.egui_ctx);

        let (tx, rx) = mpsc::unbounded_channel();
        let gateway = servers::detect_local_gateway();
        let targets: Vec<TargetStats> = servers::default_targets(gateway)
            .into_iter()
            .map(TargetStats::new)
            .collect();

        let app = Self {
            rt,
            tx,
            rx,
            icons,
            page: Page::Overview,
            targets,
            selected_target_idx: 0,
            paused: false,
            last_ping_round: Instant::now() - Duration::from_secs(5),
            last_dns_check: Instant::now() - Duration::from_secs(30),
            system_dns_ms: None,
            show_add_modal: false,
            new_target_name: String::new(),
            new_target_host: String::new(),
            burst_target_idx: 0,
            burst_packet_count: 25,
            burst_running: false,
            burst_result: None,
            route_target_idx: 0,
            route_hops: Vec::new(),
            route_running: false,
            warp_running: false,
            warp_result: None,
            warp_installed: route::warp_installed(),
            speed_running: false,
            speed_phase: None,
            speed_result: None,
            recorder: history::Recorder::default(),
            history_target_idx: 0,
            history_days: 7,
            history_rows: history::load_rows(7),
            gamer_active: gamer::is_active(),
            gamer_busy: false,
            bw_scanning: false,
            bw_procs: Vec::new(),
            compare_owner: std::env::var("USERNAME")
                .or_else(|_| std::env::var("USER"))
                .unwrap_or_else(|_| "Jogador".to_string()),
            compare_isp: "Detectando...".to_string(),
            compare_city: String::new(),
            compare_cards: compare::load_cards(),
            interfaces: vec![NetworkInterface {
                name: "Detectando...".to_string(),
                current_dns: vec![],
                is_dhcp: true,
            }],
            selected_interface_idx: 0,
            dns_presets: dns::presets(),
            dns_bench_results: HashMap::new(),
            dns_bench_running: false,
            dns_single_testing: None,
            dns_applying: false,
            custom_dns_primary: String::new(),
            custom_dns_secondary: String::new(),
            toast: None,
            started_at: Instant::now(),
        };

        app.spawn_startup_tasks();
        app
    }

    fn notify(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toast = Some(Toast {
            kind,
            text: text.into(),
            created_at: Instant::now(),
        });
    }

    fn spawn_startup_tasks(&self) {
        let tx_isp = self.tx.clone();
        self.rt.spawn(async move {
            let (isp, city) = compare::detect_isp().await;
            let _ = tx_isp.send(GuiEvent::IspDetected { isp, city });
        });
        let tx_relays = self.tx.clone();
        self.rt.spawn(async move {
            if let Some(ips) = servers::fetch_valve_gru_relays().await {
                let _ = tx_relays.send(GuiEvent::ValveRelaysUpdated(ips));
            }
        });
        self.refresh_interfaces();
        self.refresh_system_dns_latency();
    }

    fn refresh_interfaces(&self) {
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let ifaces = dns::list_interfaces().await;
            let _ = tx.send(GuiEvent::InterfacesLoaded(ifaces));
        });
    }

    fn refresh_system_dns_latency(&self) {
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let ms = ping::measure_system_dns_latency().await;
            let _ = tx.send(GuiEvent::SystemDnsLatency(ms));
        });
    }

    fn spawn_ping_round(&self) {
        if self.paused {
            return;
        }
        for t in &self.targets {
            let cfg = t.config.clone();
            let tx = self.tx.clone();
            self.rt.spawn(async move {
                let outcome = ping::probe_target(&cfg, 1800).await;
                let _ = tx.send(GuiEvent::PingSample {
                    target_id: cfg.id,
                    rtt_ms: outcome.rtt_ms,
                    protocol: outcome.protocol,
                });
            });
        }
    }

    fn start_speedtest(&mut self) {
        if self.speed_running {
            return;
        }
        self.speed_running = true;
        self.speed_phase = Some(speed::Phase::Idle);
        self.notify(ToastKind::Info, "Rodando Speedtest & Bufferbloat (~20s)...");
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let txp = tx.clone();
            let res = speed::run(move |ph| {
                let _ = txp.send(GuiEvent::SpeedPhase(ph));
            })
            .await;
            let _ = tx.send(GuiEvent::SpeedFinished(res));
        });
    }

    fn reload_history(&mut self) {
        self.recorder.flush();
        self.history_rows = history::load_rows(self.history_days);
    }

    fn start_bandwidth_scan(&mut self) {
        if self.bw_scanning {
            return;
        }
        self.bw_scanning = true;
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = bandwidth::scan().await;
            let _ = tx.send(GuiEvent::BandwidthScanned(res));
        });
    }

    fn kill_process(&mut self, proc_net: bandwidth::ProcNet) {
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = bandwidth::kill(&proc_net)
                .await
                .map(|()| format!("'{}' (PID {}) encerrado.", proc_net.name, proc_net.pid));
            let _ = tx.send(GuiEvent::ProcessKilled(res));
        });
    }

    fn toggle_gamer_mode(&mut self, enable: bool) {
        if self.gamer_busy {
            return;
        }
        self.gamer_busy = true;
        self.notify(
            ToastKind::Info,
            if enable {
                "Ativando Modo Gamer (aguarde UAC)..."
            } else {
                "Restaurando configurações originais (aguarde UAC)..."
            },
        );
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = if enable {
                gamer::enable().await.map(|m| (true, m))
            } else {
                gamer::disable().await.map(|m| (false, m))
            };
            let _ = tx.send(GuiEvent::GamerToggled(res));
        });
    }

    fn save_compare_card(&mut self) {
        let owner = self.compare_owner.trim();
        let owner = if owner.is_empty() { "Jogador" } else { owner }.to_string();
        let results: Vec<compare::TargetResult> = self
            .targets
            .iter()
            .filter(|t| t.sent > 0)
            .map(|t| compare::TargetResult {
                target_id: t.config.id.clone(),
                name: t.config.name.clone(),
                avg_ms: t.avg_ms().unwrap_or(0.0),
                loss_pct: t.loss_pct(),
                jitter_ms: t.jitter_ms,
                samples: t.sent,
            })
            .collect();
        if results.is_empty() {
            self.notify(ToastKind::Error, "Aguarde alguns segundos de medição antes de salvar.");
            return;
        }
        let card = compare::Card {
            version: 1,
            owner,
            isp: self.compare_isp.clone(),
            city: self.compare_city.clone(),
            created_unix: history::now_unix(),
            results,
            down_mbps: self.speed_result.as_ref().map(|r| r.down_mbps),
            up_mbps: self.speed_result.as_ref().map(|r| r.up_mbps),
            bloat_grade: self.speed_result.as_ref().and_then(|r| r.grade().map(str::to_string)),
        };
        match compare::save_card(&card) {
            Ok(path) => {
                self.compare_cards = compare::load_cards();
                self.notify(
                    ToastKind::Success,
                    format!("Cartão salvo em {}", path.display()),
                );
            }
            Err(e) => self.notify(ToastKind::Error, e),
        }
    }

    fn start_route_trace(&mut self) {
        if self.route_running {
            return;
        }
        let Some(target) = self.targets.get(self.route_target_idx) else {
            return;
        };
        let host = target.config.host.clone();
        self.route_hops.clear();
        self.route_running = true;
        self.notify(ToastKind::Info, format!("Rastreando rota até {host}..."));
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let txh = tx.clone();
            let res = route::trace(&host, move |h| {
                let _ = txh.send(GuiEvent::RouteHop(h));
            })
            .await;
            let _ = tx.send(GuiEvent::RouteFinished(res.err()));
        });
    }

    fn start_warp_compare(&mut self) {
        if self.warp_running {
            return;
        }
        let Some(target) = self.targets.get(self.route_target_idx) else {
            return;
        };
        let cfg = target.config.clone();
        self.warp_running = true;
        self.warp_result = None;
        self.notify(ToastKind::Info, "Comparando ping com e sem WARP (cerca de 30 s)...");
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = route::compare_warp(&cfg, 15).await;
            let _ = tx.send(GuiEvent::WarpResult(res));
        });
    }

    fn start_burst_test(&mut self) {
        if self.burst_running {
            return;
        }
        let Some(target) = self.targets.get(self.burst_target_idx) else {
            return;
        };
        let cfg = target.config.clone();
        let count = self.burst_packet_count;
        self.burst_running = true;
        self.burst_result = Some(BurstResult::new(&cfg, count));
        self.notify(
            ToastKind::Info,
            format!("Testando perda de pacotes ({count} envios) em {}...", cfg.name),
        );

        let tx = self.tx.clone();
        self.rt.spawn(async move {
            for _ in 0..count {
                let outcome = ping::probe_target(&cfg, 1500).await;
                let _ = tx.send(GuiEvent::BurstSample {
                    rtt_ms: outcome.rtt_ms,
                    protocol: outcome.protocol,
                });
                tokio::time::sleep(Duration::from_millis(160)).await;
            }
            let _ = tx.send(GuiEvent::BurstFinished);
        });
    }

    fn start_dns_benchmark(&mut self) {
        if self.dns_bench_running {
            return;
        }
        self.dns_bench_running = true;
        self.dns_bench_results.clear();
        self.notify(
            ToastKind::Info,
            "Medindo latência real (UDP:53) de todos os servidores DNS...",
        );

        let presets = self.dns_presets.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let mut handles = Vec::new();
            for p in presets.into_iter().filter(|p| !p.is_dhcp) {
                let tx_i = tx.clone();
                handles.push(tokio::spawn(async move {
                    let res = dns::benchmark_preset(&p).await;
                    let _ = tx_i.send(GuiEvent::DnsBenchSingle(res));
                }));
            }
            for h in handles {
                let _ = h.await;
            }
            let _ = tx.send(GuiEvent::DnsBenchFinished);
        });
    }

    fn test_single_dns(&mut self, preset: DnsPreset) {
        if self.dns_bench_running || self.dns_single_testing.is_some() {
            return;
        }
        self.dns_single_testing = Some(preset.id.clone());
        self.notify(
            ToastKind::Info,
            format!("Testando {} ({}) via UDP:53...", preset.name, preset.primary),
        );
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = dns::benchmark_preset(&preset).await;
            let lat = res.latency_ms;
            let _ = tx.send(GuiEvent::DnsBenchSingle(res));
            let _ = tx.send(GuiEvent::DnsSingleFinished {
                name: preset.name,
                latency_ms: lat,
            });
        });
    }

    fn apply_dns_preset(&mut self, preset: DnsPreset) {
        if self.dns_applying {
            return;
        }
        let Some(iface) = self.interfaces.get(self.selected_interface_idx).cloned() else {
            self.notify(ToastKind::Error, "Nenhuma placa de rede ativa detectada.");
            return;
        };
        self.dns_applying = true;
        self.notify(
            ToastKind::Info,
            format!("Aplicando {} em '{}'...", preset.name, iface.name),
        );
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = if preset.is_dhcp {
                dns::reset_dns_dhcp(&iface.name).await
            } else {
                dns::apply_dns(&iface.name, &preset.primary, Some(&preset.secondary)).await
            };
            let _ = tx.send(GuiEvent::DnsActionResult(res));
        });
    }

    fn apply_custom_dns(&mut self) {
        if self.dns_applying {
            return;
        }
        let Some(iface) = self.interfaces.get(self.selected_interface_idx).cloned() else {
            self.notify(ToastKind::Error, "Nenhuma placa de rede ativa detectada.");
            return;
        };
        let primary = self.custom_dns_primary.trim().to_string();
        let secondary = self.custom_dns_secondary.trim().to_string();

        if let Err(err) = dns::validate_ipv4(&primary) {
            self.notify(ToastKind::Error, err);
            return;
        }
        let sec_opt = if secondary.is_empty() {
            None
        } else {
            match dns::validate_ipv4(&secondary) {
                Ok(ip) => Some(ip.to_string()),
                Err(err) => {
                    self.notify(ToastKind::Error, err);
                    return;
                }
            }
        };

        self.dns_applying = true;
        self.notify(
            ToastKind::Info,
            format!("Aplicando DNS personalizado {primary} em '{}'...", iface.name),
        );
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = dns::apply_dns(&iface.name, &primary, sec_opt.as_deref()).await;
            let _ = tx.send(GuiEvent::DnsActionResult(res));
        });
    }

    fn reset_dhcp(&mut self) {
        if self.dns_applying {
            return;
        }
        let Some(iface) = self.interfaces.get(self.selected_interface_idx).cloned() else {
            return;
        };
        self.dns_applying = true;
        self.notify(
            ToastKind::Info,
            format!("Restaurando DNS Automático (DHCP) em '{}'...", iface.name),
        );
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = dns::reset_dns_dhcp(&iface.name).await;
            let _ = tx.send(GuiEvent::DnsActionResult(res));
        });
    }

    fn flush_dns(&mut self) {
        if self.dns_applying {
            return;
        }
        self.dns_applying = true;
        let tx = self.tx.clone();
        self.notify(ToastKind::Info, "Limpando cache DNS do sistema...");
        self.rt.spawn(async move {
            let res = dns::flush_dns_cache().await;
            let _ = tx.send(GuiEvent::DnsActionResult(res));
        });
    }

    fn add_custom_target(&mut self) {
        let host_raw = self.new_target_host.trim().to_string();
        if host_raw.is_empty() {
            self.notify(ToastKind::Error, "Digite um IP ou domínio válido.");
            return;
        }
        let (host, mode) = if let Some((h, p_str)) = host_raw.rsplit_once(':') {
            if let Ok(port) = p_str.parse::<u16>() {
                (h.to_string(), ProbeMode::Tcp(port))
            } else {
                (host_raw.clone(), ProbeMode::Icmp)
            }
        } else {
            (host_raw.clone(), ProbeMode::Icmp)
        };
        let name = if self.new_target_name.trim().is_empty() {
            host.clone()
        } else {
            self.new_target_name.trim().to_string()
        };

        let cfg = TargetConfig {
            id: format!("custom_{}", self.targets.len() + 1),
            name: name.clone(),
            host: host.clone(),
            region: "Custom".to_string(),
            category: TargetCategory::Custom,
            mode,
            note: format!("Alvo personalizado ({host})."),
        };
        self.targets.push(TargetStats::new(cfg));
        self.selected_target_idx = self.targets.len() - 1;
        self.new_target_name.clear();
        self.new_target_host.clear();
        self.show_add_modal = false;
        self.notify(ToastKind::Success, format!("Servidor '{name}' adicionado ao monitor!"));
    }

    fn drain_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                GuiEvent::PingSample {
                    target_id,
                    rtt_ms,
                    protocol,
                } => {
                    self.recorder.record(&target_id, rtt_ms);
                    if let Some(t) = self.targets.iter_mut().find(|t| t.config.id == target_id) {
                        t.record_sample(rtt_ms, &protocol);
                    }
                }
                GuiEvent::SystemDnsLatency(ms) => self.system_dns_ms = ms,
                GuiEvent::ValveRelaysUpdated(ips) => {
                    let mut changed = false;
                    if let Some(ip1) = ips.first() {
                        if let Some(t) = self.targets.iter_mut().find(|t| t.config.id == "cs2_gru_1")
                        {
                            if t.config.host != *ip1 {
                                t.config.host = ip1.clone();
                                t.reset();
                                changed = true;
                            }
                        }
                    }
                    if let Some(ip2) = ips.get(1) {
                        if let Some(t) = self.targets.iter_mut().find(|t| t.config.id == "cs2_gru_2")
                        {
                            if t.config.host != *ip2 {
                                t.config.host = ip2.clone();
                                t.reset();
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        self.notify(
                            ToastKind::Info,
                            "Relays CS2 São Paulo (GRU) sincronizados com a API da Valve.",
                        );
                    }
                }
                GuiEvent::InterfacesLoaded(ifaces) => {
                    if !ifaces.is_empty() {
                        self.interfaces = ifaces;
                        if self.selected_interface_idx >= self.interfaces.len() {
                            self.selected_interface_idx = 0;
                        }
                    }
                }
                GuiEvent::DnsBenchSingle(res) => {
                    self.dns_bench_results.insert(res.preset_id.clone(), res);
                }
                GuiEvent::DnsBenchFinished => {
                    self.dns_bench_running = false;
                    if let Some(best_id) = self.fastest_dns_id() {
                        if let Some(p) = self.dns_presets.iter().find(|p| p.id == best_id) {
                            let ms = self
                                .dns_bench_results
                                .get(&best_id)
                                .and_then(|r| r.latency_ms)
                                .unwrap_or(0.0);
                            self.notify(
                                ToastKind::Success,
                                format!("Benchmark concluído! Mais rápido: {} ({ms:.1} ms).", p.name),
                            );
                        }
                    } else {
                        self.notify(
                            ToastKind::Error,
                            "Nenhum servidor DNS respondeu ao teste UDP:53.",
                        );
                    }
                }
                GuiEvent::DnsSingleFinished { name, latency_ms } => {
                    self.dns_single_testing = None;
                    match latency_ms {
                        Some(ms) => self.notify(
                            ToastKind::Success,
                            format!("{name} respondeu em {ms:.1} ms (UDP:53)."),
                        ),
                        None => self.notify(
                            ToastKind::Error,
                            format!("{name} não respondeu ao teste UDP:53."),
                        ),
                    }
                }
                GuiEvent::DnsActionResult(res) => {
                    self.dns_applying = false;
                    match res {
                        Ok(msg) => {
                            self.notify(ToastKind::Success, msg);
                            self.refresh_interfaces();
                            self.refresh_system_dns_latency();
                        }
                        Err(err) => self.notify(ToastKind::Error, err),
                    }
                }
                GuiEvent::BurstSample { rtt_ms, protocol } => {
                    if let Some(ref mut b) = self.burst_result {
                        b.completed += 1;
                        b.samples.push(rtt_ms);
                        b.protocol_used = protocol;
                    }
                }
                GuiEvent::RouteHop(h) => self.route_hops.push(h),
                GuiEvent::RouteFinished(err) => {
                    self.route_running = false;
                    match err {
                        Some(e) => self.notify(ToastKind::Error, e),
                        None if self.route_hops.is_empty() => self.notify(
                            ToastKind::Error,
                            "O rastreio não retornou saltos. Verifique sua conexão ou tente outro destino.",
                        ),
                        None => self.notify(ToastKind::Success, "Diagnóstico de rota concluído."),
                    }
                }
                GuiEvent::WarpResult(res) => {
                    self.warp_running = false;
                    match res {
                        Ok(c) => {
                            self.warp_result = Some(c);
                            self.notify(ToastKind::Success, "Comparação com WARP concluída.");
                        }
                        Err(e) => self.notify(ToastKind::Error, e),
                    }
                }
                GuiEvent::SpeedPhase(ph) => self.speed_phase = Some(ph),
                GuiEvent::SpeedFinished(res) => {
                    self.speed_running = false;
                    self.speed_phase = None;
                    match res {
                        Ok(r) => {
                            self.speed_result = Some(r);
                            self.notify(ToastKind::Success, "Speedtest & Bufferbloat concluídos.");
                        }
                        Err(e) => self.notify(ToastKind::Error, e),
                    }
                }
                GuiEvent::BandwidthScanned(res) => {
                    self.bw_scanning = false;
                    match res {
                        Ok(list) => {
                            let n = list.len();
                            self.bw_procs = list;
                            self.notify(ToastKind::Info, format!("{n} programa(s) com conexões ativas."));
                        }
                        Err(e) => self.notify(ToastKind::Error, e),
                    }
                }
                GuiEvent::ProcessKilled(res) => match res {
                    Ok(msg) => {
                        self.notify(ToastKind::Success, msg);
                        self.start_bandwidth_scan();
                    }
                    Err(e) => self.notify(ToastKind::Error, e),
                },
                GuiEvent::GamerToggled(res) => {
                    self.gamer_busy = false;
                    match res {
                        Ok((active, msg)) => {
                            self.gamer_active = active;
                            self.notify(ToastKind::Success, msg);
                        }
                        Err(e) => self.notify(ToastKind::Error, e),
                    }
                }
                GuiEvent::IspDetected { isp, city } => {
                    self.compare_isp = isp;
                    self.compare_city = city;
                }
                GuiEvent::BurstFinished => {
                    self.burst_running = false;
                    let summary = if let Some(ref mut b) = self.burst_result {
                        b.finished = true;
                        let loss = b.loss_pct();
                        let kind = if loss == 0.0 {
                            ToastKind::Success
                        } else {
                            ToastKind::Error
                        };
                        let avg = b
                            .avg_ms()
                            .map(|v| format!("{v:.1} ms"))
                            .unwrap_or_else(|| "---".to_string());
                        Some((
                            kind,
                            format!(
                                "Burst concluído em {}: média {}, perda {:.1}%, jitter {:.1} ms.",
                                b.target_name,
                                avg,
                                loss,
                                b.jitter_ms()
                            ),
                        ))
                    } else {
                        None
                    };
                    if let Some((kind, msg)) = summary {
                        self.notify(kind, msg);
                    }
                }
            }
        }
    }

    fn fastest_dns_id(&self) -> Option<String> {
        self.dns_bench_results
            .values()
            .filter_map(|r| r.latency_ms.map(|ms| (r.preset_id.clone(), ms)))
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(id, _)| id)
    }

    fn current_interface(&self) -> Option<&NetworkInterface> {
        self.interfaces.get(self.selected_interface_idx)
    }

    fn current_dns_summary(&self) -> String {
        match self.current_interface() {
            Some(i) if !i.current_dns.is_empty() => i.current_dns.join(" / "),
            Some(i) if i.is_dhcp => "Automático (DHCP)".to_string(),
            _ => "Detectando...".to_string(),
        }
    }

    fn connection_score(&self, diag: &InternetDiagnostic) -> Option<u32> {
        if diag.status == InternetStatus::Checking {
            return None;
        }
        if diag.status == InternetStatus::Offline {
            return Some(0);
        }
        let games: Vec<&TargetStats> = self
            .targets
            .iter()
            .filter(|t| t.config.category == TargetCategory::Game && t.sent > 0)
            .collect();
        if games.is_empty() {
            return Some(85);
        }
        let avg_ping = {
            let vals: Vec<f64> = games.iter().filter_map(|t| t.avg_ms()).collect();
            if vals.is_empty() {
                120.0
            } else {
                vals.iter().sum::<f64>() / vals.len() as f64
            }
        };
        let max_loss = games
            .iter()
            .map(|t| t.recent_loss_pct())
            .fold(0.0_f64, f64::max);
        let max_jitter = games.iter().map(|t| t.jitter_ms).fold(0.0_f64, f64::max);

        let mut score = 100.0_f64;
        if avg_ping > 25.0 {
            score -= ((avg_ping - 25.0) * 0.32).min(42.0);
        }
        score -= (max_loss * 10.0).min(55.0);
        if max_jitter > 3.0 {
            score -= ((max_jitter - 3.0) * 1.4).min(25.0);
        }
        Some(score.round().clamp(5.0, 100.0) as u32)
    }

    fn elapsed_secs(&self) -> f32 {
        self.started_at.elapsed().as_secs_f32()
    }
}

impl eframe::App for NetPulseGui {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();

        if self.last_ping_round.elapsed() >= Duration::from_millis(1200) {
            self.spawn_ping_round();
            self.last_ping_round = Instant::now();
        }
        if self.last_dns_check.elapsed() >= Duration::from_secs(12) {
            self.refresh_system_dns_latency();
            self.last_dns_check = Instant::now();
        }
        if let Some(ref t) = self.toast {
            if t.created_at.elapsed() > Duration::from_secs(6) {
                self.toast = None;
            }
        }

        let diag = InternetDiagnostic::evaluate(&self.targets);

        // Left Sidebar — Refined Studio Rail
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(244.0)
            .frame(
                Frame::new()
                    .fill(BG_SIDEBAR)
                    .inner_margin(Margin::symmetric(16, 20))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                self.render_sidebar(ui, &diag);
            });

        // Main Content Canvas with Smooth Ambient Glow & Micro-Dot Grid
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG_CANVAS)
                    .inner_margin(Margin::symmetric(26, 22)),
            )
            .show(ctx, |ui| {
                paint_canvas_atmosphere(ui.painter(), ui.max_rect());
                let viewport_w = (ui.available_width() - 12.0).max(640.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(viewport_w);
                        match self.page {
                            Page::Overview => self.render_overview(ui, &diag),
                            Page::Burst => self.render_burst_page(ui),
                            Page::Route => self.render_route_page(ui),
                            Page::Speed => self.render_speed_page(ui),
                            Page::History => self.render_history_page(ui),
                            Page::Gamer => self.render_gamer_page(ui),
                            Page::Compare => self.render_compare_page(ui),
                            Page::Dns => self.render_dns_page(ui),
                        }
                    });
            });

        if let Some(ref toast) = self.toast {
            render_toast(ctx, toast);
        }

        if self.show_add_modal {
            self.render_add_target_modal(ctx);
        }

        ctx.request_repaint_after(Duration::from_millis(90));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.recorder.flush();
    }
}

impl NetPulseGui {
    fn render_sidebar(&mut self, ui: &mut Ui, diag: &InternetDiagnostic) {
        let time = self.elapsed_secs();

        // Brand Logo + Wordmark + PRO Pill
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
            paint_brand_icon(ui.painter(), rect);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("NetPulse")
                            .font(font_semi(18.5))
                            .color(TEXT_PRIMARY),
                    );
                    badge(ui, "PRO", ACCENT_CYAN, ACCENT_CYAN_DIM);
                });
                ui.label(
                    RichText::new("Gaming Telemetry & DNS")
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
            });
        });

        ui.add_space(18.0);

        // Animated Sonar Status Pill
        let (dot_color, pill_bg, status_label) = match diag.status {
            InternetStatus::Checking => (TEXT_MUTED, BG_CARD_SOLID, "Verificando rede..."),
            InternetStatus::OnlineExcellent => (EMERALD, EMERALD_BG, "Conexão Excelente"),
            InternetStatus::OnlineGood => (EMERALD, EMERALD_BG, "Conexão Estável"),
            InternetStatus::Unstable => (AMBER, AMBER_BG, "Conexão Instável"),
            InternetStatus::Offline => (ROSE, ROSE_BG, "Sem Conexão"),
        };

        let active_col = if self.paused { AMBER } else { dot_color };
        let active_bg = if self.paused { AMBER_BG } else { pill_bg };

        Frame::new()
            .fill(active_bg)
            .corner_radius(CornerRadius::same(11))
            .stroke(Stroke::new(1.0_f32, active_col.linear_multiply(0.5)))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    let c = dot_rect.center();
                    if !self.paused {
                        let ring_phase = (time * 0.85) % 1.0;
                        let ring_r = 3.5 + ring_phase * 5.5;
                        let ring_alpha = ((1.0 - ring_phase) * 140.0) as u8;
                        ui.painter().circle_stroke(
                            c,
                            ring_r,
                            Stroke::new(
                                1.3_f32,
                                Color32::from_rgba_unmultiplied(
                                    active_col.r(),
                                    active_col.g(),
                                    active_col.b(),
                                    ring_alpha,
                                ),
                            ),
                        );
                    }
                    ui.painter().circle_filled(c, 3.8, active_col);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(if self.paused {
                            "Monitor Pausado"
                        } else {
                            status_label
                        })
                        .font(font_semi(12.5))
                        .color(active_col),
                    );
                });
            });

        ui.add_space(22.0);
        ui.label(
            RichText::new("NAVEGAÇÃO")
                .font(font_semi(10.0))
                .color(TEXT_MUTED),
        );
        ui.add_space(8.0);

        let nav_h = (ui.available_height() - 150.0).max(160.0);
        egui::ScrollArea::vertical()
            .id_salt("sidebar_nav_scroll")
            .max_height(nav_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.nav_button(ui, Page::Overview, "Visão Geral", "Ping ao vivo & jogos");
                ui.add_space(4.0);
                self.nav_button(ui, Page::Burst, "Teste de Perda", "Rajada de pacotes");
                ui.add_space(4.0);
                self.nav_button(ui, Page::Route, "Diagnóstico de Rota", "Traceroute & WARP");
                ui.add_space(4.0);
                self.nav_button(ui, Page::Speed, "Speedtest & Bloat", "Velocidade & carga");
                ui.add_space(4.0);
                self.nav_button(ui, Page::History, "Histórico", "Ping por horário");
                ui.add_space(4.0);
                self.nav_button(ui, Page::Gamer, "Modo Gamer & Banda", "Otimizar & fechar apps");
                ui.add_space(4.0);
                self.nav_button(ui, Page::Compare, "Comparar ISPs", "Cartões com amigos");
                ui.add_space(4.0);
                self.nav_button(ui, Page::Dns, "DNS & Benchmark", "Trocar & otimizar DNS");
            });

        // Bottom footer pinned cleanly to bottom of sidebar
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.horizontal(|ui| {
                let btn_w = (ui.available_width() - 8.0) / 2.0;
                let pause_label = if self.paused { "Retomar" } else { "Pausar" };
                if icon_control_button(ui, btn_w, pause_label, !self.paused, true).clicked() {
                    self.paused = !self.paused;
                }
                if icon_control_button(ui, btn_w, "Zerar", false, false).clicked() {
                    for t in &mut self.targets {
                        t.reset();
                    }
                    self.notify(ToastKind::Info, "Estatísticas zeradas.");
                }
            });

            ui.add_space(10.0);

            let dns_summary = self.current_dns_summary();
            let iface_name = self
                .current_interface()
                .map(|i| i.name.clone())
                .unwrap_or_else(|| "Rede".to_string());
            let dns_ms_val = self.system_dns_ms;
            let dns_ms_txt = dns_ms_val
                .map(|v| format!("{v:.0} ms"))
                .unwrap_or_else(|| "...".to_string());
            let dns_ms_col = dns_ms_val.map(ping_color).unwrap_or(ACCENT_CYAN);

            let card_w = ui.available_width();
            let dns_card_resp = ui
                .allocate_ui_with_layout(
                    Vec2::new(card_w, 86.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        obsidian_card(ui, 12, false, None, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("DNS ATIVO")
                                        .font(font_semi(9.5))
                                        .color(TEXT_MUTED),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(dns_ms_txt)
                                            .font(font_mono_bold(11.0))
                                            .color(dns_ms_col),
                                    );
                                });
                            });
                            ui.add_space(5.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(dns_summary)
                                        .font(font_mono_bold(12.0))
                                        .color(TEXT_PRIMARY),
                                )
                                .wrap_mode(TextWrapMode::Truncate),
                            );
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("Placa: {iface_name}"))
                                        .size(10.5)
                                        .color(TEXT_MUTED),
                                )
                                .wrap_mode(TextWrapMode::Truncate),
                            );
                        })
                    },
                )
                .response
                .interact(Sense::click());

            if dns_card_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if dns_card_resp.clicked() {
                self.page = Page::Dns;
            }
        });
    }

    fn nav_button(&mut self, ui: &mut Ui, target_page: Page, title: &str, sub: &str) {
        let active = self.page == target_page;
        let card_rect_id = ui.next_auto_id();
        let hovered_prev = ui
            .ctx()
            .memory(|m| m.data.get_temp::<bool>(card_rect_id).unwrap_or(false));

        let fill = if active {
            BG_CARD_ALT
        } else if hovered_prev {
            Color32::from_rgb(16, 23, 39)
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if active {
            Stroke::new(1.0_f32, ACCENT_CYAN.linear_multiply(0.45))
        } else if hovered_prev {
            Stroke::new(1.0_f32, BORDER_SUBTLE)
        } else {
            Stroke::NONE
        };

        let inner = Frame::new()
            .fill(fill)
            .corner_radius(CornerRadius::same(11))
            .stroke(stroke)
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    paint_nav_icon(
                        ui.painter(),
                        icon_rect,
                        target_page,
                        if active { ACCENT_CYAN } else { TEXT_MUTED },
                    );
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(title)
                                .font(font_semi(13.0))
                                .color(if active { TEXT_PRIMARY } else { TEXT_SECONDARY }),
                        );
                        ui.label(RichText::new(sub).size(10.5).color(TEXT_MUTED));
                    });
                });
            });

        if active {
            let r = inner.response.rect;
            let bar = Rect::from_min_max(
                Pos2::new(r.left() + 1.5, r.top() + 10.0),
                Pos2::new(r.left() + 4.5, r.bottom() - 10.0),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::same(2), ACCENT_CYAN);
        }

        let resp = inner.response.interact(Sense::click());
        ui.ctx().memory_mut(|m| {
            m.data.insert_temp(card_rect_id, resp.hovered());
        });

        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            self.page = target_page;
        }
    }

    // ========================================================================
    // PAGE 1: OVERVIEW (LIVE TELEMETRY DASHBOARD)
    // ========================================================================
    fn render_overview(&mut self, ui: &mut Ui, diag: &InternetDiagnostic) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Monitor de Rede em Tempo Real")
                        .font(font_semi(23.0))
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(&diag.summary)
                        .size(13.0)
                        .color(TEXT_SECONDARY),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "+ Adicionar IP").clicked() {
                    self.show_add_modal = true;
                }
                ui.add_space(8.0);
                if subtle_button(ui, "Teste de Perda").clicked() {
                    self.burst_target_idx = self.selected_target_idx;
                    self.page = Page::Burst;
                }
            });
        });

        ui.add_space(18.0);

        // Top 4 Hero Cards — Exact matching height (114px), real game logos, zero gray bars!
        ui.columns(4, |cols| {
            self.render_game_hero_card(
                &mut cols[0],
                "gamersclub",
                "Gamers Club",
                "São Paulo",
                GAME_GC,
                "gamersclub",
            );
            self.render_game_hero_card(
                &mut cols[1],
                "cs2_gru_1",
                "Counter-Strike 2",
                "Valve SDR SP",
                GAME_CS2,
                "cs2",
            );
            self.render_game_hero_card(
                &mut cols[2],
                "valorant_sp",
                "Valorant BR",
                "São Paulo",
                GAME_VAL,
                "valorant",
            );
            self.render_score_hero_card(&mut cols[3], diag);
        });

        ui.add_space(18.0);

        // Pro Smooth Spline Telemetry Chart Card (includes Google DNS 8.8.8.8 quick pill!)
        self.render_latency_chart_card(ui);

        ui.add_space(18.0);

        // Complete Server Table Card (with real icons for every game & platform!)
        self.render_server_table_card(ui);
    }

    fn render_game_hero_card(
        &mut self,
        ui: &mut Ui,
        target_id: &str,
        title: &str,
        region: &str,
        brand_accent: Color32,
        icon_key: &str,
    ) {
        let found = self
            .targets
            .iter()
            .enumerate()
            .find(|(_, t)| t.config.id == target_id)
            .map(|(i, t)| (i, t.clone()));

        let Some((idx, stats)) = found else {
            return;
        };
        let is_selected = self.selected_target_idx == idx;
        let ping_val = stats.last_ms.or_else(|| stats.avg_ms());
        let num_color = match ping_val {
            Some(ms) if stats.loss_pct() < 2.0 => ping_color(ms),
            Some(_) => ROSE,
            None if stats.sent > 0 => ROSE,
            None => TEXT_MUTED,
        };

        let accent_opt = if is_selected { Some(brand_accent) } else { None };
        let resp = obsidian_card(ui, 15, is_selected, accent_opt, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(106.0);
            ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                // Row 1: Real Game Logo + Title + Loss pill
                ui.horizontal(|ui| {
                    self.icons.draw(ui, icon_key, 22.0);
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(title)
                                .font(font_semi(13.0))
                                .color(TEXT_PRIMARY),
                        )
                        .wrap_mode(TextWrapMode::Truncate),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let loss = stats.loss_pct();
                        let (l_col, l_bg) = if loss == 0.0 {
                            (EMERALD, EMERALD_BG)
                        } else if loss < 3.0 {
                            (AMBER, AMBER_BG)
                        } else {
                            (ROSE, ROSE_BG)
                        };
                        badge(ui, &format!("{loss:.1}%"), l_col, l_bg);
                    });
                });

                ui.add_space(12.0);

                // Row 2: Big Tabular Ping + Inline Live Smooth Spark Curve
                ui.horizontal(|ui| {
                    let main_txt = match ping_val {
                        Some(ms) => format!("{ms:.0}"),
                        None if stats.sent == 0 => "--".to_string(),
                        None => "OFF".to_string(),
                    };
                    ui.label(
                        RichText::new(main_txt)
                            .font(font_mono_bold(30.0))
                            .color(num_color),
                    );
                    if ping_val.is_some() {
                        ui.label(RichText::new("ms").size(12.5).color(TEXT_MUTED));
                    }

                    let rem_w = ui.available_width();
                    if rem_w > 34.0 {
                        let (srect, _) =
                            ui.allocate_exact_size(Vec2::new(rem_w, 30.0), Sense::hover());
                        paint_hero_mini_curve(ui.painter(), srect, &stats, brand_accent);
                    }
                });

                ui.add_space(10.0);

                // Row 3: Region + Jitter
                ui.horizontal(|ui| {
                    ui.label(RichText::new(region).size(11.0).color(TEXT_MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("Jitter {:.1}ms", stats.jitter_ms))
                                .font(FontId::monospace(10.5))
                                .color(TEXT_SECONDARY),
                        );
                    });
                });
            });
        })
        .interact(Sense::click());

        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            self.selected_target_idx = idx;
        }
    }

    fn render_score_hero_card(&self, ui: &mut Ui, diag: &InternetDiagnostic) {
        let score_opt = self.connection_score(diag);
        let score = score_opt.unwrap_or(0);
        let (ring_col, badge_bg, status_word) = match score_opt {
            None => (TEXT_MUTED, BG_CARD_ALT, "Init"),
            Some(s) if s >= 85 => (EMERALD, EMERALD_BG, "Ótimo"),
            Some(s) if s >= 65 => (AMBER, AMBER_BG, "Estável"),
            Some(_) => (ROSE, ROSE_BG, "Alerta"),
        };

        let gw_text = self
            .targets
            .iter()
            .find(|t| t.config.category == TargetCategory::Local)
            .map(|gw| match gw.avg_ms() {
                Some(ms) => format!("Gateway {:.1}ms", ms),
                None => "Gateway ...".to_string(),
            })
            .unwrap_or_else(|| "Gateway N/D".to_string());

        obsidian_card(ui, 15, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(106.0);
            ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                // Row 1: Title + Status Pill (matches height of Row 1 in game cards!)
                ui.horizontal(|ui| {
                    ui.set_min_height(22.0);
                    ui.label(
                        RichText::new("Score da Rede")
                            .font(font_semi(13.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        badge(ui, status_word, ring_col, badge_bg);
                    });
                });

                ui.add_space(6.0);

                // Row 2: Score Ring + Competitive Verdict
                ui.horizontal(|ui| {
                    let (ring_rect, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
                    paint_score_ring(ui.painter(), ring_rect, score_opt, ring_col);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        let sub = match score_opt {
                            None => "Analisando...",
                            Some(s) if s >= 85 => "Pronto p/ ranked",
                            Some(s) if s >= 65 => "Jogável",
                            Some(_) => "Rota instável",
                        };
                        ui.label(RichText::new(sub).font(font_semi(12.5)).color(TEXT_PRIMARY));
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!("Nota {score}/100"))
                                .size(11.0)
                                .color(TEXT_SECONDARY),
                        );
                    });
                });

                ui.add_space(4.0);

                // Row 3: Gateway aligned to bottom line just like Region/Jitter in game cards
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(gw_text)
                            .font(FontId::monospace(10.5))
                            .color(ACCENT_CYAN),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("LAN / Rota").size(10.5).color(TEXT_MUTED));
                    });
                });
            });
        });
    }

    fn render_latency_chart_card(&mut self, ui: &mut Ui) {
        let Some(selected) = self.targets.get(self.selected_target_idx).cloned() else {
            return;
        };

        // Quick-switch pills now include Google DNS (8.8.8.8) alongside Cloudflare, GC, CS2, Valorant, Roteador!
        let quick_ids: &[(&str, &str)] = &[
            ("gamersclub", "GC"),
            ("cs2_gru_1", "CS2"),
            ("valorant_sp", "Valorant"),
            ("cloudflare", "1.1.1.1"),
            ("google", "Google DNS"),
            ("local_gateway", "Roteador"),
        ];
        let mut switch_to: Option<usize> = None;
        let time = self.elapsed_secs();

        obsidian_card(ui, 18, false, None, |ui| {
            ui.set_width(ui.available_width());

            // Title + Real Icon + Protocol Badge + Quick-Switch Pills
            ui.horizontal(|ui| {
                if let Some(key) = IconBank::key_for_target(&selected.config.id) {
                    self.icons.draw(ui, key, 22.0);
                    ui.add_space(2.0);
                }
                ui.label(
                    RichText::new(format!("Latência — {}", selected.config.name))
                        .font(font_semi(16.0))
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(4.0);
                badge(
                    ui,
                    &selected.last_used_protocol,
                    ACCENT_CYAN,
                    ACCENT_CYAN_DIM,
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for (tid, short_label) in quick_ids.iter().rev() {
                        if let Some((idx, _)) = self
                            .targets
                            .iter()
                            .enumerate()
                            .find(|(_, t)| t.config.id == *tid)
                        {
                            let active = idx == self.selected_target_idx;
                            let pill = ui.add(
                                egui::Button::new(
                                    RichText::new(*short_label)
                                        .font(font_semi(11.0))
                                        .color(if active { BG_CANVAS } else { TEXT_SECONDARY }),
                                )
                                .fill(if active { ACCENT_CYAN } else { BG_INPUT })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if active { ACCENT_CYAN } else { BORDER_SUBTLE },
                                ))
                                .corner_radius(CornerRadius::same(7))
                                .min_size(Vec2::new(40.0, 24.0)),
                            );
                            if pill.clicked() {
                                switch_to = Some(idx);
                            }
                        }
                    }
                });
            });

            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "{} • {}",
                    selected.config.host, selected.config.note
                ))
                .size(11.5)
                .color(TEXT_MUTED),
            );

            ui.add_space(12.0);

            let fmt = |v: Option<f64>| {
                v.map(|x| format!("{x:.1} ms"))
                    .unwrap_or_else(|| "-".to_string())
            };
            ui.columns(5, |cols| {
                stat_chip(
                    &mut cols[0],
                    "MÍNIMO",
                    &fmt(selected.min_ms),
                    TEXT_PRIMARY,
                    ACCENT_CYAN,
                );
                stat_chip(
                    &mut cols[1],
                    "MÉDIA",
                    &fmt(selected.avg_ms()),
                    selected.avg_ms().map(ping_color).unwrap_or(TEXT_PRIMARY),
                    selected.avg_ms().map(ping_color).unwrap_or(ACCENT_CYAN),
                );
                stat_chip(
                    &mut cols[2],
                    "MÁXIMO",
                    &fmt(selected.max_ms),
                    TEXT_SECONDARY,
                    INDIGO,
                );
                stat_chip(
                    &mut cols[3],
                    "JITTER",
                    &format!("{:.1} ms", selected.jitter_ms),
                    if selected.jitter_ms >= 15.0 {
                        AMBER
                    } else {
                        TEXT_PRIMARY
                    },
                    if selected.jitter_ms >= 15.0 {
                        AMBER
                    } else {
                        EMERALD
                    },
                );
                stat_chip(
                    &mut cols[4],
                    "PERDA",
                    &format!("{:.1}%", selected.loss_pct()),
                    if selected.loss_pct() > 0.0 {
                        ROSE
                    } else {
                        EMERALD
                    },
                    if selected.loss_pct() > 0.0 {
                        ROSE
                    } else {
                        EMERALD
                    },
                );
            });

            ui.add_space(12.0);

            let chart_height = 186.0;
            let (rect, resp) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), chart_height),
                Sense::hover(),
            );
            paint_latency_chart(ui, rect, &resp, &selected, time);
        });

        if let Some(idx) = switch_to {
            self.selected_target_idx = idx;
        }
    }

    fn render_server_table_card(&mut self, ui: &mut Ui) {
        let mut remove_idx: Option<usize> = None;

        obsidian_card(ui, 18, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Servidores Monitorados")
                        .font(font_semi(15.5))
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Clique em qualquer linha para inspecionar no gráfico")
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
            });

            ui.add_space(12.0);

            let inner_w = (ui.available_width() - 16.0).max(600.0);
            let spacing = 6.0_f32;
            let usable = inner_w - spacing * 7.0;
            let w_name = (usable * 0.22).max(135.0);
            let w_host = (usable * 0.24).max(145.0);
            let w_last = (usable * 0.09).max(62.0);
            let w_avg = (usable * 0.09).max(62.0);
            let w_jit = (usable * 0.08).max(58.0);
            let w_loss = (usable * 0.07).max(50.0);
            let w_spark = (usable * 0.11).max(76.0);
            let w_status =
                (usable - w_name - w_host - w_last - w_avg - w_jit - w_loss - w_spark).max(76.0);

            Frame::new()
                .inner_margin(Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = spacing;
                        col_header(ui, "SERVIDOR", w_name);
                        col_header(ui, "ENDEREÇO", w_host);
                        col_header(ui, "ATUAL", w_last);
                        col_header(ui, "MÉDIA", w_avg);
                        col_header(ui, "JITTER", w_jit);
                        col_header(ui, "PERDA", w_loss);
                        col_header(ui, "PULSO", w_spark);
                        col_header(ui, "STATUS", w_status);
                    });
                });

            ui.add_space(4.0);
            let line_y = ui.cursor().top();
            ui.painter().hline(
                ui.min_rect().x_range(),
                line_y,
                Stroke::new(1.0_f32, BORDER_SUBTLE),
            );
            ui.add_space(6.0);

            for idx in 0..self.targets.len() {
                let t = self.targets[idx].clone();
                let selected = idx == self.selected_target_idx;
                let row_bg = if selected {
                    BG_CARD_ALT
                } else if idx % 2 == 1 {
                    BG_ROW_ALT
                } else {
                    Color32::TRANSPARENT
                };

                let row_resp = Frame::new()
                    .fill(row_bg)
                    .corner_radius(CornerRadius::same(9))
                    .stroke(if selected {
                        Stroke::new(1.0_f32, ACCENT_CYAN.linear_multiply(0.55))
                    } else {
                        Stroke::NONE
                    })
                    .inner_margin(Margin::symmetric(8, 7))
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = spacing;

                            // Col 1: Real Official Icon (or crisp vector icon for Router/Custom) + Name
                            fixed_slot(ui, w_name, 22.0, |ui| {
                                let drawn = IconBank::key_for_target(&t.config.id)
                                    .map(|k| self.icons.draw(ui, k, 16.0))
                                    .unwrap_or(false);
                                if !drawn {
                                    let (irect, _) =
                                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                    if t.config.category == TargetCategory::Local {
                                        paint_router_icon(ui.painter(), irect, EMERALD);
                                    } else {
                                        paint_nav_icon(ui.painter(), irect, Page::Dns, AMBER);
                                    }
                                }
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&t.config.name)
                                            .font(font_semi(12.5))
                                            .color(TEXT_PRIMARY),
                                    )
                                    .wrap_mode(TextWrapMode::Truncate),
                                );
                            });

                            // Col 2: Host
                            fixed_slot(ui, w_host, 22.0, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&t.config.host)
                                            .size(11.5)
                                            .monospace()
                                            .color(TEXT_SECONDARY),
                                    )
                                    .wrap_mode(TextWrapMode::Truncate),
                                );
                            });

                            // Col 3: Last Ping
                            let (last_txt, last_col) = match t.last_ms {
                                Some(ms) => (format!("{ms:.1} ms"), ping_color(ms)),
                                None if t.sent == 0 => ("...".to_string(), TEXT_MUTED),
                                None => ("TIMEOUT".to_string(), ROSE),
                            };
                            fixed_mono_cell(ui, w_last, &last_txt, last_col, true);

                            // Col 4: Avg
                            let avg_txt = t
                                .avg_ms()
                                .map(|v| format!("{v:.1} ms"))
                                .unwrap_or_else(|| "-".to_string());
                            fixed_mono_cell(ui, w_avg, &avg_txt, TEXT_SECONDARY, false);

                            // Col 5: Jitter
                            let jit_txt = if t.received >= 2 {
                                format!("{:.1} ms", t.jitter_ms)
                            } else {
                                "-".to_string()
                            };
                            fixed_mono_cell(ui, w_jit, &jit_txt, TEXT_SECONDARY, false);

                            // Col 6: Loss%
                            let loss = t.loss_pct();
                            let loss_col = if loss == 0.0 {
                                EMERALD
                            } else if loss < 3.0 {
                                AMBER
                            } else {
                                ROSE
                            };
                            fixed_mono_cell(
                                ui,
                                w_loss,
                                &format!("{loss:.1}%"),
                                loss_col,
                                loss > 0.0,
                            );

                            // Col 7: Mini sparkline
                            fixed_slot(ui, w_spark, 22.0, |ui| {
                                let (srect, _) = ui.allocate_exact_size(
                                    Vec2::new((w_spark - 6.0).max(40.0), 18.0),
                                    Sense::hover(),
                                );
                                paint_mini_sparkline(ui.painter(), srect, &t);
                            });

                            // Col 8: Status badge + optional remove button
                            fixed_slot(ui, w_status, 22.0, |ui| {
                                let q = t.quality();
                                let (qc, qbg) = quality_colors(q);
                                badge(ui, q.label(), qc, qbg);

                                if t.config.category == TargetCategory::Custom {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .small_button(RichText::new("x").strong().color(ROSE))
                                            .on_hover_text("Remover alvo personalizado")
                                            .clicked()
                                        {
                                            remove_idx = Some(idx);
                                        }
                                    });
                                }
                            });
                        });
                    })
                    .response
                    .interact(Sense::click());

                if row_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if row_resp.clicked() {
                    self.selected_target_idx = idx;
                }
                ui.add_space(2.0);
            }
        });

        if let Some(idx) = remove_idx {
            let removed = self.targets.remove(idx);
            if self.selected_target_idx >= self.targets.len() && !self.targets.is_empty() {
                self.selected_target_idx = self.targets.len() - 1;
            }
            if self.burst_target_idx >= self.targets.len() && !self.targets.is_empty() {
                self.burst_target_idx = self.targets.len() - 1;
            }
            self.notify(
                ToastKind::Info,
                format!("Servidor '{}' removido.", removed.config.name),
            );
        }
    }

    // ========================================================================
    // PAGE 2: BURST PACKET-LOSS STRESS TEST
    // ========================================================================
    fn render_burst_page(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Teste Intensivo de Perda de Pacotes")
                .font(font_semi(23.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "Dispara uma rajada rápida de pacotes para detectar micro-perdas, spikes de latência e jitter antes de entrar na partida.",
            )
            .size(13.0)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(18.0);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Servidor:").size(13.0).color(TEXT_SECONDARY));
                let current_name = self
                    .targets
                    .get(self.burst_target_idx)
                    .map(|t| format!("{} ({})", t.config.name, t.config.host))
                    .unwrap_or_else(|| "Selecione".to_string());

                egui::ComboBox::from_id_salt("burst_target_combo")
                    .width(280.0)
                    .selected_text(current_name)
                    .show_ui(ui, |ui| {
                        for (i, t) in self.targets.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.burst_target_idx,
                                i,
                                format!("{} — {}", t.config.name, t.config.host),
                            );
                        }
                    });

                ui.add_space(10.0);
                ui.label(RichText::new("Pacotes:").size(13.0).color(TEXT_SECONDARY));
                for count in [15usize, 25, 50] {
                    let active = self.burst_packet_count == count;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("{count}"))
                                    .font(font_mono_bold(12.0))
                                    .color(if active { BG_CANVAS } else { TEXT_PRIMARY }),
                            )
                            .fill(if active { ACCENT_CYAN } else { BG_INPUT })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if active { ACCENT_CYAN } else { BORDER_SUBTLE },
                            ))
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        self.burst_packet_count = count;
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let btn_text = if self.burst_running {
                        "Testando..."
                    } else {
                        "Iniciar Teste"
                    };
                    if ui
                        .add_enabled(
                            !self.burst_running,
                            egui::Button::new(
                                RichText::new(btn_text)
                                    .font(font_semi(13.0))
                                    .color(BG_CANVAS),
                            )
                            .fill(ACCENT_CYAN)
                            .min_size(Vec2::new(138.0, 34.0))
                            .corner_radius(CornerRadius::same(9)),
                        )
                        .clicked()
                    {
                        self.start_burst_test();
                    }
                });
            });
        });

        ui.add_space(16.0);

        if let Some(ref burst) = self.burst_result {
            let progress =
                (burst.completed as f32 / burst.total_packets.max(1) as f32).clamp(0.0, 1.0);
            let bar_col = if burst.loss_pct() > 0.0 {
                ROSE
            } else if burst.finished {
                EMERALD
            } else {
                ACCENT_CYAN
            };

            obsidian_card(ui, 14, false, None, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} ({})", burst.target_name, burst.target_host))
                            .font(font_semi(13.5))
                            .color(TEXT_PRIMARY),
                    );
                    badge(ui, &burst.protocol_used, ACCENT_CYAN, ACCENT_CYAN_DIM);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}/{} pacotes",
                                burst.completed, burst.total_packets
                            ))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                        );
                    });
                });
                ui.add_space(8.0);
                ui.add(
                    egui::ProgressBar::new(progress)
                        .fill(bar_col)
                        .desired_height(8.0)
                        .corner_radius(CornerRadius::same(4)),
                );
            });

            ui.add_space(14.0);

            let loss = burst.loss_pct();
            let avg = burst
                .avg_ms()
                .map(|v| format!("{v:.1} ms"))
                .unwrap_or_else(|| "--".to_string());
            let jitter = burst.jitter_ms();
            let spikes = burst.spikes_count();
            let stability = ((100.0 - loss * 8.0 - jitter * 1.2 - spikes as f64 * 4.0)
                .clamp(0.0, 100.0)
                .round()) as u32;

            ui.columns(4, |cols| {
                kpi_box(
                    &mut cols[0],
                    "Perda de Pacotes",
                    &format!("{loss:.1}%"),
                    &format!("{} perdidos de {}", burst.lost(), burst.completed),
                    if loss == 0.0 { EMERALD } else { ROSE },
                );
                kpi_box(
                    &mut cols[1],
                    "Ping Médio",
                    &avg,
                    &format!(
                        "Mín {} • Máx {}",
                        burst
                            .min_ms()
                            .map(|v| format!("{v:.0}ms"))
                            .unwrap_or_else(|| "-".into()),
                        burst
                            .max_ms()
                            .map(|v| format!("{v:.0}ms"))
                            .unwrap_or_else(|| "-".into()),
                    ),
                    burst.avg_ms().map(ping_color).unwrap_or(TEXT_MUTED),
                );
                kpi_box(
                    &mut cols[2],
                    "Jitter",
                    &format!("{jitter:.1} ms"),
                    "Oscilação entre pacotes",
                    if jitter < 8.0 {
                        EMERALD
                    } else if jitter < 18.0 {
                        AMBER
                    } else {
                        ROSE
                    },
                );
                kpi_box(
                    &mut cols[3],
                    "Estabilidade",
                    &format!("{stability}/100"),
                    &format!("{spikes} spike(s) detectado(s)"),
                    if stability >= 85 {
                        EMERALD
                    } else if stability >= 60 {
                        AMBER
                    } else {
                        ROSE
                    },
                );
            });

            ui.add_space(14.0);

            obsidian_card(ui, 18, false, None, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Linha do Tempo Pacote a Pacote")
                            .font(font_semi(15.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        badge(ui, "Perda", ROSE, ROSE_BG);
                        badge(ui, "Spike", AMBER, AMBER_BG);
                        badge(ui, "OK", EMERALD, EMERALD_BG);
                    });
                });
                ui.add_space(12.0);
                let (rect, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 180.0),
                    Sense::hover(),
                );
                paint_burst_bars(ui, rect, &resp, burst);
            });

            ui.add_space(14.0);

            let (v_col, v_bg, v_title, v_desc) = if !burst.finished {
                (
                    ACCENT_CYAN,
                    ACCENT_CYAN_DIM,
                    "Teste em andamento...",
                    "Aguarde o envio de todos os pacotes para o veredito competitivo.",
                )
            } else if loss >= 5.0 {
                (
                    ROSE,
                    ROSE_BG,
                    "Perda severa detectada — impróprio para competitivo",
                    "Você sofrerá rollbacks e falha de registro. Teste o Roteador Local para saber se o problema está no Wi-Fi/cabo ou no provedor.",
                )
            } else if loss > 0.0 {
                (
                    AMBER,
                    AMBER_BG,
                    "Micro-perda de pacotes detectada",
                    "Mesmo 1%–4% de perda causa engasgos no CS2, Gamers Club e Valorant. Prefira cabo Ethernet e teste outro DNS.",
                )
            } else if jitter >= 15.0 || spikes >= 3 {
                (
                    AMBER,
                    AMBER_BG,
                    "0% perda, mas com oscilações (Jitter/Spikes)",
                    "Feche downloads, uploads ou streams em segundo plano e reinicie o roteador antes da partida.",
                )
            } else {
                (
                    EMERALD,
                    EMERALD_BG,
                    "Conexão excelente para partidas competitivas!",
                    "0% de perda de pacotes e latência super consistente — pronto para puxar fila.",
                )
            };

            Frame::new()
                .fill(v_bg)
                .corner_radius(CornerRadius::same(12))
                .stroke(Stroke::new(1.0_f32, v_col.linear_multiply(0.55)))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(v_title).font(font_semi(14.0)).color(v_col));
                    ui.add_space(3.0);
                    ui.label(RichText::new(v_desc).size(12.5).color(TEXT_PRIMARY));
                });
        } else {
            obsidian_card(ui, 36, false, None, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    let (irec, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                    paint_nav_icon(ui.painter(), irec, Page::Burst, ACCENT_CYAN);
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Pronto para testar sua estabilidade")
                            .font(font_semi(16.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Escolha Gamers Club, CS2, Valorant, Google DNS ou seu Roteador acima e clique em Iniciar Teste.",
                        )
                        .size(13.0)
                        .color(TEXT_SECONDARY),
                    );
                });
            });
        }
    }

    // ========================================================================
    // PAGE 3: DNS MANAGER & BENCHMARK (WITH REAL PLATFORM LOGOS + INDIVIDUAL TEST)
    // ========================================================================
    fn render_route_page(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Diagnóstico de Rota")
                .font(font_semi(23.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "Veja por quais saltos seu pacote passa até o servidor e descubra se o ping alto vem do Wi-Fi, da operadora ou da distância.",
            )
            .size(13.0)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(18.0);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Destino:").size(13.0).color(TEXT_SECONDARY));
                let current = self
                    .targets
                    .get(self.route_target_idx)
                    .map(|t| format!("{} ({})", t.config.name, t.config.host))
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("route_target_combo")
                    .width(300.0)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for (i, t) in self.targets.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.route_target_idx,
                                i,
                                format!("{} — {}", t.config.name, t.config.host),
                            );
                        }
                    });
                ui.add_space(8.0);
                let label = if self.route_running { "Rastreando..." } else { "Rastrear rota" };
                if primary_button(ui, label).clicked() {
                    self.start_route_trace();
                }
            });
        });
        ui.add_space(14.0);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                fixed_mono_cell(ui, 40.0, "#", TEXT_MUTED, true);
                fixed_mono_cell(ui, 170.0, "IP", TEXT_MUTED, true);
                fixed_mono_cell(ui, 90.0, "Latência", TEXT_MUTED, true);
            });
            ui.add_space(4.0);
            if self.route_hops.is_empty() {
                ui.label(
                    RichText::new("Nenhum rastreio ainda. Clique em \"Rastrear rota\".")
                        .size(12.5)
                        .color(TEXT_MUTED),
                );
            }
            for h in &self.route_hops {
                ui.horizontal(|ui| {
                    fixed_mono_cell(ui, 40.0, &h.n.to_string(), TEXT_SECONDARY, false);
                    fixed_mono_cell(ui, 170.0, h.ip.as_deref().unwrap_or("*"), TEXT_PRIMARY, false);
                    match h.rtt_ms {
                        Some(ms) => fixed_mono_cell(ui, 90.0, &format!("{ms:.0} ms"), ping_color(ms), true),
                        None => fixed_mono_cell(ui, 90.0, "sem resposta", TEXT_MUTED, false),
                    }
                });
            }
            if !self.route_running && !self.route_hops.is_empty() {
                ui.add_space(10.0);
                for line in route::analyze(&self.route_hops) {
                    ui.label(RichText::new(format!("• {line}")).size(12.5).color(TEXT_SECONDARY));
                }
            }
        });
        ui.add_space(14.0);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Comparar com Cloudflare WARP")
                    .font(font_semi(16.0))
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Mede o ping do destino selecionado sem e com WARP e mostra se a rota da Cloudflare é melhor que a da sua operadora. O estado original do WARP é restaurado ao final.",
                )
                .size(12.5)
                .color(TEXT_SECONDARY),
            );
            ui.add_space(10.0);
            if self.warp_installed {
                let label = if self.warp_running { "Comparando..." } else { "Comparar ping com/sem WARP" };
                if primary_button(ui, label).clicked() {
                    self.start_warp_compare();
                }
            } else {
                ui.label(
                    RichText::new("WARP não encontrado. Instale grátis em one.one.one.one e reabra o NetPulse.")
                        .size(12.5)
                        .color(AMBER),
                );
            }
            if let Some(c) = &self.warp_result {
                ui.add_space(10.0);
                let fmt = |v: Option<f64>, loss: f64| match v {
                    Some(ms) => format!("{ms:.0} ms (perda {loss:.0}%)"),
                    None => "sem resposta".to_string(),
                };
                ui.label(RichText::new(format!("Sem WARP: {}", fmt(c.without_ms, c.without_loss))).size(13.0).color(TEXT_PRIMARY));
                ui.label(RichText::new(format!("Com WARP: {}", fmt(c.with_ms, c.with_loss))).size(13.0).color(TEXT_PRIMARY));
                ui.add_space(4.0);
                ui.label(RichText::new(c.verdict()).size(13.0).color(ACCENT_CYAN));
            }
        });
    }

    fn render_speed_page(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Speedtest & Bufferbloat")
                .font(font_semi(23.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "Mede download, upload e o quanto seu ping dispara quando a rede está sob carga (bufferbloat) usando a Cloudflare.",
            )
            .size(13.0)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(18.0);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let label = match self.speed_phase {
                    Some(speed::Phase::Idle) => "Medindo ping ocioso...",
                    Some(speed::Phase::Download) => "Testando Download...",
                    Some(speed::Phase::Upload) => "Testando Upload...",
                    None => "Iniciar Speedtest & Bufferbloat",
                };
                if primary_button(ui, label).clicked() && !self.speed_running {
                    self.start_speedtest();
                }
                ui.add_space(12.0);
                ui.label(
                    RichText::new("Dura ~20 segundos. Evite rodar durante a partida.")
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
            });
        });
        ui.add_space(14.0);

        if let Some(r) = &self.speed_result {
            let grade = r.grade().unwrap_or("?");
            let bloat = r.bloat_ms();
            let grade_col = match grade {
                "A+" | "A" => EMERALD,
                "B" => AMBER,
                _ => ROSE,
            };
            ui.columns(4, |cols| {
                kpi_box(&mut cols[0], "DOWNLOAD", &format!("{:.1} Mbps", r.down_mbps), "Cloudflare 4 streams", ACCENT_CYAN);
                kpi_box(&mut cols[1], "UPLOAD", &format!("{:.1} Mbps", r.up_mbps), "Cloudflare 4 streams", ACCENT_CYAN);
                kpi_box(
                    &mut cols[2],
                    "PING OCIOSO",
                    &r.idle_ms.map(|v| format!("{v:.0} ms")).unwrap_or_else(|| "—".into()),
                    "1.1.1.1 sem carga",
                    r.idle_ms.map(ping_color).unwrap_or(TEXT_MUTED),
                );
                kpi_box(
                    &mut cols[3],
                    "BUFFERBLOAT",
                    grade,
                    &bloat.map(|b| format!("+{b:.0} ms sob carga")).unwrap_or_else(|| "—".into()),
                    grade_col,
                );
            });
            ui.add_space(14.0);

            obsidian_card(ui, 16, false, None, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Ping sob carga")
                        .font(font_semi(15.0))
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                let idle = r.idle_ms.unwrap_or(0.0);
                let fmt_loaded = |v: Option<f64>| match v {
                    Some(ms) => format!("{ms:.0} ms (+{:.0} ms)", (ms - idle).max(0.0)),
                    None => "sem resposta".to_string(),
                };
                ui.label(RichText::new(format!("• Ocioso: {idle:.0} ms")).size(13.0).color(TEXT_PRIMARY));
                ui.label(RichText::new(format!("• Durante Download: {}", fmt_loaded(r.down_loaded_ms))).size(13.0).color(TEXT_PRIMARY));
                ui.label(RichText::new(format!("• Durante Upload: {}", fmt_loaded(r.up_loaded_ms))).size(13.0).color(TEXT_PRIMARY));
                ui.add_space(8.0);
                ui.label(RichText::new(speed::grade_advice(grade)).size(13.0).color(grade_col));
            });
        }
    }

    fn render_history_page(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Histórico por Horário")
                .font(font_semi(23.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "Salva automaticamente um resumo por minuto enquanto o NetPulse está aberto, para provar horários de pico da operadora.",
            )
            .size(13.0)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(18.0);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Servidor:").size(13.0).color(TEXT_SECONDARY));
                let cur = self
                    .targets
                    .get(self.history_target_idx)
                    .map(|t| t.config.name.clone())
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("history_target_combo")
                    .width(220.0)
                    .selected_text(cur)
                    .show_ui(ui, |ui| {
                        for (i, t) in self.targets.iter().enumerate() {
                            ui.selectable_value(&mut self.history_target_idx, i, &t.config.name);
                        }
                    });

                ui.add_space(8.0);
                for (days, lbl) in [(1u64, "24h"), (7, "7 dias"), (30, "30 dias")] {
                    let active = self.history_days == days;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lbl)
                                    .font(font_semi(12.0))
                                    .color(if active { BG_CANVAS } else { TEXT_SECONDARY }),
                            )
                            .fill(if active { ACCENT_CYAN } else { BG_CARD_ALT })
                            .corner_radius(CornerRadius::same(7)),
                        )
                        .clicked()
                    {
                        self.history_days = days;
                        self.reload_history();
                    }
                }

                ui.add_space(8.0);
                if subtle_button(ui, "Atualizar").clicked() {
                    self.reload_history();
                }
                if subtle_button(ui, "Exportar CSV").clicked() {
                    self.reload_history();
                    let dest = history::data_dir()
                        .join(format!("netpulse_export_{}.csv", history::now_unix()));
                    match history::export_csv(&self.history_rows, &dest) {
                        Ok(()) => self.notify(ToastKind::Success, format!("CSV salvo em {}", dest.display())),
                        Err(e) => self.notify(ToastKind::Error, format!("Falha ao exportar: {e}")),
                    }
                }
                if subtle_button(ui, "Limpar").clicked() {
                    history::clear_history();
                    self.history_rows.clear();
                    self.notify(ToastKind::Info, "Histórico apagado.");
                }
            });
        });
        ui.add_space(14.0);

        let target_id = self
            .targets
            .get(self.history_target_idx)
            .map(|t| t.config.id.as_str())
            .unwrap_or("");
        let stats = history::hourly(&self.history_rows, target_id);
        let max_ms = stats
            .iter()
            .map(|s| s.avg_ms)
            .fold(10.0_f64, f64::max);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Ping médio por hora do dia (00h – 23h)")
                    .font(font_semi(15.0))
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(10.0);

            let desired = Vec2::new(ui.available_width().max(320.0), 170.0);
            let (rect, resp) = ui.allocate_exact_size(desired, Sense::hover());
            let painter = ui.painter();
            let chart = Rect::from_min_max(
                Pos2::new(rect.left() + 6.0, rect.top() + 8.0),
                Pos2::new(rect.right() - 6.0, rect.bottom() - 22.0),
            );
            let col_w = chart.width() / 24.0;
            let mut hovered: Option<(usize, history::HourStat)> = None;

            for (h, st) in stats.iter().enumerate() {
                let x0 = chart.left() + h as f32 * col_w + 2.0;
                let x1 = x0 + (col_w - 4.0).max(4.0);
                let bg_bar = Rect::from_min_max(Pos2::new(x0, chart.top()), Pos2::new(x1, chart.bottom()));
                painter.rect_filled(bg_bar, CornerRadius::same(3), BG_INPUT);

                if st.samples > 0 && st.avg_ms > 0.0 {
                    let frac = (st.avg_ms / max_ms).clamp(0.06, 1.0) as f32;
                    let top = chart.bottom() - chart.height() * frac;
                    let bar = Rect::from_min_max(Pos2::new(x0, top), Pos2::new(x1, chart.bottom()));
                    painter.rect_filled(bar, CornerRadius::same(3), ping_color(st.avg_ms));
                }

                if h % 3 == 0 {
                    painter.text(
                        Pos2::new((x0 + x1) * 0.5, chart.bottom() + 10.0),
                        egui::Align2::CENTER_CENTER,
                        format!("{h:02}h"),
                        FontId::proportional(10.0),
                        TEXT_MUTED,
                    );
                }

                if let Some(pos) = resp.hover_pos() {
                    if bg_bar.contains(pos) {
                        hovered = Some((h, *st));
                    }
                }
            }

            if let Some((h, st)) = hovered {
                egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), egui::Id::new("hist_tip"), |ui| {
                    if st.samples == 0 {
                        ui.label(format!("{h:02}h: sem dados"));
                    } else {
                        ui.label(format!(
                            "{h:02}h — média {:.0} ms | perda {:.1}% | {} amostras",
                            st.avg_ms, st.loss_pct, st.samples
                        ));
                    }
                });
            }

            ui.add_space(8.0);
            if let Some(msg) = history::insight(&stats) {
                ui.label(RichText::new(msg).size(13.0).color(ACCENT_CYAN));
            } else {
                ui.label(
                    RichText::new("Deixe o NetPulse aberto em horários diferentes para comparar picos de ping.")
                        .size(12.5)
                        .color(TEXT_MUTED),
                );
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Registros carregados: {} minuto(s) | Arquivo: {}",
                    self.history_rows.len(),
                    history::history_path().display()
                ))
                .size(11.0)
                .color(TEXT_MUTED),
            );
        });
    }

    fn render_gamer_page(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Modo Gamer & Uso de Banda")
                .font(font_semi(23.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "Ajustes locais para reduzir engasgos e fechar programas que roubam banda. Melhora estabilidade e jitter — não reduz o ping físico em ms.",
            )
            .size(13.0)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(18.0);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Modo Gamer (Windows)")
                        .font(font_semi(16.0))
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(8.0);
                if self.gamer_active {
                    badge(ui, "ATIVO", EMERALD, EMERALD_BG);
                } else {
                    badge(ui, "INATIVO", TEXT_MUTED, BG_CARD_ALT);
                }
            });
            ui.add_space(8.0);
            for (title, desc) in gamer::describe() {
                ui.label(
                    RichText::new(format!("• {title} — {desc}"))
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                );
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if !self.gamer_active {
                    let lbl = if self.gamer_busy { "Aplicando..." } else { "Ativar Modo Gamer (Admin)" };
                    if primary_button(ui, lbl).clicked() && !self.gamer_busy {
                        self.toggle_gamer_mode(true);
                    }
                } else {
                    let lbl = if self.gamer_busy { "Restaurando..." } else { "Restaurar Padrão (Admin)" };
                    if primary_button(ui, lbl).clicked() && !self.gamer_busy {
                        self.toggle_gamer_mode(false);
                    }
                }
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Salva backup automático antes de alterar o registro.")
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
            });
        });
        ui.add_space(14.0);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Quem está usando a rede")
                        .font(font_semi(16.0))
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let lbl = if self.bw_scanning { "Escaneando..." } else { "Escanear agora" };
                    if primary_button(ui, lbl).clicked() && !self.bw_scanning {
                        self.start_bandwidth_scan();
                    }
                });
            });
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                fixed_mono_cell(ui, 65.0, "PID", TEXT_MUTED, true);
                fixed_mono_cell(ui, 210.0, "Programa", TEXT_MUTED, true);
                fixed_mono_cell(ui, 55.0, "TCP", TEXT_MUTED, true);
                fixed_mono_cell(ui, 55.0, "UDP", TEXT_MUTED, true);
                fixed_mono_cell(ui, 90.0, "Status", TEXT_MUTED, true);
            });
            ui.add_space(4.0);

            if self.bw_procs.is_empty() {
                ui.label(
                    RichText::new("Clique em \"Escanear agora\" para listar os programas com conexões ativas.")
                        .size(12.5)
                        .color(TEXT_MUTED),
                );
            } else {
                let mut to_kill: Option<bandwidth::ProcNet> = None;
                for p in self.bw_procs.iter().take(25) {
                    ui.horizontal(|ui| {
                        fixed_mono_cell(ui, 65.0, &p.pid.to_string(), TEXT_MUTED, false);
                        fixed_mono_cell(ui, 210.0, &p.name, TEXT_PRIMARY, bandwidth::is_heavy_hint(&p.name));
                        fixed_mono_cell(ui, 55.0, &p.tcp.to_string(), TEXT_SECONDARY, false);
                        fixed_mono_cell(ui, 55.0, &p.udp.to_string(), TEXT_SECONDARY, false);
                        if bandwidth::is_protected(&p.name) {
                            fixed_mono_cell(ui, 90.0, "Protegido", TEXT_MUTED, false);
                        } else {
                            if bandwidth::is_heavy_hint(&p.name) {
                                badge(ui, "BANDA", AMBER, AMBER_BG);
                            }
                            if subtle_button(ui, "Encerrar").clicked() {
                                to_kill = Some(p.clone());
                            }
                        }
                    });
                }
                if let Some(p) = to_kill {
                    self.kill_process(p);
                }
            }
        });
    }

    fn render_compare_page(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Comparador de Operadoras")
                .font(font_semi(23.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "Exporte um cartão com seus resultados (sem incluir seu IP) e coloque os cartões JSON dos seus amigos na mesma pasta para comparar rotas.",
            )
            .size(13.0)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(18.0);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Seu apelido:").size(13.0).color(TEXT_SECONDARY));
                ui.add(
                    egui::TextEdit::singleline(&mut self.compare_owner)
                        .desired_width(140.0)
                        .hint_text("Ex.: Victor"),
                );
                ui.add_space(10.0);
                let isp_txt = if self.compare_city.is_empty() {
                    format!("Operadora: {}", self.compare_isp)
                } else {
                    format!("Operadora: {} ({})", self.compare_isp, self.compare_city)
                };
                ui.label(RichText::new(isp_txt).size(12.5).color(ACCENT_CYAN));
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Salvar meu cartão").clicked() {
                    self.save_compare_card();
                }
                if subtle_button(ui, "Recarregar pasta").clicked() {
                    self.compare_cards = compare::load_cards();
                    self.notify(
                        ToastKind::Info,
                        format!("{} cartão(ões) carregado(s).", self.compare_cards.len()),
                    );
                }
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("Pasta de cartões: {}", compare::cards_dir().display()))
                    .size(11.5)
                    .color(TEXT_MUTED),
            );
        });
        ui.add_space(14.0);

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            if self.compare_cards.is_empty() {
                ui.label(
                    RichText::new(
                        "Nenhum cartão na pasta ainda. Salve o seu cartão acima e peça para seus amigos mandarem o arquivo .json deles.",
                    )
                    .size(12.5)
                    .color(TEXT_MUTED),
                );
            } else {
                let targets = compare::all_targets(&self.compare_cards);
                egui::ScrollArea::horizontal()
                    .id_salt("compare_table_hscroll")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            fixed_mono_cell(ui, 170.0, "Servidor", TEXT_MUTED, true);
                            for c in &self.compare_cards {
                                let hdr = format!("{} ({})", c.owner, c.isp);
                                fixed_mono_cell(ui, 155.0, &hdr, TEXT_PRIMARY, true);
                            }
                        });
                        ui.add_space(6.0);

                        for (tid, tname) in &targets {
                            let best_idx = compare::best_for(&self.compare_cards, tid);
                            ui.horizontal(|ui| {
                                fixed_mono_cell(ui, 170.0, tname, TEXT_SECONDARY, false);
                                for (idx, c) in self.compare_cards.iter().enumerate() {
                                    let is_best = best_idx == Some(idx);
                                    let cell = c
                                        .results
                                        .iter()
                                        .find(|r| r.target_id == *tid)
                                        .map(|r| {
                                            if r.loss_pct > 0.0 {
                                                format!("{:.0} ms ({:.0}% loss)", r.avg_ms, r.loss_pct)
                                            } else {
                                                format!("{:.0} ms", r.avg_ms)
                                            }
                                        })
                                        .unwrap_or_else(|| "—".to_string());
                                    let col = if is_best { EMERALD } else { TEXT_PRIMARY };
                                    fixed_mono_cell(ui, 155.0, &cell, col, is_best);
                                }
                            });
                        }

                        if self.compare_cards.iter().any(|c| c.down_mbps.is_some()) {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                fixed_mono_cell(ui, 170.0, "Speed / Bloat", TEXT_MUTED, true);
                                for c in &self.compare_cards {
                                    let txt = match (c.down_mbps, c.up_mbps, c.bloat_grade.as_deref()) {
                                        (Some(d), Some(u), Some(g)) => format!("{d:.0}/{u:.0}M ({g})"),
                                        _ => "—".to_string(),
                                    };
                                    fixed_mono_cell(ui, 155.0, &txt, ACCENT_CYAN, false);
                                }
                            });
                        }
                    });
            }
        });
    }

    fn render_dns_page(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Gerenciador & Benchmark de DNS")
                        .font(font_semi(23.0))
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(
                        "Compare a velocidade real (UDP:53) do Google DNS, Cloudflare e outros provedores e aplique com 1 clique.",
                    )
                    .size(13.0)
                    .color(TEXT_SECONDARY),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let bench_label = if self.dns_bench_running {
                    "Testando Todos..."
                } else {
                    "Testar Todos os DNS"
                };
                if ui
                    .add_enabled(
                        !self.dns_bench_running,
                        egui::Button::new(
                            RichText::new(bench_label)
                                .font(font_semi(13.0))
                                .color(BG_CANVAS),
                        )
                        .fill(ACCENT_CYAN)
                        .min_size(Vec2::new(160.0, 34.0))
                        .corner_radius(CornerRadius::same(9)),
                    )
                    .clicked()
                {
                    self.start_dns_benchmark();
                }
            });
        });

        ui.add_space(18.0);

        let active_dns_list = self
            .current_interface()
            .map(|i| i.current_dns.clone())
            .unwrap_or_default();

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Placa:").size(13.0).color(TEXT_SECONDARY));
                let cur_name = self
                    .current_interface()
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| "Nenhuma".to_string());

                egui::ComboBox::from_id_salt("dns_iface_combo")
                    .width(170.0)
                    .selected_text(cur_name)
                    .show_ui(ui, |ui| {
                        for (i, iface) in self.interfaces.iter().enumerate() {
                            ui.selectable_value(&mut self.selected_interface_idx, i, &iface.name);
                        }
                    });

                ui.add_space(10.0);
                ui.label(RichText::new("Atual:").size(12.5).color(TEXT_MUTED));
                badge(ui, &self.current_dns_summary(), EMERALD, EMERALD_BG);

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(!self.dns_applying, |ui| {
                        if subtle_button(ui, "DHCP Automático").clicked() {
                            self.reset_dhcp();
                        }
                        ui.add_space(6.0);
                        if subtle_button(ui, "Limpar Cache").clicked() {
                            self.flush_dns();
                        }
                    });
                });
            });
        });

        ui.add_space(16.0);

        let max_bench_ms = self
            .dns_bench_results
            .values()
            .filter_map(|r| r.latency_ms)
            .fold(30.0_f64, f64::max);

        let fastest_id = self.fastest_dns_id();
        let presets: Vec<DnsPreset> = self
            .dns_presets
            .iter()
            .filter(|p| !p.is_dhcp)
            .cloned()
            .collect();

        let mut preset_to_apply: Option<DnsPreset> = None;
        let mut preset_to_test: Option<DnsPreset> = None;

        for pair in presets.chunks(2) {
            ui.columns(2, |cols| {
                for (col_idx, preset) in pair.iter().enumerate() {
                    let ui = &mut cols[col_idx];
                    let is_active = active_dns_list.iter().any(|ip| ip == &preset.primary);
                    let is_fastest = fastest_id.as_deref() == Some(preset.id.as_str());
                    let is_testing_this =
                        self.dns_single_testing.as_deref() == Some(preset.id.as_str());
                    let bench = self.dns_bench_results.get(&preset.id);

                    let accent = if is_active {
                        Some(EMERALD)
                    } else if is_fastest {
                        Some(ACCENT_CYAN)
                    } else {
                        None
                    };

                    obsidian_card(ui, 16, is_active || is_fastest, accent, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(130.0);
                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                            ui.horizontal(|ui| {
                                if let Some(key) = IconBank::key_for_dns(&preset.id) {
                                    self.icons.draw(ui, key, 22.0);
                                    ui.add_space(2.0);
                                }
                                ui.label(
                                    RichText::new(&preset.name)
                                        .font(font_semi(15.0))
                                        .color(TEXT_PRIMARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if is_active {
                                        badge(ui, "ATIVO", EMERALD, EMERALD_BG);
                                    }
                                    if is_fastest {
                                        badge(ui, "MAIS RÁPIDO", ACCENT_CYAN, ACCENT_CYAN_DIM);
                                    }
                                });
                            });

                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!(
                                    "{}  •  {}",
                                    preset.primary, preset.secondary
                                ))
                                .font(font_mono_bold(12.5))
                                .color(ACCENT_CYAN),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(&preset.description)
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                            );

                            ui.add_space(10.0);

                            if let Some(b) = bench {
                                if let Some(ms) = b.latency_ms {
                                    let speed_score =
                                        (1.0 - (ms / (max_bench_ms * 1.15))).clamp(0.18, 1.0)
                                            as f32;
                                    let (bar_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 5.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        bar_rect,
                                        CornerRadius::same(3),
                                        BG_INPUT,
                                    );
                                    let fill_rect = Rect::from_min_max(
                                        bar_rect.min,
                                        Pos2::new(
                                            bar_rect.left() + bar_rect.width() * speed_score,
                                            bar_rect.bottom(),
                                        ),
                                    );
                                    ui.painter().rect_filled(
                                        fill_rect,
                                        CornerRadius::same(3),
                                        if is_fastest { EMERALD } else { ping_color(ms) },
                                    );
                                    ui.add_space(8.0);
                                }
                            }

                            ui.horizontal(|ui| {
                                if is_testing_this || self.dns_bench_running {
                                    ui.label(
                                        RichText::new("Medindo...").size(12.0).color(AMBER),
                                    );
                                } else if let Some(b) = bench {
                                    match b.latency_ms {
                                        Some(ms) => {
                                            ui.label(
                                                RichText::new(format!("{ms:.1} ms"))
                                                    .font(font_mono_bold(13.0))
                                                    .color(if is_fastest {
                                                        EMERALD
                                                    } else {
                                                        ping_color(ms)
                                                    }),
                                            );
                                        }
                                        None => {
                                            ui.label(
                                                RichText::new("Timeout").size(12.0).color(ROSE),
                                            );
                                        }
                                    }
                                } else {
                                    ui.label(
                                        RichText::new("Pronto para testar")
                                            .size(11.5)
                                            .color(TEXT_MUTED),
                                    );
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let btn_txt = if is_active {
                                        "Reaplicar"
                                    } else {
                                        "Aplicar"
                                    };
                                    let btn_fill = if is_active {
                                        BG_CARD_ALT
                                    } else {
                                        ACCENT_CYAN
                                    };
                                    let btn_fg = if is_active { TEXT_PRIMARY } else { BG_CANVAS };

                                    if ui
                                        .add_enabled(
                                            !self.dns_applying,
                                            egui::Button::new(
                                                RichText::new(btn_txt)
                                                    .font(font_semi(12.0))
                                                    .color(btn_fg),
                                            )
                                            .fill(btn_fill)
                                            .min_size(Vec2::new(86.0, 30.0))
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        preset_to_apply = Some(preset.clone());
                                    }

                                    ui.add_space(6.0);

                                    if ui
                                        .add_enabled(
                                            !self.dns_bench_running
                                                && self.dns_single_testing.is_none(),
                                            egui::Button::new(
                                                RichText::new("Testar")
                                                    .font(font_semi(12.0))
                                                    .color(TEXT_PRIMARY),
                                            )
                                            .fill(BG_INPUT)
                                            .stroke(Stroke::new(1.0_f32, BORDER_BRIGHT))
                                            .min_size(Vec2::new(68.0, 30.0))
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        preset_to_test = Some(preset.clone());
                                    }
                                });
                            });
                        });
                    });
                }
            });
            ui.add_space(12.0);
        }

        if let Some(p) = preset_to_apply {
            self.apply_dns_preset(p);
        }
        if let Some(p) = preset_to_test {
            self.test_single_dns(p);
        }

        obsidian_card(ui, 16, false, None, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("DNS Personalizado (IPv4)")
                    .font(font_semi(14.5))
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Primário:").size(12.5).color(TEXT_SECONDARY));
                ui.add(
                    egui::TextEdit::singleline(&mut self.custom_dns_primary)
                        .hint_text("ex: 8.8.8.8")
                        .desired_width(145.0),
                );
                ui.add_space(10.0);
                ui.label(RichText::new("Secundário:").size(12.5).color(TEXT_SECONDARY));
                ui.add(
                    egui::TextEdit::singleline(&mut self.custom_dns_secondary)
                        .hint_text("opcional: 8.8.4.4")
                        .desired_width(145.0),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !self.dns_applying,
                            egui::Button::new(
                                RichText::new("Aplicar Personalizado")
                                    .font(font_semi(12.5))
                                    .color(BG_CANVAS),
                            )
                            .fill(EMERALD)
                            .min_size(Vec2::new(160.0, 32.0))
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        self.apply_custom_dns();
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "No Windows, o NetPulse solicita automaticamente permissão de Administrador (UAC) se necessário. No Linux/macOS, execute com sudo para gravar o DNS.",
                )
                .size(11.0)
                .color(TEXT_MUTED),
            );
        });
    }

    fn render_add_target_modal(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new("Adicionar Servidor Personalizado")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .open(&mut open)
            .frame(
                Frame::new()
                    .fill(BG_CARD_ELEVATED)
                    .corner_radius(CornerRadius::same(14))
                    .stroke(Stroke::new(1.0_f32, ACCENT_CYAN.linear_multiply(0.6)))
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(
                    RichText::new(
                        "Adicione um IP de partida, servidor específico ou domínio. Use host:porta (ex: 1.1.1.1:443) para testar via TCP.",
                    )
                    .size(12.0)
                    .color(TEXT_SECONDARY),
                );
                ui.add_space(12.0);
                ui.label(RichText::new("Nome (opcional)").size(12.0).color(TEXT_MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_target_name)
                        .hint_text("Ex: Servidor da Partida")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);
                ui.label(RichText::new("IP ou Domínio").size(12.0).color(TEXT_MUTED));
                let host_edit = ui.add(
                    egui::TextEdit::singleline(&mut self.new_target_host)
                        .hint_text("Ex: 45.164.124.10 ou google.com:443")
                        .desired_width(f32::INFINITY),
                );
                let enter_pressed =
                    host_edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_button(ui, "Adicionar").clicked() || enter_pressed {
                            self.add_custom_target();
                        }
                        ui.add_space(6.0);
                        if subtle_button(ui, "Cancelar").clicked() {
                            self.show_add_modal = false;
                        }
                    });
                });
            });
        if !open {
            self.show_add_modal = false;
        }
    }
}

// ============================================================================
// Clean Obsidian Surface & Smooth Radial Atmosphere Painters
// ============================================================================

fn paint_radial_glow(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    center_alpha: u8,
) {
    let segments = 40usize;
    let mut mesh = Mesh::default();
    let c_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), center_alpha);
    let edge_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    mesh.colored_vertex(center, c_col);
    for i in 0..=segments {
        let a = (i as f32 / segments as f32) * TAU;
        mesh.colored_vertex(
            Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()),
            edge_col,
        );
    }
    for i in 1..=segments as u32 {
        mesh.add_triangle(0, i, i + 1);
    }
    painter.add(Shape::mesh(mesh));
}

fn paint_canvas_atmosphere(painter: &egui::Painter, rect: Rect) {
    paint_radial_glow(
        painter,
        Pos2::new(rect.left() + 210.0, rect.top() + 30.0),
        380.0,
        ACCENT_CYAN,
        22,
    );
    paint_radial_glow(
        painter,
        Pos2::new(rect.right() - 180.0, rect.top() + 70.0),
        360.0,
        INDIGO,
        18,
    );

    let step = 30.0_f32;
    let dot_col = Color32::from_rgba_unmultiplied(148, 163, 184, 12);
    let mut y = rect.top() + 14.0;
    while y < rect.bottom() {
        let mut x = rect.left() + 14.0;
        while x < rect.right() {
            painter.circle_filled(Pos2::new(x, y), 0.85, dot_col);
            x += step;
        }
        y += step;
    }
}

/// Silky uniform obsidian card — zero gray top bars, zero additive white lines!
fn obsidian_card(
    ui: &mut Ui,
    padding: i8,
    elevated: bool,
    accent_border: Option<Color32>,
    add_contents: impl FnOnce(&mut Ui),
) -> egui::Response {
    let where_to_put_bg = ui.painter().add(Shape::Noop);
    let inner = Frame::new()
        .fill(Color32::TRANSPARENT)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(padding))
        .show(ui, add_contents);

    let rect = inner.response.rect;
    let mut shapes: Vec<Shape> = Vec::with_capacity(4);

    // Subtle soft ambient drop shadow
    shapes.push(Shape::rect_filled(
        rect.translate(Vec2::new(0.0, 4.0)),
        CornerRadius::same(14),
        Color32::from_rgba_unmultiplied(0, 0, 0, 58),
    ));

    // Clean, seamless rounded obsidian surface
    let body_col = if elevated {
        BG_CARD_ELEVATED
    } else {
        BG_CARD_SOLID
    };
    shapes.push(Shape::rect_filled(rect, CornerRadius::same(14), body_col));

    // Optional soft outer glow halo when selected with brand accent
    if let Some(ac) = accent_border {
        shapes.push(Shape::rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(15),
            Stroke::new(
                2.5_f32,
                Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 34),
            ),
            StrokeKind::Outside,
        ));
    }

    // Crisp 1px rounded perimeter border
    let border_col = match accent_border {
        Some(ac) => ac.linear_multiply(0.85),
        None if elevated => BORDER_BRIGHT,
        None => BORDER_SUBTLE,
    };
    shapes.push(Shape::rect_stroke(
        rect,
        CornerRadius::same(14),
        Stroke::new(1.0_f32, border_col),
        StrokeKind::Inside,
    ));

    ui.painter().set(where_to_put_bg, Shape::Vec(shapes));
    inner.response
}

// ============================================================================
// Vector Icons, Score Ring, Smooth Spline Chart & Sparklines
// ============================================================================

fn paint_router_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let w = rect.width() * 0.42;
    let body = Rect::from_min_max(
        Pos2::new(c.x - w, c.y + 1.0),
        Pos2::new(c.x + w, c.y + w * 0.9),
    );
    painter.rect_stroke(body, CornerRadius::same(2), Stroke::new(1.3_f32, color), StrokeKind::Inside);
    // Signal arcs above router
    for r in [3.5_f32, 6.2] {
        let mut pts = Vec::new();
        for i in 0..=8 {
            let a = -2.4 + (i as f32 / 8.0) * 1.65;
            pts.push(Pos2::new(c.x + r * a.cos(), c.y + 1.0 + r * a.sin()));
        }
        painter.add(Shape::line(pts, Stroke::new(1.2_f32, color)));
    }
}

fn paint_score_ring(painter: &egui::Painter, rect: Rect, score_opt: Option<u32>, color: Color32) {
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.42;
    let stroke_w = 4.8_f32;

    painter.circle_stroke(
        center,
        radius,
        Stroke::new(stroke_w, Color32::from_rgb(24, 34, 56)),
    );

    let frac = score_opt.map(|s| s as f32 / 100.0).unwrap_or(0.0);
    if frac > 0.01 {
        let steps = (frac * 48.0).ceil().max(6.0) as usize;
        let start_angle = -std::f32::consts::FRAC_PI_2;
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let a = start_angle + (i as f32 / steps as f32) * frac * TAU;
            pts.push(Pos2::new(
                center.x + radius * a.cos(),
                center.y + radius * a.sin(),
            ));
        }
        painter.add(Shape::line(
            pts.clone(),
            Stroke::new(
                stroke_w + 3.2,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36),
            ),
        ));
        painter.add(Shape::line(pts, Stroke::new(stroke_w, color)));
    }

    let label = score_opt
        .map(|s| format!("{s}"))
        .unwrap_or_else(|| "--".to_string());
    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        font_mono_bold(15.0),
        TEXT_PRIMARY,
    );
}

fn paint_hero_mini_curve(
    painter: &egui::Painter,
    rect: Rect,
    target: &TargetStats,
    accent: Color32,
) {
    let vals: Vec<f64> = target
        .history
        .iter()
        .rev()
        .take(20)
        .filter_map(|s| *s)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if vals.len() < 2 {
        return;
    }
    let min_v = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let max_v = vals.iter().copied().fold(0.0_f64, f64::max);
    let span = (max_v - min_v).max(8.0);
    let base_v = (min_v - span * 0.25).max(0.0);
    let top_v = max_v + span * 0.25;

    let pad_rect = rect.shrink2(Vec2::new(4.0, 3.0));
    let n = vals.len();
    let pts: Vec<Pos2> = vals
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = pad_rect.left() + (i as f32 / (n - 1) as f32) * pad_rect.width();
            let norm = ((*v - base_v) / (top_v - base_v)).clamp(0.0, 1.0) as f32;
            let y = pad_rect.bottom() - norm * pad_rect.height();
            Pos2::new(x, y)
        })
        .collect();

    let smooth = catmull_rom_smooth(&pts, 4);
    let fill_top = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 42);
    let fill_bot = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 0);
    let mut mesh = Mesh::default();
    for pair in smooth.windows(2) {
        let p0 = pair[0];
        let p1 = pair[1];
        let b0 = Pos2::new(p0.x, pad_rect.bottom());
        let b1 = Pos2::new(p1.x, pad_rect.bottom());
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(p0, fill_top);
        mesh.colored_vertex(p1, fill_top);
        mesh.colored_vertex(b1, fill_bot);
        mesh.colored_vertex(b0, fill_bot);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(smooth, Stroke::new(1.7_f32, accent)));
}

fn catmull_rom_smooth(pts: &[Pos2], subdivisions: usize) -> Vec<Pos2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(pts.len() * subdivisions);
    for i in 0..pts.len() - 1 {
        let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 < pts.len() {
            pts[i + 2]
        } else {
            pts[pts.len() - 1]
        };
        let min_y = p1.y.min(p2.y);
        let max_y = p1.y.max(p2.y);
        for s in 0..subdivisions {
            let t = s as f32 / subdivisions as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * ((2.0 * p1.x)
                    + (-p0.x + p2.x) * t
                    + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
                    + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
            let y = 0.5
                * ((2.0 * p1.y)
                    + (-p0.y + p2.y) * t
                    + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                    + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
            out.push(Pos2::new(x, y.clamp(min_y - 2.0, max_y + 2.0)));
        }
    }
    if let Some(&last) = pts.last() {
        out.push(last);
    }
    out
}

fn paint_brand_icon(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(
        rect.expand(2.5),
        CornerRadius::same(12),
        Color32::from_rgba_unmultiplied(34, 211, 238, 22),
    );
    painter.rect_filled(rect, CornerRadius::same(10), ACCENT_CYAN_DIM);
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.5_f32, ACCENT_CYAN),
        StrokeKind::Inside,
    );

    let cx = rect.center().x;
    let cy = rect.center().y;
    let w = rect.width() * 0.36;
    let h = rect.height() * 0.28;
    let pts = vec![
        Pos2::new(cx - w, cy),
        Pos2::new(cx - w * 0.45, cy),
        Pos2::new(cx - w * 0.15, cy - h),
        Pos2::new(cx + w * 0.15, cy + h),
        Pos2::new(cx + w * 0.45, cy - h * 0.35),
        Pos2::new(cx + w, cy),
    ];
    painter.add(Shape::line(pts, Stroke::new(2.2_f32, ACCENT_CYAN)));
}

fn paint_nav_icon(painter: &egui::Painter, rect: Rect, page: Page, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.37;
    match page {
        Page::Overview => {
            let pts = vec![
                Pos2::new(c.x - r, c.y),
                Pos2::new(c.x - r * 0.45, c.y),
                Pos2::new(c.x - r * 0.15, c.y - r * 0.85),
                Pos2::new(c.x + r * 0.15, c.y + r * 0.85),
                Pos2::new(c.x + r * 0.45, c.y - r * 0.3),
                Pos2::new(c.x + r, c.y),
            ];
            painter.add(Shape::line(pts, Stroke::new(1.8_f32, color)));
        }
        Page::Burst => {
            let bar_w = (r * 0.44).max(2.5);
            let heights = [0.55_f32, 1.0, 0.78];
            let xs = [c.x - r * 0.75, c.x, c.x + r * 0.75];
            let bottom = c.y + r * 0.85;
            for (x, h_frac) in xs.into_iter().zip(heights) {
                let h = r * 1.65 * h_frac;
                let bar = Rect::from_min_max(
                    Pos2::new(x - bar_w * 0.5, bottom - h),
                    Pos2::new(x + bar_w * 0.5, bottom),
                );
                painter.rect_filled(bar, CornerRadius::same(1), color);
            }
        }
        Page::Route => {
            let pts = [
                Pos2::new(c.x - r, c.y + r * 0.6),
                Pos2::new(c.x - r * 0.3, c.y - r * 0.1),
                Pos2::new(c.x + r * 0.2, c.y + r * 0.35),
                Pos2::new(c.x + r, c.y - r * 0.7),
            ];
            painter.add(Shape::line(pts.to_vec(), Stroke::new(1.6_f32, color)));
            for q in pts {
                painter.circle_filled(q, 2.2, color);
            }
        }
        Page::Speed => {
            painter.circle_stroke(c, r, Stroke::new(1.5_f32, color));
            painter.line_segment(
                [c, Pos2::new(c.x + r * 0.65, c.y - r * 0.55)],
                Stroke::new(1.8_f32, color),
            );
            painter.circle_filled(c, 2.0, color);
        }
        Page::History => {
            painter.circle_stroke(c, r, Stroke::new(1.5_f32, color));
            painter.line_segment(
                [c, Pos2::new(c.x, c.y - r * 0.6)],
                Stroke::new(1.6_f32, color),
            );
            painter.line_segment(
                [c, Pos2::new(c.x + r * 0.5, c.y + r * 0.25)],
                Stroke::new(1.6_f32, color),
            );
        }
        Page::Gamer => {
            let pts = vec![
                Pos2::new(c.x + r * 0.15, c.y - r * 0.9),
                Pos2::new(c.x - r * 0.55, c.y + r * 0.05),
                Pos2::new(c.x + r * 0.05, c.y + r * 0.05),
                Pos2::new(c.x - r * 0.15, c.y + r * 0.9),
                Pos2::new(c.x + r * 0.55, c.y - r * 0.05),
                Pos2::new(c.x - r * 0.05, c.y - r * 0.05),
            ];
            painter.add(Shape::line(pts, Stroke::new(1.6_f32, color)));
        }
        Page::Compare => {
            let w = r * 0.72;
            let left = Rect::from_min_max(Pos2::new(c.x - r, c.y - r * 0.7), Pos2::new(c.x - r + w, c.y + r * 0.7));
            let right = Rect::from_min_max(Pos2::new(c.x + r - w, c.y - r * 0.7), Pos2::new(c.x + r, c.y + r * 0.7));
            painter.rect_stroke(left, CornerRadius::same(2), Stroke::new(1.4_f32, color), StrokeKind::Inside);
            painter.rect_stroke(right, CornerRadius::same(2), Stroke::new(1.4_f32, color), StrokeKind::Inside);
        }
        Page::Dns => {
            painter.circle_stroke(c, r, Stroke::new(1.6_f32, color));
            painter.line_segment(
                [Pos2::new(c.x - r, c.y), Pos2::new(c.x + r, c.y)],
                Stroke::new(1.2_f32, color),
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y - r), Pos2::new(c.x, c.y + r)],
                Stroke::new(1.2_f32, color),
            );
        }
    }
}

fn paint_latency_chart(
    ui: &Ui,
    rect: Rect,
    resp: &egui::Response,
    target: &TargetStats,
    time_secs: f32,
) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(11), BG_INPUT);
    painter.rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 54.0, rect.top() + 16.0),
        Pos2::new(rect.right() - 18.0, rect.bottom() - 24.0),
    );

    let max_sample = target
        .history
        .iter()
        .filter_map(|s| *s)
        .fold(15.0_f64, f64::max);
    let y_max = (max_sample * 1.28).ceil().max(25.0);

    for step in 0..=3 {
        let frac = step as f32 / 3.0;
        let y = plot.bottom() - frac * plot.height();
        let val = y_max * frac as f64;
        painter.hline(
            plot.x_range(),
            y,
            Stroke::new(1.0_f32, Color32::from_rgb(20, 29, 48)),
        );
        painter.text(
            Pos2::new(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            format!("{val:.0}ms"),
            FontId::monospace(10.0),
            TEXT_MUTED,
        );
    }

    if target.history.is_empty() {
        painter.text(
            plot.center(),
            Align2::CENTER_CENTER,
            "Coletando amostras de ping em tempo real...",
            FontId::proportional(13.0),
            TEXT_MUTED,
        );
        return;
    }

    if let Some(avg) = target.avg_ms() {
        let norm_avg = (avg / y_max).clamp(0.0, 1.0) as f32;
        let y_avg = plot.bottom() - norm_avg * plot.height();
        let dash_col = Color32::from_rgba_unmultiplied(148, 163, 184, 70);
        let mut x = plot.left();
        while x < plot.right() - 10.0 {
            let x2 = (x + 5.0).min(plot.right() - 10.0);
            painter.line_segment(
                [Pos2::new(x, y_avg), Pos2::new(x2, y_avg)],
                Stroke::new(1.0_f32, dash_col),
            );
            x += 10.0;
        }
        let tag_y_bottom = (y_avg - 4.0).max(plot.top() + 18.0);
        let tag_rect = Rect::from_min_max(
            Pos2::new(plot.left() + 6.0, tag_y_bottom - 17.0),
            Pos2::new(plot.left() + 80.0, tag_y_bottom),
        );
        painter.rect_filled(tag_rect, CornerRadius::same(4), BG_CARD_ALT);
        painter.rect_stroke(
            tag_rect,
            CornerRadius::same(4),
            Stroke::new(0.8_f32, BORDER_SUBTLE),
            StrokeKind::Inside,
        );
        painter.text(
            tag_rect.center(),
            Align2::CENTER_CENTER,
            format!("Méd {avg:.1}ms"),
            FontId::monospace(9.5),
            TEXT_SECONDARY,
        );
    }

    let n = target.history.len();
    let denom = (n.max(2) - 1) as f32;
    let line_color = target.avg_ms().map(ping_color).unwrap_or(ACCENT_CYAN);
    let fill_top =
        Color32::from_rgba_unmultiplied(line_color.r(), line_color.g(), line_color.b(), 58);
    let fill_bot =
        Color32::from_rgba_unmultiplied(line_color.r(), line_color.g(), line_color.b(), 2);

    let mut segments: Vec<Vec<Pos2>> = Vec::new();
    let mut current_seg: Vec<Pos2> = Vec::new();
    let mut loss_xs: Vec<f32> = Vec::new();

    for (i, sample) in target.history.iter().enumerate() {
        let x = if n == 1 {
            plot.right()
        } else {
            plot.left() + (i as f32 / denom) * plot.width()
        };
        match sample {
            Some(ms) => {
                let norm = (*ms / y_max).clamp(0.0, 1.0) as f32;
                let y = plot.bottom() - norm * plot.height();
                current_seg.push(Pos2::new(x, y));
            }
            None => {
                loss_xs.push(x);
                if !current_seg.is_empty() {
                    segments.push(std::mem::take(&mut current_seg));
                }
            }
        }
    }
    if !current_seg.is_empty() {
        segments.push(current_seg);
    }

    for seg in &segments {
        if seg.len() >= 2 {
            let smooth = catmull_rom_smooth(seg, 5);
            let mut mesh = Mesh::default();
            for pair in smooth.windows(2) {
                let p0 = pair[0];
                let p1 = pair[1];
                let b0 = Pos2::new(p0.x, plot.bottom());
                let b1 = Pos2::new(p1.x, plot.bottom());
                let base = mesh.vertices.len() as u32;
                mesh.colored_vertex(p0, fill_top);
                mesh.colored_vertex(p1, fill_top);
                mesh.colored_vertex(b1, fill_bot);
                mesh.colored_vertex(b0, fill_bot);
                mesh.add_triangle(base, base + 1, base + 2);
                mesh.add_triangle(base, base + 2, base + 3);
            }
            painter.add(Shape::mesh(mesh));
            painter.add(Shape::line(
                smooth.clone(),
                Stroke::new(
                    5.0_f32,
                    Color32::from_rgba_unmultiplied(
                        line_color.r(),
                        line_color.g(),
                        line_color.b(),
                        32,
                    ),
                ),
            ));
            painter.add(Shape::line(smooth, Stroke::new(2.2_f32, line_color)));
        } else if let Some(&pt) = seg.first() {
            painter.circle_filled(pt, 3.5, line_color);
        }
    }

    if let Some(&last_pt) = segments.last().and_then(|s| s.last()) {
        let phase = (time_secs * 0.9) % 1.0;
        let pulse_r = 4.0 + phase * 8.0;
        let pulse_a = ((1.0 - phase) * 120.0) as u8;
        painter.circle_stroke(
            last_pt,
            pulse_r,
            Stroke::new(
                1.4_f32,
                Color32::from_rgba_unmultiplied(
                    line_color.r(),
                    line_color.g(),
                    line_color.b(),
                    pulse_a,
                ),
            ),
        );
        painter.circle_filled(last_pt, 3.6, line_color);
        painter.circle_filled(last_pt, 1.5, TEXT_PRIMARY);
    }

    for lx in loss_xs {
        painter.vline(
            lx,
            plot.y_range(),
            Stroke::new(1.5_f32, ROSE.linear_multiply(0.8)),
        );
        painter.circle_filled(Pos2::new(lx, plot.top() + 5.0), 3.0, ROSE);
    }

    if let Some(pointer) = resp.hover_pos() {
        if plot.contains(pointer) && n >= 1 {
            let frac = ((pointer.x - plot.left()) / plot.width()).clamp(0.0, 1.0);
            let idx = ((frac * (n - 1) as f32).round() as usize).min(n - 1);
            let x = if n == 1 {
                plot.right()
            } else {
                plot.left() + (idx as f32 / denom) * plot.width()
            };
            painter.vline(
                x,
                plot.y_range(),
                Stroke::new(1.0_f32, ACCENT_CYAN.linear_multiply(0.55)),
            );

            let tip_lines = match target.history.get(idx).copied().flatten() {
                Some(ms) => {
                    let norm = (ms / y_max).clamp(0.0, 1.0) as f32;
                    let py = plot.bottom() - norm * plot.height();
                    painter.circle_filled(Pos2::new(x, py), 4.5, TEXT_PRIMARY);
                    painter.circle_stroke(
                        Pos2::new(x, py),
                        4.5,
                        Stroke::new(2.0_f32, line_color),
                    );
                    let delta = target
                        .avg_ms()
                        .map(|a| {
                            let d = ms - a;
                            if d >= 0.0 {
                                format!("+{d:.1} ms vs média")
                            } else {
                                format!("{d:.1} ms vs média")
                            }
                        })
                        .unwrap_or_default();
                    (
                        format!("Amostra #{}: {:.1} ms", idx + 1, ms),
                        delta,
                        line_color,
                    )
                }
                None => (
                    format!("Amostra #{}: PERDA", idx + 1),
                    "Pacote não respondeu (timeout)".to_string(),
                    ROSE,
                ),
            };
            egui::show_tooltip_at_pointer(
                ui.ctx(),
                ui.layer_id(),
                egui::Id::new("latency_chart_tip"),
                |ui| {
                    ui.label(
                        RichText::new(tip_lines.0)
                            .font(font_mono_bold(12.0))
                            .color(tip_lines.2),
                    );
                    if !tip_lines.1.is_empty() {
                        ui.label(RichText::new(tip_lines.1).size(10.5).color(TEXT_SECONDARY));
                    }
                },
            );
        }
    }

    painter.text(
        Pos2::new(plot.left(), rect.bottom() - 10.0),
        Align2::LEFT_CENTER,
        format!("-{} amostras", target.history.len()),
        FontId::proportional(10.5),
        TEXT_MUTED,
    );
    painter.text(
        Pos2::new(plot.right(), rect.bottom() - 10.0),
        Align2::RIGHT_CENTER,
        "Agora",
        FontId::proportional(10.5),
        TEXT_MUTED,
    );
}

fn paint_mini_sparkline(painter: &egui::Painter, rect: Rect, target: &TargetStats) {
    let take_n = 18usize;
    let total = target.history.len();
    if total == 0 {
        return;
    }
    let slice: Vec<Option<f64>> = target
        .history
        .iter()
        .skip(total.saturating_sub(take_n))
        .copied()
        .collect();
    let max_v = slice.iter().filter_map(|s| *s).fold(20.0_f64, f64::max);
    let step = rect.width() / take_n as f32;
    let bar_w = (step - 1.3).max(2.0);

    for (i, sample) in slice.iter().enumerate() {
        let x = rect.left() + i as f32 * step;
        match sample {
            Some(ms) => {
                let h = ((*ms / max_v).clamp(0.18, 1.0) as f32) * rect.height();
                let bar = Rect::from_min_max(
                    Pos2::new(x, rect.bottom() - h),
                    Pos2::new(x + bar_w, rect.bottom()),
                );
                painter.rect_filled(bar, CornerRadius::same(1), ping_color(*ms));
            }
            None => {
                let bar = Rect::from_min_max(
                    Pos2::new(x, rect.top() + 2.0),
                    Pos2::new(x + bar_w, rect.bottom()),
                );
                painter.rect_filled(bar, CornerRadius::same(1), ROSE);
            }
        }
    }
}

fn paint_burst_bars(ui: &Ui, rect: Rect, resp: &egui::Response, burst: &BurstResult) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(11), BG_INPUT);
    painter.rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 14.0, rect.top() + 14.0),
        Pos2::new(rect.right() - 14.0, rect.bottom() - 14.0),
    );

    let total = burst.total_packets.max(1);
    let max_v = burst.max_ms().unwrap_or(40.0).max(25.0) * 1.18;
    let avg = burst.avg_ms().unwrap_or(50.0);
    let spike_thresh = (avg * 1.5).max(avg + 20.0);

    if burst.avg_ms().is_some() {
        let y_avg = plot.bottom() - ((avg / max_v).clamp(0.0, 1.0) as f32) * plot.height();
        painter.hline(
            plot.x_range(),
            y_avg,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(148, 163, 184, 50)),
        );
    }

    let slot_w = plot.width() / total as f32;
    let bar_w = (slot_w - 3.0).max(3.0);
    let pointer = resp.hover_pos();
    let mut hovered_info: Option<String> = None;

    for i in 0..total {
        let x0 = plot.left() + i as f32 * slot_w + (slot_w - bar_w) * 0.5;
        let x1 = x0 + bar_w;

        if let Some(sample) = burst.samples.get(i) {
            let (bar_rect, color, label) = match sample {
                Some(ms) => {
                    let h = ((*ms / max_v).clamp(0.08, 1.0) as f32) * plot.height();
                    let col = if *ms > spike_thresh { AMBER } else { EMERALD };
                    (
                        Rect::from_min_max(
                            Pos2::new(x0, plot.bottom() - h),
                            Pos2::new(x1, plot.bottom()),
                        ),
                        col,
                        format!("Pacote #{}: {:.1} ms", i + 1, ms),
                    )
                }
                None => (
                    Rect::from_min_max(Pos2::new(x0, plot.top()), Pos2::new(x1, plot.bottom())),
                    ROSE,
                    format!("Pacote #{}: PERDIDO (timeout)", i + 1),
                ),
            };
            painter.rect_filled(bar_rect, CornerRadius::same(3), color);
            if let Some(pos) = pointer {
                if pos.x >= x0 && pos.x <= x1 && pos.y >= plot.top() && pos.y <= plot.bottom() {
                    painter.rect_stroke(
                        bar_rect.expand(1.0),
                        CornerRadius::same(3),
                        Stroke::new(1.5_f32, TEXT_PRIMARY),
                        StrokeKind::Outside,
                    );
                    hovered_info = Some(label);
                }
            }
        } else {
            let placeholder = Rect::from_min_max(
                Pos2::new(x0, plot.bottom() - 6.0),
                Pos2::new(x1, plot.bottom()),
            );
            painter.rect_filled(placeholder, CornerRadius::same(2), BORDER_SUBTLE);
        }
    }

    if let Some(txt) = hovered_info {
        egui::show_tooltip_at_pointer(
            ui.ctx(),
            ui.layer_id(),
            egui::Id::new("burst_bar_tooltip"),
            |ui| {
                ui.label(
                    RichText::new(txt)
                        .font(font_mono_bold(12.0))
                        .color(TEXT_PRIMARY),
                );
            },
        );
    }
}

// ============================================================================
// Reusable UI Components
// ============================================================================

fn icon_control_button(
    ui: &mut Ui,
    width: f32,
    label: &str,
    is_pause_icon: bool,
    is_pause_btn: bool,
) -> egui::Response {
    let resp = ui.add_sized(
        [width, 34.0],
        egui::Button::new(
            RichText::new(format!("   {label}"))
                .font(font_semi(12.0))
                .color(TEXT_PRIMARY),
        )
        .fill(BG_CARD_SOLID)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(9)),
    );
    let r = resp.rect;
    let cx = r.left() + 18.0;
    let cy = r.center().y;
    let col = if is_pause_btn {
        ACCENT_CYAN
    } else {
        TEXT_SECONDARY
    };
    if is_pause_btn {
        if is_pause_icon {
            ui.painter().rect_filled(
                Rect::from_min_max(Pos2::new(cx - 4.0, cy - 4.5), Pos2::new(cx - 1.5, cy + 4.5)),
                CornerRadius::same(1),
                col,
            );
            ui.painter().rect_filled(
                Rect::from_min_max(Pos2::new(cx + 1.5, cy - 4.5), Pos2::new(cx + 4.0, cy + 4.5)),
                CornerRadius::same(1),
                col,
            );
        } else {
            let tri = vec![
                Pos2::new(cx - 3.5, cy - 5.0),
                Pos2::new(cx + 4.5, cy),
                Pos2::new(cx - 3.5, cy + 5.0),
            ];
            ui.painter()
                .add(Shape::convex_polygon(tri, EMERALD, Stroke::NONE));
        }
    } else {
        let mut pts = Vec::new();
        for i in 0..=12 {
            let a = -0.5 + (i as f32 / 12.0) * 4.8;
            pts.push(Pos2::new(cx + 4.2 * a.cos(), cy + 4.2 * a.sin()));
        }
        ui.painter().add(Shape::line(pts, Stroke::new(1.5_f32, col)));
    }
    resp
}

fn render_toast(ctx: &egui::Context, toast: &Toast) {
    let (accent, bg, prefix) = match toast.kind {
        ToastKind::Info => (ACCENT_CYAN, Color32::from_rgb(11, 31, 48), "INFO"),
        ToastKind::Success => (EMERALD, EMERALD_BG, "OK"),
        ToastKind::Error => (ROSE, ROSE_BG, "ERRO"),
    };
    let rem = (1.0 - toast.created_at.elapsed().as_secs_f32() / 6.0).clamp(0.0, 1.0);

    egui::Area::new(egui::Id::new("netpulse_toast"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-22.0, -20.0))
        .show(ctx, |ui| {
            let inner = Frame::new()
                .fill(bg)
                .corner_radius(CornerRadius::same(11))
                .stroke(Stroke::new(1.2_f32, accent))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        badge(ui, prefix, BG_CANVAS, accent);
                        ui.add_space(4.0);
                        ui.label(RichText::new(&toast.text).size(12.5).color(TEXT_PRIMARY));
                    });
                });
            let r = inner.response.rect;
            let bar = Rect::from_min_max(
                Pos2::new(r.left() + 10.0, r.bottom() - 2.5),
                Pos2::new(r.left() + 10.0 + (r.width() - 20.0) * rem, r.bottom() - 0.5),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::same(1), accent);
        });
}

fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(0.8_f32, fg.linear_multiply(0.35)))
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(text).font(font_semi(10.5)).color(fg))
                    .wrap_mode(TextWrapMode::Extend),
            );
        });
}

fn stat_chip(ui: &mut Ui, label: &str, value: &str, value_color: Color32, pip_color: Color32) {
    let inner = Frame::new()
        .fill(BG_INPUT)
        .corner_radius(CornerRadius::same(9))
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .inner_margin(Margin::symmetric(11, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(RichText::new(label).font(font_semi(10.0)).color(TEXT_MUTED))
                        .wrap_mode(TextWrapMode::Extend),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(value)
                                .font(font_mono_bold(12.5))
                                .color(value_color),
                        )
                        .wrap_mode(TextWrapMode::Extend),
                    );
                });
            });
        });

    let r = inner.response.rect;
    let pip = Rect::from_min_max(
        Pos2::new(r.left() + 4.0, r.top() + 8.0),
        Pos2::new(r.left() + 6.5, r.bottom() - 8.0),
    );
    ui.painter()
        .rect_filled(pip, CornerRadius::same(2), pip_color);
}

fn kpi_box(ui: &mut Ui, title: &str, value: &str, sub: &str, color: Color32) {
    obsidian_card(ui, 14, false, None, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(84.0);
        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
            ui.label(
                RichText::new(title)
                    .font(font_semi(12.0))
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(5.0);
            ui.label(RichText::new(value).font(font_mono_bold(24.0)).color(color));
            ui.add_space(3.0);
            ui.label(RichText::new(sub).size(11.0).color(TEXT_MUTED));
        });
    });
}

fn fixed_slot(ui: &mut Ui, width: f32, height: f32, add_contents: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, height),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_size(Vec2::new(width, height));
            ui.set_max_size(Vec2::new(width, height));
            add_contents(ui);
        },
    );
}

fn col_header(ui: &mut Ui, label: &str, width: f32) {
    fixed_slot(ui, width, 16.0, |ui| {
        ui.add(
            egui::Label::new(RichText::new(label).font(font_semi(10.0)).color(TEXT_MUTED))
                .wrap_mode(TextWrapMode::Truncate),
        );
    });
}

fn fixed_mono_cell(ui: &mut Ui, width: f32, text: &str, color: Color32, bold: bool) {
    fixed_slot(ui, width, 22.0, |ui| {
        let rt = if bold {
            RichText::new(text).font(font_mono_bold(12.0)).color(color)
        } else {
            RichText::new(text).font(FontId::monospace(11.8)).color(color)
        };
        ui.add(egui::Label::new(rt).wrap_mode(TextWrapMode::Truncate));
    });
}

fn primary_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).font(font_semi(12.5)).color(BG_CANVAS))
            .fill(ACCENT_CYAN)
            .min_size(Vec2::new(118.0, 34.0))
            .corner_radius(CornerRadius::same(9)),
    )
}

fn subtle_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).font(font_semi(12.5)).color(TEXT_PRIMARY))
            .fill(BG_CARD_ALT)
            .stroke(Stroke::new(1.0_f32, BORDER_BRIGHT))
            .min_size(Vec2::new(114.0, 34.0))
            .corner_radius(CornerRadius::same(9)),
    )
}

fn ping_color(ms: f64) -> Color32 {
    if ms <= 35.0 {
        EMERALD
    } else if ms <= 75.0 {
        AMBER
    } else {
        ROSE
    }
}

fn quality_colors(q: PingQuality) -> (Color32, Color32) {
    match q {
        PingQuality::Waiting => (TEXT_MUTED, BG_INPUT),
        PingQuality::Excellent | PingQuality::Good => (EMERALD, EMERALD_BG),
        PingQuality::Fair => (AMBER, AMBER_BG),
        PingQuality::Poor | PingQuality::Offline => (ROSE, ROSE_BG),
    }
}

fn install_studio_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "inter_regular".to_owned(),
        Arc::new(FontData::from_static(FONT_INTER_REGULAR)),
    );
    fonts.font_data.insert(
        "inter_semibold".to_owned(),
        Arc::new(FontData::from_static(FONT_INTER_SEMIBOLD)),
    );
    fonts.font_data.insert(
        "jb_mono_med".to_owned(),
        Arc::new(FontData::from_static(FONT_JB_MONO_MEDIUM)),
    );
    fonts.font_data.insert(
        "jb_mono_bold".to_owned(),
        Arc::new(FontData::from_static(FONT_JB_MONO_BOLD)),
    );

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter_regular".to_owned());

    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "jb_mono_med".to_owned());

    fonts.families.insert(
        FontFamily::Name("semibold".into()),
        vec!["inter_semibold".to_owned(), "inter_regular".to_owned()],
    );

    fonts.families.insert(
        FontFamily::Name("mono_bold".into()),
        vec!["jb_mono_bold".to_owned(), "jb_mono_med".to_owned()],
    );

    ctx.set_fonts(fonts);
}

fn apply_premium_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_CARD_ELEVATED;
    visuals.panel_fill = BG_CANVAS;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_CARD_ALT;
    visuals.selection.bg_fill = ACCENT_CYAN_DIM;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_CYAN);
    visuals.widgets.noninteractive.bg_fill = BG_CARD_SOLID;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.bg_fill = BG_CARD_ALT;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(30, 44, 72);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_CYAN);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = ACCENT_CYAN_DIM;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_CYAN);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    ctx.set_style(style);
}

const ICON_APP_PNG: &[u8] = include_bytes!("../../assets/netpulse_icon.png");

fn generate_app_icon() -> egui::IconData {
    let img = image::load_from_memory(ICON_APP_PNG)
        .expect("Falha ao carregar netpulse_icon.png")
        .to_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

fn main() -> eframe::Result<()> {
    let rt = Arc::new(Runtime::new().expect("Falha ao inicializar runtime assíncrono Tokio"));

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("NetPulse — Gaming Telemetry & DNS Monitor")
            .with_inner_size([1200.0, 770.0])
            .with_min_inner_size([960.0, 640.0])
            .with_icon(Arc::new(generate_app_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "NetPulse",
        native_options,
        Box::new(move |cc| Ok(Box::new(NetPulseGui::new(cc, Arc::clone(&rt))))),
    )
}
