//! Subsonic browse/search/playback routing.
//!
//! The seam that keeps the Spotify [`Network`](crate::infra::network)
//! Spotify-only: [`route_subsonic_event`] is called from the runtime IoEvent
//! pump *after* the local-files dispatch and *before* `handle_network_event`.
//! When an event targets the Subsonic source (a browse/search request, or a
//! `subsonic:` playback URI) it is handled here and consumed; otherwise it falls
//! through to the normal Spotify dispatch.
//!
//! Unlike the local-files source, Subsonic's [`MediaSource`]/[`Searcher`] methods
//! are genuinely async (reqwest REST calls), so they are awaited directly rather
//! than run on the blocking pool.
//!
//! ## Decoupling & device ownership
//!
//! Subsonic playback owns a single piece of state, [`App::subsonic_playback`],
//! and never writes Spotify/librespot fields — the playbar reads progress/pause
//! live from the player. Only one backend holds the audio device at a time:
//! starting Subsonic pauses or parks librespot **and** tears down any local session; the
//! reciprocal teardown lives in the local and network start paths.
//!
//! ## Streaming
//!
//! Each track is downloaded from `stream.view` to a tempfile (off the `App`
//! lock), then played from disk through the shared [`LocalPlayer`]. The download
//! window is much longer than a local decode, so the `advancing` guard is
//! load-bearing, and a download failure tears the session down rather than
//! skipping past (avoids cascading the whole queue when the network is down).

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use tempfile::NamedTempFile;
use tokio::sync::Mutex;

use super::{track_id_from_uri, SubsonicPlaybackState, SubsonicSource};
use crate::core::app::{App, TrackTableContext};
use crate::core::source::{MediaSource, Searcher, Source};
use crate::infra::audio::LocalPlayer;
use crate::infra::network::IoEvent;
use crate::infra::queue::{
  advance_index, apply_resolved, placeholder_uri, replay_file, snapshot_tracks,
};

/// Environment variable that overrides the configured Subsonic password. Prefer
/// it over the plaintext config field so the secret is never written to disk.
const PASSWORD_ENV: &str = "ECHOVENA_SUBSONIC_PASSWORD";

/// Whether a URI is owned by the Subsonic source.
fn is_subsonic_uri(uri: &str) -> bool {
  uri.starts_with("subsonic:") || uri.starts_with("mornye:url:")
}

/// Skip direction within the subsonic queue.
#[derive(Clone, Copy)]
enum Direction {
  Next,
  Prev,
}

/// Intercept events that target the Subsonic source.
///
/// Returns `true` if the event was handled (and must **not** be forwarded to the
/// Spotify network), `false` to let the normal dispatch run.
pub async fn route_subsonic_event(app: &Arc<Mutex<App>>, event: &IoEvent) -> bool {
  match event {
    IoEvent::GetSubsonicPlaylists => {
      load_subsonic_playlists(app).await;
      true
    }
    IoEvent::GetSubsonicTracks(uri) => {
      load_subsonic_tracks(app, uri).await;
      true
    }
    IoEvent::GetSubsonicSearchResults(query) => {
      run_subsonic_search(app, query).await;
      true
    }
    // Start a playlist of subsonic tracks: queue all and start at the offset.
    IoEvent::StartPlayback(None, Some(uris), offset)
      if uris.first().is_some_and(|u| is_subsonic_uri(u)) =>
    {
      start_subsonic_queue(app, uris, offset.unwrap_or(0)).await;
      true
    }
    // A single subsonic track with no surrounding playlist: a one-track queue.
    IoEvent::StartPlayback(Some(uri), _, _) if is_subsonic_uri(uri) => {
      start_subsonic_queue(app, std::slice::from_ref(uri), 0).await;
      true
    }
    // Bare "resume current" — ours only while subsonic owns the session.
    IoEvent::StartPlayback(None, None, None) => match player(app).await {
      Some(p) => {
        p.resume();
        true
      }
      None => false,
    },
    // Any other start is a local/Spotify play: relinquish the device, then let
    // the normal dispatch run.
    IoEvent::StartPlayback(..) => {
      teardown_subsonic(app).await;
      false
    }
    IoEvent::PausePlayback => match player(app).await {
      Some(p) => {
        p.pause();
        true
      }
      None => false,
    },
    IoEvent::Seek(position_ms) => match player(app).await {
      Some(p) => {
        if p.seek(Duration::from_millis(*position_ms as u64)).is_err() && *position_ms == 0 {
          return replay_current(app).await;
        }
        true
      }
      None => false,
    },
    IoEvent::ChangeVolume(volume) => match player(app).await {
      Some(p) => {
        p.set_volume(*volume);
        let mut app = app.lock().await;
        app.runtime_state.volume_percent = *volume;
        app.schedule_state_save(crate::core::state::PersistedRuntimeState::volume_percent(
          *volume,
        ));
        true
      }
      None => false,
    },
    IoEvent::NextTrack => skip(app, Direction::Next).await,
    IoEvent::JumpToQueueIndex(target) => {
      let target = *target;
      let valid = {
        let guard = app.lock().await;
        guard.subsonic_playback.as_ref().is_some_and(|s| target < s.tracks.len())
      };
      if valid {
        play_index(app, target).await;
        true
      } else {
        false
      }
    },
    IoEvent::PreviousTrack | IoEvent::ForcePreviousTrack => skip(app, Direction::Prev).await,
    // Repeat-one auto-advance: replay the current track (dispatched by the runner
    // tick only while Subsonic owns the session).
    IoEvent::ReplayCurrentTrack => replay_current(app).await,
    // Explicit repeat-mode set (e.g. a plugin's `set_repeat`): store it as the
    // decoded repeat mode while a queueable decoded source owns playback (the
    // method's ownership gate excludes a context suspended under the native
    // queue), so it never reaches the Spotify context.
    IoEvent::Repeat(state) => app.lock().await.set_decoded_repeat_from_state(*state),
    _ => false,
  }
}

// ---------------------------------------------------------------------------
// Browse + search
// ---------------------------------------------------------------------------

/// Build a [`SubsonicSource`] from the saved server config, with the password
/// taken from the `ECHOVENA_SUBSONIC_PASSWORD` env var when set. Returns `None`
/// (after surfacing a status message) when no server URL is configured.
pub(crate) async fn build_source(app: &Arc<Mutex<App>>) -> Option<SubsonicSource> {
  match build_sync_source(app).await {
    Ok(source) => Some(source),
    Err(_) => {
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_no_server
          .to_string(),
      )
      .await;
      None
    }
  }
}

/// A source for the playlist sync, with the unconfigured case left to the caller.
///
/// Checks `behavior.subsonic_url` first (supporting comma-separated URLs and
/// falling back to `providers.json` `fallback_urls`), and otherwise falls back to
/// the first enabled `"opensubsonic"` provider in `providers.json`, probing
/// candidate URLs (LAN -> Tailscale) for reachability.
pub(crate) async fn build_sync_source(app: &Arc<Mutex<App>>) -> Result<SubsonicSource> {
  let (url, username, config_password) = {
    let guard = app.lock().await;
    let behavior = &guard.user_config.behavior;
    (
      behavior.subsonic_url.clone(),
      behavior.subsonic_username.clone(),
      behavior.subsonic_password.clone(),
    )
  };

  #[cfg(not(test))]
  let registry_provider = crate::config::providers::ProviderRegistry::load_or_create_default()
    .ok()
    .and_then(|reg| {
      reg
        .audio_providers
        .into_iter()
        .find(|p| p.enabled && p.provider_type == "opensubsonic")
    });
  #[cfg(test)]
  let registry_provider: Option<crate::config::providers::AudioProviderConfig> = None;

  let (candidates, resolved_username, pass_env) = if let Some(raw_url) = url {
    let mut urls: Vec<String> = raw_url
      .split(',')
      .map(|s| s.trim().trim_end_matches('/').to_string())
      .filter(|s| !s.is_empty())
      .collect();
    if let Some(ref p) = registry_provider {
      for extra in p.fallback_urls.iter() {
        let trimmed = extra.trim().trim_end_matches('/');
        if !trimmed.is_empty() && !urls.iter().any(|u| u == trimmed) {
          urls.push(trimmed.to_string());
        }
      }
    }
    let user = username
      .or_else(|| registry_provider.as_ref().and_then(|p| p.username.clone()))
      .unwrap_or_default();
    let env_name = registry_provider
      .as_ref()
      .and_then(|p| p.password_env.clone())
      .unwrap_or_else(|| PASSWORD_ENV.to_string());
    (urls, user, env_name)
  } else if let Some(p) = registry_provider {
    let urls = p.candidate_urls();
    if urls.is_empty() {
      return Err(crate::core::playlist_sync::SyncReason::SubsonicNotConfigured.into());
    }
    let user = username.or(p.username).unwrap_or_default();
    let env_name = p.password_env.unwrap_or_else(|| PASSWORD_ENV.to_string());
    (urls, user, env_name)
  } else {
    return Err(crate::core::playlist_sync::SyncReason::SubsonicNotConfigured.into());
  };

  let active_url = if candidates.len() > 1 {
    crate::sources::lossless_relay::mornye_client::resolve_subsonic_base_url(&candidates)
      .await
      .unwrap_or_else(|_| candidates[0].clone())
  } else {
    candidates.into_iter().next().unwrap_or_default()
  };

  // Env override takes precedence over the plaintext config field.
  let password = std::env::var(&pass_env)
    .ok()
    .or_else(|| std::env::var(PASSWORD_ENV).ok())
    .or(config_password)
    .unwrap_or_default();

  Ok(SubsonicSource::new(active_url, resolved_username, password))
}

/// Throttle server rescans so we do not hammer `startScan.view`.
fn should_trigger_rescan() -> bool {
  static LAST_SCAN: std::sync::OnceLock<std::sync::Mutex<Option<std::time::Instant>>> =
    std::sync::OnceLock::new();
  let lock = LAST_SCAN.get_or_init(|| std::sync::Mutex::new(None));
  let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
  let now = std::time::Instant::now();
  if guard
    .as_ref()
    .is_some_and(|last| now.duration_since(*last) < Duration::from_secs(30))
  {
    return false;
  }
  *guard = Some(now);
  true
}

fn has_unknown_metadata(tracks: &[crate::core::plugin_api::TrackInfo]) -> bool {
  tracks.iter().any(|t| {
    t.artists.is_empty()
      || t
        .artists
        .iter()
        .all(|a| a.trim().is_empty() || a.eq_ignore_ascii_case("Unknown Artist"))
      || t.album.eq_ignore_ascii_case("Unknown Album")
  })
}

/// Cache a parsed karaoke timeline in SQLite under both track URI and artist:title key.
fn cache_embedded_lyrics(
  track_uri: Option<&str>,
  title: &str,
  artist: &str,
  isrc: Option<&str>,
  tl: &crate::lyrics::KaraokeTimeline,
) {
  let Ok(db) = crate::sources::lossless_relay::db::Database::open_default() else {
    return;
  };
  let Ok(json) = serde_json::to_string(tl) else {
    return;
  };
  let sync_type = match tl.sync_type {
    crate::lyrics::SyncType::Syllable => "SYLLABLE",
    crate::lyrics::SyncType::Line => "LINE",
    crate::lyrics::SyncType::Unsynced => "UNSYNCED",
  };
  let (clean_artist, clean_title) =
    crate::sources::lossless_relay::youtube_importer::clean_youtube_title(title, Some(artist));
  let mut keys = vec![format!("{}:{}", clean_artist.to_lowercase(), clean_title.to_lowercase())];
  if let Some(uri) = track_uri {
    if !uri.is_empty() {
      keys.push(uri.to_string());
    }
  }
  for key in keys {
    let entry = crate::sources::lossless_relay::db::LyricsEntry {
      source_track_id: key,
      isrc: isrc.map(str::to_string),
      provider: tl.provider.clone(),
      sync_type: sync_type.to_string(),
      timeline_json: json.clone(),
      raw_elrc: tl.raw_elrc.clone(),
      user_offset_ms: 0,
      fetched_at: chrono::Utc::now().timestamp(),
    };
    let _ = db.upsert_lyrics(&entry);
  }
}

/// Spawn background lyrics resolution for a Subsonic track when embedded tags lacked lyrics.
fn spawn_subsonic_lyrics_fetch(
  app: Arc<Mutex<App>>,
  source: Arc<SubsonicSource>,
  track_id: String,
) {
  tokio::spawn(async move {
    let mut got_syllable = false;
    if let Ok(Some(tl)) = source.get_structured_lyrics(&track_id).await {
      got_syllable = tl.sync_type == crate::lyrics::SyncType::Syllable;
      let (uri, title, artist, isrc) = {
        let mut guard = app.lock().await;
        let still_current = guard
          .subsonic_playback
          .as_ref()
          .and_then(|s| s.current())
          .and_then(|t| t.uri.as_deref())
          .is_some_and(|u| u.ends_with(&track_id));
        if !still_current {
          return;
        }
        let info = guard.subsonic_playback.as_ref().and_then(|s| {
          let t = s.current()?;
          Some((t.uri.clone(), t.name.clone(), t.artists.join(", "), s.isrc.clone()))
        });
        guard.upgrade_karaoke_timeline(tl.clone());
        info.unwrap_or((None, String::new(), String::new(), None))
      };
      if !title.is_empty() {
        cache_embedded_lyrics(uri.as_deref(), &title, &artist, isrc.as_deref(), &tl);
      }
    }
    if !got_syllable {
      crate::infra::youtube::dispatch::refetch_active_karaoke_lyrics(app, false).await;
    }
  });
}

/// Fetch the user's server playlists into `app.subsonic_playlists()`.
async fn load_subsonic_playlists(app: &Arc<Mutex<App>>) {
  let Some(source) = build_source(app).await else {
    return;
  };
  if should_trigger_rescan() {
    let _ = source.start_scan().await;
  }
  match source.playlists().await {
    Ok(mut playlists) => {
      if let Ok(albums) = source.get_album_list().await {
        for alb in albums {
          if !playlists.iter().any(|p| p.uri == alb.uri) {
            playlists.push(alb);
          }
        }
      }
      let should_populate_library = {
        let mut guard = app.lock().await;
        *guard.subsonic_playlists_mut() = playlists;
        guard.active_source == Source::Subsonic
          && guard
            .search_results()
            .tracks
            .as_ref()
            .is_none_or(|t| t.items.is_empty())
      };
      if should_populate_library {
        run_subsonic_search(app, "").await;
      }
    }
    Err(e) => {
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_playlists_failed(&e.to_string()),
      )
      .await
    }
  }
}

/// Fetch a playlist's tracks into the shared track table, tagged
/// [`TrackTableContext::SubsonicPlaylist`] so selecting a row plays it.
async fn load_subsonic_tracks(app: &Arc<Mutex<App>>, playlist_uri: &str) {
  let Some(source) = build_source(app).await else {
    return;
  };
  match source.tracks(playlist_uri).await {
    Ok(tracks) => {
      let mut app = app.lock().await;
      app.set_source_track_table(playlist_uri, tracks, TrackTableContext::SubsonicPlaylist);
    }
    Err(e) => {
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_playlist_failed(&e.to_string()),
      )
      .await
    }
  }
}

/// Run a catalog search and populate `app.search_results`.
///
/// M2 populates **only** the songs block: album/artist search-result Enter
/// dispatches rspotify-bound `GetAlbum`/`GetArtist` events that fail for Subsonic
/// ids, so those blocks are left `None` to avoid dead rows. Album/artist
/// drill-down is a tracked follow-up.
async fn connect_mornye_client() -> Option<(crate::sources::lossless_relay::mornye_client::MornyeClient, String)> {
  #[cfg(test)]
  { None }
  #[cfg(not(test))]
  {
    let reg = match crate::config::providers::ProviderRegistry::load_or_create_default() {
      Ok(r) => r,
      Err(e) => { log::warn!("[mornye] failed to load providers.json: {e:#}"); return None; }
    };
    let Some(p) = reg.audio_providers.into_iter().find(|p| p.enabled && p.provider_type == "mornye-rest-api") else {
      log::warn!("[mornye] no enabled mornye-rest-api provider in providers.json");
      return None;
    };
    let env_name = p.token_env.as_deref().unwrap_or("ECHOVENA_MORNYE_TOKEN");
    let tok = std::env::var(env_name).ok();
    if tok.as_deref().is_none_or(|t| t.trim().is_empty()) {
      log::warn!("[mornye] env var {env_name} is unset or empty");
    }
    let client = match crate::sources::lossless_relay::mornye_client::MornyeClient::connect(&p.candidate_urls(), tok).await {
      Ok(c) => c,
      Err(e) => { log::warn!("[mornye] failed to connect: {e:#}"); return None; }
    };
    let q = p.quality.unwrap_or_else(|| "LOSSLESS".to_string());
    Some((client, q))
  }
}

async fn search_mornye_catalog_tracks(query: &str) -> Vec<crate::core::plugin_api::TrackInfo> {
  if query.trim().is_empty() {
    return Vec::new();
  }
  let Some((client, _)) = connect_mornye_client().await else {
    return Vec::new();
  };
  let items = match client.search_catalog_tracks(query, 20).await {
    Ok(v) => v,
    Err(e) => { log::warn!("[mornye] /api/v1/search failed for '{query}': {e:#}"); return Vec::new(); }
  };
  items.into_iter().filter(|t| !t.external_url.is_empty()).map(|t| {
    let artists: Vec<String> = t.artists.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    crate::core::plugin_api::TrackInfo {
      generated_name: None,
      uri: Some(format!("mornye:url:{}", t.external_url)),
      name: t.title,
      artists,
      album: t.album,
      duration_ms: t.duration_ms,
      id: Some(format!("mornye:catalog:{}", t.id)),
      album_id: None,
      artist_refs: Vec::new(),
      is_playable: true,
      is_local: false,
      track_number: t.track_number,
      explicit: t.is_explicit,
      image_url: t.cover_url,
      release_date: (!t.release_date.is_empty()).then_some(t.release_date),
    }
  }).collect()
}

async fn run_subsonic_search(app: &Arc<Mutex<App>>, query: &str) {
  let Some(source) = build_source(app).await else {
    return;
  };
  let (sub_res, catalog_tracks) = tokio::join!(source.search(query), search_mornye_catalog_tracks(query));
  match sub_res {
    Ok(mut results) => {
      if has_unknown_metadata(&results.tracks)
        && should_trigger_rescan()
        && source.start_scan().await.is_ok()
      {
        tokio::time::sleep(Duration::from_millis(600)).await;
        if let Ok(rescanned) = source.search(query).await {
          results = rescanned;
        }
      }
      for cat in catalog_tracks {
        let cat_title = cat.name.to_lowercase();
        let cat_artist = cat.artists.first().map(|a| a.to_lowercase()).unwrap_or_default();
        let already_on_server = results.tracks.iter().any(|srv| {
          srv.name.to_lowercase() == cat_title
            && (cat_artist.is_empty() || srv.artists.iter().any(|a| a.to_lowercase().contains(&cat_artist)))
        });
        if !already_on_server {
          results.tracks.push(cat);
        }
      }
      app
        .lock()
        .await
        .show_source_search_tracks(query, results.tracks);
    }
    Err(e) => {
      if !catalog_tracks.is_empty() {
        log::warn!("[subsonic] search3.view failed ({e:#}), showing Mornye catalog results");
        app.lock().await.show_source_search_tracks(query, catalog_tracks);
      } else {
        set_error(
          app,
          crate::infra::app_strings(app)
            .await
            .status
            .infra
            .subsonic_search_failed(&e.to_string()),
        )
        .await
      }
    }
  }
}

// ---------------------------------------------------------------------------
// Playback
// ---------------------------------------------------------------------------

/// The live subsonic player, if a subsonic session is active.
async fn player(app: &Arc<Mutex<App>>) -> Option<Arc<LocalPlayer>> {
  app
    .lock()
    .await
    .subsonic_playback
    .as_ref()
    .map(|s| Arc::clone(&s.player))
}

/// Release the other backends so only subsonic holds the output device.
async fn release_other_backends(app: &Arc<Mutex<App>>) {
  // Take the sink from native Spotify so no rebuild resumes it under this
  // source.
  #[cfg(feature = "streaming")]
  app.lock().await.release_native_for_decoded();
  // The other decoded sources never see this subsonic: start (the pump's
  // `!handled_subsonic` short-circuit), so their sessions are torn down here.
  let players = app
    .lock()
    .await
    .take_decoded_sessions_except(Source::Subsonic);
  for player in players {
    player.stop_detached();
  }
}

/// Reuse the live subsonic player, or open a fresh output device for one. A
/// freshly opened player is **not** published to `App` here — the caller
/// publishes the session only on a successful first play.
async fn acquire_player(app: &Arc<Mutex<App>>) -> Option<Arc<LocalPlayer>> {
  if let Some(p) = player(app).await {
    return Some(p);
  }
  match tokio::task::spawn_blocking(LocalPlayer::new).await {
    Ok(Ok(p)) => Some(Arc::new(p)),
    Ok(Err(e)) => {
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_audio_unavailable(&e.to_string()),
      )
      .await;
      None
    }
    Err(e) => {
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .audio_init_failed(&e.to_string()),
      )
      .await;
      None
    }
  }
}

/// Persistent cache path for a downloaded Subsonic/Mornye FLAC track under
/// `~/.cache/echovena/audio/`.
fn cached_subsonic_path(track_id: &str) -> Option<std::path::PathBuf> {
  let safe: String = track_id
    .chars()
    .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
    .collect();
  crate::core::paths::audio_cache_dir().map(|d| d.join(format!("subsonic_{safe}.flac")))
}

/// Allocate a `.flac`-suffixed temp file inside EchoVena's persistent audio cache
/// directory (`~/.cache/echovena/audio/`) to avoid Windows `%TEMP%` blocks and help
/// `symphonia`/`rodio` detect the container format cleanly.
fn create_subsonic_tempfile() -> Result<NamedTempFile> {
  if let Some(cache_dir) = crate::core::paths::audio_cache_dir() {
    if std::fs::create_dir_all(&cache_dir).is_ok() {
      if let Ok(tmp) = tempfile::Builder::new()
        .prefix("echovena_subsonic_")
        .suffix(".flac")
        .tempfile_in(&cache_dir)
      {
        return Ok(tmp);
      }
    }
  }
  tempfile::Builder::new()
    .suffix(".flac")
    .tempfile()
    .context("creating temp file for Subsonic stream")
}

/// Download a track's audio into a fresh `.flac` tempfile (reusing the persistent
/// disk cache outside tests). Must be awaited **without** holding the `App` lock.
async fn download_track(source: &SubsonicSource, track_id: &str) -> Result<NamedTempFile> {
  let tmp = create_subsonic_tempfile()?;

  #[cfg(not(test))]
  if let Some(cache_path) = cached_subsonic_path(track_id) {
    if cache_path
      .metadata()
      .map(|m| m.len() > 1024)
      .unwrap_or(false)
    {
      std::fs::copy(&cache_path, tmp.path())
        .with_context(|| format!("copying cached FLAC {}", cache_path.display()))?;
      return Ok(tmp);
    }

    if let Some(parent) = cache_path.parent() {
      let _ = std::fs::create_dir_all(parent);
    }
    let part_path = cache_path.with_extension(format!("part_{}", std::process::id()));
    let dl_res = source.download_track(track_id, &part_path).await;
    if let Err(e) = dl_res {
      let _ = std::fs::remove_file(&part_path);
      return Err(e);
    }
    let part_len = part_path.metadata().map(|m| m.len()).unwrap_or(0);
    if part_len <= 1024 {
      let _ = std::fs::remove_file(&part_path);
      return Err(anyhow::anyhow!(
        "Subsonic stream for {} returned too few bytes ({part_len})",
        track_id
      ));
    }
    if std::fs::rename(&part_path, &cache_path).is_err() {
      // Fall back to direct copy if rename fails (e.g. antivirus briefly inspecting)
      std::fs::copy(&part_path, &cache_path)
        .with_context(|| format!("saving cached FLAC {}", cache_path.display()))?;
      let _ = std::fs::remove_file(&part_path);
    }
    std::fs::copy(&cache_path, tmp.path())
      .with_context(|| format!("copying downloaded FLAC {}", cache_path.display()))?;
    return Ok(tmp);
  }

  source.download_track(track_id, tmp.path()).await?;
  Ok(tmp)
}

/// Download the track at `uri` into a tempfile, for the native queue engine's
/// off-pump fetch (playing is the queue's job — it re-checks that the queue
/// slot is still current before touching the shared player).
pub(crate) async fn download_for_queue(
  source: &SubsonicSource,
  uri: &str,
) -> Result<NamedTempFile> {
  let track_id = track_id_from_uri(uri)?.to_string();
  download_track(source, &track_id).await
}

/// Begin playing a queue of subsonic tracks, taking over the session and
/// starting at `start_idx` (clamped into range).
async fn start_subsonic_queue(app: &Arc<Mutex<App>>, uris: &[String], start_idx: usize) {
  // Snapshot the track metadata under one short lock, from whichever browse view
  // the request came from (track table for browse, search results for search).
  let mut tracks = {
    let guard = app.lock().await;
    let search = guard
      .search_results()
      .tracks
      .as_ref()
      .map(|p| p.items.as_slice());
    snapshot_tracks(&guard.track_table.tracks, search, uris)
  };
  if tracks.is_empty() {
    set_error(
      app,
      crate::infra::app_strings(app)
        .await
        .status
        .infra
        .subsonic_no_tracks
        .to_string(),
    )
    .await;
    return;
  }
  let index = start_idx.min(tracks.len() - 1);

  let Some(source) = build_source(app).await else {
    return;
  };

  let track_id = match tracks[index].uri.as_deref() {
    Some(u) if u.starts_with("mornye:url:") => {
      let target_url = u.trim_start_matches("mornye:url:");
      let title = tracks[index].name.clone();
      let artist = tracks[index].artists.first().cloned().unwrap_or_default();
      app.lock().await.set_status_message(
        format!("Downloading '{title}' on Mornye server (FLAC)..."),
        120,
      );
      let Some((client, quality)) = connect_mornye_client().await else {
        set_error(app, "No enabled mornye-rest-api provider reachable to download this track.".to_string()).await;
        return;
      };
      let job = match client.submit_download(target_url, &quality).await {
        Ok(j) => j,
        Err(e) => {
          set_error(app, format!("Mornye download request failed: {e}")).await;
          return;
        }
      };
      match client.wait_for_download(&job.id, Duration::from_secs(2), Duration::from_secs(120)).await {
        Ok(done) if done.is_failed() => {
          set_error(app, format!("Mornye download failed: {}", done.error.unwrap_or_else(|| "unknown".into()))).await;
          return;
        }
        Err(e) => {
          set_error(app, format!("Mornye download timed out: {e}")).await;
          return;
        }
        Ok(_) => {}
      }
      let _ = source.start_scan().await;
      tokio::time::sleep(Duration::from_millis(800)).await;
      let q = format!("{artist} {title}");
      let found = source.search(q.trim()).await.ok().and_then(|r| {
        r.tracks.into_iter().find_map(|t| t.uri.and_then(|uri| track_id_from_uri(&uri).ok().map(str::to_string)))
      });
      let Some(new_id) = found else {
        set_error(app, format!("Downloaded on Mornye, but '{title}' was not indexed yet. Try searching again in a moment.")).await;
        return;
      };
      tracks[index].uri = Some(format!("subsonic:track:{new_id}"));
      new_id
    }
    Some(u) => match track_id_from_uri(u) {
      Ok(id) => id.to_string(),
      Err(_) => {
        set_error(app, crate::infra::app_strings(app).await.status.infra.subsonic_uri_invalid.to_string()).await;
        return;
      }
    }
    None => {
      set_error(app, crate::infra::app_strings(app).await.status.infra.subsonic_uri_invalid.to_string()).await;
      return;
    }
  };
  let source = Arc::new(source);

  // Only one backend owns the device at a time.
  app.lock().await.claim_decoded_sink(Source::Subsonic);
  release_other_backends(app).await;

  let Some(player) = acquire_player(app).await else {
    return;
  };
  // Stop previous track immediately so it does not keep playing while a new FLAC downloads.
  player.pause();
  let display_name = tracks[index].name.clone();
  app
    .lock()
    .await
    .set_status_message(format!("Fetching FLAC from Mornye: {display_name}..."), 90);

  // Download off the lock, then decode on the blocking pool.
  let tmp = match download_track(&source, &track_id).await {
    Ok(t) => t,
    Err(e) => {
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_download_failed(&e.to_string()),
      )
      .await;
      return;
    }
  };
  let path = tmp.path().to_path_buf();
  let decode_player = Arc::clone(&player);
  let result = tokio::task::spawn_blocking(move || {
    let meta = crate::infra::subsonic::read_embedded_audio_meta(&path);
    decode_player.play_file(&path).map(|()| meta)
  })
  .await;

  match result {
    Ok(Ok(meta)) => {
      let volume = app.lock().await.runtime_state.volume_percent;
      player.set_volume(volume);

      let mut tracks = tracks;
      if let Some(track) = tracks.get_mut(index) {
        crate::infra::subsonic::enrich_track_from_embedded(track, &meta);
      }
      let quality = meta.quality.clone().or_else(|| Some("FLAC".to_string()));
      let isrc = meta.isrc.clone();
      let embedded_tl = meta
        .lyrics_text
        .as_deref()
        .and_then(|raw| crate::infra::subsonic::parse_embedded_lyrics(raw, "mornye_flac"));

      let (track_uri, display, artist_joined) = tracks
        .get(index)
        .map(|t| (t.uri.clone(), t.name.clone(), t.artists.join(", ")))
        .unwrap_or_default();

      if let Some(ref tl) = embedded_tl {
        cache_embedded_lyrics(track_uri.as_deref(), &display, &artist_joined, isrc.as_deref(), tl);
      }

      let mut guard = app.lock().await;
      // Publish the session exactly once, now that the source is decoding.
      let mut state = SubsonicPlaybackState {
        player,
        source: Arc::clone(&source),
        tracks,
        index,
        advancing: false,
        tempfile: tmp,
        shuffle_backup: None,
        resume_at: None,
        quality,
        isrc,
      };
      // Honor the player-global decoded shuffle for the freshly-built queue.
      if guard.decoded_shuffle {
        state.set_shuffle(true);
      }
      spawn_resolve(app, &state);
      guard.subsonic_playback = Some(state);
      let needs_ttml_upgrade = embedded_tl
        .as_ref()
        .is_none_or(|t| t.sync_type != crate::lyrics::SyncType::Syllable);
      guard.set_karaoke_timeline(embedded_tl);
      guard.set_status_message(format!("\u{266a} {display}"), 4);
      drop(guard);

      if needs_ttml_upgrade {
        spawn_subsonic_lyrics_fetch(Arc::clone(app), source, track_id);
      }
    }
    Ok(Err(e)) => {
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_play_failed(&e.to_string()),
      )
      .await
    }
    Err(e) => {
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_task_failed(&e.to_string()),
      )
      .await
    }
  }
}

/// Move the subsonic queue index in `direction` and play the new track. Returns
/// `true` if subsonic owns the session (so the event is consumed).
async fn skip(app: &Arc<Mutex<App>>, direction: Direction) -> bool {
  let target = {
    let mut guard = app.lock().await;
    // Repeat-all wraps at the ends; Off/Repeat-one clamp.
    let mode = guard.decoded_repeat;
    let Some(s) = guard.subsonic_playback.as_mut() else {
      return false; // not ours
    };
    // Guard the empty-sink download window from spurious auto-advance.
    s.advancing = true;
    let forward = matches!(direction, Direction::Next);
    advance_index(s.index, s.tracks.len(), mode, forward)
  };

  match target {
    Some(idx) => play_index(app, idx).await,
    None => {
      if matches!(direction, Direction::Prev) {
        return replay_current(app).await;
      }
      // Queue boundary: clear the optimistic guard so it doesn't wedge
      // auto-advance off for the rest of the track.
      if let Some(s) = app.lock().await.subsonic_playback.as_mut() {
        s.advancing = false;
      }
    }
  }
  true
}

/// Replay the current Subsonic track (repeat-one auto-advance) via
/// [`replay_file`]. Re-decodes the **already-downloaded tempfile** — no second
/// network fetch — and on failure tears the session down (rather than leaving
/// an empty sink that would re-fire replay every tick). Returns `true` if
/// Subsonic owns the session.
async fn replay_current(app: &Arc<Mutex<App>>) -> bool {
  let (player, path, resume) = {
    let mut guard = app.lock().await;
    let Some(s) = guard.subsonic_playback.as_mut() else {
      return false; // not ours
    };
    s.advancing = true;
    (
      Arc::clone(&s.player),
      s.tempfile.path().to_path_buf(),
      s.resume_at
        .take()
        .or(Some(crate::infra::queue::ResumePoint {
          position_ms: 0,
          paused: s.player.is_paused(),
        })),
    )
  };
  if replay_file(player, path, resume).await {
    if let Some(s) = app.lock().await.subsonic_playback.as_mut() {
      s.advancing = false;
    }
  } else {
    teardown_subsonic(app).await;
    set_error(
      app,
      crate::infra::app_strings(app)
        .await
        .status
        .infra
        .subsonic_replay_failed
        .to_string(),
    )
    .await;
  }
  true
}

/// What the locked snapshot in [`play_index`] decided to do.
enum Plan {
  Play(Arc<LocalPlayer>, Arc<SubsonicSource>, String),
  OutOfRange,
  BadUri,
}

/// Play the queued track at `target`, reusing the published session. Used by
/// Next/Previous and the runner tick's auto-advance.
///
/// A download failure tears the session down (deliberate divergence from the
/// local source's skip-past): on a network outage, walking the whole queue at
/// tick speed would spray error toasts, so one failure ends playback instead.
pub(crate) async fn play_index(app: &Arc<Mutex<App>>, target: usize) {
  let plan = {
    let guard = app.lock().await;
    match guard.subsonic_playback.as_ref() {
      None => return, // session torn down between dispatch and here
      Some(s) => match s.tracks.get(target) {
        None => Plan::OutOfRange,
        Some(track) => match track.uri.as_deref().map(track_id_from_uri) {
          Some(Ok(id)) => Plan::Play(Arc::clone(&s.player), Arc::clone(&s.source), id.to_string()),
          _ => Plan::BadUri,
        },
      },
    }
  };

  let (player, source, track_id) = match plan {
    Plan::Play(p, s, id) => (p, s, id),
    Plan::OutOfRange => {
      if let Some(s) = app.lock().await.subsonic_playback.as_mut() {
        s.advancing = false;
      }
      return;
    }
    Plan::BadUri => {
      teardown_subsonic(app).await;
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_uri_invalid
          .to_string(),
      )
      .await;
      return;
    }
  };

  player.pause();
  {
    let mut guard = app.lock().await;
    if let Some(name) = guard
      .subsonic_playback
      .as_ref()
      .and_then(|s| s.tracks.get(target))
      .map(|t| t.name.clone())
    {
      guard.set_status_message(format!("Fetching FLAC from Mornye: {name}..."), 90);
    }
  }
  let tmp = match download_track(&source, &track_id).await {
    Ok(t) => t,
    Err(e) => {
      teardown_subsonic(app).await;
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_download_failed(&e.to_string()),
      )
      .await;
      return;
    }
  };
  let path = tmp.path().to_path_buf();
  // Taken after the download: a device recovery during it leaves the pause
  // to apply here.
  let resume = {
    let mut guard = app.lock().await;
    guard
      .subsonic_playback
      .as_mut()
      .and_then(|s| s.resume_at.take())
  };
  let decode_player = Arc::clone(&player);
  let result = tokio::task::spawn_blocking(move || {
    let meta = crate::infra::subsonic::read_embedded_audio_meta(&path);
    crate::infra::queue::restage(&decode_player, &path, resume).map(|()| meta)
  })
  .await;

  match result {
    Ok(Ok(meta)) => commit_index(app, target, tmp, meta, source, track_id).await,
    Ok(Err(e)) => {
      teardown_subsonic(app).await;
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_play_failed(&e.to_string()),
      )
      .await;
    }
    Err(e) => {
      teardown_subsonic(app).await;
      set_error(
        app,
        crate::infra::app_strings(app)
          .await
          .status
          .infra
          .subsonic_task_failed(&e.to_string()),
      )
      .await;
    }
  }
}

/// Commit `target` as the live index, clear the auto-advance guard, and swap in
/// the new track's tempfile (dropping the previous one). Ordering is safe: the
/// blocking `play_file` already cleared the old source from the sink, so rodio
/// no longer holds the old file by the time it is dropped here.
async fn commit_index(
  app: &Arc<Mutex<App>>,
  target: usize,
  tmp: NamedTempFile,
  meta: crate::infra::subsonic::EmbeddedAudioMeta,
  source: Arc<SubsonicSource>,
  track_id: String,
) {
  let embedded_tl = meta
    .lyrics_text
    .as_deref()
    .and_then(|raw| crate::infra::subsonic::parse_embedded_lyrics(raw, "mornye_flac"));
  let needs_ttml_upgrade = embedded_tl
    .as_ref()
    .is_none_or(|t| t.sync_type != crate::lyrics::SyncType::Syllable);

  let mut guard = app.lock().await;
  let info = if let Some(s) = guard.subsonic_playback.as_mut() {
    s.index = target;
    s.advancing = false;
    s.tempfile = tmp;
    s.quality = meta.quality.clone().or_else(|| Some("FLAC".to_string()));
    s.isrc = meta.isrc.clone();
    if let Some(track) = s.tracks.get_mut(target) {
      crate::infra::subsonic::enrich_track_from_embedded(track, &meta);
    }
    spawn_resolve(app, s);
    s.tracks
      .get(target)
      .map(|t| (t.uri.clone(), t.name.clone(), t.artists.join(", "), s.isrc.clone()))
  } else {
    None
  };
  if let Some((uri, display, artist, isrc)) = info {
    if let Some(ref tl) = embedded_tl {
      cache_embedded_lyrics(uri.as_deref(), &display, &artist, isrc.as_deref(), tl);
    }
    guard.set_karaoke_timeline(embedded_tl);
    guard.set_status_message(format!("\u{266a} {display}"), 4);
  }
  drop(guard);

  if needs_ttml_upgrade {
    spawn_subsonic_lyrics_fetch(Arc::clone(app), source, track_id);
  }
}

/// Look the current song up with `getSong` when it is a placeholder (a URI
/// started from outside the track table, as an MCP or AI DJ `play_now` sends,
/// #716), so the playbar and the OS media controls show its title instead of
/// the URI. Called once the song is current, and runs on its own task so the
/// pump never waits for it. The answer lands only while that row is still the
/// current one; a failed lookup keeps the placeholder and never stops playback.
fn spawn_resolve(app: &Arc<Mutex<App>>, session: &SubsonicPlaybackState) {
  let Some(uri) = placeholder_uri(&session.tracks, session.index) else {
    return;
  };
  let Ok(track_id) = track_id_from_uri(&uri).map(str::to_string) else {
    return;
  };
  let app = Arc::clone(app);
  let source = Arc::clone(&session.source);
  tokio::spawn(async move {
    let track = match source.song_info(&track_id).await {
      Ok(track) => track,
      Err(e) => {
        log::info!("subsonic: no getSong metadata for {uri}: {e:#}");
        return;
      }
    };
    let mut guard = app.lock().await;
    // A new session (another server, or a fresh start) builds a new source:
    // the same URI there is a different track, so drop this result.
    if let Some(s) = guard
      .subsonic_playback
      .as_mut()
      .filter(|s| Arc::ptr_eq(&s.source, &source))
    {
      let index = s.index;
      apply_resolved(&mut s.tracks, index, &uri, track);
    }
  });
}

/// End the subsonic session, releasing the output device and cleaning up the
/// current tempfile.
async fn teardown_subsonic(app: &Arc<Mutex<App>>) {
  // Take under the lock, stop off it: a sink clear waits for the audio thread.
  let session = app.lock().await.subsonic_playback.take();
  if let Some(s) = session {
    // Dropping `s` drops the tempfile (cleanup) and, if it held the last
    // reference, the keepalive thread exits and the device is released.
    Arc::clone(&s.player).stop_detached_holding(s);
  }
}

async fn set_error(app: &Arc<Mutex<App>>, message: String) {
  app.lock().await.set_status_message(message, 6);
}

#[cfg(test)]
mod tests {
  use super::*;

  /// End-to-end dispatch test: drive `route_subsonic_event` exactly as the
  /// runtime pump does — browse, play, advance the queue, and tear down on a
  /// foreign start. Exercises the dispatch glue/state machine the direct-client
  /// smoke tests bypass. Ignored (needs network **and** an audio device); run:
  /// `cargo test --features subsonic -- --ignored live_dispatch`
  #[tokio::test]
  #[ignore = "hits the live demo server AND requires an audio output device"]
  async fn live_dispatch_browse_play_and_advance() {
    use crate::core::user_config::UserConfig;
    use std::sync::mpsc::channel;
    use std::time::SystemTime;

    let (tx, _rx) = channel();
    let mut app = App::new(tx, UserConfig::new(), Some(SystemTime::now()));
    app.user_config.behavior.subsonic_url = Some("https://demo.navidrome.org".to_string());
    app.user_config.behavior.subsonic_username = Some("demo".to_string());
    app.user_config.behavior.subsonic_password = Some("demo".to_string());
    let app = Arc::new(Mutex::new(app));

    // Browse playlists, then a playlist's tracks into the shared table.
    assert!(route_subsonic_event(&app, &IoEvent::GetSubsonicPlaylists).await);
    let playlist_uri = app
      .lock()
      .await
      .subsonic_playlists()
      .first()
      .expect("demo has playlists")
      .uri
      .clone();
    assert!(route_subsonic_event(&app, &IoEvent::GetSubsonicTracks(playlist_uri)).await);
    let uris: Vec<String> = app
      .lock()
      .await
      .track_table
      .tracks
      .iter()
      .filter_map(|t| t.uri.clone())
      .collect();
    assert!(
      uris.len() >= 2,
      "need a multi-track playlist to test advance"
    );

    // Start the queue at index 0 — downloads + plays the first track.
    assert!(
      route_subsonic_event(&app, &IoEvent::StartPlayback(None, Some(uris), Some(0))).await,
      "subsonic StartPlayback must be consumed"
    );
    {
      let guard = app.lock().await;
      let s = guard.subsonic_playback.as_ref().expect("session published");
      assert_eq!(s.index, 0);
      assert!(!s.player.is_paused(), "should be playing");
    }

    // Advance — downloads + plays the next track, moving the index.
    assert!(route_subsonic_event(&app, &IoEvent::NextTrack).await);
    {
      let guard = app.lock().await;
      let s = guard
        .subsonic_playback
        .as_ref()
        .expect("session still active");
      assert_eq!(s.index, 1, "Next should advance the queue index");
    }

    // A foreign (Spotify) start tears the session down and falls through.
    assert!(
      !route_subsonic_event(
        &app,
        &IoEvent::StartPlayback(Some("spotify:track:x".to_string()), None, None)
      )
      .await,
      "a non-subsonic start must fall through to the network"
    );
    assert!(
      app.lock().await.subsonic_playback.is_none(),
      "a foreign start must tear down the subsonic session (device handoff)"
    );
  }

  /// Regression for the search->play path: search, then play a result **without**
  /// browsing it into the track table first, so the metadata can only come from
  /// the search results. Before the `snapshot_tracks` fix this published no
  /// session ("No Subsonic tracks to play").
  #[tokio::test]
  #[ignore = "hits the live demo server AND requires an audio output device"]
  async fn live_dispatch_search_to_play() {
    use crate::core::user_config::UserConfig;
    use std::sync::mpsc::channel;
    use std::time::SystemTime;

    let (tx, _rx) = channel();
    let mut app = App::new(tx, UserConfig::new(), Some(SystemTime::now()));
    app.user_config.behavior.subsonic_url = Some("https://demo.navidrome.org".to_string());
    app.user_config.behavior.subsonic_username = Some("demo".to_string());
    app.user_config.behavior.subsonic_password = Some("demo".to_string());
    let app = Arc::new(Mutex::new(app));

    assert!(
      route_subsonic_event(&app, &IoEvent::GetSubsonicSearchResults("love".to_string())).await
    );
    let uris: Vec<String> = app
      .lock()
      .await
      .search_results()
      .tracks
      .as_ref()
      .expect("search populated the songs block")
      .items
      .iter()
      .filter_map(|t| t.uri.clone())
      .collect();
    assert!(!uris.is_empty(), "search should return tracks");
    // Track table is empty (never browsed) — metadata must resolve from search.
    assert!(app.lock().await.track_table.tracks.is_empty());

    assert!(route_subsonic_event(&app, &IoEvent::StartPlayback(None, Some(uris), Some(0))).await);
    let guard = app.lock().await;
    let s = guard
      .subsonic_playback
      .as_ref()
      .expect("search->play must publish a session");
    assert!(
      s.current().is_some_and(|t| !t.name.is_empty()),
      "metadata must resolve from the search results"
    );
  }
}

#[cfg(test)]
mod sync_error_localization_tests {
  use super::*;
  #[tokio::test]
  async fn an_unconfigured_sync_source_is_structured_and_keeps_the_english_diagnostic() {
    use crate::core::playlist_sync::SyncReason;
    let mut state = App::default();
    state.user_config.behavior.subsonic_url = None;
    let app = Arc::new(Mutex::new(state));
    let error = match build_sync_source(&app).await {
      Err(error) => error,
      Ok(_) => panic!("missing URL accepted"),
    };
    assert_eq!(
      error.to_string(),
      "No Subsonic server configured (set behavior.subsonic_url)"
    );
    let reason = SyncReason::from_error(&error);
    assert_eq!(reason, SyncReason::SubsonicNotConfigured);
    for strings in [
      &crate::core::i18n::EN,
      &crate::core::i18n::ZH_HANS,
      &crate::core::i18n::ZH_HANT,
    ] {
      assert_eq!(
        reason.render(strings),
        strings.status.infra.sync_subsonic_not_configured
      );
    }
  }
}
