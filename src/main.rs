mod app;
mod ui;

use app::{ActiveTab, App, AppEvent, InputModal};
use netpulse::{dns, models, ping, servers};
use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use models::{InternetDiagnostic, TargetStats};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

#[derive(Parser, Debug)]
#[command(
    name = "netpulse",
    version,
    about = "Monitor de internet, perda de pacotes e ping para Gamers Club, CS2 e Valorant + gerenciador de DNS"
)]
struct Cli {
    /// Executa um teste rápido no terminal (sem abrir a interface TUI) e exibe o resumo
    #[arg(long)]
    once: bool,

    /// Número de pacotes por servidor no modo --once (padrão: 4)
    #[arg(short = 'n', long, default_value_t = 4)]
    count: usize,

    /// Exibe a saída do modo --once em formato JSON
    #[arg(long)]
    json: bool,

    /// Executa o benchmark real (UDP:53) dos servidores DNS e exibe o ranking
    #[arg(long)]
    dns_bench: bool,

    /// Altera o DNS diretamente via CLI (ex: cloudflare, google, quad9, opendns, adguard, dhcp, ou "1.1.1.1,1.0.0.1")
    #[arg(long)]
    set_dns: Option<String>,

    /// Nome da interface de rede para --set-dns (ex: "Ethernet" ou "Wi-Fi"; se omitido, usa a primeira ativa)
    #[arg(long)]
    interface: Option<String>,

    /// Intervalo entre rodadas de ping na TUI em milissegundos (padrão: 1200)
    #[arg(long, default_value_t = 1200)]
    interval: u64,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    if let Some(ref dns_arg) = cli.set_dns {
        return run_cli_set_dns(dns_arg, cli.interface.as_deref()).await;
    }

    if cli.dns_bench {
        return run_cli_dns_bench(cli.json).await;
    }

    if cli.once || cli.json {
        return run_cli_once(cli.count.max(1), cli.json).await;
    }

    run_tui(cli.interval.max(400)).await
}

async fn run_cli_set_dns(
    dns_arg: &str,
    interface_opt: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let ifaces = dns::list_interfaces().await;
    let iface_name = match interface_opt {
        Some(name) => name.to_string(),
        None => ifaces
            .first()
            .map(|i| i.name.clone())
            .ok_or("Nenhuma interface de rede encontrada.")?,
    };

    let arg_lower = dns_arg.trim().to_lowercase();
    if arg_lower == "dhcp" || arg_lower == "auto" || arg_lower == "automatico" {
        match dns::reset_dns_dhcp(&iface_name).await {
            Ok(msg) => {
                println!("✓ {msg}");
                return Ok(());
            }
            Err(err) => {
                eprintln!("✖ {err}");
                std::process::exit(1);
            }
        }
    }

    let presets = dns::presets();
    let (primary, secondary) = if let Some(p) = presets.iter().find(|p| p.id == arg_lower) {
        (p.primary.clone(), Some(p.secondary.clone()))
    } else if let Some((p, s)) = dns_arg.split_once(',') {
        (p.trim().to_string(), Some(s.trim().to_string()))
    } else {
        (dns_arg.trim().to_string(), None)
    };

    match dns::apply_dns(&iface_name, &primary, secondary.as_deref()).await {
        Ok(msg) => {
            println!("✓ {msg}");
            Ok(())
        }
        Err(err) => {
            eprintln!("✖ {err}");
            std::process::exit(1);
        }
    }
}

async fn run_cli_dns_bench(as_json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let presets = dns::presets();
    let mut handles = Vec::new();
    for p in presets.into_iter().filter(|p| !p.is_dhcp) {
        handles.push(tokio::spawn(async move {
            let res = dns::benchmark_preset(&p).await;
            (p, res)
        }));
    }

    let mut rows = Vec::new();
    for h in handles {
        if let Ok(item) = h.await {
            rows.push(item);
        }
    }

    rows.sort_by(|a, b| {
        let la = a.1.latency_ms.unwrap_or(f64::MAX);
        let lb = b.1.latency_ms.unwrap_or(f64::MAX);
        la.partial_cmp(&lb).unwrap_or(std::cmp::Ordering::Equal)
    });

    if as_json {
        let out: Vec<_> = rows
            .iter()
            .map(|(p, r)| {
                serde_json::json!({
                    "id": p.id,
                    "name": p.name,
                    "primary": p.primary,
                    "secondary": p.secondary,
                    "latency_ms": r.latency_ms,
                    "success_rate": r.success_rate,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }

    println!("⚡ NetPulse — Benchmark DNS (Consultas reais UDP:53)\n");
    println!(
        "{:<24} {:<16} {:<16} {:>10} {:>8}",
        "PROVEDOR", "PRIMÁRIO", "SECUNDÁRIO", "LATÊNCIA", "SUCESSO"
    );
    println!("{}", "-".repeat(78));
    for (idx, (p, r)) in rows.iter().enumerate() {
        let lat = r
            .latency_ms
            .map(|ms| format!("{ms:.1} ms"))
            .unwrap_or_else(|| "Timeout".to_string());
        let star = if idx == 0 && r.latency_ms.is_some() {
            " ★"
        } else {
            ""
        };
        println!(
            "{:<24} {:<16} {:<16} {:>10} {:>7.0}%{}",
            p.name, p.primary, p.secondary, lat, r.success_rate, star
        );
    }
    Ok(())
}

async fn run_cli_once(count: usize, as_json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let gateway = servers::detect_local_gateway();
    let mut configs = servers::default_targets(gateway);

    // Try refreshing live Valve CS2 GRU relays quickly
    if let Some(ips) = servers::fetch_valve_gru_relays().await {
        if let Some(ip1) = ips.first() {
            if let Some(t) = configs.iter_mut().find(|t| t.id == "cs2_gru_1") {
                t.host = ip1.clone();
            }
        }
        if let Some(ip2) = ips.get(1) {
            if let Some(t) = configs.iter_mut().find(|t| t.id == "cs2_gru_2") {
                t.host = ip2.clone();
            }
        }
    }

    let mut stats: Vec<TargetStats> = configs.into_iter().map(TargetStats::new).collect();

    if !as_json {
        println!("⚡ NetPulse — Coletando {count} amostras por servidor (Gamers Club, CS2, Valorant e Internet)...\n");
    }

    for round in 0..count {
        let mut handles = Vec::new();
        for (idx, t) in stats.iter().enumerate() {
            let cfg = t.config.clone();
            handles.push(tokio::spawn(async move {
                let outcome = ping::probe_target(&cfg, 1800).await;
                (idx, outcome)
            }));
        }
        for h in handles {
            if let Ok((idx, outcome)) = h.await {
                stats[idx].record_sample(outcome.rtt_ms, &outcome.protocol);
            }
        }
        if round + 1 < count {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    let diagnostic = InternetDiagnostic::evaluate(&stats);
    let interfaces = dns::list_interfaces().await;
    let sys_dns_ms = ping::measure_system_dns_latency().await;

    if as_json {
        let payload = serde_json::json!({
            "diagnostic": diagnostic,
            "system_dns_ms": sys_dns_ms,
            "interfaces": interfaces,
            "targets": stats,
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    println!(
        "{:<22} {:<32} {:<8} {:>9} {:>9} {:>9} {:>8} {:>7}",
        "SERVIDOR", "ENDEREÇO", "PROTO", "MÍN", "MÉDIA", "MÁX", "JITTER", "LOSS%"
    );
    println!("{}", "-".repeat(110));
    for t in &stats {
        let fmt_opt = |v: Option<f64>| {
            v.map(|x| format!("{x:.1}ms"))
                .unwrap_or_else(|| "TIMEOUT".to_string())
        };
        println!(
            "{:<22} {:<32} {:<8} {:>9} {:>9} {:>9} {:>7.1}ms {:>6.1}%",
            t.config.name,
            t.config.host,
            t.last_used_protocol,
            fmt_opt(t.min_ms),
            fmt_opt(t.avg_ms()),
            fmt_opt(t.max_ms),
            t.jitter_ms,
            t.loss_pct()
        );
    }

    println!("\nStatus: {} — {}", diagnostic.status.label(), diagnostic.summary);
    println!("Dica:   {}", diagnostic.tip);
    if let Some(iface) = interfaces.first() {
        let dns_str = if iface.current_dns.is_empty() {
            "Automático (DHCP)".to_string()
        } else {
            iface.current_dns.join(", ")
        };
        let lat = sys_dns_ms
            .map(|ms| format!(" ({ms:.1}ms)"))
            .unwrap_or_default();
        println!("DNS:    {} -> {}{}", iface.name, dns_str, lat);
    }

    Ok(())
}

async fn run_tui(ping_interval_ms: u64) -> Result<(), Box<dyn std::error::Error>> {
    // Ensure terminal is always restored on panic
    let orig_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        orig_hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let (tx, mut rx) = mpsc::unbounded_channel::<AppEvent>();
    let mut app = App::new(tx);
    app.trigger_startup_tasks();
    app.spawn_ping_round();

    let ping_interval = Duration::from_millis(ping_interval_ms);
    let dns_interval = Duration::from_secs(12);
    let mut last_ping = Instant::now();
    let mut last_dns_check = Instant::now();

    let result = loop {
        // Drain all pending background events
        while let Ok(ev) = rx.try_recv() {
            app.handle_event(ev);
        }

        app.clear_expired_notice();
        app.tick_count = app.tick_count.wrapping_add(1);

        if last_ping.elapsed() >= ping_interval {
            app.spawn_ping_round();
            last_ping = Instant::now();
        }

        if last_dns_check.elapsed() >= dns_interval {
            app.refresh_system_dns_latency();
            last_dns_check = Instant::now();
        }

        if let Err(err) = terminal.draw(|f| ui::render(f, &app)) {
            break Err(err.into());
        }

        if event::poll(Duration::from_millis(80))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    handle_key(&mut app, key);
                }
            }
        }

        if app.should_quit {
            break Ok(());
        }
    };

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}

fn handle_key(app: &mut App, key: KeyEvent) {
    // Ctrl+C always quits cleanly
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    // Modal input handling takes priority
    if app.modal != InputModal::None {
        handle_modal_key(app, key);
        return;
    }

    match key.code {
        KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.should_quit = true;
            return;
        }
        KeyCode::Char('1') => {
            app.tab = ActiveTab::Monitor;
            return;
        }
        KeyCode::Char('2') => {
            app.tab = ActiveTab::Burst;
            return;
        }
        KeyCode::Char('3') => {
            app.tab = ActiveTab::Dns;
            return;
        }
        KeyCode::Tab => {
            app.tab = app.tab.next();
            return;
        }
        KeyCode::BackTab => {
            app.tab = app.tab.prev();
            return;
        }
        _ => {}
    }

    match app.tab {
        ActiveTab::Monitor => match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                if app.selected_target > 0 {
                    app.selected_target -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if app.selected_target + 1 < app.targets.len() {
                    app.selected_target += 1;
                }
            }
            KeyCode::Char(' ') => {
                app.paused = !app.paused;
            }
            KeyCode::Char('r') | KeyCode::Char('R') => {
                app.reset_all_stats();
            }
            KeyCode::Char('a') | KeyCode::Char('A') => {
                app.modal = InputModal::AddTarget {
                    name: String::new(),
                    host: String::new(),
                    focus_host: false,
                };
            }
            KeyCode::Char('x') | KeyCode::Delete => {
                app.remove_selected_custom_target();
            }
            _ => {}
        },
        ActiveTab::Burst => match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                if app.burst_selected_target > 0 {
                    app.burst_selected_target -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if app.burst_selected_target + 1 < app.targets.len() {
                    app.burst_selected_target += 1;
                }
            }
            KeyCode::Enter | KeyCode::Char('r') => {
                app.start_burst_test();
            }
            _ => {}
        },
        ActiveTab::Dns => match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                if app.selected_dns > 0 {
                    app.selected_dns -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if app.selected_dns + 1 < app.dns_presets.len() {
                    app.selected_dns += 1;
                }
            }
            KeyCode::Left | KeyCode::Char('h') => {
                if !app.interfaces.is_empty() {
                    app.selected_interface = if app.selected_interface == 0 {
                        app.interfaces.len() - 1
                    } else {
                        app.selected_interface - 1
                    };
                }
            }
            KeyCode::Right | KeyCode::Char('l') => {
                if !app.interfaces.is_empty() {
                    app.selected_interface = (app.selected_interface + 1) % app.interfaces.len();
                }
            }
            KeyCode::Enter => {
                app.apply_selected_dns();
            }
            KeyCode::Char('t') | KeyCode::Char('T') => {
                app.start_dns_benchmark();
            }
            KeyCode::Char('d') | KeyCode::Char('D') => {
                app.apply_dhcp_shortcut();
            }
            KeyCode::Char('f') | KeyCode::Char('F') => {
                app.flush_dns_shortcut();
            }
            KeyCode::Char('r') | KeyCode::Char('R') => {
                app.refresh_interfaces();
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                app.modal = InputModal::CustomDns {
                    primary: String::new(),
                    secondary: String::new(),
                    focus_secondary: false,
                };
            }
            _ => {}
        },
    }
}

fn handle_modal_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => {
            app.modal = InputModal::None;
        }
        KeyCode::Tab | KeyCode::Down | KeyCode::Up => match &mut app.modal {
            InputModal::AddTarget { focus_host, .. } => *focus_host = !*focus_host,
            InputModal::CustomDns {
                focus_secondary, ..
            } => *focus_secondary = !*focus_secondary,
            InputModal::None => {}
        },
        KeyCode::Enter => {
            let current = std::mem::replace(&mut app.modal, InputModal::None);
            match current {
                InputModal::AddTarget {
                    name,
                    host,
                    focus_host,
                } => {
                    if !focus_host && host.trim().is_empty() {
                        // Move to host field if user pressed Enter on name first
                        app.modal = InputModal::AddTarget {
                            name,
                            host,
                            focus_host: true,
                        };
                    } else {
                        app.add_custom_target(name, host);
                    }
                }
                InputModal::CustomDns {
                    primary,
                    secondary,
                    focus_secondary,
                } => {
                    if !focus_secondary && primary.trim().is_empty() {
                        app.modal = InputModal::CustomDns {
                            primary,
                            secondary,
                            focus_secondary: false,
                        };
                    } else {
                        app.apply_custom_dns(primary, secondary);
                    }
                }
                InputModal::None => {}
            }
        }
        KeyCode::Backspace => match &mut app.modal {
            InputModal::AddTarget {
                name,
                host,
                focus_host,
            } => {
                if *focus_host {
                    host.pop();
                } else {
                    name.pop();
                }
            }
            InputModal::CustomDns {
                primary,
                secondary,
                focus_secondary,
            } => {
                if *focus_secondary {
                    secondary.pop();
                } else {
                    primary.pop();
                }
            }
            InputModal::None => {}
        },
        KeyCode::Char(c) => match &mut app.modal {
            InputModal::AddTarget {
                name,
                host,
                focus_host,
            } => {
                if *focus_host {
                    if host.len() < 64 && !c.is_whitespace() {
                        host.push(c);
                    }
                } else if name.len() < 32 {
                    name.push(c);
                }
            }
            InputModal::CustomDns {
                primary,
                secondary,
                focus_secondary,
            } => {
                if c.is_ascii_digit() || c == '.' {
                    if *focus_secondary {
                        if secondary.len() < 15 {
                            secondary.push(c);
                        }
                    } else if primary.len() < 15 {
                        primary.push(c);
                    }
                }
            }
            InputModal::None => {}
        },
        _ => {}
    }
}
