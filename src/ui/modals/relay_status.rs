use crate::config::ProviderRegistry;
use crate::core::app::App;
use crate::tui::theme::ThemeExt;
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Row, Table},
    Frame,
};

/// Helper to center a rect with given width and height percentages
pub fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

pub fn draw_relay_status_modal(f: &mut Frame<'_>, app: &App) {
    if !app.view.relay_status_visible {
        return;
    }
    render_relay_status_modal(f, app);
}

fn render_relay_status_modal(f: &mut Frame<'_>, app: &App) {

    let theme = &app.user_config.theme;
    let area = centered_rect(80, 80, f.area());
    f.render_widget(Clear, area);

    let main_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.selected.into()))
        .style(theme.base_style())
        .title(Span::styled(
            " EchoVena — Provider & Lossless Relay Health (Press '\\' or 'Esc' to close) ",
            Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD),
        ));
    f.render_widget(main_block, area);

    let inner_area = Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width.saturating_sub(4),
        height: area.height.saturating_sub(2),
    };

    let registry = ProviderRegistry::load_or_create_default().unwrap_or_default();
    let audio_height = (registry.audio_providers.len() as u16)
        .saturating_add(4)
        .clamp(6, 12);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),            // Telemetry summary banner
            Constraint::Length(audio_height), // Audio Providers table
            Constraint::Min(6),               // Lyric Providers table
            Constraint::Length(1),            // Footer hotkeys
        ])
        .split(inner_area);

    // 1. Telemetry Summary Banner
    let summary_lines = vec![
        Line::from(vec![
            Span::styled(" [Lossless Engine: Active] ", Style::default().fg(theme.hovered.into()).add_modifier(Modifier::BOLD)),
            Span::raw(" "),
            Span::styled(" [Concurrency: Semaphore(1)] ", Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD)),
            Span::raw(" "),
            Span::styled(format!(" [Timeout: {}ms] ", registry.waterfall_timeout_ms), Style::default().fg(theme.hint.into())),
            Span::raw(" "),
            Span::styled(" [Queue: Idle / Position: #0] ", Style::default().fg(theme.header.into())),
        ]),
        Line::from(vec![
            Span::styled(format!(" Quality: {} ", app.user_config.lossless_relay.prefer_quality), Style::default().fg(theme.selected.into())),
            Span::raw(" | "),
            Span::styled(format!(" Atmos Excluded: {} ", app.user_config.lossless_relay.exclude_dolby_atmos), Style::default().fg(theme.inactive.into())),
            Span::raw(" | "),
            Span::styled(format!(" Pre-resolve: {}s ", app.user_config.lossless_relay.pre_resolve_next_track_seconds), Style::default().fg(theme.inactive.into())),
            Span::raw(" | "),
            Span::styled(format!(" Auth Mode: {} ", app.user_config.lossless_relay.auth_mode), Style::default().fg(theme.inactive.into())),
        ]),
    ];
    let summary_para = Paragraph::new(summary_lines).block(Block::default().borders(Borders::BOTTOM));
    f.render_widget(summary_para, chunks[0]);

    // 2. Audio Providers Table
    let audio_header = Row::new(vec![
        "Pri",
        "ID",
        "Provider Type",
        "Status",
        "Formats",
        "Target Endpoint",
    ])
    .style(Style::default().fg(theme.header.into()).add_modifier(Modifier::BOLD))
    .bottom_margin(1);

    let mut audio_rows = Vec::new();
    for p in &registry.audio_providers {
        let missing_env = p
            .password_env
            .as_deref()
            .or(p.token_env.as_deref())
            .is_some_and(|var| {
                !std::env::var(var)
                    .map(|v| !v.trim().is_empty())
                    .unwrap_or(false)
            });
        let status_span = if !p.enabled {
            Span::styled("Disabled", Style::default().fg(theme.inactive.into()))
        } else if missing_env {
            Span::styled("No Env", Style::default().fg(theme.hint.into()))
        } else {
            Span::styled("Active", Style::default().fg(theme.hovered.into()))
        };
        let base_endpoint = p
            .base_url
            .as_deref()
            .or(p.playback_url.as_deref())
            .unwrap_or("builtin CLI");
        let endpoint = if p.fallback_urls.is_empty() {
            base_endpoint.to_string()
        } else {
            format!("{} (+{} fallback)", base_endpoint, p.fallback_urls.len())
        };
        let formats = if p.supported_formats.is_empty() {
            "-".to_string()
        } else {
            p.supported_formats.join(", ")
        };

        audio_rows.push(Row::new(vec![
            Span::raw(p.priority.to_string()),
            Span::styled(&p.id, Style::default().add_modifier(Modifier::BOLD)),
            Span::raw(&p.provider_type),
            status_span,
            Span::raw(formats),
            Span::styled(endpoint, Style::default().fg(theme.selected.into())),
        ]));
    }

    let audio_table = Table::new(
        audio_rows,
        [
            Constraint::Length(4),
            Constraint::Length(22),
            Constraint::Length(18),
            Constraint::Length(10),
            Constraint::Length(24),
            Constraint::Min(20),
        ],
    )
    .header(audio_header)
    .block(
        Block::default()
            .title(Span::styled(" Lossless Audio Relays (Priority Waterfall) ", Style::default().add_modifier(Modifier::BOLD)))
            .borders(Borders::BOTTOM),
    );
    f.render_widget(audio_table, chunks[1]);

    // 3. Lyric Providers Table
    let lyric_header = Row::new(vec!["Pri", "ID", "Provider Type", "Status", "Base URL"])
        .style(Style::default().fg(theme.header.into()).add_modifier(Modifier::BOLD))
        .bottom_margin(1);

    let mut lyric_rows = Vec::new();
    for p in &registry.lyric_providers {
        let status_span = if p.enabled {
            Span::styled("Active", Style::default().fg(theme.hovered.into()))
        } else {
            Span::styled("Disabled", Style::default().fg(theme.inactive.into()))
        };

        lyric_rows.push(Row::new(vec![
            Span::raw(p.priority.to_string()),
            Span::styled(&p.id, Style::default().add_modifier(Modifier::BOLD)),
            Span::raw(&p.provider_type),
            status_span,
            Span::styled(&p.base_url, Style::default().fg(theme.selected.into())),
        ]));
    }

    let lyric_table = Table::new(
        lyric_rows,
        [
            Constraint::Length(4),
            Constraint::Length(32),
            Constraint::Length(24),
            Constraint::Length(10),
            Constraint::Min(25),
        ],
    )
    .header(lyric_header)
    .block(
        Block::default()
            .title(Span::styled(" Multi-Source Karaoke & Lyrics Waterfall ", Style::default().add_modifier(Modifier::BOLD))),
    );
    f.render_widget(lyric_table, chunks[2]);

    // 4. Footer Hotkeys
    let footer_text = Line::from(vec![
        Span::styled(" [\\] / [Alt+r] ", Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD)),
        Span::raw("Toggle Health Modal  "),
        Span::styled(" [Esc] / [q] ", Style::default().fg(theme.hint.into()).add_modifier(Modifier::BOLD)),
        Span::raw("Close Modal  "),
        Span::styled(" [providers.json] ", Style::default().fg(theme.header.into()).add_modifier(Modifier::BOLD)),
        Span::raw("Dynamic hot-swap enabled"),
    ]);
    let footer_para = Paragraph::new(footer_text).alignment(Alignment::Center);
    f.render_widget(footer_para, chunks[3]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_centered_rect_math() {
        let parent = Rect {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
        };
        let centered = centered_rect(80, 60, parent);
        assert_eq!(centered.width, 80);
        assert_eq!(centered.height, 60);
        assert_eq!(centered.x, 10);
        assert_eq!(centered.y, 20);
    }

    #[test]
    fn test_draw_relay_status_modal_renders_without_panic() {
        use ratatui::{backend::TestBackend, Terminal};

        let app = App::default();
        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| render_relay_status_modal(f, &app)).unwrap();

        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("Provider & Lossless Relay Health"));
        assert!(text.contains("[\\] / [Alt+r]"));
    }
}
