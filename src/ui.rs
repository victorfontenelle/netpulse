use crate::app::{ActiveTab, App, InputModal, NoticeLevel};
use netpulse::models::{InternetStatus, PingQuality, TargetCategory};
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Axis, Block, Borders, Cell, Chart, Clear, Dataset, Gauge, GraphType, Paragraph, Row, Sparkline,
    Table, Tabs, Wrap,
};
use ratatui::Frame;

const ACCENT: Color = Color::Cyan;
const GREEN: Color = Color::Green;
const YELLOW: Color = Color::Yellow;
const RED: Color = Color::Red;
const MUTED: Color = Color::DarkGray;
const SURFACE_HIGHLIGHT: Color = Color::Rgb(30, 41, 59);

pub fn render(frame: &mut Frame, app: &App) {
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Top header & tabs
            Constraint::Length(3), // Health & DNS summary bar
            Constraint::Min(12),   // Active tab body
            Constraint::Length(if app.notice.is_some() { 2 } else { 0 }),
            Constraint::Length(2), // Keybindings footer
        ])
        .split(frame.area());

    render_header(frame, app, root[0]);
    render_status_strip(frame, app, root[1]);

    match app.tab {
        ActiveTab::Monitor => render_monitor_tab(frame, app, root[2]),
        ActiveTab::Burst => render_burst_tab(frame, app, root[2]),
        ActiveTab::Dns => render_dns_tab(frame, app, root[2]),
    }

    if app.notice.is_some() {
        render_notice(frame, app, root[3]);
    }
    render_footer(frame, app, root[4]);

    if app.modal != InputModal::None {
        render_modal(frame, app);
    }
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(30), Constraint::Min(30)])
        .split(area);

    let state_tag = if app.paused {
        Span::styled(" PAUSADO ", Style::default().fg(Color::Black).bg(YELLOW).add_modifier(Modifier::BOLD))
    } else {
        let spinner = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        let ch = spinner[(app.tick_count as usize) % spinner.len()];
        Span::styled(format!(" {ch} AO VIVO "), Style::default().fg(Color::Black).bg(GREEN).add_modifier(Modifier::BOLD))
    };

    let brand = Paragraph::new(Line::from(vec![
        Span::styled(" ⚡ NETPULSE ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        state_tag,
    ]))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(MUTED)),
    );
    frame.render_widget(brand, chunks[0]);

    let titles = vec![
        Line::from(" [1] Monitor ao Vivo "),
        Line::from(" [2] Teste de Perda (Burst) "),
        Line::from(" [3] Trocar DNS & Benchmark "),
    ];
    let tabs = Tabs::new(titles)
        .select(app.tab.index())
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(MUTED))
                .title(" Navegação (Tab / 1-3) "),
        )
        .highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        );
    frame.render_widget(tabs, chunks[1]);
}

fn render_status_strip(frame: &mut Frame, app: &App, area: Rect) {
    let diag = app.diagnostic();
    let (badge_bg, badge_fg) = match diag.status {
        InternetStatus::Checking => (Color::DarkGray, Color::White),
        InternetStatus::OnlineExcellent => (GREEN, Color::Black),
        InternetStatus::OnlineGood => (Color::LightGreen, Color::Black),
        InternetStatus::Unstable => (YELLOW, Color::Black),
        InternetStatus::Offline => (RED, Color::White),
    };

    let dns_ms = app
        .system_dns_ms
        .map(|ms| format!("{ms:.0}ms"))
        .unwrap_or_else(|| "...".to_string());

    let line = Line::from(vec![
        Span::styled(
            format!(" {} ", diag.status.label()),
            Style::default()
                .bg(badge_bg)
                .fg(badge_fg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(diag.summary, Style::default().fg(Color::White)),
        Span::styled("  │  ", Style::default().fg(MUTED)),
        Span::styled("DNS: ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Span::styled(app.current_dns_summary(), Style::default().fg(Color::White)),
        Span::styled(format!(" ({dns_ms})"), Style::default().fg(MUTED)),
    ]);

    let bar = Paragraph::new(line).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(MUTED))
            .title(" Saúde da Internet "),
    );
    frame.render_widget(bar, area);
}

fn render_monitor_tab(frame: &mut Frame, app: &App, area: Rect) {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);

    render_targets_table(frame, app, vertical[0]);

    let bottom = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(65), Constraint::Percentage(35)])
        .split(vertical[1]);

    render_selected_chart(frame, app, bottom[0]);
    render_selected_details(frame, app, bottom[1]);
}

fn render_targets_table(frame: &mut Frame, app: &App, area: Rect) {
    let header_cells = [
        "Tipo", "Servidor", "Endereço", "Proto", "Atual", "Média", "Min/Max", "Jitter", "Loss%",
        "Env", "Status",
    ]
    .into_iter()
    .map(|h| Cell::from(h).style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)));

    let header = Row::new(header_cells).height(1).bottom_margin(1);

    let rows = app.targets.iter().enumerate().map(|(idx, t)| {
        let selected = idx == app.selected_target;
        let q = t.quality();
        let q_color = quality_color(q);
        let cat_color = match t.config.category {
            TargetCategory::Game => Color::Magenta,
            TargetCategory::Internet => ACCENT,
            TargetCategory::Local => Color::Blue,
            TargetCategory::Custom => YELLOW,
        };

        let last_str = match t.last_ms {
            Some(ms) => format!("{ms:.1} ms"),
            None if t.sent == 0 => "...".to_string(),
            None => "TIMEOUT".to_string(),
        };
        let avg_str = t
            .avg_ms()
            .map(|v| format!("{v:.1} ms"))
            .unwrap_or_else(|| "-".to_string());
        let minmax_str = match (t.min_ms, t.max_ms) {
            (Some(mn), Some(mx)) => format!("{mn:.0}/{mx:.0}"),
            _ => "-".to_string(),
        };
        let jitter_str = if t.received >= 2 {
            format!("{:.1} ms", t.jitter_ms)
        } else {
            "-".to_string()
        };
        let loss = t.loss_pct();
        let loss_style = if loss == 0.0 {
            Style::default().fg(GREEN)
        } else if loss < 3.0 {
            Style::default().fg(YELLOW).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(RED).add_modifier(Modifier::BOLD)
        };

        let ping_style = match t.last_ms {
            Some(ms) => Style::default().fg(ping_color(ms)).add_modifier(Modifier::BOLD),
            None if t.sent > 0 => Style::default().fg(RED).add_modifier(Modifier::BOLD),
            None => Style::default().fg(MUTED),
        };

        let row_style = if selected {
            Style::default().bg(SURFACE_HIGHLIGHT)
        } else {
            Style::default()
        };

        let prefix = if selected { "▸ " } else { "  " };

        Row::new(vec![
            Cell::from(t.config.category.label()).style(Style::default().fg(cat_color).add_modifier(Modifier::BOLD)),
            Cell::from(format!("{prefix}{}", t.config.name)).style(Style::default().fg(Color::White).add_modifier(if selected { Modifier::BOLD } else { Modifier::empty() })),
            Cell::from(t.config.host.clone()).style(Style::default().fg(Color::Gray)),
            Cell::from(t.last_used_protocol.clone()).style(Style::default().fg(MUTED)),
            Cell::from(last_str).style(ping_style),
            Cell::from(avg_str),
            Cell::from(minmax_str).style(Style::default().fg(Color::Gray)),
            Cell::from(jitter_str),
            Cell::from(format!("{loss:.1}%")).style(loss_style),
            Cell::from(format!("{}", t.sent)).style(Style::default().fg(MUTED)),
            Cell::from(format!("● {}", q.label())).style(Style::default().fg(q_color)),
        ])
        .style(row_style)
    });

    let widths = [
        Constraint::Length(7),
        Constraint::Length(22),
        Constraint::Min(22),
        Constraint::Length(9),
        Constraint::Length(10),
        Constraint::Length(9),
        Constraint::Length(9),
        Constraint::Length(9),
        Constraint::Length(7),
        Constraint::Length(5),
        Constraint::Length(12),
    ];

    let table = Table::new(rows, widths).header(header).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT))
            .title(" Servidores Monitorados (↑/↓ selecionar • 'a' adicionar IP • 'r' zerar) "),
    );

    frame.render_widget(table, area);
}

fn render_selected_chart(frame: &mut Frame, app: &App, area: Rect) {
    let Some(target) = app.targets.get(app.selected_target) else {
        return;
    };

    let points: Vec<(f64, f64)> = target
        .history
        .iter()
        .enumerate()
        .filter_map(|(i, sample)| sample.map(|ms| (i as f64, ms)))
        .collect();

    if points.is_empty() {
        let placeholder = Paragraph::new("Aguardando pacotes para desenhar o gráfico de latência...")
            .alignment(Alignment::Center)
            .style(Style::default().fg(MUTED))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(MUTED))
                    .title(format!(" Histórico de Ping — {} ", target.config.name)),
            );
        frame.render_widget(placeholder, area);
        return;
    }

    let max_val = points
        .iter()
        .map(|(_, y)| *y)
        .fold(10.0_f64, f64::max);
    let y_max = (max_val * 1.25).ceil().max(20.0);
    let x_max = (target.history.len().max(10) - 1) as f64;

    let color = ping_color(target.avg_ms().unwrap_or(50.0));
    let dataset = Dataset::default()
        .name(format!("{} ({})", target.config.name, target.config.host))
        .marker(symbols::Marker::Braille)
        .graph_type(GraphType::Line)
        .style(Style::default().fg(color))
        .data(&points);

    let y_mid = y_max / 2.0;
    let chart = Chart::new(vec![dataset])
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(MUTED))
                .title(format!(
                    " Latência em Tempo Real — {} ({}) ",
                    target.config.name, target.config.region
                )),
        )
        .x_axis(
            Axis::default()
                .style(Style::default().fg(MUTED))
                .bounds([0.0, x_max])
                .labels(vec![
                    Span::raw(format!("-{}s", target.history.len())),
                    Span::raw("Agora"),
                ]),
        )
        .y_axis(
            Axis::default()
                .style(Style::default().fg(MUTED))
                .bounds([0.0, y_max])
                .labels(vec![
                    Span::raw("0ms"),
                    Span::raw(format!("{y_mid:.0}ms")),
                    Span::raw(format!("{y_max:.0}ms")),
                ]),
        );

    frame.render_widget(chart, area);
}

fn render_selected_details(frame: &mut Frame, app: &App, area: Rect) {
    let Some(target) = app.targets.get(app.selected_target) else {
        return;
    };
    let diag = app.diagnostic();

    let spark_data: Vec<u64> = target
        .history
        .iter()
        .map(|s| s.map(|ms| ms.round() as u64).unwrap_or(0))
        .collect();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(4)])
        .split(area);

    let avg = target
        .avg_ms()
        .map(|v| format!("{v:.1} ms"))
        .unwrap_or_else(|| "-".to_string());
    let min = target
        .min_ms
        .map(|v| format!("{v:.1} ms"))
        .unwrap_or_else(|| "-".to_string());
    let max = target
        .max_ms
        .map(|v| format!("{v:.1} ms"))
        .unwrap_or_else(|| "-".to_string());

    let lines = vec![
        Line::from(vec![
            Span::styled("Alvo: ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(&target.config.name, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            Span::styled(format!(" ({})", target.config.region), Style::default().fg(MUTED)),
        ]),
        Line::from(vec![
            Span::styled("Host: ", Style::default().fg(ACCENT)),
            Span::raw(&target.config.host),
            Span::styled(format!("  [{}]", target.last_used_protocol), Style::default().fg(MUTED)),
        ]),
        Line::from(vec![
            Span::styled("Ping: ", Style::default().fg(ACCENT)),
            Span::raw(format!("Min {min}  │  Méd {avg}  │  Máx {max}")),
        ]),
        Line::from(vec![
            Span::styled("Estabilidade: ", Style::default().fg(ACCENT)),
            Span::raw(format!(
                "Jitter {:.1}ms  │  Loss {:.1}% ({}/{})",
                target.jitter_ms,
                target.loss_pct(),
                target.lost,
                target.sent
            )),
        ]),
        Line::from(""),
        Line::from(Span::styled(&target.config.note, Style::default().fg(Color::Gray))),
        Line::from(""),
        Line::from(vec![
            Span::styled("Diagnóstico: ", Style::default().fg(YELLOW).add_modifier(Modifier::BOLD)),
            Span::styled(diag.tip, Style::default().fg(Color::White)),
        ]),
    ];

    let info = Paragraph::new(lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(MUTED))
            .title(" Detalhes & Diagnóstico "),
    );
    frame.render_widget(info, chunks[0]);

    let spark = Sparkline::default()
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(MUTED))
                .title(" Pulso recente (0 = perda) "),
        )
        .data(&spark_data)
        .style(Style::default().fg(ping_color(target.avg_ms().unwrap_or(40.0))));
    frame.render_widget(spark, chunks[1]);
}

fn render_burst_tab(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(35), Constraint::Percentage(65)])
        .split(area);

    // Left: target selector
    let rows = app.targets.iter().enumerate().map(|(i, t)| {
        let selected = i == app.burst_selected_target;
        let prefix = if selected { "▸ " } else { "  " };
        Row::new(vec![
            Cell::from(format!("{prefix}{}", t.config.name)).style(Style::default().fg(Color::White)),
            Cell::from(t.config.host.clone()).style(Style::default().fg(MUTED)),
        ])
        .style(if selected {
            Style::default().bg(SURFACE_HIGHLIGHT).add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        })
    });

    let left_table = Table::new(rows, [Constraint::Percentage(55), Constraint::Percentage(45)])
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(ACCENT))
                .title(" Escolha o Servidor (↑/↓ • Enter iniciar) "),
        );
    frame.render_widget(left_table, chunks[0]);

    // Right: burst results & timeline
    let right = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Length(7), Constraint::Min(6)])
        .split(chunks[1]);

    if let Some(ref burst) = app.burst_result {
        let ratio = (burst.completed as f64 / burst.total_packets.max(1) as f64).clamp(0.0, 1.0);
        let gauge_color = if burst.loss_pct() > 0.0 {
            RED
        } else if burst.finished {
            GREEN
        } else {
            ACCENT
        };
        let gauge = Gauge::default()
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(MUTED))
                    .title(format!(
                        " Progresso — {} ({}) [{}] ",
                        burst.target_name, burst.target_host, burst.protocol_used
                    )),
            )
            .gauge_style(Style::default().fg(gauge_color))
            .ratio(ratio)
            .label(format!("{}/{} pacotes", burst.completed, burst.total_packets));
        frame.render_widget(gauge, right[0]);

        let avg = burst
            .avg_ms()
            .map(|v| format!("{v:.1} ms"))
            .unwrap_or_else(|| "-".to_string());
        let min = burst
            .min_ms()
            .map(|v| format!("{v:.1} ms"))
            .unwrap_or_else(|| "-".to_string());
        let max = burst
            .max_ms()
            .map(|v| format!("{v:.1} ms"))
            .unwrap_or_else(|| "-".to_string());
        let loss = burst.loss_pct();
        let jitter = burst.jitter_ms();
        let spikes = burst.spikes_count();

        let (verdict, verdict_color) = if !burst.finished {
            ("Testando rajada de pacotes...", ACCENT)
        } else if loss >= 5.0 {
            ("CRÍTICO: Perda severa de pacotes! Você terá rollbacks/teleporte no jogo.", RED)
        } else if loss > 0.0 {
            ("ATENÇÃO: Micro-perda detectada! Pode causar falha no registro de tiros.", YELLOW)
        } else if jitter >= 15.0 || spikes >= 3 {
            ("OSCILAÇÃO: 0% loss, mas jitter/spikes altos — verifique Wi-Fi ou downloads.", YELLOW)
        } else {
            ("PERFEITO: 0% de perda e latência super estável para partidas competitivas!", GREEN)
        };

        let metrics = Paragraph::new(vec![
            Line::from(vec![
                Span::styled("Recebidos: ", Style::default().fg(ACCENT)),
                Span::raw(format!("{}  │  ", burst.received())),
                Span::styled("Perdidos: ", Style::default().fg(if burst.lost() > 0 { RED } else { GREEN })),
                Span::styled(
                    format!("{} ({loss:.1}%)  │  ", burst.lost()),
                    Style::default().fg(if burst.lost() > 0 { RED } else { GREEN }).add_modifier(Modifier::BOLD),
                ),
                Span::styled("Spikes: ", Style::default().fg(ACCENT)),
                Span::raw(format!("{spikes}")),
            ]),
            Line::from(vec![
                Span::styled("Ping: ", Style::default().fg(ACCENT)),
                Span::raw(format!("Min {min}  │  Média {avg}  │  Máx {max}  │  Jitter {jitter:.1} ms")),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                verdict,
                Style::default().fg(verdict_color).add_modifier(Modifier::BOLD),
            )),
        ])
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(MUTED))
                .title(" Resultado do Teste de Perda "),
        );
        frame.render_widget(metrics, right[1]);

        // Visual packet-by-packet strip
        let avg_num = burst.avg_ms().unwrap_or(50.0);
        let spike_thresh = (avg_num * 1.5).max(avg_num + 20.0);
        let mut spans: Vec<Span> = Vec::new();
        for (i, sample) in burst.samples.iter().enumerate() {
            match sample {
                Some(ms) if *ms > spike_thresh => {
                    spans.push(Span::styled(
                        format!("#{:02}:{:.0}ms▲ ", i + 1, ms),
                        Style::default().fg(YELLOW),
                    ));
                }
                Some(ms) => {
                    spans.push(Span::styled(
                        format!("#{:02}:{:.0}ms ", i + 1, ms),
                        Style::default().fg(GREEN),
                    ));
                }
                None => {
                    spans.push(Span::styled(
                        format!("#{:02}:LOSS✕ ", i + 1),
                        Style::default().fg(RED).add_modifier(Modifier::BOLD),
                    ));
                }
            }
        }
        let timeline = Paragraph::new(Line::from(spans))
            .wrap(Wrap { trim: true })
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(MUTED))
                    .title(" Pacote a Pacote (Verde = OK • ▲ Amarelo = Spike • ✕ Vermelho = Perda) "),
            );
        frame.render_widget(timeline, right[2]);
    } else {
        let intro = Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                "Teste Intensivo de Perda de Pacotes (Burst)",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from("Envia uma rajada rápida de 25 pacotes seguidos para detectar:"),
            Line::from("  • Micro-perdas (Packet Loss) que causam engasgos em CS2, GC e Valorant"),
            Line::from("  • Spikes repentinos de latência e Jitter alto"),
            Line::from(""),
            Line::from(Span::styled(
                "Selecione um servidor à esquerda e pressione [Enter] para começar!",
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
            )),
        ])
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(MUTED))
                .title(" Como Funciona "),
        );
        frame.render_widget(intro, chunks[1]);
    }
}

fn render_dns_tab(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(4), Constraint::Min(10), Constraint::Length(4)])
        .split(area);

    // Interface selector box
    let iface_text = match app.current_interface() {
        Some(iface) => {
            let dns_str = if iface.current_dns.is_empty() {
                "Automático (DHCP)".to_string()
            } else {
                iface.current_dns.join(" / ")
            };
            let multi_hint = if app.interfaces.len() > 1 {
                format!(
                    "  ({}/{} — use ←/→ para trocar placa)",
                    app.selected_interface + 1,
                    app.interfaces.len()
                )
            } else {
                String::new()
            };
            vec![
                Line::from(vec![
                    Span::styled("Placa de Rede: ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
                    Span::styled(&iface.name, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
                    Span::styled(multi_hint, Style::default().fg(MUTED)),
                ]),
                Line::from(vec![
                    Span::styled("DNS Atual:     ", Style::default().fg(ACCENT)),
                    Span::styled(dns_str, Style::default().fg(GREEN)),
                ]),
            ]
        }
        None => vec![Line::from("Nenhuma interface de rede encontrada.")],
    };

    let iface_panel = Paragraph::new(iface_text).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(MUTED))
            .title(" Interface de Rede Ativa "),
    );
    frame.render_widget(iface_panel, chunks[0]);

    // DNS presets table
    let fastest_id = app.fastest_dns_preset_id();
    let header = Row::new([
        Cell::from("Provedor DNS").style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Cell::from("Primário").style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Cell::from("Secundário").style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Cell::from("Benchmark").style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Cell::from("Descrição").style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
    ])
    .height(1)
    .bottom_margin(1);

    let rows = app.dns_presets.iter().enumerate().map(|(i, p)| {
        let selected = i == app.selected_dns;
        let prefix = if selected { "▸ " } else { "  " };

        let (bench_str, bench_style) = if p.is_dhcp {
            ("Provedor".to_string(), Style::default().fg(MUTED))
        } else if let Some(res) = app.dns_bench_results.get(&p.id) {
            match res.latency_ms {
                Some(ms) => {
                    let is_best = fastest_id.as_deref() == Some(p.id.as_str());
                    if is_best {
                        (
                            format!("★ {ms:.1} ms"),
                            Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
                        )
                    } else {
                        (format!("{ms:.1} ms"), Style::default().fg(ping_color(ms)))
                    }
                }
                None => ("Timeout".to_string(), Style::default().fg(RED)),
            }
        } else if app.dns_bench_running {
            ("Testando...".to_string(), Style::default().fg(YELLOW))
        } else {
            ("Pressione 't'".to_string(), Style::default().fg(MUTED))
        };

        Row::new(vec![
            Cell::from(format!("{prefix}{}", p.name)).style(Style::default().fg(Color::White)),
            Cell::from(p.primary.clone()).style(Style::default().fg(ACCENT)),
            Cell::from(p.secondary.clone()).style(Style::default().fg(Color::Gray)),
            Cell::from(bench_str).style(bench_style),
            Cell::from(p.description.clone()).style(Style::default().fg(Color::Gray)),
        ])
        .style(if selected {
            Style::default().bg(SURFACE_HIGHLIGHT).add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        })
    });

    let widths = [
        Constraint::Length(28),
        Constraint::Length(16),
        Constraint::Length(17),
        Constraint::Length(14),
        Constraint::Min(28),
    ];

    let table = Table::new(rows, widths).header(header).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT))
            .title(" Servidores DNS — [Enter] Aplicar • [t] Benchmark • [c] Personalizado • [d] DHCP • [f] Flush Cache "),
    );
    frame.render_widget(table, chunks[1]);

    let note = Paragraph::new(vec![
        Line::from(vec![
            Span::styled("Dica: ", Style::default().fg(YELLOW).add_modifier(Modifier::BOLD)),
            Span::raw("No Windows, execute o NetPulse como "),
            Span::styled("Administrador", Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            Span::raw(" para alterar o DNS. No Linux/macOS, use "),
            Span::styled("sudo", Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            Span::raw(". Pressione [t] antes para descobrir qual DNS responde mais rápido na sua internet!"),
        ]),
    ])
    .wrap(Wrap { trim: true })
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(MUTED))
            .title(" Observação "),
    );
    frame.render_widget(note, chunks[2]);
}

fn render_notice(frame: &mut Frame, app: &App, area: Rect) {
    let Some(ref notice) = app.notice else {
        return;
    };
    let (bg, fg, icon) = match notice.level {
        NoticeLevel::Info => (Color::Blue, Color::White, "ℹ"),
        NoticeLevel::Success => (GREEN, Color::Black, "✓"),
        NoticeLevel::Error => (RED, Color::White, "✖"),
    };
    let banner = Paragraph::new(Line::from(vec![
        Span::styled(
            format!(" {icon} {} ", notice.message),
            Style::default().bg(bg).fg(fg).add_modifier(Modifier::BOLD),
        ),
    ]));
    frame.render_widget(banner, area);
}

fn render_footer(frame: &mut Frame, app: &App, area: Rect) {
    let shortcuts = match app.tab {
        ActiveTab::Monitor => {
            " [Tab/1-3] Abas │ [↑/↓] Selecionar │ [Espaço] Pausar │ [a] Adicionar IP │ [x] Remover custom │ [r] Zerar │ [q] Sair "
        }
        ActiveTab::Burst => {
            " [Tab/1-3] Abas │ [↑/↓] Escolher alvo │ [Enter] Iniciar rajada (25 pcts) │ [q] Sair "
        }
        ActiveTab::Dns => {
            " [Tab/1-3] Abas │ [←/→] Placa │ [↑/↓] DNS │ [Enter] Aplicar │ [t] Benchmark │ [c] Custom │ [d] DHCP │ [f] Flush │ [q] Sair "
        }
    };

    let footer = Paragraph::new(shortcuts)
        .style(Style::default().fg(Color::Gray))
        .alignment(Alignment::Center);
    frame.render_widget(footer, area);
}

fn render_modal(frame: &mut Frame, app: &App) {
    let area = centered_rect(58, 11, frame.area());
    frame.render_widget(Clear, area);

    match &app.modal {
        InputModal::AddTarget {
            name,
            host,
            focus_host,
        } => {
            let name_style = if !focus_host {
                Style::default().fg(Color::Black).bg(ACCENT)
            } else {
                Style::default().fg(Color::White)
            };
            let host_style = if *focus_host {
                Style::default().fg(Color::Black).bg(ACCENT)
            } else {
                Style::default().fg(Color::White)
            };

            let lines = vec![
                Line::from("Adicione um IP de partida, servidor ou roteador (ex: 45.164.124.10 ou host:443):"),
                Line::from(""),
                Line::from(vec![
                    Span::styled("Nome (opcional): ", Style::default().fg(ACCENT)),
                    Span::styled(format!(" {name}_ "), name_style),
                ]),
                Line::from(""),
                Line::from(vec![
                    Span::styled("IP ou Host:      ", Style::default().fg(ACCENT)),
                    Span::styled(format!(" {host}_ "), host_style),
                ]),
                Line::from(""),
                Line::from(Span::styled(
                    "[Tab] Trocar campo  •  [Enter] Salvar  •  [Esc] Cancelar",
                    Style::default().fg(MUTED),
                )),
            ];

            let popup = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(ACCENT))
                    .title(" Adicionar Servidor Personalizado "),
            );
            frame.render_widget(popup, area);
        }
        InputModal::CustomDns {
            primary,
            secondary,
            focus_secondary,
        } => {
            let p_style = if !focus_secondary {
                Style::default().fg(Color::Black).bg(ACCENT)
            } else {
                Style::default().fg(Color::White)
            };
            let s_style = if *focus_secondary {
                Style::default().fg(Color::Black).bg(ACCENT)
            } else {
                Style::default().fg(Color::White)
            };

            let lines = vec![
                Line::from("Informe os endereços IPv4 do DNS desejado (ex: 1.1.1.1 e 1.0.0.1):"),
                Line::from(""),
                Line::from(vec![
                    Span::styled("DNS Primário:             ", Style::default().fg(ACCENT)),
                    Span::styled(format!(" {primary}_ "), p_style),
                ]),
                Line::from(""),
                Line::from(vec![
                    Span::styled("DNS Secundário (opcional):", Style::default().fg(ACCENT)),
                    Span::styled(format!(" {secondary}_ "), s_style),
                ]),
                Line::from(""),
                Line::from(Span::styled(
                    "[Tab] Trocar campo  •  [Enter] Aplicar DNS  •  [Esc] Cancelar",
                    Style::default().fg(MUTED),
                )),
            ];

            let popup = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(ACCENT))
                    .title(" Definir DNS Personalizado "),
            );
            frame.render_widget(popup, area);
        }
        InputModal::None => {}
    }
}

fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(height.min(area.height)),
            Constraint::Min(0),
        ])
        .split(area);

    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1]);

    horizontal[1]
}

fn ping_color(ms: f64) -> Color {
    if ms <= 35.0 {
        GREEN
    } else if ms <= 75.0 {
        YELLOW
    } else {
        RED
    }
}

fn quality_color(q: PingQuality) -> Color {
    match q {
        PingQuality::Waiting => MUTED,
        PingQuality::Excellent => GREEN,
        PingQuality::Good => Color::LightGreen,
        PingQuality::Fair => YELLOW,
        PingQuality::Poor | PingQuality::Offline => RED,
    }
}
