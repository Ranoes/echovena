use crate::core::app::{
  ActiveBlock, AlbumTableContext, App, EpisodeTableContext, RecommendationsContext,
};
use crate::core::plugin_api::{EpisodeInfo, SavedAlbumInfo, ShowInfo, TrackInfo};
use ratatui::{
  layout::{Constraint, Rect},
  style::{Modifier, Style},
  text::Span,
  widgets::{Block, Borders, Row, Table},
  Frame,
};
use rspotify::model::PlayableItem;
use rspotify::prelude::Id;

#[cfg(test)]
use super::columns::resolve_columns;
use super::columns::{resolve_columns_localized, ResolvedColumn, TableColumnSet};
use super::util::{
  get_color, get_percentage_width, join_artist_names, millis_to_minutes, release_year,
};
use crate::tui::theme::{EmphasisExt, ThemeExt};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TableId {
  Album,
  AlbumList,
  Artist,
  Podcast,
  Song,
  RecentlyPlayed,
  PodcastEpisodes,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnId {
  #[default]
  None,
  Title,
  Liked,
}

pub struct TableHeader {
  pub id: TableId,
  pub items: Vec<TableHeaderItem>,
}

impl TableHeader {
  pub fn get_index(&self, id: ColumnId) -> Option<usize> {
    self.items.iter().position(|item| item.id == id)
  }
}

#[derive(Default)]
pub struct TableHeaderItem {
  pub id: ColumnId,
  pub text: String,
  pub width: u16,
}

#[derive(Clone)]
pub struct TableItem {
  pub id: String,
  pub format: Vec<String>,
}

struct AlbumUi {
  selected_index: usize,
  items: Vec<TableItem>,
  title: String,
  offset: usize,
}

fn table_visible_rows(app: &App, layout_chunk: Rect) -> usize {
  // Clamp the configured padding to half the table height so an oversized
  // value can never zero out the visible-row count (which would pin the
  // scroll offset to 0 and make off-screen rows unreachable).
  let padding = app
    .user_config
    .behavior
    .table_scroll_padding
    .min(layout_chunk.height / 2);
  layout_chunk
    .height
    .checked_sub(padding)
    .map(|height| height as usize)
    .unwrap_or(0)
}

fn window_at<T>(offset: usize, layout_chunk: Rect, items: &[T]) -> (usize, &[T]) {
  // The scroll offset math works with fewer rows than the drawable area (that
  // gap is the scroll padding below the selection), but the table still
  // renders rows into it, so slice a full chunk-height of rows to fill every
  // line.
  let offset = offset.min(items.len());
  let end = items
    .len()
    .min(offset.saturating_add(layout_chunk.height as usize));
  (offset, &items[offset..end])
}

/// Slice a backing collection down to the rows that can be visible in this
/// layout, so callers only format the viewport instead of the whole
/// collection. Returns the scroll offset and the visible slice; the offset
/// math must stay in sync with what `draw_table` expects.
fn visible_window<'a, T>(
  app: &App,
  layout_chunk: Rect,
  selected_index: usize,
  items: &'a [T],
) -> (usize, &'a [T]) {
  let visible_rows = table_visible_rows(app, layout_chunk);
  window_at(
    table_scroll_offset(selected_index, visible_rows),
    layout_chunk,
    items,
  )
}

/// Like `visible_window`, but anchored to a persisted scroll offset: the
/// cursor moves within the visible rows without moving the view, and the view
/// scrolls only when the cursor reaches the top visible row (going up) or the
/// padded bottom row (going down). The updated offset is written back to
/// `scroll_offset` so the next frame and the mouse handler see it.
fn visible_window_anchored<'a, T>(
  app: &App,
  layout_chunk: Rect,
  selected_index: usize,
  scroll_offset: &std::cell::Cell<usize>,
  items: &'a [T],
) -> (usize, &'a [T]) {
  let visible_rows = table_visible_rows(app, layout_chunk);
  let max_cursor_row = visible_rows.saturating_sub(1);

  let anchor = scroll_offset.get().min(items.len().saturating_sub(1));
  let offset = if selected_index < anchor {
    selected_index
  } else if selected_index > anchor.saturating_add(max_cursor_row) {
    selected_index - max_cursor_row
  } else {
    anchor
  };
  scroll_offset.set(offset);

  window_at(offset, layout_chunk, items)
}

fn table_columns(app: &App, table: TableColumnSet, layout_width: u16) -> Vec<ResolvedColumn> {
  let configured = match table {
    TableColumnSet::Songs => &app.user_config.tables.songs,
    TableColumnSet::AlbumTracks => &app.user_config.tables.album_tracks,
    TableColumnSet::Albums => &app.user_config.tables.albums,
    TableColumnSet::Podcasts => &app.user_config.tables.podcasts,
    TableColumnSet::Episodes => &app.user_config.tables.episodes,
    TableColumnSet::RecentlyPlayed => &app.user_config.tables.recently_played,
  };
  resolve_columns_localized(table, layout_width, configured, &app.strings().screens)
}

fn table_header(id: TableId, columns: &[ResolvedColumn]) -> TableHeader {
  TableHeader {
    id,
    items: columns
      .iter()
      .map(|column| TableHeaderItem {
        id: column.column_id,
        text: column.header.clone(),
        width: column.width,
      })
      .collect(),
  }
}

fn track_table_item(
  track: &TrackInfo,
  columns: &[ResolvedColumn],
  strings: &crate::core::i18n::Strings,
) -> TableItem {
  TableItem {
    id: track.id.clone().unwrap_or_default(),
    format: columns
      .iter()
      .map(|column| match column.id.as_str() {
        "liked" => String::new(),
        "index" => track.track_number.to_string(),
        "title" => track.display_name(strings).to_owned(),
        "artist" => track.artists.join(", "),
        "album" => track.album.clone(),
        "length" => millis_to_minutes(track.duration_ms as u128),
        "year" => release_year(track.release_date.as_deref())
          .unwrap_or_default()
          .to_string(),
        _ => String::new(),
      })
      .collect(),
  }
}

fn album_table_item(album: &SavedAlbumInfo, columns: &[ResolvedColumn], app: &App) -> TableItem {
  let has_liked_column = columns.iter().any(|column| column.id == "liked");
  TableItem {
    id: album.album.id.clone().unwrap_or_default(),
    format: columns
      .iter()
      .map(|column| match column.id.as_str() {
        "liked" => app.user_config.padded_liked_icon(),
        "title" => {
          if has_liked_column {
            album.album.name.clone()
          } else {
            format!(
              "{}{}",
              app.user_config.padded_liked_icon(),
              album.album.name
            )
          }
        }
        "artist" => join_artist_names(&album.album.artists),
        "date" => album.album.release_date.clone().unwrap_or_default(),
        _ => String::new(),
      })
      .collect(),
  }
}

fn podcast_table_item(show: &ShowInfo, columns: &[ResolvedColumn]) -> TableItem {
  TableItem {
    id: show.id.clone().unwrap_or_default(),
    format: columns
      .iter()
      .map(|column| match column.id.as_str() {
        "title" => show.name.clone(),
        "publisher" => show.publisher.clone(),
        _ => String::new(),
      })
      .collect(),
  }
}

fn episode_table_item(episode: &EpisodeInfo, columns: &[ResolvedColumn], app: &App) -> TableItem {
  let duration_ms = episode.duration_ms as u128;
  let (played_str, time_str) = match &episode.resume_point {
    Some(resume_point) => (
      if resume_point.fully_played {
        format!(" {}", app.user_config.behavior.episode_played_icon)
      } else {
        String::new()
      },
      format!(
        "{} / {}",
        millis_to_minutes(resume_point.resume_position_ms as u128),
        millis_to_minutes(duration_ms)
      ),
    ),
    None => (String::new(), millis_to_minutes(duration_ms)),
  };

  TableItem {
    id: episode.id.clone().unwrap_or_default(),
    format: columns
      .iter()
      .map(|column| match column.id.as_str() {
        "played" => played_str.clone(),
        "date" => episode.release_date.clone(),
        "title" => episode.name.clone(),
        "duration" => time_str.clone(),
        _ => String::new(),
      })
      .collect(),
  }
}

/// Format a local folder path like `Artist/Album` into an album-structured label.
fn format_local_album_label(app: &App, folder: &crate::core::plugin_api::PlaylistInfo) -> String {
  let raw = folder.display_name(app.strings());
  let display = if let Some((artist, album)) = raw.rsplit_once('/') {
    format!("\u{1F4BF} {} — {}", album.trim(), artist.trim())
  } else {
    format!("\u{1F4BF} {}", raw)
  };
  if folder.track_count > 0 {
    app.strings().screens.folder_tracks(&display, folder.track_count)
  } else {
    display
  }
}

/// Entries `(uri, display_label)` shown in the Library screen for the active view & filter modes.
pub fn library_entries(app: &App) -> Vec<(String, String)> {
  use crate::core::app::{LibraryFilterMode, LibraryViewMode};
  use std::collections::BTreeMap;

  let mut out = Vec::new();
  let mode = app.view.library_view_mode;
  let filter = app.view.library_filter_mode;

  let db = crate::sources::lossless_relay::db::Database::open_default().ok();

  // Local Favorites and Spotify Liked Songs kept strictly separate
  if matches!(filter, LibraryFilterMode::All | LibraryFilterMode::Playlists) {
    let fav_count = db
      .as_ref()
      .and_then(|d| d.get_playlist_tracks("local:playlist:favorites").ok())
      .map(|t| t.len())
      .unwrap_or(0);
    out.push((
      "local:playlist:favorites".to_string(),
      format!("♥ Local Favorites ({fav_count})"),
    ));
    let sp_liked_pl = db
      .as_ref()
      .and_then(|d| d.get_imported_playlist("spotify:personal:liked_songs").ok())
      .flatten();
    let sp_liked_tracks = db
      .as_ref()
      .and_then(|d| d.get_playlist_tracks("spotify:personal:liked_songs").ok())
      .map(|t| t.len())
      .unwrap_or(0);
    if sp_liked_pl.is_some() || sp_liked_tracks > 0 {
      out.push((
        "spotify:personal:liked_songs".to_string(),
        format!("♥ Spotify Liked ({sp_liked_tracks})"),
      ));
    }
  }

  let downloaded = db
    .as_ref()
    .and_then(|d| d.list_downloaded_tracks().ok())
    .unwrap_or_default();

  // Tracks filter (sorted by Artist -> Album -> Disc -> Track # -> Title)
  if matches!(filter, LibraryFilterMode::Tracks) {
    if matches!(mode, LibraryViewMode::Combined | LibraryViewMode::LocalAlbum) {
      let mut sorted: Vec<_> = downloaded
        .iter()
        .filter(|d| std::path::Path::new(&d.file_path).exists())
        .collect();
      sorted.sort_by_cached_key(|d| {
        let (disc, track_num) =
          crate::sources::lossless_relay::archiver::read_audio_disc_and_track(
            std::path::Path::new(&d.file_path),
          );
        let order_num = if track_num == 0 { u32::MAX } else { track_num };
        (
          d.artist.to_lowercase(),
          d.album.as_deref().unwrap_or("").to_lowercase(),
          disc,
          order_num,
          d.title.to_lowercase(),
        )
      });
      for d in sorted {
        let label = format!("{} — {}", d.title, d.artist);
        let label = if mode == LibraryViewMode::Combined {
          format!("[Local] {label}")
        } else {
          label
        };
        out.push((format!("library:track:{}", d.source_track_id), label));
      }
    }
    return out;
  }

  // Albums filter
  if matches!(filter, LibraryFilterMode::Albums) {
    let mut albums: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for d in &downloaded {
      if !std::path::Path::new(&d.file_path).exists() {
        continue;
      }
      let alb = d
        .album
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Singles")
        .to_string();
      let entry = albums.entry(alb).or_insert_with(|| (d.artist.clone(), 0));
      entry.1 += 1;
    }
    for (alb, (artist, count)) in albums {
      out.push((
        format!("library:album:{alb}"),
        format!("{alb} — {artist} ({count})"),
      ));
    }
    if matches!(mode, LibraryViewMode::Combined | LibraryViewMode::LocalAlbum) {
      for folder in app.local_playlists() {
        let label = format_local_album_label(app, folder);
        out.push((folder.uri.clone(), label));
      }
    }
    return out;
  }

  // Artists filter
  if matches!(filter, LibraryFilterMode::Artists) {
    let mut artists: BTreeMap<String, usize> = BTreeMap::new();
    for d in &downloaded {
      if !std::path::Path::new(&d.file_path).exists() {
        continue;
      }
      let name = if d.artist.trim().is_empty() {
        "Unknown Artist".to_string()
      } else {
        d.artist.trim().to_string()
      };
      *artists.entry(name).or_default() += 1;
    }
    for (artist, count) in artists {
      out.push((
        format!("library:artist:{artist}"),
        format!("{artist} ({count})"),
      ));
    }
    return out;
  }

  // Playlists filter (and included in All)
  if let Some(ref d) = db {
    if let Ok(pls) = d.list_imported_playlists() {
      for p in pls {
        if p.id == "local:playlist:favorites" || p.id == "spotify:personal:liked_songs" {
          continue;
        }
        let tag = match p.platform.as_str() {
          "spotify" => "[Spotify] ",
          "youtube" => "[YouTube] ",
          _ => "",
        };
        out.push((p.id, format!("{tag}{} ({})", p.title, p.track_count)));
      }
    }
  }

  if filter == LibraryFilterMode::Playlists {
    #[cfg(feature = "subsonic")]
    if matches!(mode, LibraryViewMode::Combined | LibraryViewMode::MornyeOnly) {
      for pl in app.subsonic_playlists() {
        out.push((pl.uri.clone(), format!("[Mornye] {}", pl.display_name(app.strings()))));
      }
    }
    return out;
  }

  // All view: include local folders + Mornye server + downloaded tracks
  if matches!(mode, LibraryViewMode::Combined | LibraryViewMode::LocalAlbum) {
    for folder in app.local_playlists() {
      let label = format_local_album_label(app, folder);
      let prefixed = if mode == LibraryViewMode::Combined {
        format!("[Local] {label}")
      } else {
        label
      };
      out.push((folder.uri.clone(), prefixed));
    }
  }

  #[cfg(feature = "subsonic")]
  if matches!(mode, LibraryViewMode::Combined | LibraryViewMode::MornyeOnly) {
    for pl in app.subsonic_playlists() {
      let base = if pl.track_count > 0 {
        app.strings().screens.folder_tracks(pl.display_name(app.strings()), pl.track_count)
      } else {
        pl.display_name(app.strings()).to_string()
      };
      let prefixed = if mode == LibraryViewMode::Combined {
        format!("[Mornye] {base}")
      } else {
        base
      };
      out.push((pl.uri.clone(), prefixed));
    }
  }

  if matches!(mode, LibraryViewMode::Combined | LibraryViewMode::LocalAlbum) {
    for d in &downloaded {
      if std::path::Path::new(&d.file_path).exists() {
        out.push((
          format!("library:track:{}", d.source_track_id),
          format!("{} — {}", d.title, d.artist),
        ));
      }
    }
  }

  let q = app.view.library_filter_query.trim().to_lowercase();
  if !q.is_empty() {
    out.retain(|(_, label)| label.to_lowercase().contains(&q));
  }

  out
}

/// Render the unified Library browser with 3 views:
/// Combined (Local + Mornye), Local Offline (Album-structured), and Mornye Server Only.
pub fn draw_local_browser(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  use crate::core::app::LibraryViewMode;
  use ratatui::{
    layout::{Constraint, Layout},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
  };

  let st = super::util::source_theme(crate::core::source::Source::Local);
  let folder_hint = crate::core::paths::music_archive_dir()
    .map(|p| p.display().to_string())
    .unwrap_or_else(|| "~/Music/EchoVena".to_string());
  let (banner_area, list_area) = if layout_chunk.height >= 6 {
    let [top, bottom] = layout_chunk.layout(&Layout::vertical([
      Constraint::Length(4),
      Constraint::Min(3),
    ]));
    (Some(top), bottom)
  } else {
    (None, layout_chunk)
  };

  let entries = library_entries(app);
  if let Some(area) = banner_area {
    let mode = app.view.library_view_mode;
    let tab_span = |m: LibraryViewMode, label: &'static str, accent: ratatui::style::Color| {
      if mode == m {
        Span::styled(
          format!(" ● [{label}] "),
          Style::default().fg(accent).add_modifier(Modifier::BOLD),
        )
      } else {
        Span::styled(
          format!(" ○ {label} "),
          Style::default().fg(app.user_config.theme.inactive.into()),
        )
      }
    };
    let mornye_accent = super::util::source_theme(crate::core::source::Source::Subsonic).accent;
    let cur_filter = app.view.library_filter_mode;
    let filter_span = |fm: crate::core::app::LibraryFilterMode| {
      if cur_filter == fm {
        Span::styled(
          format!(" [{}] ", fm.label()),
          Style::default()
            .fg(app.user_config.theme.selected.into())
            .add_modifier(Modifier::BOLD),
        )
      } else {
        Span::styled(
          format!(" {} ", fm.label()),
          Style::default().fg(app.user_config.theme.inactive.into()),
        )
      }
    };
    let trailing = if app.view.library_filter_editing || !app.view.library_filter_query.is_empty() {
      let cursor = if app.view.library_filter_editing { "▏" } else { "" };
      Span::styled(
        format!("/{}{}", app.view.library_filter_query, cursor),
        Style::default().fg(app.user_config.theme.selected.into()),
      )
    } else {
      Span::styled(
        folder_hint,
        Style::default().fg(app.user_config.theme.inactive.into()),
      )
    };
    let banner = Paragraph::new(vec![
      Line::from(vec![
        tab_span(LibraryViewMode::Combined, "1 Combined", app.user_config.theme.selected.into()),
        Span::styled("·", Style::default().fg(app.user_config.theme.inactive.into())),
        tab_span(LibraryViewMode::LocalAlbum, "2 Local", st.accent),
        Span::styled("·", Style::default().fg(app.user_config.theme.inactive.into())),
        tab_span(LibraryViewMode::MornyeOnly, "3 Mornye", mornye_accent),
        Span::styled(
          format!("  ({})", entries.len()),
          Style::default().fg(app.user_config.theme.inactive.into()),
        ),
      ]),
      Line::from(vec![
        filter_span(crate::core::app::LibraryFilterMode::All),
        filter_span(crate::core::app::LibraryFilterMode::Tracks),
        filter_span(crate::core::app::LibraryFilterMode::Albums),
        filter_span(crate::core::app::LibraryFilterMode::Artists),
        filter_span(crate::core::app::LibraryFilterMode::Playlists),
        Span::styled("  ·  ", Style::default().fg(app.user_config.theme.inactive.into())),
        trailing,
      ]),
    ])
    .block(
      Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(st.accent))
        .title(Span::styled(" Library ", Style::default().fg(st.accent).add_modifier(Modifier::BOLD))),
    );
    f.render_widget(banner, area);
  }

  let current_route = app.get_current_route();
  let highlight_state = (
    current_route.active_block == ActiveBlock::LocalBrowser,
    current_route.hovered_block == ActiveBlock::LocalBrowser,
  );

  let items: Vec<String> = entries.into_iter().map(|(_, label)| label).collect();

  let title = if items.is_empty() {
    app.strings().screens.local_files_empty
  } else {
    app.strings().screens.local_files
  };
  let selected = (!items.is_empty()).then(|| app.view.local_playlists_index.min(items.len() - 1));

  super::util::draw_selectable_list(
    f,
    app,
    list_area,
    title,
    &items,
    highlight_state,
    selected,
    &app.view.local_files_scroll_offset,
  );
}

pub fn draw_artist_table(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  let header = TableHeader {
    id: TableId::Artist,
    items: vec![TableHeaderItem {
      text: app.strings().screens.artist.to_string(),
      width: get_percentage_width(layout_chunk.width, 1.0),
      ..Default::default()
    }],
  };

  let current_route = app.get_current_route();
  let highlight_state = (
    current_route.active_block == ActiveBlock::Artists,
    current_route.hovered_block == ActiveBlock::Artists,
  );

  // Directly calculate window over all continuous artists:
  let (offset, visible) =
    visible_window(app, layout_chunk, app.view.artists_list_index, &app.artists);
  let items = visible
    .iter()
    .map(|item| TableItem {
      id: item.id.clone().unwrap_or_default(),
      format: vec![item.name.to_owned()],
    })
    .collect::<Vec<TableItem>>();

  draw_table(
    f,
    app,
    layout_chunk,
    (app.strings().screens.artists, &header),
    &items,
    app.view.artists_list_index,
    offset,
    highlight_state,
  );
}

pub fn draw_podcast_table(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  let columns = table_columns(app, TableColumnSet::Podcasts, layout_chunk.width);
  let header = table_header(TableId::Podcast, &columns);

  let current_route = app.get_current_route();

  let highlight_state = (
    current_route.active_block == ActiveBlock::Podcasts,
    current_route.hovered_block == ActiveBlock::Podcasts,
  );

  if let Some(saved_shows) = app.library().saved_shows.get_results(None) {
    let (offset, visible) = visible_window(
      app,
      layout_chunk,
      app.view.shows_list_index,
      &saved_shows.items,
    );
    let items = visible
      .iter()
      .map(|show| podcast_table_item(show, &columns))
      .collect::<Vec<TableItem>>();

    draw_table(
      f,
      app,
      layout_chunk,
      (app.strings().screens.podcasts, &header),
      &items,
      app.view.shows_list_index,
      offset,
      highlight_state,
    )
  } else {
    draw_table(
      f,
      app,
      layout_chunk,
      (app.strings().screens.podcasts, &header),
      &[],
      app.view.shows_list_index,
      0,
      highlight_state,
    )
  }
}

pub fn draw_album_table(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  let columns = table_columns(app, TableColumnSet::AlbumTracks, layout_chunk.width);
  let header = table_header(TableId::Album, &columns);

  let current_route = app.get_current_route();
  let highlight_state = (
    current_route.active_block == ActiveBlock::AlbumTracks,
    current_route.hovered_block == ActiveBlock::AlbumTracks,
  );

  let album_ui = match &app.album_table_context {
    AlbumTableContext::Simplified => {
      app
        .selected_album_simplified
        .as_ref()
        .map(|selected_album_simplified| {
          let (offset, visible) = visible_window(
            app,
            layout_chunk,
            selected_album_simplified.selected_index,
            &selected_album_simplified.tracks.items,
          );
          AlbumUi {
            items: visible
              .iter()
              .map(|item| track_table_item(item, &columns, app.strings()))
              .collect::<Vec<TableItem>>(),
            title: app.strings().screens.title_by_artist(
              &selected_album_simplified.album.name,
              &join_artist_names(&selected_album_simplified.album.artists),
            ),
            selected_index: selected_album_simplified.selected_index,
            offset,
          }
        })
    }
    AlbumTableContext::Full => app.selected_album_full.as_ref().map(|selected_album| {
      let (offset, visible) = visible_window(
        app,
        layout_chunk,
        app.view.saved_album_tracks_index,
        &selected_album.album.tracks,
      );
      AlbumUi {
        items: visible
          .iter()
          .map(|item| track_table_item(item, &columns, app.strings()))
          .collect::<Vec<TableItem>>(),
        title: app.strings().screens.title_by_artist(
          &selected_album.album.name,
          &join_artist_names(&selected_album.album.artists),
        ),
        selected_index: app.view.saved_album_tracks_index,
        offset,
      }
    }),
  };

  if let Some(album_ui) = album_ui {
    draw_table(
      f,
      app,
      layout_chunk,
      (&album_ui.title, &header),
      &album_ui.items,
      album_ui.selected_index,
      album_ui.offset,
      highlight_state,
    );
  };
}

pub fn draw_recommendations_table(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  let columns = table_columns(app, TableColumnSet::Songs, layout_chunk.width);
  let header = table_header(TableId::Song, &columns);

  let current_route = app.get_current_route();
  let highlight_state = (
    current_route.active_block == ActiveBlock::TrackTable,
    current_route.hovered_block == ActiveBlock::TrackTable,
  );

  let (offset, visible) = visible_window_anchored(
    app,
    layout_chunk,
    app.view.track_table_index,
    &app.view.track_table_scroll_offset,
    &app.track_table.tracks,
  );
  let items = visible
    .iter()
    .map(|item| track_table_item(item, &columns, app.strings()))
    .collect::<Vec<TableItem>>();
  // match RecommendedContext
  let recommendations_ui = match &app.recommendations_context {
    Some(RecommendationsContext::Song) => app
      .strings()
      .screens
      .recommendations_song(&app.recommendations_seed),
    Some(RecommendationsContext::Artist) => app
      .strings()
      .screens
      .recommendations_artist(&app.recommendations_seed),
    None => app.strings().screens.recommendations.to_string(),
  };
  draw_table(
    f,
    app,
    layout_chunk,
    (&recommendations_ui[..], &header),
    &items,
    app.view.track_table_index,
    offset,
    highlight_state,
  )
}

pub fn draw_song_table(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  let columns = table_columns(app, TableColumnSet::Songs, layout_chunk.width);
  let header = table_header(TableId::Song, &columns);

  let current_route = app.get_current_route();
  let highlight_state = (
    current_route.active_block == ActiveBlock::TrackTable,
    current_route.hovered_block == ActiveBlock::TrackTable,
  );

  let (offset, visible) = visible_window_anchored(
    app,
    layout_chunk,
    app.view.track_table_index,
    &app.view.track_table_scroll_offset,
    &app.track_table.tracks,
  );
  let items = visible
    .iter()
    .map(|item| track_table_item(item, &columns, app.strings()))
    .collect::<Vec<TableItem>>();

  let title = if app.is_playlist_track_table_context() {
    if let Some(query) = app.pending_playlist_track_search.as_ref() {
      app.strings().screens.songs_searching(query)
    } else if let Some(query) = app.active_playlist_track_filter.as_ref() {
      app.strings().screens.songs_filtered(query)
    } else if let Some(uri) = app.source_table_uri() {
      let count = app.track_table.tracks.len();
      if uri.starts_with("spotify:") {
        let name = app.all_playlists().iter().find(|p| p.uri.as_str() == uri || p.id.as_deref().map(|id| format!("spotify:playlist:{id}")).as_deref() == Some(uri)).map(|p| p.name.clone());
        let db_name = crate::sources::lossless_relay::db::Database::open_default().ok().and_then(|db| db.get_imported_playlist(uri).ok().flatten()).map(|p| p.title);
        let pl_title = name.or(db_name).unwrap_or_else(|| "Playlist".to_string());
        format!("Playlist: Spotify — {} ({} tracks)", pl_title, count)
      } else if uri.starts_with("yt:") || uri.starts_with("youtube:") {
        let name = app.youtube_playlists().iter().find(|p| p.uri.as_str() == uri).map(|p| p.name.clone());
        let db_name = crate::sources::lossless_relay::db::Database::open_default().ok().and_then(|db| db.get_imported_playlist(uri).ok().flatten()).map(|p| p.title);
        let pl_title = name.or(db_name).unwrap_or_else(|| "Playlist".to_string());
        format!("Playlist: YouTube — {} ({} tracks)", pl_title, count)
      } else if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
        if let Ok(Some(pl)) = db.get_imported_playlist(uri) {
          let platform_label = match pl.platform.as_str() {
            "spotify" | "spotify_synced" => "Spotify",
            "youtube" | "ytmusic" => "YouTube",
            _ => "EchoVena",
          };
          format!("Playlist: {} — {} ({} tracks)", platform_label, pl.title, count)
        } else {
          format!("Playlist: EchoVena — {} tracks", count)
        }
      } else {
        format!("Playlist: EchoVena — {} tracks", count)
      }
    } else {
      app.strings().screens.songs.to_string()
    }
  } else {
    app.strings().screens.songs.to_string()
  };
  let title = format!("{} │ Scope: {} [Tab]", title, app.view.song_list_scope.label());

  if app.view.song_list_scope != crate::core::app::SongListScope::Title {
    let rows = crate::core::app::song_list_rows(
      &app.track_table.tracks,
      app.view.song_list_scope,
      &app.view.song_list_expanded,
    );
    let cursor = app.view.song_list_cursor.min(rows.len().saturating_sub(1));
    let visible_rows = layout_chunk.height.saturating_sub(3) as usize;
    let offset = table_scroll_offset(cursor, visible_rows);
    let title_idx = header.get_index(ColumnId::Title).unwrap_or(0);
    let items = rows
      .iter()
      .skip(offset)
      .take(visible_rows.max(1))
      .map(|row| match row {
        crate::core::app::SongListRow::Group { key, count, expanded } => {
          let mut format = vec![String::new(); header.items.len()];
          if let Some(cell) = format.get_mut(title_idx) {
            *cell = format!("{} {} ({})", if *expanded { "▼" } else { "▶" }, key, count);
          }
          TableItem { id: String::new(), format }
        }
        crate::core::app::SongListRow::Track(i) => {
          let mut item = track_table_item(&app.track_table.tracks[*i], &columns, app.strings());
          if let Some(cell) = item.format.get_mut(title_idx) {
            cell.insert_str(0, "    ");
          }
          item
        }
      })
      .collect::<Vec<TableItem>>();
    return draw_table(f, app, layout_chunk, (&title, &header), &items, cursor, offset, highlight_state);
  }

  draw_table(
    f,
    app,
    layout_chunk,
    (&title, &header),
    &items,
    app.view.track_table_index,
    offset,
    highlight_state,
  )
}

pub fn draw_album_list(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  let columns = table_columns(app, TableColumnSet::Albums, layout_chunk.width);
  let header = table_header(TableId::AlbumList, &columns);

  let current_route = app.get_current_route();

  let highlight_state = (
    current_route.active_block == ActiveBlock::AlbumList,
    current_route.hovered_block == ActiveBlock::AlbumList,
  );

  let selected_song_index = app.view.album_list_index;

  if let Some(saved_albums) = app.library().saved_albums.get_results(None) {
    let (offset, visible) =
      visible_window(app, layout_chunk, selected_song_index, &saved_albums.items);
    let items = visible
      .iter()
      .map(|saved_album| album_table_item(saved_album, &columns, app))
      .collect::<Vec<TableItem>>();

    draw_table(
      f,
      app,
      layout_chunk,
      (app.strings().screens.saved_albums, &header),
      &items,
      selected_song_index,
      offset,
      highlight_state,
    )
  } else {
    draw_table(
      f,
      app,
      layout_chunk,
      (app.strings().screens.saved_albums, &header),
      &[],
      selected_song_index,
      0,
      highlight_state,
    )
  }
}

pub fn draw_show_episodes(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  let columns = table_columns(app, TableColumnSet::Episodes, layout_chunk.width);
  let header = table_header(TableId::PodcastEpisodes, &columns);

  let current_route = app.get_current_route();

  let highlight_state = (
    current_route.active_block == ActiveBlock::EpisodeTable,
    current_route.hovered_block == ActiveBlock::EpisodeTable,
  );

  let title = match &app.episode_table_context {
    EpisodeTableContext::Simplified => match &app.selected_show_simplified {
      Some(selected_show) => app
        .strings()
        .screens
        .title_by_artist(&selected_show.show.name, &selected_show.show.publisher),
      None => app.strings().screens.episodes.to_owned(),
    },
    EpisodeTableContext::Full => match &app.selected_show_full {
      Some(selected_show) => app
        .strings()
        .screens
        .title_by_artist(&selected_show.show.name, &selected_show.show.publisher),
      None => app.strings().screens.episodes.to_owned(),
    },
  };

  if let Some(episodes) = app.library().show_episodes.get_results(None) {
    let (offset, visible) = visible_window(
      app,
      layout_chunk,
      app.view.episode_list_index,
      &episodes.items,
    );
    let items = visible
      .iter()
      .map(|episode| episode_table_item(episode, &columns, app))
      .collect::<Vec<TableItem>>();

    draw_table(
      f,
      app,
      layout_chunk,
      (&title, &header),
      &items,
      app.view.episode_list_index,
      offset,
      highlight_state,
    );
  } else {
    draw_table(
      f,
      app,
      layout_chunk,
      (&title, &header),
      &[],
      app.view.episode_list_index,
      0,
      highlight_state,
    );
  }
}

pub fn draw_recently_played_table(f: &mut Frame<'_>, app: &App, layout_chunk: Rect) {
  let columns = table_columns(app, TableColumnSet::RecentlyPlayed, layout_chunk.width);
  let header = table_header(TableId::RecentlyPlayed, &columns);

  let current_route = app.get_current_route();

  let highlight_state = (
    current_route.active_block == ActiveBlock::RecentlyPlayed,
    current_route.hovered_block == ActiveBlock::RecentlyPlayed,
  );

  let selected_song_index = app.view.recently_played_index;

  if let Some(recently_played) = &app.recently_played {
    let (offset, visible) = visible_window(
      app,
      layout_chunk,
      selected_song_index,
      &recently_played.items,
    );
    let items = visible
      .iter()
      .map(|item| track_table_item(item, &columns, app.strings()))
      .collect::<Vec<TableItem>>();

    draw_table(
      f,
      app,
      layout_chunk,
      (app.strings().screens.recent_tracks, &header),
      &items,
      selected_song_index,
      offset,
      highlight_state,
    )
  } else {
    draw_table(
      f,
      app,
      layout_chunk,
      (app.strings().screens.recent_tracks, &header),
      &[],
      selected_song_index,
      0,
      highlight_state,
    )
  }
}

#[allow(clippy::too_many_arguments)]
fn draw_table(
  f: &mut Frame<'_>,
  app: &App,
  layout_chunk: Rect,
  table_layout: (&str, &TableHeader), // (title, header colums)
  items: &[TableItem], // Visible window only (see `visible_window`); same length as `header_columns`
  selected_index: usize,
  offset: usize, // Index of `items[0]` within the full backing collection
  highlight_state: (bool, bool),
) {
  let selected_style = get_color(highlight_state, app.user_config.theme)
    .add_modifier(app.user_config.behavior.emphasis(Modifier::BOLD));

  let track_playing_index = app.current_playback_context.as_ref().and_then(|ctx| {
    ctx.item.as_ref().and_then(|item| match item {
      PlayableItem::Track(track) => {
        let track_id_str = track.id.as_ref().map(|id| id.id().to_string());
        items.iter().position(|item| {
          track_id_str
            .as_ref()
            .map(|id| id == &item.id)
            .unwrap_or(false)
        })
      }
      PlayableItem::Episode(episode) => {
        let episode_id_str = episode.id.id().to_string();
        items.iter().position(|item| episode_id_str == item.id)
      }
      _ => None,
    })
  });

  let (title, header) = table_layout;

  let rows = items.iter().enumerate().map(|(i, item)| {
    let mut formatted_row = item.format.clone();
    let mut style = app.user_config.theme.base_style(); // default styling

    // if table displays songs
    match header.id {
      TableId::Song | TableId::RecentlyPlayed | TableId::Album => {
        // First check if the song should be highlighted because it is currently playing.
        // The marker goes on the title cell, falling back to the first cell when the
        // user's column config omits `title` so the playing row is never unmarked.
        if track_playing_index == Some(i) {
          let title_idx = header.get_index(ColumnId::Title).unwrap_or(0);
          if let Some(cell) = formatted_row.get_mut(title_idx) {
            cell.insert_str(0, &app.user_config.padded_playing_icon());
          }
          style = Style::default()
            .fg(app.user_config.theme.active.into())
            .add_modifier(app.user_config.behavior.emphasis(Modifier::BOLD));
        }

        // Show this the liked icon if the song is liked
        if let Some(liked_idx) = header.get_index(ColumnId::Liked) {
          if app.liked_song_ids_set().contains(item.id.as_str()) {
            formatted_row[liked_idx] = app.user_config.padded_liked_icon();
          }
        }
      }
      TableId::PodcastEpisodes if track_playing_index == Some(i) => {
        let name_idx = header.get_index(ColumnId::Title).unwrap_or(0);
        if let Some(cell) = formatted_row.get_mut(name_idx) {
          cell.insert_str(0, &app.user_config.padded_playing_icon());
        }
        style = Style::default()
          .fg(app.user_config.theme.active.into())
          .add_modifier(app.user_config.behavior.emphasis(Modifier::BOLD));
      }
      _ => {}
    }

    // Next check if the item is under selection.
    if Some(i) == selected_index.checked_sub(offset) {
      style = selected_style;
    }

    // Return row styled data
    Row::new(formatted_row).style(style)
  });

  let widths = header
    .items
    .iter()
    .map(|h| Constraint::Length(h.width))
    .collect::<Vec<Constraint>>();

  let table = Table::new(rows, &widths)
    .header(
      Row::new(header.items.iter().map(|h| h.text.as_str()))
        .style(Style::default().fg(app.user_config.theme.header.into())),
    )
    .block(
      Block::default()
        .borders(Borders::ALL)
        .style(app.user_config.theme.base_style())
        .title(Span::styled(
          title,
          get_color(highlight_state, app.user_config.theme),
        ))
        .border_style(get_color(highlight_state, app.user_config.theme)),
    )
    .style(app.user_config.theme.base_style());
  f.render_widget(table, layout_chunk);
}

pub fn table_scroll_offset(selected_index: usize, visible_rows: usize) -> usize {
  if visible_rows == 0 {
    return 0;
  }

  selected_index.saturating_sub(visible_rows.saturating_sub(1))
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::core::plugin_api::PlaylistInfo;
  use ratatui::{backend::TestBackend, Terminal};

  fn rendered(app: &App, area: Rect) -> String {
    rendered_with(app, area, draw_local_browser)
  }

  fn rendered_with(app: &App, area: Rect, draw: fn(&mut Frame<'_>, &App, Rect)) -> String {
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    terminal.draw(|f| draw(f, app, area)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..area.height)
      .flat_map(|y| (0..area.width).map(move |x| (x, y)))
      .filter_map(|(x, y)| buffer.cell((x, y)).map(|c| c.symbol().to_string()))
      .collect()
  }

  fn folder(name: &str, track_count: u32) -> PlaylistInfo {
    PlaylistInfo {
      generated_name: None,
      uri: format!("file:///music/{name}"),
      name: name.to_string(),
      owner: "local".to_string(),
      track_count,
      id: None,
      owner_id: None,
      collaborative: false,
      public: None,
      image_url: None,
    }
  }

  fn track(i: u32) -> TrackInfo {
    TrackInfo {
      generated_name: None,
      uri: Some(format!("spotify:track:{i:022}")),
      name: format!("Track {i}"),
      artists: vec![format!("Artist {i}")],
      album: format!("Album {i}"),
      duration_ms: 180_000,
      id: Some(format!("{i:022}")),
      album_id: None,
      artist_refs: Vec::new(),
      is_playable: true,
      is_local: false,
      track_number: i + 1,
      explicit: false,
      image_url: None,
      release_date: None,
    }
  }

  fn column(id: &str) -> crate::core::user_config::ColumnSpec {
    crate::core::user_config::ColumnSpec {
      id: id.to_string(),
      ..Default::default()
    }
  }

  fn dated(release_date: Option<&str>) -> TrackInfo {
    TrackInfo {
      release_date: release_date.map(str::to_string),
      ..track(1)
    }
  }

  #[test]
  fn the_year_column_renders_the_album_release_year() {
    let columns = resolve_columns(
      TableColumnSet::Songs,
      80,
      &[column("title"), column("year")],
    );
    for date in ["1997", "1997-01", "1997-01-20"] {
      assert_eq!(
        track_table_item(&dated(Some(date)), &columns, &crate::core::i18n::EN).format,
        ["Track 1", "1997"],
        "{date}"
      );
    }
  }

  #[test]
  fn the_year_column_is_empty_for_an_unknown_release_date() {
    let columns = resolve_columns(TableColumnSet::Songs, 80, &[column("year")]);
    for date in [None, Some(""), Some("0000")] {
      assert_eq!(
        track_table_item(&dated(date), &columns, &crate::core::i18n::EN).format,
        [""],
        "{date:?}"
      );
    }
  }

  #[test]
  fn a_configured_year_column_shows_in_the_song_table() {
    let mut app = App::default();
    app.user_config.tables.songs = vec![column("title"), column("year")];
    app.track_table.tracks = vec![dated(Some("1997-01-20"))];

    let content = rendered_with(&app, Rect::new(0, 0, 60, 6), draw_song_table);
    assert!(content.contains("Year"), "header: {content}");
    assert!(content.contains("1997"), "row: {content}");
  }

  #[test]
  fn song_table_fills_rows_below_scroll_padding() {
    let mut app = App::default();
    app.track_table.tracks = (0..30).map(track).collect();
    app.view.track_table_index = 15;

    // Height 12 with the default scroll padding of 5: the scroll offset math
    // treats 7 rows as visible, but the drawable area holds 9 data rows
    // (12 minus 2 borders and 1 header). The rows past the padding window
    // must still be filled with the following tracks, not left blank.
    let area = Rect::new(0, 0, 80, 12);
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    terminal.draw(|f| draw_song_table(f, &app, area)).unwrap();
    let buffer = terminal.backend().buffer();
    let content: String = (0..area.height)
      .flat_map(|y| (0..area.width).map(move |x| (x, y)))
      .filter_map(|(x, y)| buffer.cell((x, y)).map(|c| c.symbol().to_string()))
      .collect();

    for i in [15, 16, 17] {
      assert!(
        content.contains(&format!("Track {i}")),
        "row for track {i} should be rendered: {content}"
      );
    }
    assert!(
      !content.contains("Track 18"),
      "track 18 is below the drawable area and should not be rendered: {content}"
    );
  }

  #[test]
  fn song_table_view_stays_anchored_until_cursor_hits_top() {
    let mut app = App::default();
    app.track_table.tracks = (0..30).map(track).collect();

    let area = Rect::new(0, 0, 80, 12);
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    let first_data_row = |terminal: &Terminal<TestBackend>| -> String {
      let buffer = terminal.backend().buffer();
      (0..area.width)
        .filter_map(|x| buffer.cell((x, 2)).map(|c| c.symbol().to_string()))
        .collect()
    };

    // Scroll down to row 15: with height 12 and default padding 5 the offset
    // math treats 7 rows as visible, so the view lands at offset 9.
    app.view.track_table_index = 15;
    terminal.draw(|f| draw_song_table(f, &app, area)).unwrap();
    assert!(
      first_data_row(&terminal).contains("Track 9"),
      "view should scroll to offset 9"
    );

    // Moving the cursor back up within the window must NOT move the view.
    app.view.track_table_index = 12;
    terminal.draw(|f| draw_song_table(f, &app, area)).unwrap();
    assert!(
      first_data_row(&terminal).contains("Track 9"),
      "view should stay anchored while the cursor moves inside the window"
    );

    // At the top visible row the view still holds...
    app.view.track_table_index = 9;
    terminal.draw(|f| draw_song_table(f, &app, area)).unwrap();
    assert!(
      first_data_row(&terminal).contains("Track 9"),
      "cursor on the top visible row should not scroll yet"
    );

    // ...and only going past it scrolls the view up.
    app.view.track_table_index = 8;
    terminal.draw(|f| draw_song_table(f, &app, area)).unwrap();
    assert!(
      first_data_row(&terminal).contains("Track 8"),
      "going above the top visible row should scroll the view up"
    );
  }

  #[test]
  fn local_browser_lists_folders_with_track_counts() {
    let mut app = App::default();
    *app.local_playlists_mut() = vec![folder("MyAlbum", 3)];
    let content = rendered(&app, Rect::new(0, 0, 80, 12));
    assert!(
      content.contains("MyAlbum (3 tracks)"),
      "folder name and track count should render: {content}"
    );
  }

  #[test]
  fn local_browser_says_track_for_a_one_track_folder() {
    let mut app = App::default();
    *app.local_playlists_mut() = vec![folder("Single", 1)];
    let content = rendered(&app, Rect::new(0, 0, 80, 12));
    assert!(
      content.contains("Single (1 track)"),
      "a one-track folder should use the singular: {content}"
    );
  }

  #[test]
  fn local_browser_empty_shows_config_hint() {
    let app = App::default();
    let content = rendered(&app, Rect::new(0, 0, 80, 12));
    assert!(
      content.contains("Favorites"),
      "Library should pin Favorites even when no local folders exist: {content}"
    );
  }

  fn assert_empty_titled_table(draw: fn(&mut Frame<'_>, &App, Rect), title: &str) {
    let app = App::default();
    let content = rendered_with(&app, Rect::new(0, 0, 80, 8), draw);
    assert!(
      content.contains(title),
      "pane should show the {title:?} title before data loads: {content}"
    );
  }

  #[test]
  fn album_list_draws_an_empty_titled_table_before_data_loads() {
    assert_empty_titled_table(draw_album_list, "Saved Albums");
  }

  #[test]
  fn podcast_table_draws_an_empty_titled_table_before_data_loads() {
    assert_empty_titled_table(draw_podcast_table, "Podcasts");
  }

  #[test]
  fn recently_played_draws_an_empty_titled_table_before_data_loads() {
    assert_empty_titled_table(draw_recently_played_table, "History");
  }

  #[test]
  fn show_episodes_draws_an_empty_titled_table_before_data_loads() {
    assert_empty_titled_table(draw_show_episodes, "Episodes");
  }
  #[test]
  fn cached_generated_track_titles_follow_language_in_table_cells_without_renaming_user_tracks() {
    use crate::core::i18n::Language;
    use crate::core::plugin_api::GeneratedTrackName;
    let mut app = App::default();
    let mut generated = track(0);
    generated.name = "Unknown Track".into();
    generated.generated_name = Some(GeneratedTrackName::LocalUnknown);
    let mut user = generated.clone();
    user.generated_name = None;
    let columns = resolve_columns(TableColumnSet::Songs, 80, &[column("title")]);
    for language in [Language::En, Language::ZhHans, Language::ZhHant] {
      app.user_config.behavior.language = language;
      app.refresh_language();
      assert_eq!(
        track_table_item(&generated, &columns, app.strings()).format,
        [app.strings().status.infra.local_unknown_track]
      );
      assert_eq!(
        track_table_item(&user, &columns, app.strings()).format,
        ["Unknown Track"]
      );
      assert_eq!(generated.name, "Unknown Track");
    }
  }
}
