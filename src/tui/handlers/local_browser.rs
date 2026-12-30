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
    Key::Enter => {
      let uri = entries
        .get(app.view.local_playlists_index)
        .map(|(uri, _)| uri.clone());
      super::playlist::open_source_playlist(app, uri);
    }
    _ => {}
  }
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
    app.view.local_playlists_index = 1;

    handler(Key::Enter, &mut app);

    match rx.try_recv() {
      Ok(IoEvent::GetLocalTracks(uri)) => assert_eq!(uri, "file:///music/second"),
      _ => panic!("expected GetLocalTracks for the selected folder"),
    }
  }
}
