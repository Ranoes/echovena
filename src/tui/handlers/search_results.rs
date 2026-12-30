use super::common_key_events;
use crate::core::action::{Action, OpenTarget};
use crate::core::app::{ActiveBlock, App, ArtistDetailSection, DialogContext, RouteId, SearchDrilldown, SearchResultBlock};
use crate::core::plugin_api::{ShowInfo, TrackInfo};
use crate::core::source::Source;
use crate::sources::youtube_search::SearchScope;
use crate::tui::event::Key;

fn handle_down_press_on_selected_block(app: &mut App) {
  // Start selecting within the selected block
  match app.view.search_selected_block {
    SearchResultBlock::AlbumSearch => {
      if let Some(result) = &app.search_results().albums {
        let next_index = common_key_events::on_down_press_handler(
          &result.items,
          app.view.search_selected_album_index,
        );
        app.view.search_selected_album_index = Some(next_index);
      }
    }
    SearchResultBlock::SongSearch => {
      if let Some(result) = &app.search_results().tracks {
        let next_index = common_key_events::on_down_press_handler(
          &result.items,
          app.view.search_selected_tracks_index,
        );
        app.view.search_selected_tracks_index = Some(next_index);
      }
    }
    SearchResultBlock::ArtistSearch => {
      if let Some(result) = &app.search_results().artists {
        let next_index = common_key_events::on_down_press_handler(
          &result.items,
          app.view.search_selected_artists_index,
        );
        app.view.search_selected_artists_index = Some(next_index);
      }
    }
    SearchResultBlock::PlaylistSearch => {
      if let Some(result) = &app.search_results().playlists {
        let next_index = common_key_events::on_down_press_handler(
          &result.items,
          app.view.search_selected_playlists_index,
        );
        app.view.search_selected_playlists_index = Some(next_index);
      }
    }
    SearchResultBlock::ShowSearch => {
      if let Some(result) = &app.search_results().shows {
        let next_index = common_key_events::on_down_press_handler(
          &result.items,
          app.view.search_selected_shows_index,
        );
        app.view.search_selected_shows_index = Some(next_index);
      }
    }
    SearchResultBlock::Empty => {}
  }
}

fn handle_down_press_on_hovered_block(app: &mut App) {
  match app.view.search_hovered_block {
    SearchResultBlock::AlbumSearch => {
      app.view.search_hovered_block = SearchResultBlock::ShowSearch;
    }
    SearchResultBlock::SongSearch => {
      app.view.search_hovered_block = SearchResultBlock::AlbumSearch;
    }
    SearchResultBlock::ArtistSearch => {
      app.view.search_hovered_block = SearchResultBlock::PlaylistSearch;
    }
    SearchResultBlock::PlaylistSearch => {
      app.view.search_hovered_block = SearchResultBlock::ShowSearch;
    }
    SearchResultBlock::ShowSearch => {
      app.view.search_hovered_block = SearchResultBlock::SongSearch;
    }
    SearchResultBlock::Empty => {}
  }
}

fn handle_up_press_on_selected_block(app: &mut App) {
  // Start selecting within the selected block
  match app.view.search_selected_block {
    SearchResultBlock::AlbumSearch => {
      if let Some(result) = &app.search_results().albums {
        let next_index = common_key_events::on_up_press_handler(
          &result.items,
          app.view.search_selected_album_index,
        );
        app.view.search_selected_album_index = Some(next_index);
      }
    }
    SearchResultBlock::SongSearch => {
      if let Some(result) = &app.search_results().tracks {
        let next_index = common_key_events::on_up_press_handler(
          &result.items,
          app.view.search_selected_tracks_index,
        );
        app.view.search_selected_tracks_index = Some(next_index);
      }
    }
    SearchResultBlock::ArtistSearch => {
      if let Some(result) = &app.search_results().artists {
        let next_index = common_key_events::on_up_press_handler(
          &result.items,
          app.view.search_selected_artists_index,
        );
        app.view.search_selected_artists_index = Some(next_index);
      }
    }
    SearchResultBlock::PlaylistSearch => {
      if let Some(result) = &app.search_results().playlists {
        let next_index = common_key_events::on_up_press_handler(
          &result.items,
          app.view.search_selected_playlists_index,
        );
        app.view.search_selected_playlists_index = Some(next_index);
      }
    }
    SearchResultBlock::ShowSearch => {
      if let Some(result) = &app.search_results().shows {
        let next_index = common_key_events::on_up_press_handler(
          &result.items,
          app.view.search_selected_shows_index,
        );
        app.view.search_selected_shows_index = Some(next_index);
      }
    }
    SearchResultBlock::Empty => {}
  }
}

fn handle_up_press_on_hovered_block(app: &mut App) {
  match app.view.search_hovered_block {
    SearchResultBlock::AlbumSearch => {
      app.view.search_hovered_block = SearchResultBlock::SongSearch;
    }
    SearchResultBlock::SongSearch => {
      app.view.search_hovered_block = SearchResultBlock::ShowSearch;
    }
    SearchResultBlock::ArtistSearch => {
      app.view.search_hovered_block = SearchResultBlock::ShowSearch;
    }
    SearchResultBlock::PlaylistSearch => {
      app.view.search_hovered_block = SearchResultBlock::ArtistSearch;
    }
    SearchResultBlock::ShowSearch => {
      app.view.search_hovered_block = SearchResultBlock::AlbumSearch;
    }
    SearchResultBlock::Empty => {}
  }
}

fn handle_high_press_on_selected_block(app: &mut App) {
  match app.view.search_selected_block {
    SearchResultBlock::AlbumSearch => {
      if let Some(_result) = &app.search_results().albums {
        let next_index = common_key_events::on_high_press_handler();
        app.view.search_selected_album_index = Some(next_index);
      }
    }
    SearchResultBlock::SongSearch => {
      if let Some(_result) = &app.search_results().tracks {
        let next_index = common_key_events::on_high_press_handler();
        app.view.search_selected_tracks_index = Some(next_index);
      }
    }
    SearchResultBlock::ArtistSearch => {
      if let Some(_result) = &app.search_results().artists {
        let next_index = common_key_events::on_high_press_handler();
        app.view.search_selected_artists_index = Some(next_index);
      }
    }
    SearchResultBlock::PlaylistSearch => {
      if let Some(_result) = &app.search_results().playlists {
        let next_index = common_key_events::on_high_press_handler();
        app.view.search_selected_playlists_index = Some(next_index);
      }
    }
    SearchResultBlock::ShowSearch => {
      if let Some(_result) = &app.search_results().shows {
        let next_index = common_key_events::on_high_press_handler();
        app.view.search_selected_shows_index = Some(next_index);
      }
    }
    SearchResultBlock::Empty => {}
  }
}

fn handle_middle_press_on_selected_block(app: &mut App) {
  match app.view.search_selected_block {
    SearchResultBlock::AlbumSearch => {
      if let Some(result) = &app.search_results().albums {
        let next_index = common_key_events::on_middle_press_handler(&result.items);
        app.view.search_selected_album_index = Some(next_index);
      }
    }
    SearchResultBlock::SongSearch => {
      if let Some(result) = &app.search_results().tracks {
        let next_index = common_key_events::on_middle_press_handler(&result.items);
        app.view.search_selected_tracks_index = Some(next_index);
      }
    }
    SearchResultBlock::ArtistSearch => {
      if let Some(result) = &app.search_results().artists {
        let next_index = common_key_events::on_middle_press_handler(&result.items);
        app.view.search_selected_artists_index = Some(next_index);
      }
    }
    SearchResultBlock::PlaylistSearch => {
      if let Some(result) = &app.search_results().playlists {
        let next_index = common_key_events::on_middle_press_handler(&result.items);
        app.view.search_selected_playlists_index = Some(next_index);
      }
    }
    SearchResultBlock::ShowSearch => {
      if let Some(result) = &app.search_results().shows {
        let next_index = common_key_events::on_middle_press_handler(&result.items);
        app.view.search_selected_shows_index = Some(next_index);
      }
    }
    SearchResultBlock::Empty => {}
  }
}

fn handle_low_press_on_selected_block(app: &mut App) {
  match app.view.search_selected_block {
    SearchResultBlock::AlbumSearch => {
      if let Some(result) = &app.search_results().albums {
        let next_index = common_key_events::on_low_press_handler(&result.items);
        app.view.search_selected_album_index = Some(next_index);
      }
    }
    SearchResultBlock::SongSearch => {
      if let Some(result) = &app.search_results().tracks {
        let next_index = common_key_events::on_low_press_handler(&result.items);
        app.view.search_selected_tracks_index = Some(next_index);
      }
    }
    SearchResultBlock::ArtistSearch => {
      if let Some(result) = &app.search_results().artists {
        let next_index = common_key_events::on_low_press_handler(&result.items);
        app.view.search_selected_artists_index = Some(next_index);
      }
    }
    SearchResultBlock::PlaylistSearch => {
      if let Some(result) = &app.search_results().playlists {
        let next_index = common_key_events::on_low_press_handler(&result.items);
        app.view.search_selected_playlists_index = Some(next_index);
      }
    }
    SearchResultBlock::ShowSearch => {
      if let Some(result) = &app.search_results().shows {
        let next_index = common_key_events::on_low_press_handler(&result.items);
        app.view.search_selected_shows_index = Some(next_index);
      }
    }
    SearchResultBlock::Empty => {}
  }
}

fn handle_add_item_to_queue(app: &mut App) {
  if let SearchResultBlock::SongSearch = app.view.search_selected_block {
    let track = app.view.search_selected_tracks_index.and_then(|index| {
      app
        .search_results()
        .tracks
        .as_ref()
        .and_then(|tracks| tracks.items.get(index).cloned())
    });
    if let Some(track) = track {
      app.apply(Action::QueueTrackNext(track));
    }
  }
}

fn handle_add_item_to_queue_end(app: &mut App) {
  if let SearchResultBlock::SongSearch = app.view.search_selected_block {
    let track = app.view.search_selected_tracks_index.and_then(|index| {
      app
        .search_results()
        .tracks
        .as_ref()
        .and_then(|tracks| tracks.items.get(index).cloned())
    });
    if let Some(track) = track {
      app.apply(Action::QueueTrack(track));
    }
  }
}

/// The highlighted album's id; `.get()` guards a stale index.
fn selected_search_album_id(app: &App) -> Option<String> {
  let index = app.view.search_selected_album_index?;
  app
    .search_results()
    .albums
    .as_ref()?
    .items
    .get(index)?
    .id
    .clone()
}

/// The highlighted artist's (id, name).
fn selected_search_artist_identity(app: &App) -> Option<(String, String)> {
  let index = app.view.search_selected_artists_index?;
  let artist = app.search_results().artists.as_ref()?.items.get(index)?;
  Some((artist.id.clone()?, artist.name.clone()))
}

/// The highlighted track row; `None` without a selection.
fn selected_search_track_row(app: &App) -> Option<&TrackInfo> {
  let index = app.view.search_selected_tracks_index?;
  app.search_results().tracks.as_ref()?.items.get(index)
}

/// The highlighted show row; `None` without a selection.
fn selected_search_show_row(app: &App) -> Option<&ShowInfo> {
  let index = app.view.search_selected_shows_index?;
  app.search_results().shows.as_ref()?.items.get(index)
}

/// The highlighted show's Spotify id, for the save/unsave keys.
fn selected_search_show_id(app: &App) -> Option<String> {
  selected_search_show_row(app)?.id.clone()
}

fn handle_enter_event_on_selected_block(app: &mut App) {
  match &app.view.search_selected_block {
    SearchResultBlock::AlbumSearch => {
      if let Some(idx) = app.view.search_selected_album_index {
        if let Some(album) = app.search_results().albums.as_ref().and_then(|a| a.items.get(idx)) {
          let id = album.id.clone().unwrap_or_default();
          let title = album.name.clone();
          let artist = album.artists.first().map(|a| a.name.clone()).unwrap_or_default();
          let year = album.release_date.clone();
          open_album_drilldown_with_artist(app, &id, &title, &artist, &year);
          return;
        }
      }
      if let Some(id) = selected_search_album_id(app) {
        open_album_drilldown(app, &id, "Album", &None);
      }
    }
    SearchResultBlock::SongSearch => {
      let items: Vec<TrackInfo> = {
        let Some(paged) = app.search_results().tracks.as_ref() else {
          return;
        };
        paged.items.clone()
      };
      // No selection: an out-of-range index yields None
      let selected = app
        .view
        .search_selected_tracks_index
        .unwrap_or(items.len());
      if let Some(track) = items.get(selected) {
        if let Some(ref uri) = track.uri {
          app.apply(Action::PlayUris {
            uris: vec![uri.clone()],
            offset: Some(0),
          });
        }
      }
    }
    SearchResultBlock::ArtistSearch => {
      if let Some((id, name)) = selected_search_artist_identity(app) {
        open_artist_drilldown(app, &id, &name);
      }
    }
    SearchResultBlock::PlaylistSearch => {
      // Go to playlist tracks table: navigates immediately with the cleared
      // table as the loading state (see open_playlist_tracks).
      if let Some(id) = app.selected_search_result_playlist_id() {
        app.apply(Action::Open(OpenTarget::Playlist {
          id,
          from_search: true,
        }));
      }
    }
    SearchResultBlock::ShowSearch => {
      // OpenShowEpisodes populates app.library().show_episodes (opening the show
      // by id sets EpisodeTableContext::Full but does NOT populate it, leaving
      // a blank episode list). `show` is already a domain ShowInfo.
      if let Some(show) = selected_search_show_row(app).cloned() {
        app.apply(Action::OpenShowEpisodes(show));
      }
    }
    SearchResultBlock::Empty => {}
  };
}

fn handle_enter_event_on_hovered_block(app: &mut App) {
  match app.view.search_hovered_block {
    SearchResultBlock::AlbumSearch => {
      let next_index = app.view.search_selected_album_index.unwrap_or(0);

      app.view.search_selected_album_index = Some(next_index);
      app.view.search_selected_block = SearchResultBlock::AlbumSearch;
    }
    SearchResultBlock::SongSearch => {
      let next_index = app.view.search_selected_tracks_index.unwrap_or(0);

      app.view.search_selected_tracks_index = Some(next_index);
      app.view.search_selected_block = SearchResultBlock::SongSearch;
    }
    SearchResultBlock::ArtistSearch => {
      let next_index = app.view.search_selected_artists_index.unwrap_or(0);

      app.view.search_selected_artists_index = Some(next_index);
      app.view.search_selected_block = SearchResultBlock::ArtistSearch;
    }
    SearchResultBlock::PlaylistSearch => {
      let next_index = app.view.search_selected_playlists_index.unwrap_or(0);

      app.view.search_selected_playlists_index = Some(next_index);
      app.view.search_selected_block = SearchResultBlock::PlaylistSearch;
    }
    SearchResultBlock::ShowSearch => {
      let next_index = app.view.search_selected_shows_index.unwrap_or(0);

      app.view.search_selected_shows_index = Some(next_index);
      app.view.search_selected_block = SearchResultBlock::ShowSearch;
    }
    SearchResultBlock::Empty => {}
  };
}

#[allow(dead_code)]
fn handle_recommended_tracks(app: &mut App) {
  match app.view.search_selected_block {
    SearchResultBlock::AlbumSearch => {}
    SearchResultBlock::SongSearch => {
      if let Some(index) = app.view.search_selected_tracks_index {
        let identity = app
          .search_results()
          .tracks
          .as_ref()
          .and_then(|paged| paged.items.get(index))
          .and_then(|track| Some((track.id.clone()?, track.name.clone())));
        if let Some((id, name)) = identity {
          app.apply(Action::RecommendFromTrackId { id, name });
        }
      };
    }
    SearchResultBlock::ArtistSearch => {
      if let Some((id, name)) = selected_search_artist_identity(app) {
        app.apply(Action::RecommendFromArtist { id, name });
      }
    }
    SearchResultBlock::PlaylistSearch => {}
    SearchResultBlock::ShowSearch => {}
    SearchResultBlock::Empty => {}
  }
}

fn selected_radio_station(app: &App) -> Option<TrackInfo> {
  let index = app.view.search_selected_tracks_index?;
  app
    .search_results()
    .tracks
    .as_ref()?
    .items
    .get(index)
    .cloned()
}

pub(super) fn favorite_selected_radio_station(app: &mut App) {
  let Some(station) = selected_radio_station(app) else {
    app.set_status_message(app.strings().status.app.no_radio_selected.to_string(), 4);
    return;
  };
  app.apply(Action::FavoriteRadioStation(station));
}

#[cfg(feature = "internet-radio")]
pub(super) fn favorite_current_radio_station(app: &mut App) -> bool {
  let Some(station) = app
    .radio_playback
    .as_ref()
    .map(|session| session.station.clone())
  else {
    return false;
  };
  app.apply(Action::FavoriteRadioStation(station));
  true
}

#[allow(dead_code)]
#[cfg(not(feature = "internet-radio"))]
pub(super) fn favorite_current_radio_station(_app: &mut App) -> bool {
  false
}

/// Key handling for the internet-radio results view: a single full-area
/// Stations panel (see `draw_radio_station_results`), backed by the
/// `SongSearch` block. Navigation is pinned to that one block so focus can
/// never wander into the four Spotify-only blocks that aren't drawn, and
/// Enter plays the highlighted station directly (no select-the-block first —
/// there is only one block). Spotify-only actions (`w`/`D`/`r`/queue) are
/// inert here.
fn handle_radio_key(key: Key, app: &mut App) {
  // Whatever mouse hovering or stale state did, the only visible block is
  // the station list.
  app.view.search_hovered_block = SearchResultBlock::SongSearch;
  match key {
    Key::Esc => {
      app.view.search_selected_block = SearchResultBlock::Empty;
    }
    k if common_key_events::toward_sidebar_event(k, &app.user_config) => {
      app.view.search_selected_block = SearchResultBlock::Empty;
      common_key_events::focus_sidebar(app);
    }
    k if common_key_events::down_event(k, &app.user_config.keys) => {
      app.view.search_selected_block = SearchResultBlock::SongSearch;
      handle_down_press_on_selected_block(app);
    }
    k if common_key_events::up_event(k, &app.user_config.keys) => {
      app.view.search_selected_block = SearchResultBlock::SongSearch;
      handle_up_press_on_selected_block(app);
    }
    k if common_key_events::high_event(k) => {
      app.view.search_selected_block = SearchResultBlock::SongSearch;
      handle_high_press_on_selected_block(app);
    }
    k if common_key_events::middle_event(k) => {
      app.view.search_selected_block = SearchResultBlock::SongSearch;
      handle_middle_press_on_selected_block(app);
    }
    k if common_key_events::low_event(k) => {
      app.view.search_selected_block = SearchResultBlock::SongSearch;
      handle_low_press_on_selected_block(app);
    }
    k if k == app.user_config.keys.like_track => {
      app.view.search_selected_block = SearchResultBlock::SongSearch;
      favorite_selected_radio_station(app);
    }
    Key::Enter => {
      app.view.search_selected_block = SearchResultBlock::SongSearch;
      handle_enter_event_on_selected_block(app);
    }
    _ => {}
  }
}

pub fn open_album_drilldown(app: &mut App, album_id: &str, title: &str, year: &Option<String>) {
  open_album_drilldown_with_artist(app, album_id, title, "", year);
}

pub fn open_album_drilldown_with_artist(
  app: &mut App,
  album_id: &str,
  title: &str,
  artist: &str,
  year: &Option<String>,
) {
  let prev_drilldown = if matches!(app.view.search_drilldown, SearchDrilldown::ArtistDetail { .. }) {
    Some(Box::new(app.view.search_drilldown.clone()))
  } else {
    None
  };

  let mut tracks = Vec::new();
  if let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() {
    if let Ok(pl_tracks) = db.get_playlist_tracks(album_id) {
      for t in pl_tracks {
        tracks.push(TrackInfo {
          uri: Some(t.source_track_id.clone()),
          name: t.clean_title,
          artists: vec![t.artist],
          album: title.to_string(),
          duration_ms: t.duration_ms as u64,
          id: Some(t.source_track_id),
          album_id: Some(album_id.to_string()),
          artist_refs: Vec::new(),
          is_playable: true,
          is_local: false,
          track_number: 1,
          explicit: false,
          image_url: t.cover_art_url,
          release_date: None,
          generated_name: None,
        });
      }
    }
  }

  // Populate from existing search results if album has matching tracks
  if tracks.is_empty() {
    if let Some(ref paged) = app.search_results().tracks {
      for t in &paged.items {
        if t.album.to_lowercase().contains(&title.to_lowercase()) {
          tracks.push(t.clone());
        }
      }
    }
  }

  app.view.search_drilldown = SearchDrilldown::AlbumDetail {
    album_id: album_id.to_string(),
    title: title.to_string(),
    artist: artist.to_string(),
    year: year.clone(),
    cover_art_url: None,
    tracks,
    selected_index: 0,
    from_artist: prev_drilldown,
  };

  app.dispatch(crate::infra::network::IoEvent::FetchAlbumDetail(
    album_id.to_string(),
    title.to_string(),
  ));
}

pub fn open_artist_drilldown(app: &mut App, artist_id: &str, name: &str) {
  let mut top_songs = Vec::new();
  let mut albums = Vec::new();

  if let Some(ref paged) = app.search_results().tracks {
    for t in &paged.items {
      if t.artists.iter().any(|a| a.to_lowercase().contains(&name.to_lowercase())) {
        top_songs.push(t.clone());
      }
    }
  }
  if let Some(ref paged_albums) = app.search_results().albums {
    for a in &paged_albums.items {
      if a.artists.iter().any(|ar| ar.name.to_lowercase().contains(&name.to_lowercase())) {
        albums.push(crate::core::app::AlbumDetailHeader {
          id: a.id.clone().unwrap_or_default(),
          title: a.name.clone(),
          year: a.release_date.clone(),
          track_count: 0,
        });
      }
    }
  }

  app.view.search_drilldown = SearchDrilldown::ArtistDetail {
    artist_id: artist_id.to_string(),
    name: name.to_string(),
    albums,
    top_songs,
    focus_section: ArtistDetailSection::TopSongs,
    selected_index: 0,
  };

  app.dispatch(crate::infra::network::IoEvent::FetchArtistDetail(
    artist_id.to_string(),
    name.to_string(),
  ));
}

fn handle_drilldown_events(key: Key, app: &mut App) {
  match key {
    Key::Esc | Key::Char('q') | Key::Char('Q') | Key::Backspace => {
      match &app.view.search_drilldown {
        SearchDrilldown::AlbumDetail { from_artist: Some(prev), .. } => {
          app.view.search_drilldown = *prev.clone();
        }
        _ => {
          app.view.search_drilldown = SearchDrilldown::None;
          app.pop_navigation_stack();
        }
      }
    }
    k if k == app.user_config.keys.back => {
      match &app.view.search_drilldown {
        SearchDrilldown::AlbumDetail { from_artist: Some(prev), .. } => {
          app.view.search_drilldown = *prev.clone();
        }
        _ => {
          app.view.search_drilldown = SearchDrilldown::None;
          app.pop_navigation_stack();
        }
      }
    }
    k if common_key_events::down_event(k, &app.user_config.keys) => {
      match &mut app.view.search_drilldown {
        SearchDrilldown::AlbumDetail { tracks, selected_index, .. } => {
          if !tracks.is_empty() {
            *selected_index = (*selected_index + 1).min(tracks.len().saturating_sub(1));
          }
        }
        SearchDrilldown::ArtistDetail { top_songs, albums, focus_section, selected_index, .. } => {
          match focus_section {
            ArtistDetailSection::TopSongs => {
              if !top_songs.is_empty() {
                *selected_index = (*selected_index + 1).min(top_songs.len().saturating_sub(1));
              }
            }
            ArtistDetailSection::Albums => {
              if !albums.is_empty() {
                *selected_index = (*selected_index + 1).min(albums.len().saturating_sub(1));
              }
            }
          }
        }
        _ => {}
      }
    }
    k if common_key_events::up_event(k, &app.user_config.keys) => {
      match &mut app.view.search_drilldown {
        SearchDrilldown::AlbumDetail { selected_index, .. } => {
          *selected_index = selected_index.saturating_sub(1);
        }
        SearchDrilldown::ArtistDetail { selected_index, .. } => {
          *selected_index = selected_index.saturating_sub(1);
        }
        _ => {}
      }
    }
    Key::Tab | Key::BackTab | Key::Char('h') | Key::Char('l') | Key::Left | Key::Right => {
      if let SearchDrilldown::ArtistDetail { focus_section, selected_index, .. } = &mut app.view.search_drilldown {
        *focus_section = match focus_section {
          ArtistDetailSection::TopSongs => ArtistDetailSection::Albums,
          ArtistDetailSection::Albums => ArtistDetailSection::TopSongs,
        };
        *selected_index = 0;
      }
    }
    Key::Enter => {
      let drilldown_clone = app.view.search_drilldown.clone();
      match drilldown_clone {
        SearchDrilldown::AlbumDetail { tracks, selected_index, title, .. } => {
          if let Some(track) = tracks.get(selected_index) {
            let uris: Vec<String> = tracks.iter().filter_map(|t| t.uri.clone().or_else(|| t.id.clone())).collect();
            if !uris.is_empty() {
              app.apply(Action::PlayUris {
                uris,
                offset: Some(selected_index),
              });
              app.track_table.tracks = tracks.clone();
              app.track_table.context = Some(crate::core::app::TrackTableContext::AlbumSearch);
              app.set_status_message(format!("Playing '{}' from album '{}' ({}/{})", track.name, title, selected_index + 1, tracks.len()), 4);
            }
          }
        }
        SearchDrilldown::ArtistDetail { top_songs, albums, focus_section, selected_index, name, .. } => {
          match focus_section {
            ArtistDetailSection::TopSongs => {
              if let Some(track) = top_songs.get(selected_index) {
                let uris: Vec<String> = top_songs.iter().filter_map(|t| t.uri.clone().or_else(|| t.id.clone())).collect();
                if !uris.is_empty() {
                  app.apply(Action::PlayUris {
                    uris,
                    offset: Some(selected_index),
                  });
                  app.track_table.tracks = top_songs.clone();
                  app.track_table.context = Some(crate::core::app::TrackTableContext::YouTubePlaylist);
                  app.set_status_message(format!("Playing '{}' by {} ({}/{})", track.name, name, selected_index + 1, top_songs.len()), 4);
                }
              }
            }
            ArtistDetailSection::Albums => {
              if let Some(album) = albums.get(selected_index) {
                open_album_drilldown_with_artist(app, &album.id, &album.title, &name, &album.year);
              }
            }
          }
        }
        _ => {}
      }
    }
    Key::Char('e') => {
      let track_opt = match &app.view.search_drilldown {
        SearchDrilldown::AlbumDetail { tracks, selected_index, .. } => tracks.get(*selected_index).cloned(),
        SearchDrilldown::ArtistDetail { top_songs, selected_index, focus_section: ArtistDetailSection::TopSongs, .. } => {
          top_songs.get(*selected_index).cloned()
        }
        _ => None,
      };
      if let Some(track) = track_opt {
        let name = track.name.clone();
        app.apply(Action::QueueTrackNext(track));
        app.set_status_message(format!("Queued '{}' next", name), 3);
      }
    }
    Key::Char('E') => {
      let track_opt = match &app.view.search_drilldown {
        SearchDrilldown::AlbumDetail { tracks, selected_index, .. } => tracks.get(*selected_index).cloned(),
        SearchDrilldown::ArtistDetail { top_songs, selected_index, focus_section: ArtistDetailSection::TopSongs, .. } => {
          top_songs.get(*selected_index).cloned()
        }
        _ => None,
      };
      if let Some(track) = track_opt {
        let name = track.name.clone();
        app.apply(Action::QueueTrack(track));
        app.set_status_message(format!("Queued '{}' to end of queue", name), 3);
      }
    }
    Key::Char('z') => {
      super::handle_save_album_or_playlist(app);
    }
    _ => {}
  }
}

/// Key handling for the Subsonic / Mornye FLAC search results view: pins
/// navigation to the single `SongSearch` panel so focus never wanders into
/// hidden Spotify quadrants, and plays immediately on the first Enter press.
fn handle_unified_search_key(key: Key, app: &mut App) {
  app.view.search_hovered_block = SearchResultBlock::SongSearch;
  app.view.search_selected_block = SearchResultBlock::SongSearch;
  if app.view.search_selected_tracks_index.is_none() {
    if let Some(ref tracks) = app.search_results().tracks {
      if !tracks.items.is_empty() {
        app.view.search_selected_tracks_index = Some(0);
      }
    }
  }
  match key {
    Key::Esc => {
      app.view.search_selected_block = SearchResultBlock::Empty;
      common_key_events::focus_sidebar(app);
    }
    Key::Char('/') => {
      app.set_current_route_state(Some(ActiveBlock::Input), Some(ActiveBlock::Input));
    }
    k if common_key_events::toward_sidebar_event(k, &app.user_config) => {
      app.view.search_selected_block = SearchResultBlock::Empty;
      common_key_events::focus_sidebar(app);
    }
    k if common_key_events::down_event(k, &app.user_config.keys) => {
      handle_down_press_on_selected_block(app);
    }
    k if common_key_events::up_event(k, &app.user_config.keys) => {
      handle_up_press_on_selected_block(app);
    }
    k if common_key_events::high_event(k) => {
      handle_high_press_on_selected_block(app);
    }
    k if common_key_events::middle_event(k) => {
      handle_middle_press_on_selected_block(app);
    }
    k if common_key_events::low_event(k) => {
      handle_low_press_on_selected_block(app);
    }
    Key::Char('e') => handle_add_item_to_queue(app),
    Key::Char('E') => handle_add_item_to_queue_end(app),
    Key::Char('s') => handle_save_track_event(app),
    Key::Char('w') | Key::Char('W') => {
      if let Some(t) = selected_search_track_row(app).cloned() {
        app.begin_add_track_info_to_playlist_flow(&t);
      }
    }
    Key::Enter => {
      handle_enter_event_on_selected_block(app);
    }
    _ => {}
  }
}

pub fn handler(key: Key, app: &mut App) {
  if app.view.search_drilldown != SearchDrilldown::None {
    handle_drilldown_events(key, app);
    return;
  }

  if app.active_source == Source::Radio {
    handle_radio_key(key, app);
    return;
  }
  if matches!(
    app.active_source,
    Source::Subsonic | Source::Spotify | Source::Local
  ) && app.live_search_items.is_empty()
    && matches!(
      app.view.search_selected_block,
      SearchResultBlock::Empty | SearchResultBlock::SongSearch
    )
  {
    handle_unified_search_key(key, app);
    return;
  }
  if !app.live_search_items.is_empty() {
    match key {
      Key::Esc | Key::Char('q') => {
        app.view.search_selected_block = SearchResultBlock::Empty;
        app.set_current_route_state(Some(ActiveBlock::Input), Some(ActiveBlock::Input));
        return;
      }
      Key::Char('/') | Key::Char('i') => {
        app.set_current_route_state(Some(ActiveBlock::Input), Some(ActiveBlock::Input));
        return;
      }
      Key::Tab => {
        app.cycle_search_scope();
        return;
      }
      Key::BackTab => {
        app.cycle_search_scope_back();
        return;
      }
      k if common_key_events::down_event(k, &app.user_config.keys) => {
        app.move_live_search_down();
        app.view.search_selected_tracks_index = Some(app.live_search_selected_index);
        return;
      }
      k if common_key_events::up_event(k, &app.user_config.keys) => {
        app.move_live_search_up();
        app.view.search_selected_tracks_index = Some(app.live_search_selected_index);
        return;
      }
      Key::Enter => {
        if let Some(item) = app.selected_live_search_item().cloned() {
          // If in Music or Video scope, or if item has video_id / is playable music, play it directly!
          if app.search_scope == SearchScope::Music
            || app.search_scope == SearchScope::Video
            || item.scope == SearchScope::Music
            || item.scope == SearchScope::Video
            || item.video_id.is_some()
          {
            app.play_selected_live_search_item();
            return;
          }
          match item.scope {
            SearchScope::Album => {
              let id = item.playlist_id.as_deref().unwrap_or(&item.id);
              open_album_drilldown_with_artist(app, id, &item.title, &item.artist, &None);
              return;
            }
            SearchScope::Artist => {
              let id = item.playlist_id.as_deref().unwrap_or(&item.id);
              open_artist_drilldown(app, id, &item.title);
              return;
            }
            _ => {
              app.play_selected_live_search_item();
              return;
            }
          }
        }
        app.play_selected_live_search_item();
        return;
      }
      Key::Char('e') => {
        app.queue_selected_live_search_item_next();
        return;
      }
      Key::Char('E') => {
        app.queue_selected_live_search_item_end();
        return;
      }
      _ => {}
    }
  }
  match key {
    Key::Esc => {
      app.view.search_selected_block = SearchResultBlock::Empty;
    }
    k if common_key_events::down_event(k, &app.user_config.keys) => {
      if app.view.search_selected_block != SearchResultBlock::Empty {
        handle_down_press_on_selected_block(app);
      } else {
        handle_down_press_on_hovered_block(app);
      }
    }
    k if common_key_events::up_event(k, &app.user_config.keys) => {
      if app.view.search_selected_block != SearchResultBlock::Empty {
        handle_up_press_on_selected_block(app);
      } else {
        handle_up_press_on_hovered_block(app);
      }
    }
    k if common_key_events::left_event(k, &app.user_config.keys) => {
      app.view.search_selected_block = SearchResultBlock::Empty;
      match app.view.search_hovered_block {
        SearchResultBlock::AlbumSearch => {
          if !common_key_events::sidebar_on_right(&app.user_config) {
            common_key_events::focus_sidebar(app);
          } else {
            app.view.search_hovered_block = SearchResultBlock::PlaylistSearch;
          }
        }
        SearchResultBlock::SongSearch => {
          if !common_key_events::sidebar_on_right(&app.user_config) {
            common_key_events::focus_sidebar(app);
          } else {
            app.view.search_hovered_block = SearchResultBlock::ArtistSearch;
          }
        }
        SearchResultBlock::ArtistSearch => {
          app.view.search_hovered_block = SearchResultBlock::SongSearch;
        }
        SearchResultBlock::PlaylistSearch => {
          app.view.search_hovered_block = SearchResultBlock::AlbumSearch;
        }
        SearchResultBlock::ShowSearch => {
          if !common_key_events::sidebar_on_right(&app.user_config) {
            common_key_events::focus_sidebar(app);
          }
        }
        SearchResultBlock::Empty => {}
      }
    }
    k if common_key_events::right_event(k, &app.user_config.keys) => {
      app.view.search_selected_block = SearchResultBlock::Empty;
      match app.view.search_hovered_block {
        SearchResultBlock::AlbumSearch => {
          app.view.search_hovered_block = SearchResultBlock::PlaylistSearch;
        }
        SearchResultBlock::SongSearch => {
          app.view.search_hovered_block = SearchResultBlock::ArtistSearch;
        }
        SearchResultBlock::ArtistSearch => {
          if common_key_events::sidebar_on_right(&app.user_config) {
            common_key_events::focus_sidebar(app);
          } else {
            app.view.search_hovered_block = SearchResultBlock::SongSearch;
          }
        }
        SearchResultBlock::PlaylistSearch => {
          if common_key_events::sidebar_on_right(&app.user_config) {
            common_key_events::focus_sidebar(app);
          } else {
            app.view.search_hovered_block = SearchResultBlock::AlbumSearch;
          }
        }
        SearchResultBlock::ShowSearch => {
          if common_key_events::sidebar_on_right(&app.user_config) {
            common_key_events::focus_sidebar(app);
          }
        }
        SearchResultBlock::Empty => {}
      }
    }
    k if common_key_events::high_event(k)
      && app.view.search_selected_block != SearchResultBlock::Empty =>
    {
      handle_high_press_on_selected_block(app);
    }
    k if common_key_events::middle_event(k)
      && app.view.search_selected_block != SearchResultBlock::Empty =>
    {
      handle_middle_press_on_selected_block(app);
    }
    k if common_key_events::low_event(k)
      && app.view.search_selected_block != SearchResultBlock::Empty =>
    {
      handle_low_press_on_selected_block(app)
    }
    // Handle pressing enter when block is selected to start playing track
    Key::Enter => match app.view.search_selected_block {
      SearchResultBlock::Empty => handle_enter_event_on_hovered_block(app),
      _ => handle_enter_event_on_selected_block(app),
    },
    Key::Char('w') => match app.view.search_selected_block {
      SearchResultBlock::AlbumSearch => {
        if let Some(id) = selected_search_album_id(app) {
          app.apply(Action::SaveAlbum(id));
        }
      }
      SearchResultBlock::SongSearch => {
        let live_item = app.selected_live_search_item().map(|item| item.to_track_info());
        let track = live_item.or_else(|| {
          selected_search_track_row(app).cloned()
        });
        if let Some(t) = track {
          app.begin_add_track_info_to_playlist_flow(&t);
        }
      }
      SearchResultBlock::ArtistSearch => {
        if let Some((id, _name)) = selected_search_artist_identity(app) {
          app.apply(Action::FollowArtist(id));
        }
      }
      SearchResultBlock::PlaylistSearch => {
        if let Some(id) = app.selected_search_result_playlist_id() {
          app.apply(Action::FollowPlaylist(id));
        }
      }
      SearchResultBlock::ShowSearch => {
        if let Some(id) = selected_search_show_id(app) {
          app.apply(Action::SaveShow(id));
        }
      }
      SearchResultBlock::Empty => {}
    },
    Key::Char('D') => match app.view.search_selected_block {
      SearchResultBlock::AlbumSearch => {
        if let Some(id) = selected_search_album_id(app) {
          app.apply(Action::UnsaveAlbum(id));
        }
      }
      SearchResultBlock::SongSearch => {}
      SearchResultBlock::ArtistSearch => {
        if let Some((id, _name)) = selected_search_artist_identity(app) {
          app.apply(Action::UnfollowArtist(id));
        }
      }
      SearchResultBlock::PlaylistSearch => {
        if let (Some(playlists), Some(selected_index)) = (
          &app.search_results().playlists,
          app.view.search_selected_playlists_index,
        ) {
          if let Some(selected_playlist) = playlists.items.get(selected_index) {
            let selected_playlist = selected_playlist.name.clone();
            app.view.dialog = Some(selected_playlist);
            app.view.confirm = false;

            app.push_navigation_stack(
              RouteId::Dialog,
              ActiveBlock::Dialog(DialogContext::PlaylistSearch),
            );
          }
        }
      }
      SearchResultBlock::ShowSearch => {
        if let Some(id) = selected_search_show_id(app) {
          app.apply(Action::UnsaveShow(id));
        }
      }
      SearchResultBlock::Empty => {}
    },
    Key::Char('e') => handle_add_item_to_queue(app),
    Key::Char('E') => handle_add_item_to_queue_end(app),
    Key::Char('z') => super::handle_save_album_or_playlist(app),
    Key::Char('s') => handle_save_track_event(app),
    Key::Char('\'') => {
      super::sort_menu::open_sort_menu(app, crate::core::sort::SortContext::SavedAlbums);
    }
    _ => {}
  }
}

fn handle_save_track_event(app: &mut App) {
  if let SearchResultBlock::SongSearch = app.view.search_selected_block {
    let uri = app.view.search_selected_tracks_index.and_then(|index| {
      app
        .search_results()
        .tracks
        .as_ref()
        .and_then(|tracks| tracks.items.get(index))
        .and_then(|track| track.uri.clone())
    });
    if let Some(uri) = uri {
      app.apply(Action::ToggleSaveTrack(uri));
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::core::{
    app::{ActiveBlock, RouteId, TrackTableContext},
    pagination::Paged,
    plugin_api::TrackInfo,
    test_helpers::{full_track, playlist_info, user_info},
    user_config::UserConfig,
  };
  use crate::infra::network::IoEvent;
  use std::{sync::mpsc::channel, time::SystemTime};

  fn station(uri: &str, name: &str) -> TrackInfo {
    TrackInfo {
      generated_name: None,
      uri: Some(uri.to_string()),
      name: name.to_string(),
      artists: vec!["ambient".to_string()],
      album: "US \u{2022} MP3 \u{2022} 128 kbps".to_string(),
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

  /// Radio results are a single panel: navigation must stay pinned to the
  /// SongSearch block (the others aren't drawn) and Enter must start the
  /// highlighted station.
  #[test]
  fn radio_results_pin_navigation_and_enter_plays_station() {
    let (tx, rx) = channel();
    let mut app = App::new(tx, UserConfig::new(), Some(SystemTime::now()));
    app.active_source = Source::Radio;
    app.set_search_results(crate::core::app::SearchResult {
      tracks: Some(Paged {
        items: vec![
          station("radio:https://a.example/one", "One FM"),
          station("radio:https://b.example/two", "Two FM"),
        ],
        total: 2,
        ..Default::default()
      }),
      ..Default::default()
    });
    app.view.search_selected_tracks_index = Some(0);
    app.view.search_hovered_block = SearchResultBlock::SongSearch;
    app.push_navigation_stack(RouteId::Search, ActiveBlock::SearchResultBlock);

    // Down/right-style keys must never hover/select another block.
    handler(Key::Down, &mut app);
    assert_eq!(app.view.search_hovered_block, SearchResultBlock::SongSearch);
    assert_eq!(
      app.view.search_selected_block,
      SearchResultBlock::SongSearch
    );
    assert_eq!(app.view.search_selected_tracks_index, Some(1));

    // Enter plays the highlighted station via the shared StartPlayback path.
    handler(Key::Enter, &mut app);
    match rx.try_recv().unwrap() {
      IoEvent::StartPlayback(None, Some(uris), Some(0)) => {
        assert_eq!(uris, vec!["radio:https://b.example/two".to_string()]);
      }
      _ => panic!("expected a StartPlayback of the station uris"),
    }
  }

  #[test]
  fn radio_results_favorite_key_saves_selected_station() {
    use crate::core::user_config::UserConfigPaths;

    let dir = tempfile::tempdir().unwrap();
    let mut user_config = UserConfig::new();
    user_config.path_to_config = Some(UserConfigPaths {
      config_file_path: dir.path().join("config.yml"),
    });
    let (tx, _rx) = channel();
    let mut app = App::new(tx, user_config, Some(SystemTime::now()));
    app.state_path = Some(dir.path().join("state.yml"));
    app.active_source = Source::Radio;
    app.set_search_results(crate::core::app::SearchResult {
      tracks: Some(Paged {
        items: vec![station(
          "radio:https://ice1.somafm.com/groovesalad-128-mp3",
          "Groove Salad",
        )],
        total: 1,
        ..Default::default()
      }),
      ..Default::default()
    });
    app.view.search_selected_tracks_index = Some(0);
    app.push_navigation_stack(RouteId::Search, ActiveBlock::SearchResultBlock);

    let favorite_key = app.user_config.keys.like_track;
    handler(favorite_key, &mut app);

    assert_eq!(app.runtime_state.radio_stations.len(), 1);
    assert_eq!(
      app.runtime_state.radio_stations[0].url,
      "https://ice1.somafm.com/groovesalad-128-mp3"
    );
    assert_eq!(app.radio_stations().len(), 1);
    assert_eq!(
      app.status_message(),
      Some("Favorited radio station: Groove Salad")
    );
  }

  #[test]
  fn pressing_w_on_search_song_opens_add_to_playlist_picker() {
    let (tx, _rx) = channel();
    let mut app = App::new(tx, UserConfig::new(), Some(SystemTime::now()));
    *app.user_mut() = Some(user_info("echovena-owner"));
    *app.playlists_mut() = Some(Paged {
      total: 1,
      ..Default::default()
    });
    *app.all_playlists_mut() = vec![playlist_info(
      "37i9dQZF1DXcBWIGoYBM5M",
      "Owned Playlist",
      "echovena-owner",
      false,
    )];
    app.set_search_results(crate::core::app::SearchResult {
      tracks: Some(Paged {
        items: vec![TrackInfo::from(&full_track(
          "0000000000000000000001",
          "Search Track",
        ))],
        offset: 0,
        limit: 1,
        total: 1,
        next: None,
        previous: None,
      }),
      ..Default::default()
    });
    app.view.search_selected_block = SearchResultBlock::SongSearch;
    app.view.search_selected_tracks_index = Some(0);
    app.push_navigation_stack(RouteId::Search, ActiveBlock::SearchResultBlock);

    handler(Key::Char('w'), &mut app);

    assert_eq!(
      app
        .pending_playlist_track_add
        .as_ref()
        .map(|pending| pending.track_name.as_str()),
      Some("Search Track")
    );
    assert_eq!(
      app.get_current_route().active_block,
      ActiveBlock::Dialog(DialogContext::AddTrackToPlaylistPicker)
    );
  }

  /// Issue #348 regression: `s` on a highlighted search-result track must
  /// toggle its saved/liked state, matching the track-table binding shown in
  /// the help menu ("Save track in list or table").
  #[test]
  fn pressing_s_on_search_song_toggles_saved_track() {
    let (tx, rx) = channel();
    let mut app = App::new(tx, UserConfig::new(), Some(SystemTime::now()));
    app.set_search_results(crate::core::app::SearchResult {
      tracks: Some(Paged {
        items: vec![TrackInfo::from(&full_track(
          "0000000000000000000001",
          "Search Track",
        ))],
        offset: 0,
        limit: 1,
        total: 1,
        next: None,
        previous: None,
      }),
      ..Default::default()
    });
    app.view.search_selected_block = SearchResultBlock::SongSearch;
    app.view.search_selected_tracks_index = Some(0);
    app.push_navigation_stack(RouteId::Search, ActiveBlock::SearchResultBlock);

    handler(Key::Char('s'), &mut app);

    match rx.try_recv().unwrap() {
      IoEvent::ToggleSaveTrack(uri) => {
        assert_eq!(uri, "spotify:track:0000000000000000000001");
      }
      _ => panic!("expected a ToggleSaveTrack for the selected search track"),
    }
  }

  /// panic-1 regression: a stale `selected_playlists_index` left over from a
  /// longer search page must not panic when a shorter page has since replaced
  /// it (the root-cause clamp lives in `infra/network/search.rs`; this test
  /// guards the handler-side defense in depth: `.get()` instead of `[..]`).
  #[test]
  fn pressing_shift_d_with_stale_index_past_shorter_playlist_page_does_not_panic() {
    let (_tx, _rx) = channel();
    let mut app = App::new(_tx, UserConfig::new(), Some(SystemTime::now()));
    app.set_search_results(crate::core::app::SearchResult {
      playlists: Some(Paged {
        items: vec![playlist_info(
          "37i9dQZF1DXcBWIGoYBM5M",
          "Only Playlist",
          "echovena-owner",
          false,
        )],
        offset: 0,
        limit: 1,
        total: 1,
        next: None,
        previous: None,
      }),
      ..Default::default()
    });
    // Stale index from a previous, longer page — out of range for the page above.
    app.view.search_selected_playlists_index = Some(20);
    app.view.search_selected_block = SearchResultBlock::PlaylistSearch;
    app.push_navigation_stack(RouteId::Search, ActiveBlock::SearchResultBlock);

    // Must not panic.
    handler(Key::Char('D'), &mut app);

    // Out-of-range index: the dialog is not opened (no-op), matching sibling
    // `.get()`-guarded handlers elsewhere in this file.
    assert!(app.view.dialog.is_none());
  }

  #[test]
  fn enter_on_song_search_without_results_starts_nothing() {
    let (tx, rx) = channel();
    let mut app = App::new(tx, UserConfig::new(), Some(SystemTime::now()));
    app.push_navigation_stack(RouteId::Search, ActiveBlock::SearchResultBlock);

    handler(Key::Enter, &mut app);
    handler(Key::Enter, &mut app);

    assert_eq!(
      app.view.search_selected_block,
      SearchResultBlock::SongSearch
    );
    assert!(rx.try_recv().is_err(), "no results means nothing starts");
  }

  #[test]
  fn enter_on_playlist_search_opens_the_track_table_in_the_search_context() {
    let (tx, _rx) = channel();
    let mut app = App::new(tx, UserConfig::new(), Some(SystemTime::now()));
    // No public setter for search results: seeded directly.
    app.set_search_results(crate::core::app::SearchResult {
      playlists: Some(Paged {
        items: vec![playlist_info(
          "37i9dQZF1DXcBWIGoYBM5M",
          "Search Playlist",
          "echovena-owner",
          false,
        )],
        offset: 0,
        limit: 1,
        total: 1,
        next: None,
        previous: None,
      }),
      ..Default::default()
    });
    app.push_navigation_stack(RouteId::Search, ActiveBlock::SearchResultBlock);

    handler(Key::Right, &mut app);
    handler(Key::Down, &mut app);
    handler(Key::Enter, &mut app);
    handler(Key::Enter, &mut app);

    assert_eq!(
      app.track_table.context,
      Some(TrackTableContext::PlaylistSearch)
    );
    assert_eq!(app.get_current_route().id, RouteId::TrackTable);
    assert_eq!(
      app.pending_playlist_open.as_deref(),
      Some("37i9dQZF1DXcBWIGoYBM5M")
    );
  }

  #[test]
  fn subsonic_search_single_enter_plays_track_immediately() {
    let (tx, rx) = channel();
    let mut app = App::new(tx, UserConfig::new(), Some(SystemTime::now()));
    app.set_active_source(Source::Subsonic);
    app.set_search_results(crate::core::app::SearchResult {
      tracks: Some(Paged {
        items: vec![TrackInfo {
          uri: Some("subsonic:track:sp-999".into()),
          name: "Starboy".into(),
          artists: vec!["The Weeknd".into()],
          album: "Starboy".into(),
          duration_ms: 230_000,
          id: Some("subsonic:track:sp-999".into()),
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
        offset: 0,
        limit: 1,
        total: 1,
        next: None,
        previous: None,
      }),
      ..Default::default()
    });
    app.push_navigation_stack(RouteId::Search, ActiveBlock::SearchResultBlock);

    handler(Key::Enter, &mut app);

    assert!(
      rx.try_recv().is_ok(),
      "expected single Enter on Subsonic search result to start playback immediately"
    );
  }
}
