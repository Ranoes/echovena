use crate::core::app::{ActiveBlock, App};
use ratatui::{
  layout::{Constraint, Layout, Rect},
  style::{Modifier, Style},
  text::{Line, Span},
  widgets::{Block, BorderType, Borders, List, ListItem, Paragraph, Wrap},
  Frame,
};

use super::util::{get_color, hint_span};

pub fn draw_playlist_sync(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  let current_route = app.get_current_route();
  let highlight_state = (
    current_route.active_block == ActiveBlock::PlaylistSync,
    current_route.hovered_block == ActiveBlock::PlaylistSync,
  );
  let [settings_area, playlists_area, help_area] = layout_chunk.layout(&Layout::vertical([
    Constraint::Length(10),
    Constraint::Min(6),
    Constraint::Length(1),
  ]));

  // 1. Settings & Platform Authentication Status Area
  draw_sync_settings(f, app, settings_area, highlight_state);

  // 2. Synced Cloud Playlists (SQLite Cache)
  draw_synced_playlists(f, app, playlists_area, highlight_state);

  // 3. Bottom Help & Action Bar
  draw_help_bar(f, app, help_area);
}

fn draw_sync_settings(f: &mut Frame<'_>, app: &App, area: Rect, highlight_state: (bool, bool)) {
  let theme = app.user_config.theme;
  let oauth_connected = app.spotify_connected
    || crate::sources::lossless_relay::spotify_cookie_sync::has_saved_spotify_oauth();
  let sp_dc_connected = crate::sources::sync::auth::SpotifyAuthHandler::resolve_sp_dc().is_some();
  let youtube_connected = crate::sources::sync::auth::YouTubeAuthHandler::has_auth();
  let sync_in_flight = app.playlist_sync_in_flight();

  let oauth_spans = if oauth_connected {
    vec![
      Span::styled("  ● Spotify OAuth  ", Style::default().fg(theme.hovered.into()).add_modifier(Modifier::BOLD)),
      Span::styled("Connected    ", Style::default().fg(theme.text.into())),
      Span::styled("[a]", Style::default().fg(theme.inactive.into())),
    ]
  } else {
    vec![
      Span::styled("  ○ Spotify OAuth  ", Style::default().fg(theme.hint.into())),
      Span::styled("Not connected  ", Style::default().fg(theme.inactive.into())),
      Span::styled("[a] ", Style::default().fg(theme.selected.into())),
      Span::styled("Login", Style::default().fg(theme.text.into())),
    ]
  };

  let spotify_spans = if sp_dc_connected {
    vec![
      Span::styled("  ● Spotify sp_dc  ", Style::default().fg(theme.hovered.into()).add_modifier(Modifier::BOLD)),
      Span::styled("Saved        ", Style::default().fg(theme.text.into())),
      Span::styled("[c]", Style::default().fg(theme.inactive.into())),
    ]
  } else {
    vec![
      Span::styled("  ○ Spotify sp_dc  ", Style::default().fg(theme.hint.into())),
      Span::styled("Not set        ", Style::default().fg(theme.inactive.into())),
      Span::styled("[c]", Style::default().fg(theme.inactive.into())),
    ]
  };

  let youtube_spans = if youtube_connected {
    vec![
      Span::styled("  ● YouTube        ", Style::default().fg(theme.hovered.into()).add_modifier(Modifier::BOLD)),
      Span::styled("Connected    ", Style::default().fg(theme.text.into())),
      Span::styled("[y]", Style::default().fg(theme.inactive.into())),
    ]
  } else {
    vec![
      Span::styled("  ○ YouTube        ", Style::default().fg(theme.hint.into())),
      Span::styled("Not set        ", Style::default().fg(theme.inactive.into())),
      Span::styled("[y]", Style::default().fg(theme.inactive.into())),
    ]
  };

  let sync_status_spans = if sync_in_flight {
    vec![
      Span::styled("  · Sync           ", Style::default().fg(theme.hint.into())),
      Span::styled("Syncing...", Style::default().fg(theme.hint.into())),
    ]
  } else {
    vec![
      Span::styled("  · Sync           ", Style::default().fg(theme.inactive.into())),
      Span::styled("Ready          ", Style::default().fg(theme.text.into())),
      Span::styled("[s] ", Style::default().fg(theme.selected.into())),
      Span::styled("Sync  ", Style::default().fg(theme.text.into())),
      Span::styled("[I] ", Style::default().fg(theme.selected.into())),
      Span::styled("Import URL", Style::default().fg(theme.text.into())),
    ]
  };

  let mut content = vec![
    Line::from(""),
    Line::from(oauth_spans),
    Line::from(spotify_spans),
    Line::from(youtube_spans),
    Line::from(sync_status_spans),
  ];
  if let Some(ref summary) = app.view.last_playlist_sync_summary {
    let color = if summary.contains("429") || summary.contains("warning") || summary.contains("error") {
      theme.error_text
    } else {
      theme.hint
    };
    content.push(Line::from(vec![
      Span::styled("  · Last           ", Style::default().fg(theme.inactive.into())),
      Span::styled(summary.as_str(), Style::default().fg(color.into())),
    ]));
  }

  let block = Block::default()
    .borders(Borders::ALL)
    .border_type(BorderType::Rounded)
    .title(Span::styled(
      " Sync ",
      get_color(highlight_state, theme).add_modifier(Modifier::BOLD),
    ))
    .border_style(get_color(highlight_state, theme));

  f.render_widget(Paragraph::new(content).block(block), area);
}

fn draw_synced_playlists(f: &mut Frame<'_>, app: &App, area: Rect, highlight_state: (bool, bool)) {
  let theme = app.user_config.theme;

  let imported_playlists = crate::sources::lossless_relay::db::Database::open_default()
    .ok()
    .and_then(|db| db.list_imported_playlists().ok())
    .unwrap_or_default();

  let title = format!(" Synced ({}) ", imported_playlists.len());

  if imported_playlists.is_empty() {
    let empty_text = vec![
      Line::from(""),
      Line::from(Span::styled(
        "  No synced playlists",
        Style::default().fg(theme.inactive.into()),
      )),
    ];

    let empty = Paragraph::new(empty_text)
      .wrap(Wrap { trim: true })
      .block(
        Block::default()
          .borders(Borders::ALL)
          .border_type(BorderType::Rounded)
          .title(Span::styled(&title, get_color(highlight_state, theme)))
          .border_style(get_color(highlight_state, theme)),
      );
    f.render_widget(empty, area);
  } else {
    let selected_idx = app.view.playlist_sync_selected_link.min(imported_playlists.len().saturating_sub(1));

    let items: Vec<ListItem> = imported_playlists
      .iter()
      .enumerate()
      .map(|(idx, pl)| {
        let is_selected = idx == selected_idx;
        let prefix = if is_selected { " ▶ " } else { "   " };

        let (tag_color, tag_text) = match pl.platform.as_str() {
          "spotify" => (theme.hovered.into(), "[Spotify] "),
          "youtube" => (theme.error_text.into(), "[YouTube] "),
          _ => (theme.selected.into(), "[EchoVena] "),
        };

        let mut spans = vec![
          Span::styled(prefix, Style::default().fg(if is_selected { theme.selected.into() } else { theme.inactive.into() })),
          Span::styled(tag_text, Style::default().fg(tag_color).add_modifier(Modifier::BOLD)),
          Span::styled(
            &pl.title,
            if is_selected {
              Style::default().fg(theme.text.into()).add_modifier(Modifier::BOLD)
            } else {
              Style::default().fg(theme.text.into())
            },
          ),
        ];

        if let Some(ref author) = pl.author {
          if !author.is_empty() {
            spans.push(Span::styled(format!("  by {}", author), Style::default().fg(theme.inactive.into())));
          }
        }

        spans.push(Span::styled(
          format!("  ({} tracks)", pl.track_count),
          Style::default().fg(theme.hint.into()),
        ));

        if pl.last_synced_at > 0 {
          let synced_time = chrono::DateTime::from_timestamp(pl.last_synced_at, 0)
            .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "recent".to_string());
          spans.push(Span::styled(format!("  Synced: {}", synced_time), Style::default().fg(theme.inactive.into())));
        }

        let item_style = if is_selected {
          Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD)
        } else {
          Style::default()
        };

        ListItem::new(Line::from(spans)).style(item_style)
      })
      .collect();

    let list = List::new(items).block(
      Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .title(Span::styled(&title, get_color(highlight_state, theme)))
        .border_style(get_color(highlight_state, theme)),
    );

    f.render_widget(list, area);
  }
}

fn draw_help_bar(f: &mut Frame<'_>, app: &App, area: Rect) {
  let theme = app.user_config.theme;
  let label = |text: &'static str| Span::styled(text, Style::default().fg(theme.inactive.into()));

  let line = Line::from(vec![
    hint_span("a", theme),
    label(" Login Spotify   "),
    hint_span("I", theme),
    label(" Import URL   "),
    hint_span("s/Enter", theme),
    label(" Sync Now   "),
    hint_span("c", theme),
    label(" sp_dc   "),
    hint_span("y", theme),
    label(" YT Cookies   "),
    hint_span("D", theme),
    label(" Delete   "),
    hint_span("←", theme),
    label(" Back"),
  ]);

  f.render_widget(Paragraph::new(line), area);
}
