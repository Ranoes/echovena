use crate::core::app::{ActiveBlock, App, InputContext, SearchResultBlock};
use crate::sources::youtube_search::{SearchBadge, SearchScope};
use crate::tui::layout::COMPACT_TOP_ROW_THRESHOLD;
use crate::tui::theme::ThemeExt;
use ratatui::{
  layout::{Constraint, Layout, Rect},
  style::{Modifier, Style},
  text::{Line, Span, Text},
  widgets::{Block, BorderType, Borders, Paragraph},
  Frame,
};

use super::util::{
  draw_selectable_list, get_color, get_search_results_highlight_state,
};

/// Draws the search input, Help button and Settings button into pre-split
/// areas (see `tui::layout::split_input_help_and_settings`). Splitting is
/// owned by `compute_main_layout` so mouse hit-testing always matches.
pub fn draw_input_and_help_box(
  f: &mut Frame<'_>,
  app: &App,
  input_area: Rect,
  help_area: Rect,
  settings_area: Rect,
) {
  let row_width = input_area
    .width
    .saturating_add(help_area.width)
    .saturating_add(settings_area.width);
  let compact_top_row = row_width < COMPACT_TOP_ROW_THRESHOLD;

  let current_route = app.get_current_route();

  let highlight_state = (
    current_route.active_block == ActiveBlock::Input,
    current_route.hovered_block == ActiveBlock::Input,
  );

  let show_loading = app.live_search_loading
    || (app.is_loading && app.user_config.behavior.show_loading_indicator);
  let border_type = if show_loading {
    BorderType::Double
  } else {
    BorderType::Rounded
  };

  let input_string: String = app.view.input.iter().collect();
  let lines = Text::from(input_string.clone());
  // Compute horizontal scroll so the cursor stays visible within the input box.
  // inner width = total width - 2 (for left and right borders)
  let inner_width = input_area.width.saturating_sub(2);
  let scroll_offset = if inner_width > 0 && app.view.input_cursor_position >= inner_width {
    app.view.input_cursor_position - inner_width + 1
  } else {
    0
  };
  app.view.input_scroll_offset.set(scroll_offset);

  let st = super::util::source_theme(app.active_source);
  let input_title_owned: String;
  let input_title = match app.view.input_context {
    InputContext::PlaylistTrackSearch => app.strings().screens.search_playlist,
    InputContext::SavedTrackSearch => app.strings().screens.search_liked,
    InputContext::GlobalSearch => {
      if app.live_search_loading {
        input_title_owned = format!(" {} Searching... ", st.badge);
      } else {
        input_title_owned = format!(" {} Search {} ", st.badge, st.short_name);
      }
      input_title_owned.as_str()
    }
  };

  let base_input_style = get_color(highlight_state, app.user_config.theme);
  let input_border_style = if highlight_state.0 || highlight_state.1 {
    base_input_style
  } else {
    Style::default()
      .fg(st.accent)
      .bg(app.user_config.theme.background.into())
  };

  let input = Paragraph::new(lines).scroll((0, scroll_offset)).block(
    Block::default()
      .borders(Borders::ALL)
      .border_type(border_type)
      .title(Span::styled(
        input_title,
        input_border_style.add_modifier(Modifier::BOLD),
      ))
      .style(app.user_config.theme.base_style())
      .border_style(input_border_style),
  );
  f.render_widget(input, input_area);

  let help_content = if show_loading {
    (app.user_config.theme.hint, "...")
  } else if compact_top_row {
    (app.user_config.theme.inactive, "?")
  } else {
    (
      app.user_config.theme.inactive,
      app.strings().screens.type_help,
    )
  };

  let block = Block::default()
    .title(Span::styled(
      app.strings().screens.help,
      Style::default().fg(help_content.0.into()),
    ))
    .borders(Borders::ALL)
    .border_type(BorderType::Rounded)
    .border_style(Style::default().fg(help_content.0.into()));

  let lines = Text::from(help_content.1);
  let help = Paragraph::new(lines).block(block).style(
    Style::default()
      .fg(help_content.0.into())
      .bg(app.user_config.theme.background.into()),
  );
  f.render_widget(help, help_area);

  let settings_keybind_string = app
    .effective_open_settings_key()
    .to_string()
    .trim_matches(|c| c == '<' || c == '>')
    .to_string();
  let settings_hint = if compact_top_row {
    settings_keybind_string
  } else {
    app.strings().screens.type_key(&settings_keybind_string)
  };
  let settings_color = app.user_config.theme.inactive;
  let settings_block = Block::default()
    .title(Span::styled(
      app.strings().screens.settings,
      Style::default().fg(settings_color.into()),
    ))
    .borders(Borders::ALL)
    .border_type(BorderType::Rounded)
    .border_style(Style::default().fg(settings_color.into()));

  let settings = Paragraph::new(settings_hint).block(settings_block).style(
    Style::default()
      .fg(settings_color.into())
      .bg(app.user_config.theme.background.into()),
  );
  f.render_widget(settings, settings_area);
}

/// Internet-radio search results: one full-area station list instead of the
/// five-block Spotify layout (a directory search returns only stations, so
/// Artists/Albums/Playlists/Podcasts would all be dead panels). Backed by the
/// same `SongSearch` block/index as the songs list so selection and Enter
/// share the existing machinery.
fn draw_radio_station_results(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  let stations: Vec<String> = match &app.search_results().tracks {
    Some(tracks) => tracks
      .items
      .iter()
      .map(|station| {
        let mut row = format!("\u{1F4FB} {}", station.name);
        // Genre tags land in `artists`, the country/codec/bitrate summary in
        // `album` (see infra::radio::station_to_track_info); both optional.
        if !station.artists.is_empty() {
          row += &format!(" - {}", station.artists.join(", "));
        }
        if !station.album.is_empty() {
          row += &format!("  ({})", station.album);
        }
        row
      })
      .collect(),
    None => vec![],
  };

  draw_selectable_list(
    f,
    app,
    layout_chunk,
    app.strings().screens.radio_stations,
    &stations,
    get_search_results_highlight_state(app, SearchResultBlock::SongSearch),
    app.view.search_selected_tracks_index,
    &app.view.search_tracks_scroll_offset,
  );
}

pub fn draw_live_youtube_search(f: &mut Frame<'_>, app: &App, area: Rect) {
  if let crate::core::app::SearchDrilldown::AlbumDetail { .. } | crate::core::app::SearchDrilldown::ArtistDetail { .. } = &app.view.search_drilldown {
    super::search_drilldown::draw_search_drilldown(f, app, area);
    return;
  }

  let [scope_area, content_area] = area.layout(&Layout::vertical([
    Constraint::Length(3),
    Constraint::Min(4),
  ]));

  let theme = &app.user_config.theme;

  // 1. Scope Filter Bar
  let mut scope_spans = vec![
    Span::raw(" "),
  ];

  let scopes = [
    (SearchScope::Music, "MUSIC"),
    (SearchScope::Album, "ALBUM"),
    (SearchScope::Artist, "ARTIST"),
    (SearchScope::Video, "VIDEO"),
  ];

  for (scope, label) in scopes {
    if app.search_scope == scope {
      scope_spans.push(Span::styled(
        format!(" ● [ {} ] ", label),
        Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD),
      ));
    } else {
      scope_spans.push(Span::styled(
        format!(" ○ {}  ", label),
        Style::default().fg(theme.inactive.into()),
      ));
    }
  }

  if app.live_search_loading {
    scope_spans.push(Span::styled(
      "  ⟳ [Searching...]",
      Style::default().fg(theme.hint.into()).add_modifier(Modifier::BOLD),
    ));
  }

  let scope_bar = Paragraph::new(Line::from(scope_spans))
    .style(theme.base_style())
    .block(
      Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.inactive.into()))
        .title(Span::styled(" Filter Scope ", Style::default().fg(theme.hint.into()))),
    );
  f.render_widget(scope_bar, scope_area);

  // 2. Suggestions + Results split
  let (suggestions_area, results_area) = if !app.live_search_suggestions.is_empty() && content_area.width > 70 {
    let [s_area, r_area] = content_area.layout(&Layout::horizontal([
      Constraint::Length(26),
      Constraint::Min(30),
    ]));
    (Some(s_area), r_area)
  } else {
    (None, content_area)
  };

  // Render Autocomplete Suggestions if present
  if let Some(s_area) = suggestions_area {
    let mut suggestion_lines = Vec::new();
    for (idx, suggestion) in app.live_search_suggestions.iter().enumerate() {
      if idx == 0 {
        suggestion_lines.push(Line::from(vec![
          Span::styled("→ ", Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD)),
          Span::styled(suggestion, Style::default().fg(theme.text.into()).add_modifier(Modifier::BOLD)),
        ]));
      } else {
        suggestion_lines.push(Line::from(vec![
          Span::styled("  ", Style::default().fg(theme.inactive.into())),
          Span::styled(suggestion, Style::default().fg(theme.inactive.into())),
        ]));
      }
    }

    let suggestions_widget = Paragraph::new(suggestion_lines)
      .style(theme.base_style())
      .block(
        Block::default()
          .borders(Borders::ALL)
          .border_type(BorderType::Rounded)
          .border_style(Style::default().fg(theme.inactive.into()))
          .title(Span::styled(" Suggestions (→) ", Style::default().fg(theme.header.into()))),
      );
    f.render_widget(suggestions_widget, s_area);
  }

  // Render Live Search Results Table
  let is_search_focused = app.get_current_route().active_block == ActiveBlock::SearchResultBlock;
  let results_border_color = if is_search_focused {
    app.user_config.theme.selected
  } else {
    app.user_config.theme.inactive
  };

  let results_title = if app.live_search_items.is_empty() {
    " YouTube InnerTube Search ".to_string()
  } else {
    format!(
      " YouTube Results [Scope: {}] ({} items) ",
      app.search_scope.as_str(),
      app.live_search_items.len()
    )
  };

  if app.live_search_items.is_empty() {
    let empty_text = if app.live_search_loading {
      vec![
        Line::from(""),
        Line::from(Span::styled(
          "    ⟳ Querying YouTube InnerTube search endpoint...",
          Style::default().fg(theme.hint.into()).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
          "    Debouncing 250ms with zero Google API keys required.",
          Style::default().fg(theme.hint.into()),
        )),
      ]
    } else {
      let query_str: String = app.view.input.iter().collect();
      if query_str.trim().is_empty() {
        vec![
          Line::from(""),
          Line::from(Span::styled(
            "    EchoVena Live YouTube & YouTube Music Search",
            Style::default().fg(theme.header.into()).add_modifier(Modifier::BOLD),
          )),
          Line::from(""),
          Line::from(Span::styled(
            "    • Type any song title, artist, album, or playlist to search in real-time",
            Style::default().fg(theme.text.into()),
          )),
          Line::from(Span::styled(
            "    • [Tab] / [Shift+Tab]   : Cycle scopes (All | Songs | Albums | Playlists)",
            Style::default().fg(theme.hint.into()),
          )),
          Line::from(Span::styled(
            "    • [↓] / [↑] or [j] / [k] : Highlight results live",
            Style::default().fg(theme.hint.into()),
          )),
          Line::from(Span::styled(
            "    • [Enter]               : Select result / instant playback",
            Style::default().fg(theme.hint.into()),
          )),
          Line::from(Span::styled(
            "    • [z]                   : Add track to queue",
            Style::default().fg(theme.hint.into()),
          )),
          Line::from(Span::styled(
            "    • [Ctrl+v] / [p]        : Paste clipboard text into search bar",
            Style::default().fg(theme.hint.into()),
          )),
          Line::from(Span::styled(
            "    • [Ctrl+i]              : Clear search query",
            Style::default().fg(theme.hint.into()),
          )),
          Line::from(Span::styled(
            "    • [Esc]                 : Return Home (preserves query)",
            Style::default().fg(theme.hint.into()),
          )),
        ]
      } else {
        vec![
          Line::from(""),
          Line::from(Span::styled(
            format!("    No YouTube results found for: \"{}\"", query_str.trim()),
            Style::default().fg(theme.hint.into()),
          )),
          Line::from(""),
          Line::from(Span::styled(
            "    Try pressing [Tab] to cycle scope (All / Songs / Albums / Playlists) or refine terms.",
            Style::default().fg(theme.hint.into()),
          )),
        ]
      }
    };

    let empty_widget = Paragraph::new(empty_text)
      .style(theme.base_style())
      .block(
        Block::default()
          .borders(Borders::ALL)
          .border_type(BorderType::Rounded)
          .border_style(Style::default().fg(results_border_color.into()))
          .title(Span::styled(results_title, Style::default().fg(theme.header.into()))),
      );
    f.render_widget(empty_widget, results_area);
    return;
  }

  // Calculate scrolling for results list
  let inner_height = results_area.height.saturating_sub(2) as usize;
  let mut scroll_offset = app.view.live_search_scroll_offset.get();

  if app.live_search_selected_index < scroll_offset {
    scroll_offset = app.live_search_selected_index;
  } else if inner_height > 0 && app.live_search_selected_index >= scroll_offset + inner_height {
    scroll_offset = app.live_search_selected_index.saturating_sub(inner_height) + 1;
  }
  app.view.live_search_scroll_offset.set(scroll_offset);

  let visible_items = app
    .live_search_items
    .iter()
    .enumerate()
    .skip(scroll_offset)
    .take(inner_height);

  let mut rows = Vec::new();
  for (idx, item) in visible_items {
    let is_selected = idx == app.live_search_selected_index;
    let mut row_spans = Vec::new();

    // Selection pointer
    if is_selected {
      row_spans.push(Span::styled(
        "▶ ",
        Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD),
      ));
    } else {
      row_spans.push(Span::styled("  ", Style::default()));
    }

    // Source Badge
    row_spans.push(Span::styled(
      "[YouTube] ",
      Style::default().fg(theme.error_text.into()).add_modifier(Modifier::BOLD),
    ));

    // Badges
    for badge in &item.badges {
      match badge {
        SearchBadge::Official => {
          row_spans.push(Span::styled(
            "[OFFICIAL] ",
            Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD),
          ));
        }
        SearchBadge::Explicit => {
          row_spans.push(Span::styled(
            "[EXPLICIT] ",
            Style::default().fg(theme.error_border.into()).add_modifier(Modifier::BOLD),
          ));
        }
        SearchBadge::Remaster => {
          row_spans.push(Span::styled(
            "[REMASTER] ",
            Style::default().fg(theme.hint.into()).add_modifier(Modifier::BOLD),
          ));
        }
        SearchBadge::Live => {
          row_spans.push(Span::styled(
            "[LIVE] ",
            Style::default().fg(theme.hovered.into()).add_modifier(Modifier::BOLD),
          ));
        }
        SearchBadge::Custom(label) => {
          row_spans.push(Span::styled(
            format!("[{}] ", label.to_uppercase()),
            Style::default().fg(theme.header.into()).add_modifier(Modifier::BOLD),
          ));
        }
      }
    }

    // Title
    let title_style = if is_selected {
      Style::default().fg(theme.text.into()).add_modifier(Modifier::BOLD)
    } else {
      Style::default().fg(theme.text.into())
    };
    row_spans.push(Span::styled(&item.title, title_style));

    // Artist
    let artist_style = if is_selected {
      Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD)
    } else {
      Style::default().fg(theme.hint.into())
    };
    row_spans.push(Span::styled(format!(" - {}", item.artist), artist_style));

    // Album if present
    if let Some(album) = &item.album {
      row_spans.push(Span::styled(
        format!("  ({})", album),
        Style::default().fg(theme.hint.into()),
      ));
    }

    // Duration if present
    if !item.duration_str.is_empty() {
      row_spans.push(Span::styled(
        format!("  [{}]", item.duration_str),
        Style::default().fg(theme.inactive.into()),
      ));
    } else if item.duration_ms > 0 {
      let secs = item.duration_ms / 1000;
      let min = secs / 60;
      let s = secs % 60;
      row_spans.push(Span::styled(
        format!("  [{}:{:02}]", min, s),
        Style::default().fg(theme.inactive.into()),
      ));
    }

    rows.push(Line::from(row_spans));
  }

  let results_widget = Paragraph::new(rows)
    .style(theme.base_style())
    .block(
      Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(results_border_color.into()))
        .title(Span::styled(results_title, Style::default().fg(theme.header.into()))),
    );
  f.render_widget(results_widget, results_area);
}

fn draw_unified_source_search(f: &mut Frame<'_>, app: &App, area: Rect) {
  use crate::core::source::Source;

  let theme = &app.user_config.theme;
  let source = app.active_source;
  let st = super::util::source_theme(source);
  let [header_area, results_area] = area.layout(&Layout::vertical([
    Constraint::Length(3),
    Constraint::Min(4),
  ]));

  let (title, box_title, blank_hint) = match source {
    Source::Subsonic => (
      "Mornye / Subsonic FLAC Search ",
      " Source: Subsonic (Mornye FLAC) ",
      "/: Filter (blank=all)",
    ),
    Source::Spotify => (
      "Spotify Search ",
      " Source: Spotify ",
      "/: Search",
    ),
    Source::Local => (
      "Local PC Library Search ",
      " Source: Local PC ",
      "/: Filter (blank=all)",
    ),
    _ => (
      "Search ",
      " Search Results ",
      "/: Search",
    ),
  };

  let mut header_spans = vec![
    Span::styled(
      format!(" {} ", st.badge),
      Style::default().fg(st.accent).add_modifier(Modifier::BOLD),
    ),
    Span::styled(
      title,
      Style::default()
        .fg(theme.selected.into())
        .add_modifier(Modifier::BOLD),
    ),
    Span::styled(" │ ", Style::default().fg(theme.inactive.into())),
    Span::styled("Enter", Style::default().fg(theme.header.into()).add_modifier(Modifier::BOLD)),
    Span::raw(": Play  "),
    Span::styled("s", Style::default().fg(theme.header.into()).add_modifier(Modifier::BOLD)),
    Span::raw(": Save  "),
    Span::styled("e/E", Style::default().fg(theme.header.into()).add_modifier(Modifier::BOLD)),
    Span::raw(": Queue  "),
    Span::styled(blank_hint, Style::default().fg(theme.hint.into())),
  ];
  if app.is_loading {
    header_spans.push(Span::styled(
      "  ⟳ Searching...",
      Style::default().fg(theme.hint.into()).add_modifier(Modifier::BOLD),
    ));
  }

  let header = Paragraph::new(Line::from(header_spans)).block(
    Block::default()
      .borders(Borders::ALL)
      .border_type(BorderType::Rounded)
      .border_style(Style::default().fg(st.accent))
      .title(Span::styled(
        box_title,
        Style::default().fg(st.accent).add_modifier(Modifier::BOLD),
      )),
  );
  f.render_widget(header, header_area);

  let playing_uri: Option<String> = match source {
    Source::Subsonic => {
      #[cfg(feature = "subsonic")]
      {
        app
          .subsonic_playback
          .as_ref()
          .and_then(|s| s.current())
          .and_then(|t| t.uri.as_deref())
          .map(str::to_string)
      }
      #[cfg(not(feature = "subsonic"))]
      {
        None
      }
    }
    Source::Local => {
      #[cfg(feature = "local-files")]
      {
        app
          .local_playback
          .as_ref()
          .and_then(|l| l.queue.get(l.index).map(String::as_str))
          .map(|u| u.to_string())
      }
      #[cfg(not(feature = "local-files"))]
      {
        None
      }
    }
    _ => None,
  };

  let tracks = app
    .search_results()
    .tracks
    .as_ref()
    .map(|p| p.items.as_slice())
    .unwrap_or(&[]);

  let is_focused = app.get_current_route().active_block == ActiveBlock::SearchResultBlock;
  let border_style = if is_focused {
    Style::default().fg(theme.selected.into())
  } else {
    Style::default().fg(theme.inactive.into())
  };

  if tracks.is_empty() {
    let query_str: String = app.view.input.iter().collect();
    let empty_lines = if app.is_loading {
      vec![
        Line::from(""),
        Line::from(Span::styled(
          format!("    ⟳ Searching {}...", st.short_name),
          Style::default().fg(theme.hint.into()).add_modifier(Modifier::BOLD),
        )),
      ]
    } else if query_str.trim().is_empty() {
      let extra = if matches!(source, Source::Subsonic | Source::Local) {
        " (or leave blank + Enter to list all)"
      } else {
        ""
      };
      vec![
        Line::from(""),
        Line::from(Span::styled(
          format!("    Press '/' to search {} and hit Enter{extra}.", st.short_name),
          Style::default().fg(theme.hint.into()),
        )),
      ]
    } else {
      vec![
        Line::from(""),
        Line::from(Span::styled(
          format!(
            "    No results found for \"{}\" in {}.",
            query_str.trim(),
            st.short_name
          ),
          Style::default().fg(theme.hint.into()),
        )),
      ]
    };

    let empty = Paragraph::new(empty_lines)
      .style(theme.base_style())
      .block(
        Block::default()
          .borders(Borders::ALL)
          .border_type(BorderType::Rounded)
          .border_style(border_style)
          .title(Span::styled(
            if source == Source::Subsonic {
              " FLAC Results "
            } else {
              " Results "
            },
            Style::default().fg(theme.header.into()),
          )),
      );
    f.render_widget(empty, results_area);
    return;
  }

  let selected_idx = app
    .view
    .search_selected_tracks_index
    .unwrap_or(0)
    .min(tracks.len().saturating_sub(1));
  let inner_height = results_area.height.saturating_sub(2) as usize;
  let mut scroll_offset = app.view.search_tracks_scroll_offset.get();
  if selected_idx < scroll_offset {
    scroll_offset = selected_idx;
  } else if inner_height > 0 && selected_idx >= scroll_offset + inner_height {
    scroll_offset = selected_idx.saturating_sub(inner_height) + 1;
  }
  app.view.search_tracks_scroll_offset.set(scroll_offset);

  let mut rows = Vec::with_capacity(inner_height.min(tracks.len()));
  for (idx, track) in tracks.iter().enumerate().skip(scroll_offset).take(inner_height) {
    let is_selected = idx == selected_idx;
    let is_playing = playing_uri
      .as_deref()
      .is_some_and(|u| track.uri.as_deref() == Some(u));

    let mut row_spans = Vec::new();
    if is_selected {
      row_spans.push(Span::styled(
        "▶ ",
        Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD),
      ));
    } else if is_playing {
      row_spans.push(Span::styled(
        "♪ ",
        Style::default().fg(st.accent).add_modifier(Modifier::BOLD),
      ));
    } else {
      row_spans.push(Span::raw("  "));
    }

    match source {
      Source::Subsonic => {
        let is_catalog = track
          .uri
          .as_deref()
          .is_some_and(|u| u.starts_with("mornye:url:"));
        if is_catalog {
          row_spans.push(Span::styled(
            "[MORNYE • Enter: Download] ",
            Style::default()
              .fg(ratatui::style::Color::Rgb(255, 195, 70))
              .add_modifier(Modifier::BOLD),
          ));
        } else {
          row_spans.push(Span::styled(
            "[FLAC] [Server] ",
            Style::default().fg(st.accent).add_modifier(Modifier::BOLD),
          ));
        }
      }
      Source::Spotify => {
        row_spans.push(Span::styled(
          "[Spotify] ",
          Style::default().fg(st.accent).add_modifier(Modifier::BOLD),
        ));
      }
      Source::Local => {
        row_spans.push(Span::styled(
          "[Local] ",
          Style::default().fg(st.accent).add_modifier(Modifier::BOLD),
        ));
      }
      _ => {}
    }

    let title_style = if is_selected {
      Style::default().fg(theme.text.into()).add_modifier(Modifier::BOLD)
    } else {
      Style::default().fg(theme.text.into())
    };
    row_spans.push(Span::styled(track.display_name(app.strings()), title_style));

    let artists = if track.artists.is_empty() {
      "Unknown Artist".to_string()
    } else {
      track.artists.join(", ")
    };
    let artist_style = if is_selected {
      Style::default().fg(theme.selected.into()).add_modifier(Modifier::BOLD)
    } else {
      Style::default().fg(theme.hint.into())
    };
    row_spans.push(Span::styled(format!(" — {artists}"), artist_style));

    if !track.album.is_empty() {
      row_spans.push(Span::styled(
        format!("  ({})", track.album),
        Style::default().fg(theme.hint.into()),
      ));
    }
    if track.duration_ms > 0 {
      let secs = track.duration_ms / 1000;
      row_spans.push(Span::styled(
        format!("  [{}:{:02}]", secs / 60, secs % 60),
        Style::default().fg(theme.inactive.into()),
      ));
    }
    rows.push(Line::from(row_spans));
  }

  let results_title = if source == Source::Subsonic {
    format!(" FLAC Results ({}) ", tracks.len())
  } else {
    format!(" {} Results ({}) ", st.short_name, tracks.len())
  };
  let results_widget = Paragraph::new(rows)
    .style(theme.base_style())
    .block(
      Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(border_style)
        .title(Span::styled(results_title, Style::default().fg(theme.header.into()))),
    );
  f.render_widget(results_widget, results_area);
}

pub fn draw_search_results(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  if let crate::core::app::SearchDrilldown::AlbumDetail { .. } | crate::core::app::SearchDrilldown::ArtistDetail { .. } = &app.view.search_drilldown {
    super::search_drilldown::draw_search_drilldown(f, app, layout_chunk);
    return;
  }

  if app.active_source == crate::core::source::Source::Radio {
    draw_radio_station_results(f, app, layout_chunk);
    return;
  }

  // Draw real-time YouTube InnerTube search when YouTube is active or live results exist
  if app.active_source == crate::core::source::Source::YouTube
    || !app.live_search_items.is_empty()
    || app.live_search_loading
    || !app.live_search_suggestions.is_empty()
  {
    draw_live_youtube_search(f, app, layout_chunk);
    return;
  }

  // Unified single-panel search layout for Subsonic/Mornye, Spotify, and Local PC
  draw_unified_source_search(f, app, layout_chunk);
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::core::pagination::Paged;
  use crate::core::plugin_api::TrackInfo;
  use crate::core::source::Source;
  use ratatui::{backend::TestBackend, Terminal};

  fn rendered(app: &App, area: Rect) -> String {
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    terminal
      .draw(|f| draw_search_results(f, app, area))
      .unwrap();
    let buffer = terminal.backend().buffer();
    (0..area.height)
      .flat_map(|y| (0..area.width).map(move |x| (x, y)))
      .filter_map(|(x, y)| buffer.cell((x, y)).map(|c| c.symbol().to_string()))
      .collect()
  }

  fn station(name: &str, tags: Vec<String>, summary: &str) -> TrackInfo {
    TrackInfo {
      generated_name: None,
      uri: Some(format!("radio:https://example.com/{name}")),
      name: name.to_string(),
      artists: tags,
      album: summary.to_string(),
      duration_ms: 0,
      id: None,
      album_id: None,
      artist_refs: vec![],
      is_playable: true,
      is_local: false,
      track_number: 0,
      explicit: false,
      image_url: None,
      release_date: None,
    }
  }

  /// Radio search results must render as one full-area Stations panel, not
  /// the five-block Spotify layout with stations shoved under "Songs".
  #[test]
  fn radio_results_render_single_station_panel() {
    let mut app = App::default();
    app.active_source = Source::Radio;
    app.set_search_results(crate::core::app::SearchResult {
      tracks: Some(Paged {
        items: vec![
          station(
            "Groove Salad",
            vec!["ambient".to_string(), "chillout".to_string()],
            "US \u{2022} MP3 \u{2022} 128 kbps",
          ),
          station("Bare FM", vec![], ""),
        ],
        total: 2,
        ..Default::default()
      }),
      ..Default::default()
    });

    let content = rendered(&app, Rect::new(0, 0, 90, 30));

    assert!(
      content.contains("Radio Stations"),
      "panel title should be Radio Stations: {content}"
    );
    assert!(
      content.contains("Groove Salad - ambient, chillout"),
      "station rows should show name and tags: {content}"
    );
    for spotify_panel in ["Songs", "Artists", "Albums", "Playlists"] {
      assert!(
        !content.contains(spotify_panel),
        "{spotify_panel} panel must not render under Radio: {content}"
      );
    }
    assert!(
      !content.contains("Bare FM -"),
      "a station without tags must not render a dangling separator: {content}"
    );
  }

  /// Spotify uses the unified single-panel search layout matching YouTube and Mornye.
  #[test]
  fn spotify_results_render_unified_panel() {
    let mut app = App::default();
    app.active_source = crate::core::source::Source::Spotify;
    app.set_search_results(crate::core::app::SearchResult {
      tracks: Some(Paged {
        items: vec![TrackInfo {
          uri: Some("spotify:track:1".into()),
          name: "Espresso".into(),
          artists: vec!["Sabrina Carpenter".into()],
          album: "Short n' Sweet".into(),
          duration_ms: 175_000,
          id: Some("1".into()),
          album_id: None,
          artist_refs: vec![],
          is_playable: true,
          is_local: false,
          track_number: 1,
          explicit: false,
          image_url: None,
          release_date: None,
          generated_name: None,
        }],
        limit: 1,
        total: 1,
        offset: 0,
        next: None,
        previous: None,
      }),
      ..Default::default()
    });
    let content = rendered(&app, Rect::new(0, 0, 120, 30));
    assert!(content.contains("Spotify Search"), "header: {content}");
    assert!(content.contains("[Spotify]"), "badge: {content}");
    assert!(content.contains("Espresso"), "title: {content}");
    assert!(content.contains("Sabrina Carpenter"), "artist: {content}");
    assert!(!content.contains("Podcasts"), "no legacy Podcasts panel: {content}");
  }

  fn rendered_input(app: &App, area: Rect) -> String {
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    terminal
      .draw(|f| {
        draw_input_and_help_box(
          f,
          app,
          area,
          // The help and settings boxes only matter for the compact-row
          // decision; the title under test is on the input box itself.
          Rect::new(0, 0, 0, 0),
          Rect::new(0, 0, 0, 0),
        )
      })
      .unwrap();
    let buffer = terminal.backend().buffer();
    (0..area.height)
      .flat_map(|y| (0..area.width).map(move |x| (x, y)))
      .filter_map(|(x, y)| buffer.cell((x, y)).map(|c| c.symbol().to_string()))
      .collect()
  }

  /// The input box title names the search it feeds, so a saved-track search is
  /// not mistaken for a global one.
  #[test]
  fn saved_track_search_input_titles_the_box() {
    let mut app = App::default();
    app.view.input_context = InputContext::SavedTrackSearch;
    app.view.input = "cherry".chars().collect();

    let content = rendered_input(&app, Rect::new(0, 0, 40, 3));

    assert!(
      content.contains("Search Liked Songs"),
      "the input box should title the saved-track search: {content}"
    );
    assert!(
      !content.contains("Search Playlist"),
      "the saved-track search is not the playlist one: {content}"
    );
  }

  #[test]
  fn youtube_live_search_renders_scope_badges_and_results() {
    let mut app = App::default();
    app.active_source = crate::core::source::Source::YouTube;
    app.search_scope = SearchScope::Music;
    app.live_search_suggestions = vec!["bohemian rhapsody".into()];
    app.live_search_items = vec![
      crate::sources::youtube_search::SearchResultItem {
        id: "yt:video:1".into(),
        video_id: Some("1".into()),
        playlist_id: None,
        title: "Bohemian Rhapsody".into(),
        artist: "Queen".into(),
        album: Some("A Night at the Opera".into()),
        duration_ms: 354_000,
        duration_str: "5:54".into(),
        badges: vec![SearchBadge::Official, SearchBadge::Remaster],
        scope: SearchScope::Music,
        thumbnail_url: None,
        is_playable: true,
      },
    ];

    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal
      .draw(|frame| draw_search_results(frame, &app, frame.area()))
      .unwrap();
    let buffer = terminal.backend().buffer();
    let mut text = String::new();
    for y in 0..30 {
      for x in 0..120 {
        text.push_str(buffer[(x, y)].symbol());
      }
    }

    assert!(text.contains("Filter Scope"), "Scope bar: {text}");
    assert!(text.contains("[ MUSIC ]"), "Active Music scope: {text}");
    assert!(text.contains("Suggestions"), "Suggestions panel: {text}");
    assert!(text.contains("bohemian rhapsody"), "Autocomplete suggestion: {text}");
    assert!(text.contains("Bohemian Rhapsody"), "Track title: {text}");
    assert!(text.contains("Queen"), "Artist name: {text}");
    assert!(text.contains("[OFFICIAL]"), "Official badge: {text}");
    assert!(text.contains("[REMASTER]"), "Remaster badge: {text}");
    assert!(text.contains("[5:54]"), "Duration string: {text}");
  }

  #[test]
  fn subsonic_search_renders_unified_flac_panel_without_spotify_grid() {
    let mut app = App::default();
    app.active_source = crate::core::source::Source::Subsonic;
    app.set_search_results(crate::core::app::SearchResult {
      tracks: Some(crate::core::pagination::Paged {
        items: vec![crate::core::plugin_api::TrackInfo {
          uri: Some("subsonic:track:sp-123".into()),
          name: "Get Lucky".into(),
          artists: vec!["Daft Punk".into()],
          album: "Random Access Memories".into(),
          duration_ms: 369_000,
          id: Some("subsonic:track:sp-123".into()),
          album_id: None,
          artist_refs: vec![],
          is_playable: true,
          is_local: false,
          track_number: 1,
          explicit: false,
          image_url: None,
          release_date: None,
          generated_name: None,
        }],
        limit: 1,
        total: 1,
        offset: 0,
        next: None,
        previous: None,
      }),
      ..Default::default()
    });

    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal
      .draw(|frame| draw_search_results(frame, &app, frame.area()))
      .unwrap();
    let buffer = terminal.backend().buffer();
    let mut text = String::new();
    for y in 0..30 {
      for x in 0..120 {
        text.push_str(buffer[(x, y)].symbol());
      }
    }

    assert!(text.contains("Mornye / Subsonic FLAC Search"), "header: {text}");
    assert!(text.contains("[FLAC]"), "FLAC badge: {text}");
    assert!(text.contains("Get Lucky"), "title: {text}");
    assert!(text.contains("Daft Punk"), "artist: {text}");
    assert!(text.contains("[6:09]"), "duration: {text}");
    assert!(!text.contains("[Spotify]"), "must not show [Spotify] prefix: {text}");
  }
}
