use super::common_key_events;
use crate::core::app::App;
use crate::tui::event::Key;

/// Handler for the Local Files folder browser: a list of folders (one per
/// subdirectory of the configured music directory). Enter opens a folder's
/// tracks in the shared track table.
pub fn handler(key: Key, app: &mut App) {
  use crate::core::app::LibraryViewMode;
  let entries = crate::tui::ui::tables::library_entries(app);

  match key {
    k if common_key_events::toward_sidebar_event(k, &app.user_config) => {
      common_key_events::focus_sidebar(app)
    }
    Key::Tab | Key::Right | Key::Char('l') => {
      app.view.library_view_mode = match app.view.library_view_mode {
        LibraryViewMode::Combined => LibraryViewMode::LocalAlbum,
        LibraryViewMode::LocalAlbum => LibraryViewMode::MornyeOnly,
        LibraryViewMode::MornyeOnly => LibraryViewMode::Combined,
      };
      app.view.local_playlists_index = 0;
      if !matches!(app.view.library_view_mode, LibraryViewMode::LocalAlbum) {
        #[cfg(feature = "subsonic")]
        if app.subsonic_playlists().is_empty() {
          app.refresh_mornye_library();
        }
      }
    }
    Key::Char('1') => {
      app.view.library_view_mode = LibraryViewMode::Combined;
      app.view.local_playlists_index = 0;
      #[cfg(feature = "subsonic")]
      if app.subsonic_playlists().is_empty() {
        app.refresh_mornye_library();
      }
    }
    Key::Char('2') => {
      app.view.library_view_mode = LibraryViewMode::LocalAlbum;
      app.view.local_playlists_index = 0;
    }
    Key::Char('3') => {
      app.view.library_view_mode = LibraryViewMode::MornyeOnly;
      app.view.local_playlists_index = 0;
      #[cfg(feature = "subsonic")]
      if app.subsonic_playlists().is_empty() {
        app.refresh_mornye_library();
      }
    }
    k if common_key_events::down_event(k, &app.user_config.keys) => {
      app.view.local_playlists_index = common_key_events::on_down_press_handler(
        &entries,
        Some(app.view.local_playlists_index),
      );
    }
    k if common_key_events::up_event(k, &app.user_config.keys) => {
      app.view.local_playlists_index = common_key_events::on_up_press_handler(
        &entries,
        Some(app.view.local_playlists_index),
      );
    }
    k if common_key_events::high_event(k) => {
      app.view.local_playlists_index = common_key_events::on_high_press_handler();
    }
    k if common_key_events::middle_event(k) => {
      app.view.local_playlists_index =
        common_key_events::on_middle_press_handler(&entries);
    }
    k if common_key_events::low_event(k) => {
      app.view.local_playlists_index =
        common_key_events::on_low_press_handler(&entries);
    }
    Key::Char('f') | Key::Char(']') => {
      app.view.library_filter_mode = app.view.library_filter_mode.next();
      app.view.local_playlists_index = 0;
    }
    Key::Char('[') => {
      app.view.library_filter_mode = app.view.library_filter_mode.prev();
      app.view.local_playlists_index = 0;
    }
    Key::Char('/') => {
      app.view.library_filter_editing = true;
    }
    Key::Char('a') => {
      app.view.library_crud_modal = Some(crate::core::app::LibraryCrudModal::CreatePlaylist {
        input: String::new(),
      });
    }
    Key::Char('r') => {
      if let Some((uri, _label)) = entries.get(app.view.local_playlists_index) {
        open_rename_or_edit_modal(app, uri);
      }
    }
    Key::Char('x') | Key::Char('d') | Key::Delete => {
      if let Some((uri, label)) = entries.get(app.view.local_playlists_index) {
        open_delete_confirm_modal(app, uri, label);
      }
    }
    Key::Enter => {
      let uri = entries
        .get(app.view.local_playlists_index)
        .map(|(uri, _)| uri.clone());
      if let Some(ref u) = uri {
        if u == "local:playlist:favorites" {
          app.apply(crate::core::action::Action::OpenLibrary(
            crate::core::action::LibraryTarget::LikedSongs,
          ));
          return;
        }
        if let Some(track_id) = u.strip_prefix("library:track:") {
          if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
            if let Ok(dls) = db.list_downloaded_tracks() {
              if let Some(d) = dls.into_iter().find(|d| d.source_track_id == track_id) {
                let path = std::path::Path::new(&d.file_path);
                let file_uri = url::Url::from_file_path(path)
                  .map(|x| x.to_string())
                  .unwrap_or_else(|_| format!("file://{}", d.file_path));
                app.start_playback_uris(vec![file_uri], Some(0));
                return;
              }
            }
          }
        }
        if let Some(album_name) = u.strip_prefix("library:album:") {
          if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
            let mut dls: Vec<_> = db
              .list_downloaded_tracks()
              .unwrap_or_default()
              .into_iter()
              .filter(|d| {
                let a = d.album.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Singles");
                a == album_name && std::path::Path::new(&d.file_path).exists()
              })
              .collect();
            crate::sources::lossless_relay::archiver::sort_album_tracks(&mut dls);
            let tracks: Vec<_> = dls
              .into_iter()
              .enumerate()
              .map(|(i, d)| {
                let (_, real_track_num) =
                  crate::sources::lossless_relay::archiver::read_audio_disc_and_track(
                    std::path::Path::new(&d.file_path),
                  );
                crate::core::plugin_api::TrackInfo {
                  uri: url::Url::from_file_path(&d.file_path).ok().map(|x| x.to_string()),
                  name: d.title,
                  artists: vec![d.artist],
                  album: d.album.unwrap_or_default(),
                  duration_ms: d.duration_ms,
                  id: Some(d.source_track_id),
                  album_id: None,
                  artist_refs: Vec::new(),
                  is_playable: true,
                  is_local: true,
                  track_number: if real_track_num > 0 { real_track_num } else { (i + 1) as u32 },
                  explicit: false,
                  image_url: d.cover_art_url,
                  release_date: None,
                  generated_name: None,
                }
              })
              .collect();
            if !tracks.is_empty() {
              app.set_track_table(tracks, crate::core::app::TrackTableContext::PlaylistSearch);
              app.push_navigation_stack(
                crate::core::app::RouteId::TrackTable,
                crate::core::app::ActiveBlock::TrackTable,
              );
              return;
            }
          }
        }
        if let Some(artist_name) = u.strip_prefix("library:artist:") {
          if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
            let mut dls: Vec<_> = db
              .list_downloaded_tracks()
              .unwrap_or_default()
              .into_iter()
              .filter(|d| {
                let a = if d.artist.trim().is_empty() { "Unknown Artist" } else { d.artist.trim() };
                a == artist_name && std::path::Path::new(&d.file_path).exists()
              })
              .collect();
            dls.sort_by_cached_key(|d| {
              let (disc, track_num) =
                crate::sources::lossless_relay::archiver::read_audio_disc_and_track(
                  std::path::Path::new(&d.file_path),
                );
              let order_num = if track_num == 0 { u32::MAX } else { track_num };
              (
                d.album.as_deref().unwrap_or("").to_lowercase(),
                disc,
                order_num,
                d.title.to_lowercase(),
              )
            });
            let tracks: Vec<_> = dls
              .into_iter()
              .enumerate()
              .map(|(i, d)| {
                let (_, real_track_num) =
                  crate::sources::lossless_relay::archiver::read_audio_disc_and_track(
                    std::path::Path::new(&d.file_path),
                  );
                crate::core::plugin_api::TrackInfo {
                  uri: url::Url::from_file_path(&d.file_path).ok().map(|x| x.to_string()),
                  name: d.title,
                  artists: vec![d.artist],
                  album: d.album.unwrap_or_default(),
                  duration_ms: d.duration_ms,
                  id: Some(d.source_track_id),
                  album_id: None,
                  artist_refs: Vec::new(),
                  is_playable: true,
                  is_local: true,
                  track_number: if real_track_num > 0 { real_track_num } else { (i + 1) as u32 },
                  explicit: false,
                  image_url: d.cover_art_url,
                  release_date: None,
                  generated_name: None,
                }
              })
              .collect();
            if !tracks.is_empty() {
              app.set_track_table(tracks, crate::core::app::TrackTableContext::PlaylistSearch);
              app.push_navigation_stack(
                crate::core::app::RouteId::TrackTable,
                crate::core::app::ActiveBlock::TrackTable,
              );
              return;
            }
          }
        }
        if !u.starts_with("file://") && !u.starts_with("subsonic:") {
          if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
            if let Ok(rows) = db.get_playlist_tracks(u) {
              let tracks: Vec<_> = rows
                .into_iter()
                .enumerate()
                .map(|(i, t)| crate::core::plugin_api::TrackInfo {
                  uri: Some(t.source_track_id.clone()),
                  name: t.clean_title,
                  artists: vec![t.artist],
                  album: t.album.unwrap_or_default(),
                  duration_ms: t.duration_ms as u64,
                  id: Some(t.source_track_id),
                  album_id: None,
                  artist_refs: Vec::new(),
                  is_playable: true,
                  is_local: false,
                  track_number: (i + 1) as u32,
                  explicit: false,
                  image_url: t.cover_art_url,
                  release_date: None,
                  generated_name: None,
                })
                .collect();
              app.set_track_table(tracks, crate::core::app::TrackTableContext::PlaylistSearch);
              app.push_navigation_stack(
                crate::core::app::RouteId::TrackTable,
                crate::core::app::ActiveBlock::TrackTable,
              );
              return;
            }
          }
        }
      }
      super::playlist::open_source_playlist(app, uri);
    }
    _ => {}
  }
}

fn open_rename_or_edit_modal(app: &mut App, uri: &str) {
  use crate::core::app::LibraryCrudModal;
  if uri == "local:playlist:favorites" || uri.starts_with("file://") || uri.starts_with("subsonic:") {
    app.set_status_message("Cannot rename this item", 3);
    return;
  }
  if let Some(track_id) = uri.strip_prefix("library:track:") {
    if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
      if let Ok(dls) = db.list_downloaded_tracks() {
        if let Some(d) = dls.into_iter().find(|d| d.source_track_id == track_id) {
          app.view.library_crud_modal = Some(LibraryCrudModal::EditTrack {
            source_track_id: d.source_track_id,
            file_path: d.file_path,
            title: d.title,
            artist: d.artist,
            album: d.album.unwrap_or_default(),
            field: 0,
          });
        }
      }
    }
    return;
  }
  if let Some(alb) = uri.strip_prefix("library:album:") {
    app.view.library_crud_modal = Some(LibraryCrudModal::Rename {
      target_uri: uri.to_string(),
      kind: "Album",
      old_name: alb.to_string(),
      input: alb.to_string(),
    });
    return;
  }
  if let Some(art) = uri.strip_prefix("library:artist:") {
    app.view.library_crud_modal = Some(LibraryCrudModal::Rename {
      target_uri: uri.to_string(),
      kind: "Artist",
      old_name: art.to_string(),
      input: art.to_string(),
    });
    return;
  }
  if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
    if let Ok(Some(pl)) = db.get_imported_playlist(uri) {
      app.view.library_crud_modal = Some(LibraryCrudModal::Rename {
        target_uri: uri.to_string(),
        kind: "Playlist",
        old_name: pl.title.clone(),
        input: pl.title,
      });
    }
  }
}

fn open_delete_confirm_modal(app: &mut App, uri: &str, label: &str) {
  use crate::core::app::LibraryCrudModal;
  if uri.starts_with("subsonic:") {
    app.set_status_message("Cannot delete remote server item here", 3);
    return;
  }
  let detail = if uri == "local:playlist:favorites" {
    "Clears all tracks from Favorites".to_string()
  } else if uri.starts_with("library:track:") {
    "Removes file and database entry".to_string()
  } else if uri.starts_with("library:album:") {
    "Removes all tracks in this album".to_string()
  } else if uri.starts_with("library:artist:") {
    "Removes all tracks by this artist".to_string()
  } else {
    "Removes playlist from Library".to_string()
  };
  app.view.library_crud_modal = Some(LibraryCrudModal::ConfirmDelete {
    target_uri: uri.to_string(),
    label: label.to_string(),
    detail,
  });
}

pub fn handle_inline_filter(key: Key, app: &mut App) {
  match key {
    Key::Esc => {
      app.view.library_filter_query.clear();
      app.view.library_filter_editing = false;
      app.view.local_playlists_index = 0;
    }
    Key::Enter => {
      app.view.library_filter_editing = false;
      app.view.local_playlists_index = 0;
    }
    Key::Backspace => {
      app.view.library_filter_query.pop();
      app.view.local_playlists_index = 0;
    }
    Key::Char(c) => {
      app.view.library_filter_query.push(c);
      app.view.local_playlists_index = 0;
    }
    _ => {}
  }
}

pub fn handle_crud_modal(key: Key, app: &mut App) {
  use crate::core::app::LibraryCrudModal;
  let Some(mut modal) = app.view.library_crud_modal.take() else {
    return;
  };

  match &mut modal {
    LibraryCrudModal::CreatePlaylist { input } => match key {
      Key::Esc => return,
      Key::Backspace => {
        input.pop();
      }
      Key::Char(c) => {
        input.push(c);
      }
      Key::Enter => {
        let name = input.trim().to_string();
        if !name.is_empty() {
          let slug: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect();
          let id = format!("local:playlist:{slug}");
          if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
            let _ = db.upsert_imported_playlist(
              &crate::sources::lossless_relay::db::ImportedPlaylist {
                id,
                platform: "local".to_string(),
                title: name.clone(),
                author: Some("local".to_string()),
                source_url: format!("local:playlist:{slug}"),
                cover_art_url: None,
                snapshot_id: None,
                track_count: 0,
                last_synced_at: chrono::Utc::now().timestamp(),
              },
            );
            app.set_status_message(format!("Created playlist: {name}"), 3);
          }
        }
        return;
      }
      _ => {}
    },
    LibraryCrudModal::Rename {
      target_uri,
      kind,
      old_name,
      input,
    } => match key {
      Key::Esc => return,
      Key::Backspace => {
        input.pop();
      }
      Key::Char(c) => {
        input.push(c);
      }
      Key::Enter => {
        let new_name = input.trim().to_string();
        if !new_name.is_empty() && new_name != *old_name {
          if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
            let res = match *kind {
              "Album" => db.rename_downloaded_album(old_name, &new_name).map(|_| ()),
              "Artist" => db.rename_downloaded_artist(old_name, &new_name).map(|_| ()),
              _ => db.rename_imported_playlist(target_uri, &new_name),
            };
            if res.is_ok() {
              app.set_status_message(format!("Renamed {kind}: {new_name}"), 3);
            } else {
              app.set_error_status_message(format!("Rename failed for {kind}"), 3);
            }
          }
        }
        return;
      }
      _ => {}
    },
    LibraryCrudModal::EditTrack {
      source_track_id,
      file_path,
      title,
      artist,
      album,
      field,
    } => match key {
      Key::Esc => return,
      Key::Tab | Key::Down => {
        *field = (*field + 1) % 3;
      }
      Key::BackTab | Key::Up => {
        *field = (*field + 2) % 3;
      }
      Key::Backspace => {
        let buf = match *field {
          0 => title,
          1 => artist,
          _ => album,
        };
        buf.pop();
      }
      Key::Char(c) => {
        let buf = match *field {
          0 => title,
          1 => artist,
          _ => album,
        };
        buf.push(c);
      }
      Key::Enter => {
        let t = title.trim();
        let a = artist.trim();
        let alb = (!album.trim().is_empty()).then_some(album.trim());
        if !t.is_empty() {
          if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
            let _ = db.update_downloaded_track_meta(source_track_id, t, a, alb);
          }
          #[cfg(not(test))]
          {
            let p = std::path::Path::new(file_path.as_str());
            if p.exists() {
              let _ = crate::sources::lossless_relay::archiver::tag_flac_file(
                p, t, a, alb, None, None, None,
              );
            }
          }
          let _ = file_path;
          app.set_status_message(format!("Updated track: {t}"), 3);
        }
        return;
      }
      _ => {}
    },
    LibraryCrudModal::ConfirmDelete {
      target_uri, label, ..
    } => match key {
      Key::Char('n') | Key::Char('N') | Key::Esc | Key::Char('q') => return,
      Key::Char('y') | Key::Char('Y') | Key::Enter => {
        if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
          if target_uri == "local:playlist:favorites" {
            let _ = db.clear_playlist_tracks("local:playlist:favorites");
            app.liked_song_ids_set_mut().clear();
            app.set_status_message("Cleared Favorites", 3);
          } else if let Some(track_id) = target_uri.strip_prefix("library:track:") {
            if let Ok(dls) = db.list_downloaded_tracks() {
              if let Some(d) = dls.into_iter().find(|d| d.source_track_id == track_id) {
                #[cfg(not(test))]
                {
                  let p = std::path::Path::new(&d.file_path);
                  let _ = std::fs::remove_file(p);
                  let _ = std::fs::remove_file(p.with_extension("elrc"));
                }
                let ids = [d.source_track_id.as_str(), d.file_path.as_str()];
                let _ = db.delete_track_permanently(&d.title, &d.artist, &ids);
                app.set_status_message(format!("Deleted: {}", d.title), 3);
              }
            }
          } else if let Some(album_name) = target_uri.strip_prefix("library:album:") {
            let dls = db.list_downloaded_tracks().unwrap_or_default();
            let mut count = 0usize;
            for d in dls {
              let a = d
                .album
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Singles");
              if a == album_name {
                #[cfg(not(test))]
                {
                  let p = std::path::Path::new(&d.file_path);
                  let _ = std::fs::remove_file(p);
                  let _ = std::fs::remove_file(p.with_extension("elrc"));
                }
                let ids = [d.source_track_id.as_str(), d.file_path.as_str()];
                let _ = db.delete_track_permanently(&d.title, &d.artist, &ids);
                count += 1;
              }
            }
            let _ = db.purge_missing_files();
            app.set_status_message(format!("Deleted album ({count} tracks): {album_name}"), 3);
          } else if let Some(artist_name) = target_uri.strip_prefix("library:artist:") {
            let dls = db.list_downloaded_tracks().unwrap_or_default();
            let mut count = 0usize;
            for d in dls {
              let a = if d.artist.trim().is_empty() {
                "Unknown Artist"
              } else {
                d.artist.trim()
              };
              if a == artist_name {
                #[cfg(not(test))]
                {
                  let p = std::path::Path::new(&d.file_path);
                  let _ = std::fs::remove_file(p);
                  let _ = std::fs::remove_file(p.with_extension("elrc"));
                }
                let ids = [d.source_track_id.as_str(), d.file_path.as_str()];
                let _ = db.delete_track_permanently(&d.title, &d.artist, &ids);
                count += 1;
              }
            }
            let _ = db.purge_missing_files();
            app.set_status_message(format!("Deleted artist ({count} tracks): {artist_name}"), 3);
          } else {
            let _ = db.delete_imported_playlist(target_uri);
            app.set_status_message(format!("Deleted playlist: {label}"), 3);
          }
          app.view.local_playlists_index = 0;
        }
        return;
      }
      _ => {}
    },
  }

  app.view.library_crud_modal = Some(modal);
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::core::app::{ActiveBlock, RouteId};
  use crate::core::test_helpers::playlist_info;
  use crate::core::user_config::UserConfig;
  use crate::infra::network::IoEvent;
  use std::sync::mpsc::channel;
  use std::time::SystemTime;

  #[test]
  fn right_from_sidebar_refocuses_local_files_content() {
    let mut app = App::default();
    app.push_navigation_stack(RouteId::LocalBrowser, ActiveBlock::LocalBrowser);

    handler(Key::Left, &mut app);
    super::common_key_events::focus_content(&mut app);

    assert_eq!(
      app.get_current_route().active_block,
      ActiveBlock::LocalBrowser
    );
    assert_eq!(
      app.get_current_route().hovered_block,
      ActiveBlock::LocalBrowser
    );
  }

  #[test]
  fn enter_opens_the_selected_folder_by_its_source_uri() {
    let (tx, rx) = channel();
    let mut app = App::new(tx, UserConfig::new(), Some(SystemTime::now()));
    let mut first = playlist_info("first", "First", "me", false);
    first.uri = "file:///music/first".to_string();
    let mut second = playlist_info("second", "Second", "me", false);
    second.uri = "file:///music/second".to_string();
    *app.local_playlists_mut() = vec![first, second];
    app.view.local_playlists_index = 2;

    handler(Key::Enter, &mut app);

    match rx.try_recv() {
      Ok(IoEvent::GetLocalTracks(uri)) => assert_eq!(uri, "file:///music/second"),
      _ => panic!("expected GetLocalTracks for the selected folder"),
    }
  }

  #[test]
  fn library_crud_modals_open_and_cancel_cleanly() {
    let mut app = App::default();
    app.push_navigation_stack(RouteId::LocalBrowser, ActiveBlock::LocalBrowser);

    // Create playlist modal ('a')
    handler(Key::Char('a'), &mut app);
    assert!(matches!(
      app.view.library_crud_modal,
      Some(crate::core::app::LibraryCrudModal::CreatePlaylist { .. })
    ));
    handle_crud_modal(Key::Char('M'), &mut app);
    handle_crud_modal(Key::Char('y'), &mut app);
    handle_crud_modal(Key::Esc, &mut app);
    assert!(app.view.library_crud_modal.is_none());

    // Delete confirmation modal ('x') on Favorites
    app.view.local_playlists_index = 0;
    handler(Key::Char('x'), &mut app);
    assert!(matches!(
      app.view.library_crud_modal,
      Some(crate::core::app::LibraryCrudModal::ConfirmDelete { .. })
    ));
    handle_crud_modal(Key::Char('n'), &mut app);
    assert!(app.view.library_crud_modal.is_none());

    // Inline filter ('/')
    handler(Key::Char('/'), &mut app);
    assert!(app.view.library_filter_editing);
    handle_inline_filter(Key::Char('f'), &mut app);
    handle_inline_filter(Key::Char('a'), &mut app);
    assert_eq!(app.view.library_filter_query, "fa");
    handle_inline_filter(Key::Enter, &mut app);
    assert!(!app.view.library_filter_editing);
    assert_eq!(app.view.library_filter_query, "fa");
  }
}
