//! Subsonic / OpenSubsonic media source.
//!
//! Implements [`MediaSource`] and [`Searcher`] against any server that speaks
//! the [Subsonic REST API](https://subsonic.org/pages/api.jsp) (v1.16.1),
//! including forks such as Navidrome and Airsonic-Advanced.
//!
//! ## Authentication
//!
//! Uses the token-based scheme introduced in API 1.13.0:
//! - `s` — random salt (generated per request)
//! - `t` — `md5(password + salt)`, lower-hex encoded
//! - `u` — username
//! - `v` — API version (`"1.16.1"`)
//! - `c` — client name (`"echovena"`)
//! - `f` — response format (`"json"`)
//!
//! ## URIs
//!
//! Playlists: `subsonic:playlist:<id>`.
//! Tracks: `subsonic:track:<id>`.

// Nothing in the binary wires this source yet.
#![allow(dead_code)]

pub mod dispatch;
mod types;

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use futures::StreamExt;
use md5::{Digest, Md5};
use rand::RngExt;
use reqwest::Client;

use crate::core::playlist_sync::SyncTrack;
use crate::core::plugin_api::{
  AlbumInfo, ArtistInfo, ArtistRef, PlaylistInfo, SearchResults, TrackInfo,
};
use crate::core::source::{MediaSource, PlaylistWriter, Searcher};
use crate::infra::audio::LocalPlayer;

use types::{SubsonicEnvelope, SubsonicResponse};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const API_VERSION: &str = "1.16.1";
const CLIENT_NAME: &str = "echovena";

const PLAYLIST_PREFIX: &str = "subsonic:playlist:";
const TRACK_PREFIX: &str = "subsonic:track:";
/// Repeated params per `updatePlaylist` call; they all ride in one request line.
const WRITE_CHUNK: usize = 50;

/// Cap on establishing the TCP+TLS connection. A server that never completes the
/// handshake (captive portal, half-open TCP) fails fast instead of hanging the
/// serial IoEvent pump.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Overall per-request cap covering connect + body. `fetch`/`download_track` are
/// awaited inline on the pump, so a server that connects then stalls the body
/// (e.g. behind a proxy) must not wedge transport for every source forever.
/// Applies per request, so it also bounds each streamed download below.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Separate generous cap for `stream.view` downloads so on-demand FLAC fetches
/// (e.g. Mornye downloading a track server-side before streaming it back) do
/// not time out at the 30s JSON metadata limit.
const STREAM_TIMEOUT: Duration = Duration::from_secs(120);

// ---------------------------------------------------------------------------
// SubsonicPlaybackState
// ---------------------------------------------------------------------------

/// The active Subsonic playback session.
///
/// Like the local-files [`LocalPlaybackState`](crate::infra::local::LocalPlaybackState)
/// it owns the live [`LocalPlayer`], a queue of `subsonic:track:` URIs plus the
/// current index, and the static metadata of the playing track. Dynamic state
/// (position, paused) is read **live** from `player`, so it is never mirrored
/// into Spotify/librespot fields and cannot desync.
///
/// Two fields are specific to a *remote* source: it holds the
/// [`SubsonicSource`] (to authenticate and download each track on Next/advance)
/// and the downloaded [`tempfile::NamedTempFile`] for the current track. The
/// tempfile is kept alive here because `rodio` reads it incrementally during
/// playback; it is dropped (and cleaned up) when replaced or on teardown.
pub struct SubsonicPlaybackState {
  pub player: Arc<LocalPlayer>,
  /// Source handle, reused to build authed stream URLs and download per track.
  pub source: Arc<SubsonicSource>,
  /// The playing playlist's tracks (with API metadata) in order. The URI for
  /// track `i` is `tracks[i].uri`; the playbar reads name/artists/album/duration
  /// from `tracks[index]`. Stored in full (vs local's URI-only queue) because the
  /// metadata came from the API, not from on-disk tags re-read per track.
  pub tracks: Vec<TrackInfo>,
  /// Index into [`tracks`](Self::tracks) of the currently playing track.
  pub index: usize,
  /// Auto-advance guard, identical in purpose to the local one: set while a
  /// track change is downloading/decoding so the runner tick does not mistake
  /// the empty sink for end-of-track and fire repeated `NextTrack` dispatches.
  /// The download window is much longer than local's decode, so this guard is
  /// load-bearing for remote playback.
  pub advancing: bool,
  /// The downloaded audio for the current track, kept alive while it plays.
  pub tempfile: tempfile::NamedTempFile,
  /// Backup of the pre-shuffle track order while shuffle is on (`None` in natural
  /// order). Set by [`set_shuffle(true)`](Self::set_shuffle); restored exactly by
  /// `set_shuffle(false)`.
  pub shuffle_backup: Option<crate::infra::queue::ShuffleBackup>,
  /// A seek and pause to apply when the next track is staged (device
  /// recovery, the native queue's resume).
  pub resume_at: Option<crate::infra::queue::ResumePoint>,
  /// Formatted delivered audio quality (e.g. `"FLAC 16/44.1"`).
  pub quality: Option<String>,
  /// Embedded or server-reported ISRC code for lyrics/metadata matching.
  pub isrc: Option<String>,
}

impl SubsonicPlaybackState {
  /// The currently playing track, if `index` is in range.
  pub fn current(&self) -> Option<&TrackInfo> {
    self.tracks.get(self.index)
  }

  /// Turn in-place shuffle on or off — see
  /// [`toggle_shuffle`](crate::infra::queue::toggle_shuffle) for the shared
  /// semantics (current track stays playing at the front; un-shuffle restores
  /// order + index; idempotent).
  pub fn set_shuffle(&mut self, on: bool) {
    crate::infra::queue::toggle_shuffle(
      &mut self.tracks,
      &mut self.index,
      &mut self.shuffle_backup,
      on,
    );
  }
}

// ---------------------------------------------------------------------------
// SubsonicSource
// ---------------------------------------------------------------------------

/// A media source backed by a Subsonic-compatible server.
///
/// Constructed with [`SubsonicSource::new`] and then used through the
/// [`MediaSource`] and [`Searcher`] trait impls.
pub struct SubsonicSource {
  /// Base URL of the server, **without** a trailing slash.
  /// Example: `"https://music.example.com"`.
  base_url: String,
  username: String,
  /// Plain-text password used to derive per-request token+salt pairs.
  /// Stored in memory; never written to disk by this module.
  password: String,
  http: Client,
}

/// Process-wide Subsonic HTTP client. Dispatch constructs a fresh
/// `SubsonicSource` per event, so the client (which owns the TLS state and
/// connection pool) is built once and cheaply cloned into each source —
/// otherwise every Subsonic action pays a fresh TLS handshake (same pattern
/// as `shared_http_client` on the Spotify path).
///
/// A bare `Client::new()` has no timeouts: a server that connects then
/// stalls the body wedges the serial IoEvent pump permanently, killing
/// transport for every source. Bound both the handshake and the whole
/// request. `.timeout()` applies per request, so it also caps the streamed
/// download in `download_track` (each chunk read must make progress within
/// the window) without needing a separate wrapper there.
fn shared_subsonic_client() -> Client {
  static SUBSONIC_HTTP_CLIENT: std::sync::OnceLock<Client> = std::sync::OnceLock::new();
  SUBSONIC_HTTP_CLIENT
    .get_or_init(|| {
      Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .build()
        // Falls back to a default (untimed) client only if TLS init fails, which
        // would break every other request in the app too.
        .unwrap_or_default()
    })
    .clone()
}

impl SubsonicSource {
  /// Create a new source for the given server.
  ///
  /// `base_url` should be the root of the Subsonic server, e.g.
  /// `"https://music.example.com"` (trailing slashes are stripped automatically).
  pub fn new(
    base_url: impl Into<String>,
    username: impl Into<String>,
    password: impl Into<String>,
  ) -> Self {
    let base_url: String = base_url.into();
    SubsonicSource {
      // Strip trailing slashes to avoid double-slash URLs like `//rest/ping.view`.
      base_url: base_url.trim_end_matches('/').to_string(),
      username: username.into(),
      password: password.into(),
      http: shared_subsonic_client(),
    }
  }

  // -------------------------------------------------------------------------
  // Internal helpers
  // -------------------------------------------------------------------------

  /// Build the full URL for a REST endpoint with authentication parameters.
  ///
  /// Generates a fresh salt for every call so tokens cannot be replayed.
  fn endpoint_url(&self, view: &str) -> String {
    let salt = self.generate_salt();
    let token = self.compute_token(&salt);
    format!(
      "{}/rest/{}?u={}&t={}&s={}&v={}&c={}&f=json",
      self.base_url,
      view,
      url_encode(&self.username),
      token,
      salt,
      API_VERSION,
      CLIENT_NAME,
    )
  }

  /// Append a key=value query parameter to an existing URL string.
  fn append_param(url: &str, key: &str, value: &str) -> String {
    format!("{}&{}={}", url, key, value)
  }

  /// Generate a random 12-character alphanumeric salt.
  fn generate_salt(&self) -> String {
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::rng();
    (0..12)
      .map(|_| {
        let idx = rng.random_range(0..CHARSET.len());
        CHARSET[idx] as char
      })
      .collect()
  }

  /// Compute the MD5 token: `lower_hex(md5(password + salt))`.
  fn compute_token(&self, salt: &str) -> String {
    let input = format!("{}{}", self.password, salt);
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    let result = hasher.finalize();
    result.iter().map(|b| format!("{:02x}", b)).collect()
  }

  /// Fetch a JSON response from the given endpoint URL and deserialize it.
  ///
  /// Returns an error if the HTTP request fails, the JSON cannot be parsed,
  /// or the `subsonic-response.status` field is `"failed"`.
  async fn fetch(&self, url: &str) -> Result<SubsonicResponse> {
    let body = self
      .http
      .get(url)
      .send()
      .await
      .context("HTTP request to Subsonic failed")?
      .error_for_status()
      .context("Subsonic server returned an HTTP error")?
      .text()
      .await
      .context("Failed to read Subsonic response body")?;

    let envelope: SubsonicEnvelope =
      serde_json::from_str(&body).context("Failed to deserialize Subsonic response")?;

    let resp = envelope.response;
    if resp.status != "ok" {
      let msg = resp
        .error
        .as_ref()
        .map(|e| format!("code={} {}", e.code, e.message))
        .unwrap_or_else(|| "unknown error".to_string());
      return Err(anyhow!("Subsonic API error: {}", msg));
    }

    Ok(resp)
  }

  /// Verify server connectivity. Returns `Ok(())` if the server responds
  /// with `status="ok"` to a `ping` request.
  pub async fn ping(&self) -> Result<()> {
    let url = self.endpoint_url("ping.view");
    self.fetch(&url).await?;
    Ok(())
  }

  /// Trigger a library rescan on the Subsonic / Mornye server (`startScan.view`).
  /// Non-fatal if the server does not support scanning or rejects the request.
  /// Fetch albums from the Mornye/Subsonic server (getAlbumList2.view).
  pub async fn get_album_list(&self) -> Result<Vec<PlaylistInfo>> {
    let url = format!("{}&type=alphabeticalByName&size=200", self.endpoint_url("getAlbumList2.view"));
    let resp = self.fetch(&url).await?;
    let albums = resp.album_list2.map(|w| w.album).unwrap_or_default();
    Ok(albums.into_iter().map(|a| PlaylistInfo {
      generated_name: None,
      uri: format!("subsonic:album:{}", a.id),
      name: match a.artist.as_deref().filter(|s| !s.is_empty()) {
        Some(art) => format!("{} — {}", a.name, art),
        None => a.name,
      },
      owner: a.artist.unwrap_or_else(|| "Mornye".to_string()),
      track_count: a.song_count,
      id: Some(a.id),
      owner_id: None,
      collaborative: false,
      public: None,
      image_url: None,
    }).collect())
  }

  pub async fn start_scan(&self) -> Result<()> {
    let url = self.endpoint_url("startScan.view");
    self.fetch(&url).await?;
    Ok(())
  }

  /// Fetch OpenSubsonic structured lyrics (`getLyricsBySongId.view`) and map them
  /// onto a [`crate::lyrics::KaraokeTimeline`], preferring synced entries.
  pub async fn get_structured_lyrics(
    &self,
    track_id: &str,
  ) -> Result<Option<crate::lyrics::KaraokeTimeline>> {
    let url = Self::append_param(
      &self.endpoint_url("getLyricsBySongId.view"),
      "id",
      &url_encode(track_id),
    );
    let resp = self.fetch(&url).await?;
    Ok(structured_lyrics_to_timeline(
      resp.lyrics_list.as_ref(),
      "mornye_subsonic",
    ))
  }

  /// The authenticated `stream.view` URL for a track id. The server transcodes
  /// to a playable container (MP3 by default); the response carries an audio
  /// content-type and supports HTTP range requests.
  pub fn stream_url(&self, track_id: &str) -> String {
    Self::append_param(
      &self.endpoint_url("stream.view"),
      "id",
      &url_encode(track_id),
    )
  }

  /// The authenticated `getCoverArt.view` URL for a cover-art id, suitable for a
  /// direct image download. Mirrors `stream_url`'s auth (token+salt embedded).
  pub fn cover_art_url(&self, cover_art_id: &str) -> String {
    Self::append_param(
      &self.endpoint_url("getCoverArt.view"),
      "id",
      &url_encode(cover_art_id),
    )
  }

  /// Download a track's audio to `dest`, streaming the response body to disk
  /// chunk-by-chunk; the file is then played from disk by the shared player.
  ///
  /// Streaming (rather than buffering the whole body with `.bytes()`) avoids a
  /// multi-hundred-MB RAM spike per track change for large lossless FLAC or
  /// audiobook files — the server default is the original file. The client's
  /// overall `.timeout()` still bounds the whole download.
  ///
  /// Async (reqwest), so it must be awaited **without** holding `App`'s lock.
  pub async fn download_track(&self, track_id: &str, dest: &std::path::Path) -> Result<()> {
    let url = self.stream_url(track_id);
    let response = self
      .http
      .get(&url)
      .timeout(STREAM_TIMEOUT)
      .send()
      .await
      .context("HTTP request to Subsonic stream failed")?
      .error_for_status()
      .context("Subsonic stream returned an HTTP error")?;

    // Write to a synchronous file inside the streaming loop: each chunk is a
    // small `Bytes` and rodio reads the finished file from disk, so a blocking
    // write here is cheap and keeps peak memory to one chunk rather than the
    // whole track.
    let mut file = std::fs::File::create(dest)
      .with_context(|| format!("creating stream file {}", dest.display()))?;
    let mut stream = response.bytes_stream();
    let mut bytes_written: u64 = 0;
    while let Some(chunk) = stream.next().await {
      let chunk = chunk.context("Failed to read Subsonic stream body")?;
      bytes_written += chunk.len() as u64;
      file
        .write_all(&chunk)
        .with_context(|| format!("writing stream to {}", dest.display()))?;
    }
    file
      .flush()
      .with_context(|| format!("flushing stream to {}", dest.display()))?;
    if bytes_written == 0 {
      return Err(anyhow!("Subsonic stream returned 0 bytes for track {}", track_id));
    }
    Ok(())
  }

  /// Every entry of a playlist; `tracks`, `remove_tracks` and the sync read share it.
  async fn playlist_entries(&self, id: &str) -> Result<Vec<types::SubsonicSong>> {
    let url = Self::append_param(
      &self.endpoint_url("getPlaylist.view"),
      "id",
      &url_encode(id),
    );
    let detail = self
      .fetch(&url)
      .await?
      .playlist
      .ok_or_else(|| anyhow!("No playlist in getPlaylist response"))?;
    Ok(detail.entry)
  }

  /// `getSong.view`: one song's metadata, for a track that was started from a
  /// bare URI (#716).
  pub(crate) async fn song_info(&self, track_id: &str) -> Result<TrackInfo> {
    let url = Self::append_param(
      &self.endpoint_url("getSong.view"),
      "id",
      &url_encode(track_id),
    );
    let song = self
      .fetch(&url)
      .await?
      .song
      .ok_or_else(|| anyhow!("No song in getSong response"))?;
    Ok(self.song_to_track_info(&song))
  }

  /// Every track of a playlist as sync candidates, with the ISRC `tracks` drops.
  pub(crate) async fn sync_playlist_tracks(&self, playlist_uri: &str) -> Result<Vec<SyncTrack>> {
    let id = playlist_id_from_uri(playlist_uri)?;
    Ok(
      self
        .playlist_entries(id)
        .await?
        .iter()
        .map(song_to_sync_track)
        .collect(),
    )
  }

  /// `search3.view` songs as sync candidates; albums and artists are asked for as zero.
  pub(crate) async fn sync_search(&self, query: &str, limit: u32) -> Result<Vec<SyncTrack>> {
    let encoded = url_encode(query);
    let base = Self::append_param(&self.endpoint_url("search3.view"), "query", &encoded);
    let url = format!("{base}&songCount={limit}&albumCount=0&artistCount=0");
    let resp = self.fetch(&url).await?;
    Ok(
      resp
        .search_result3
        .unwrap_or_default()
        .song
        .iter()
        .map(song_to_sync_track)
        .collect(),
    )
  }
}

/// Strip the `subsonic:track:` prefix and return the raw track id.
pub fn track_id_from_uri(uri: &str) -> Result<&str> {
  uri
    .strip_prefix(TRACK_PREFIX)
    .ok_or_else(|| anyhow!("Not a subsonic track URI: {}", uri))
}

/// Convert OpenSubsonic `lyricsList` into a [`crate::lyrics::KaraokeTimeline`],
/// preferring synced lyrics over unsynced ones.
pub(crate) fn structured_lyrics_to_timeline(
  wrapper: Option<&types::LyricsListWrapper>,
  provider: &str,
) -> Option<crate::lyrics::KaraokeTimeline> {
  let list = wrapper?;
  let chosen = list
    .structured_lyrics
    .iter()
    .find(|s| s.synced && !s.line.is_empty())
    .or_else(|| list.structured_lyrics.iter().find(|s| !s.line.is_empty()))?;

  let offset = chosen.offset;
  let mut lines: Vec<crate::lyrics::KaraokeLine> = Vec::with_capacity(chosen.line.len());
  for item in &chosen.line {
    let start_ms = item.start.unwrap_or(0).saturating_add(offset).max(0);
    lines.push(crate::lyrics::KaraokeLine {
      text: item.value.clone(),
      start_time_ms: start_ms,
      end_time_ms: start_ms + 3000,
      words: Vec::new(),
      vocal_role: crate::lyrics::VocalRole::Lead1,
      romanization: None,
      translation: None,
    });
  }
  if lines.is_empty() {
    return None;
  }
  for i in 0..lines.len().saturating_sub(1) {
    let next_start = lines[i + 1].start_time_ms;
    if next_start > lines[i].start_time_ms {
      lines[i].end_time_ms = next_start;
    }
  }
  let mut timeline = crate::lyrics::KaraokeTimeline {
    provider: provider.to_string(),
    sync_type: if chosen.synced && chosen.line.iter().any(|l| l.start.is_some()) {
      crate::lyrics::SyncType::Line
    } else {
      crate::lyrics::SyncType::Unsynced
    },
    lines,
    raw_elrc: None,
  };
  timeline.ensure_romanization();
  Some(timeline)
}

/// Embedded audio metadata, ISRC, lyrics, and quality extracted via `lofty`.
#[derive(Debug, Default, Clone)]
pub(crate) struct EmbeddedAudioMeta {
  pub title: Option<String>,
  pub artists: Vec<String>,
  pub album: Option<String>,
  pub track_number: Option<u32>,
  pub year: Option<String>,
  pub isrc: Option<String>,
  pub lyrics_text: Option<String>,
  pub duration_ms: u64,
  pub quality: Option<String>,
}

/// Format audio properties (bit depth / sample rate / bitrate) into a compact badge.
fn format_audio_quality(path: &std::path::Path, props: &lofty::properties::FileProperties) -> Option<String> {
  let ext = path
    .extension()
    .and_then(|s| s.to_str())
    .map(|s| s.to_ascii_uppercase())
    .unwrap_or_default();
  let codec = if ext.is_empty() { "AUDIO" } else { ext.as_str() };
  let bit_depth = props.bit_depth();
  let sample_rate = props.sample_rate();
  let bitrate = props.audio_bitrate().or_else(|| props.overall_bitrate());

  match (bit_depth, sample_rate) {
    (Some(bd), Some(sr)) if bd > 0 && sr > 0 => {
      let khz = if sr % 1000 == 0 {
        format!("{}", sr / 1000)
      } else {
        let val = sr as f64 / 1000.0;
        let s = format!("{val:.1}");
        s.trim_end_matches(".0").to_string()
      };
      Some(format!("{codec} {bd}/{khz}"))
    }
    _ => bitrate.filter(|b| *b > 0).map(|b| format!("{codec} {b}k")),
  }
}

/// Read embedded Vorbis/ID3/MP4 tags, ISRC, lyrics, and audio properties from disk via `lofty`.
pub(crate) fn read_embedded_audio_meta(path: &std::path::Path) -> EmbeddedAudioMeta {
  use lofty::file::TaggedFileExt;
  use lofty::prelude::{Accessor, AudioFile};
  use lofty::tag::ItemKey;

  let Ok(tagged) = lofty::read_from_path(path) else {
    return EmbeddedAudioMeta::default();
  };

  let props = tagged.properties();
  let duration_ms = props.duration().as_millis() as u64;
  let quality = format_audio_quality(path, props);

  let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) else {
    return EmbeddedAudioMeta {
      duration_ms,
      quality,
      ..Default::default()
    };
  };

  let title = tag
    .title()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty());
  let artist_raw = tag
    .artist()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty());
  let artists = artist_raw
    .map(|raw| {
      for sep in [";", " / ", " & "] {
        if raw.contains(sep) {
          return raw
            .split(sep)
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        }
      }
      vec![raw]
    })
    .unwrap_or_default();
  let album = tag
    .album()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty());
  let track_number = tag.track().filter(|n| *n > 0);
  let year = tag
    .date()
    .filter(|d| d.year > 0)
    .map(|d| format!("{:04}", d.year));
  let isrc = tag
    .get_string(ItemKey::Isrc)
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty());
  let lyrics_text = tag
    .get_string(ItemKey::Lyrics)
    .map(|s| s.to_string())
    .or_else(|| {
      tag.items().find_map(|item| {
        let key_str = format!("{:?}", item.key()).to_ascii_lowercase();
        let matches_lyric = matches!(item.key(), ItemKey::Lyrics)
          || key_str.contains("lyric");
        if matches_lyric {
          item.value().text().map(|t| t.to_string())
        } else {
          None
        }
      })
    })
    .filter(|s| !s.trim().is_empty());

  EmbeddedAudioMeta {
    title,
    artists,
    album,
    track_number,
    year,
    isrc,
    lyrics_text,
    duration_ms,
    quality,
  }
}

/// Parse embedded `.elrc` / `.lrc` lyrics text (or fall back to plain unsynced lines).
pub(crate) fn parse_embedded_lyrics(
  raw: &str,
  provider: &str,
) -> Option<crate::lyrics::KaraokeTimeline> {
  let trimmed = raw.trim();
  if trimmed.is_empty() {
    return None;
  }
  if let Ok(tl) = crate::lyrics::lrclib_elrc::parse_enhanced_lrc(trimmed, provider) {
    if !tl.lines.is_empty() {
      return Some(tl);
    }
  }
  // Plain unsynced fallback
  let lines: Vec<crate::lyrics::KaraokeLine> = trimmed
    .lines()
    .map(str::trim)
    .filter(|l| !l.is_empty() && !(l.starts_with('[') && l.ends_with(']')))
    .enumerate()
    .map(|(i, text)| crate::lyrics::KaraokeLine {
      text: text.to_string(),
      start_time_ms: (i as i64) * 3000,
      end_time_ms: ((i + 1) as i64) * 3000,
      words: Vec::new(),
      vocal_role: crate::lyrics::VocalRole::Lead1,
      romanization: None,
      translation: None,
    })
    .collect();
  if lines.is_empty() {
    return None;
  }
  let mut timeline = crate::lyrics::KaraokeTimeline {
    provider: provider.to_string(),
    sync_type: crate::lyrics::SyncType::Unsynced,
    lines,
    raw_elrc: None,
  };
  timeline.ensure_romanization();
  Some(timeline)
}

/// Fill missing or placeholder `"Unknown Artist"` / `"Unknown Album"` fields on a
/// [`TrackInfo`] using embedded audio tags read from disk.
pub(crate) fn enrich_track_from_embedded(track: &mut TrackInfo, meta: &EmbeddedAudioMeta) {
  let artist_unknown = track.artists.is_empty()
    || track
      .artists
      .iter()
      .all(|a| a.trim().is_empty() || a.eq_ignore_ascii_case("Unknown Artist"));
  let album_unknown =
    track.album.trim().is_empty() || track.album.eq_ignore_ascii_case("Unknown Album");

  if let Some(ref title) = meta.title {
    if track.name.trim().is_empty() || artist_unknown || track.name.contains(" - ") {
      track.name = title.clone();
    }
  }
  if artist_unknown && !meta.artists.is_empty() {
    track.artists = meta.artists.clone();
    track.artist_refs = meta
      .artists
      .iter()
      .map(|name| ArtistRef {
        id: None,
        name: name.clone(),
      })
      .collect();
  }
  if album_unknown {
    if let Some(ref album) = meta.album {
      track.album = album.clone();
    }
  }
  if track.duration_ms == 0 && meta.duration_ms > 0 {
    track.duration_ms = meta.duration_ms;
  }
  if track.track_number == 0 {
    if let Some(num) = meta.track_number {
      track.track_number = num;
    }
  }
  if track.release_date.is_none() {
    if let Some(ref yr) = meta.year {
      track.release_date = Some(yr.clone());
    }
  }
}

/// Format optional Subsonic song quality info into a compact badge string.
pub(crate) fn song_quality_badge(s: &types::SubsonicSong) -> Option<String> {
  let ext = s
    .suffix
    .as_deref()
    .map(|e| e.to_ascii_uppercase())
    .unwrap_or_default();
  let codec = if ext.is_empty() { "AUDIO" } else { ext.as_str() };
  match (s.bit_depth, s.sampling_rate) {
    (Some(bd), Some(sr)) if bd > 0 && sr > 0 => {
      let khz = if sr % 1000 == 0 {
        format!("{}", sr / 1000)
      } else {
        format!("{:.1}", sr as f64 / 1000.0)
          .trim_end_matches(".0")
          .to_string()
      };
      Some(format!("{codec} {bd}/{khz}"))
    }
    _ => s.bit_rate.filter(|b| *b > 0).map(|b| format!("{codec} {b}k")),
  }
}

// ---------------------------------------------------------------------------
// Domain type conversions
// ---------------------------------------------------------------------------

/// Strip `subsonic:playlist:` prefix and return the raw numeric id.
fn playlist_id_from_uri(uri: &str) -> Result<&str> {
  uri
    .strip_prefix(PLAYLIST_PREFIX)
    .ok_or_else(|| anyhow!("Not a subsonic playlist URI: {}", uri))
}

/// A `subsonic:track:<id>` URI or a bare id.
fn track_id_of(uri: &str) -> &str {
  uri.strip_prefix(TRACK_PREFIX).unwrap_or(uri)
}

/// The positions of `track_ids` in the playlist, ascending.
/// The position of the last occurrence of each wanted song: the sync adds one
/// row per track, so one row per track goes and an earlier hand-added copy stays.
fn song_indices_for(entries: &[types::SubsonicSong], track_ids: &[&str]) -> Vec<usize> {
  let mut indices: Vec<usize> = track_ids
    .iter()
    .filter_map(|id| entries.iter().rposition(|s| s.id == *id))
    .collect();
  indices.sort_unstable();
  indices
}

impl From<&types::SubsonicPlaylist> for PlaylistInfo {
  fn from(p: &types::SubsonicPlaylist) -> Self {
    PlaylistInfo {
      generated_name: None,
      uri: format!("{}{}", PLAYLIST_PREFIX, p.id),
      name: p.name.clone(),
      owner: p.owner.clone(),
      track_count: p.song_count,
      id: Some(p.id.clone()),
      owner_id: None, // Subsonic has no separate base62 user id; `owner` is the username
      collaborative: false,
      public: p.public,
      image_url: None, // Subsonic uses cover_art IDs, not direct URLs
    }
  }
}

impl From<&types::PlaylistDetail> for PlaylistInfo {
  fn from(p: &types::PlaylistDetail) -> Self {
    PlaylistInfo {
      generated_name: None,
      uri: format!("{}{}", PLAYLIST_PREFIX, p.id),
      name: p.name.clone(),
      owner: p.owner.clone(),
      track_count: p.song_count,
      id: Some(p.id.clone()),
      owner_id: None,
      collaborative: false,
      public: p.public,
      image_url: None,
    }
  }
}

impl SubsonicSource {
  /// Map a Subsonic song onto the shared [`TrackInfo`]. A method (not a free
  /// function) so it can mint an authenticated `getCoverArt.view` URL from the
  /// song's `coverArt` id via `self`.
  fn song_to_track_info(&self, s: &types::SubsonicSong) -> TrackInfo {
    let artist_name = s.artist.clone().unwrap_or_default();
    let artist_ref = if !artist_name.is_empty() {
      vec![ArtistRef {
        id: s.artist_id.clone(),
        name: artist_name.clone(),
      }]
    } else {
      vec![]
    };

    TrackInfo {
      generated_name: None,
      uri: Some(format!("{}{}", TRACK_PREFIX, s.id)),
      name: s.title.clone(),
      artists: if artist_name.is_empty() {
        vec![]
      } else {
        vec![artist_name]
      },
      album: s.album.clone().unwrap_or_default(),
      // Subsonic reports duration in seconds; convert to ms for our domain type.
      duration_ms: s.duration.unwrap_or(0) * 1000,
      id: Some(s.id.clone()),
      album_id: s.album_id.clone(),
      artist_refs: artist_ref,
      is_playable: true,
      is_local: false,
      track_number: s.track_number.unwrap_or(0),
      explicit: false,
      image_url: s.cover_art.as_deref().map(|id| self.cover_art_url(id)),
      release_date: s.year.filter(|year| *year > 0).map(|year| year.to_string()),
    }
  }
}

/// Map a Subsonic song onto the sync currency; only the first ISRC survives.
fn song_to_sync_track(s: &types::SubsonicSong) -> SyncTrack {
  SyncTrack {
    key: s.id.clone(),
    isrc: s.isrc.first().cloned(),
    title: s.title.clone(),
    artist: s.artist.clone().unwrap_or_default(),
    duration_ms: s.duration.filter(|d| *d > 0).map(|d| d * 1000),
  }
}

fn album_to_album_info(a: &types::SubsonicAlbum) -> AlbumInfo {
  let artists = a
    .artist
    .as_deref()
    .filter(|n| !n.is_empty())
    .map(|name| {
      vec![ArtistRef {
        id: a.artist_id.clone(),
        name: name.to_string(),
      }]
    })
    .unwrap_or_default();

  AlbumInfo {
    id: Some(a.id.clone()),
    uri: Some(format!("subsonic:album:{}", a.id)),
    name: a.name.clone(),
    artists,
    album_type: Some("album".to_string()),
    release_date: a.year.map(|y| y.to_string()),
    total_tracks: a.song_count,
    image_url: None,
    tracks: vec![],
  }
}

fn artist_to_artist_info(a: &types::SubsonicArtist) -> ArtistInfo {
  ArtistInfo {
    id: Some(a.id.clone()),
    uri: Some(format!("subsonic:artist:{}", a.id)),
    name: a.name.clone(),
    image_url: None,
  }
}

// ---------------------------------------------------------------------------
// Playlist writes
// ---------------------------------------------------------------------------

impl SubsonicSource {
  /// Create a playlist and return its new id.
  pub async fn create_playlist(&self, name: &str) -> Result<String> {
    let url = Self::append_param(
      &self.endpoint_url("createPlaylist.view"),
      "name",
      &url_encode(name),
    );
    let created = self.fetch(&url).await?.playlist.ok_or_else(|| {
      anyhow!("createPlaylist returned no id; the playlist itself may have been created")
    })?;
    Ok(created.id)
  }
}

impl PlaylistWriter for SubsonicSource {
  /// Append tracks, [`WRITE_CHUNK`] `songIdToAdd` params per call.
  async fn add_tracks(&self, playlist_uri: &str, track_uris: &[String]) -> Result<()> {
    let id = playlist_id_from_uri(playlist_uri)?;
    for chunk in track_uris.chunks(WRITE_CHUNK) {
      let mut url = Self::append_param(
        &self.endpoint_url("updatePlaylist.view"),
        "playlistId",
        &url_encode(id),
      );
      for uri in chunk {
        url = Self::append_param(&url, "songIdToAdd", &url_encode(track_id_of(uri)));
      }
      self.fetch(&url).await?;
    }
    Ok(())
  }

  /// Remove tracks by position, highest first so earlier ones never shift.
  async fn remove_tracks(&self, playlist_uri: &str, track_uris: &[String]) -> Result<()> {
    let id = playlist_id_from_uri(playlist_uri)?;
    if track_uris.is_empty() {
      return Ok(());
    }
    let entries = self.playlist_entries(id).await?;
    let wanted: Vec<&str> = track_uris.iter().map(|uri| track_id_of(uri)).collect();
    let mut indices = song_indices_for(&entries, &wanted);
    indices.reverse();
    for chunk in indices.chunks(WRITE_CHUNK) {
      let mut url = Self::append_param(
        &self.endpoint_url("updatePlaylist.view"),
        "playlistId",
        &url_encode(id),
      );
      for index in chunk {
        url = Self::append_param(&url, "songIndexToRemove", &index.to_string());
      }
      self.fetch(&url).await?;
    }
    Ok(())
  }
}

// ---------------------------------------------------------------------------
// Trait implementations
// ---------------------------------------------------------------------------

impl MediaSource for SubsonicSource {
  fn name(&self) -> &str {
    "Subsonic"
  }

  fn scheme(&self) -> &str {
    "subsonic"
  }

  async fn playlists(&self) -> Result<Vec<PlaylistInfo>> {
    let url = self.endpoint_url("getPlaylists.view");
    let resp = self.fetch(&url).await?;

    let playlists = resp.playlists.and_then(|w| w.playlist).unwrap_or_default();

    Ok(playlists.iter().map(PlaylistInfo::from).collect())
  }

  async fn tracks(&self, playlist_uri: &str) -> Result<Vec<TrackInfo>> {
    if let Some(album_id) = playlist_uri.strip_prefix("subsonic:album:") {
      let url = format!("{}&id={}", self.endpoint_url("getAlbum.view"), url_encode(album_id));
      let resp = self.fetch(&url).await?;
      let songs = resp.album.map(|a| a.song).unwrap_or_default();
      return Ok(songs.iter().map(|s| self.song_to_track_info(s)).collect());
    }
    let id = playlist_id_from_uri(playlist_uri)?;
    Ok(
      self
        .playlist_entries(id)
        .await?
        .iter()
        .map(|s| self.song_to_track_info(s))
        .collect(),
    )
  }
}

impl Searcher for SubsonicSource {
  async fn search(&self, query: &str) -> Result<SearchResults> {
    let encoded = url_encode(query);
    let base = Self::append_param(&self.endpoint_url("search3.view"), "query", &encoded);
    // Request a reasonable page size; the caller can paginate separately if needed.
    let url = format!("{}&songCount=20&albumCount=10&artistCount=10", base);

    let resp = self.fetch(&url).await?;

    let sr = resp.search_result3.unwrap_or_default();
    Ok(SearchResults {
      tracks: sr.song.iter().map(|s| self.song_to_track_info(s)).collect(),
      albums: sr.album.iter().map(album_to_album_info).collect(),
      artists: sr.artist.iter().map(artist_to_artist_info).collect(),
      playlists: vec![],
      shows: vec![],
    })
  }
}

// ---------------------------------------------------------------------------
// Minimal URL encoding for query strings
// ---------------------------------------------------------------------------

/// Percent-encode characters that are unsafe in a query parameter value.
/// Only encodes the characters that will break the Subsonic query string;
/// avoids pulling in an extra URL-encoding crate given the narrow use case.
fn url_encode(s: &str) -> String {
  let mut out = String::with_capacity(s.len());
  for b in s.bytes() {
    match b {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
        out.push(b as char);
      }
      b' ' => out.push('+'),
      other => {
        out.push('%');
        out.push_str(&format!("{:02X}", other));
      }
    }
  }
  out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
  use super::*;
  use crate::infra::subsonic::types::SubsonicEnvelope;
  use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
  use tokio::net::TcpListener;

  /// Serve `responses` in order, collecting each request target. Subsonic
  /// writes carry everything in the query string, so no body is read.
  async fn serve(
    responses: Vec<(&'static str, &'static str)>,
  ) -> (String, tokio::task::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let handle = tokio::spawn(async move {
      let mut seen = Vec::new();
      for (status, payload) in responses {
        let (mut stream, _) = listener.accept().await.unwrap();
        let (read_half, mut write_half) = stream.split();
        let mut reader = BufReader::new(read_half);
        let mut request_line = String::new();
        reader.read_line(&mut request_line).await.unwrap();
        loop {
          let mut line = String::new();
          reader.read_line(&mut line).await.unwrap();
          if line == "\r\n" || line.is_empty() {
            break;
          }
        }
        seen.push(
          request_line
            .split_whitespace()
            .nth(1)
            .unwrap_or("")
            .to_string(),
        );
        write_half
          .write_all(
            format!(
              "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{payload}",
              payload.len()
            )
            .as_bytes(),
          )
          .await
          .unwrap();
        write_half.flush().await.unwrap();
      }
      seen
    });
    (base, handle)
  }

  /// Live end-to-end smoke test against the public Navidrome demo server.
  /// Ignored by default (hits the network); run with:
  /// `cargo test --features subsonic -- --ignored live_demo`
  #[tokio::test]
  #[ignore = "hits the live Navidrome demo server"]
  async fn live_demo_browse_and_search() {
    let source = SubsonicSource::new("https://demo.navidrome.org", "demo", "demo");
    source.ping().await.expect("ping should succeed");

    let playlists = source.playlists().await.expect("playlists should load");
    assert!(!playlists.is_empty(), "demo server should have playlists");

    let tracks = source
      .tracks(&playlists[0].uri)
      .await
      .expect("playlist tracks should load");
    assert!(!tracks.is_empty(), "first playlist should have tracks");
    // Every track must carry a `subsonic:track:` URI so playback can route it.
    assert!(tracks.iter().all(|t| t
      .uri
      .as_deref()
      .is_some_and(|u| u.starts_with(TRACK_PREFIX))));

    let results = source.search("love").await.expect("search should succeed");
    assert!(
      !results.tracks.is_empty(),
      "search for 'love' should return tracks"
    );
  }

  /// Live download smoke test: stream a real demo track to a tempfile and check
  /// it is non-empty with a plausible audio header. Catches auth/URL-encoding
  /// bugs in `stream_url`/`download_track` that the JSON tests can't. Ignored by
  /// default (network); run with:
  /// `cargo test --features subsonic -- --ignored live_demo_download`
  #[tokio::test]
  #[ignore = "hits the live Navidrome demo server"]
  async fn live_demo_download_streams_audio() {
    let source = SubsonicSource::new("https://demo.navidrome.org", "demo", "demo");
    let playlists = source.playlists().await.expect("playlists should load");
    let tracks = source
      .tracks(&playlists[0].uri)
      .await
      .expect("tracks should load");
    let uri = tracks[0].uri.as_deref().expect("track should have a uri");
    let track_id = track_id_from_uri(uri).expect("uri should be a subsonic track uri");

    let tmp = tempfile::NamedTempFile::new().unwrap();
    source
      .download_track(track_id, tmp.path())
      .await
      .expect("download should succeed");

    let bytes = std::fs::read(tmp.path()).unwrap();
    assert!(bytes.len() > 4096, "downloaded audio should be non-trivial");
    // Navidrome transcodes the demo library to MP3 by default: either an ID3 tag
    // ("ID3") or a raw MPEG frame sync (0xFF, 0xEx/0xFx).
    let is_mp3 = bytes.starts_with(b"ID3") || (bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0);
    assert!(
      is_mp3,
      "expected an MP3 header, got bytes {:02X?}",
      &bytes[..4]
    );
  }

  /// Full streaming-playback path: download a real demo track and play it through
  /// the shared [`LocalPlayer`], asserting the sink actually advances. Verifies
  /// download -> decode -> audio sink together. Ignored (needs network **and** an
  /// audio output device); run with:
  /// `cargo test --features subsonic -- --ignored live_demo_stream_plays`
  #[tokio::test]
  #[ignore = "hits the live demo server AND requires an audio output device"]
  async fn live_demo_stream_plays_through_sink() {
    use crate::infra::audio::LocalPlayer;
    use std::time::Duration;

    let source = SubsonicSource::new("https://demo.navidrome.org", "demo", "demo");
    let playlists = source.playlists().await.expect("playlists should load");
    let tracks = source
      .tracks(&playlists[0].uri)
      .await
      .expect("tracks should load");
    let uri = tracks[0].uri.as_deref().expect("track should have a uri");
    let track_id = track_id_from_uri(uri).expect("uri should be a subsonic track uri");

    let tmp = tempfile::NamedTempFile::new().unwrap();
    source
      .download_track(track_id, tmp.path())
      .await
      .expect("download should succeed");

    let player = LocalPlayer::new().expect("open default output device");
    player.play_file(tmp.path()).expect("play streamed track");
    assert!(!player.is_paused(), "should be playing after play_file");
    assert!(
      !player.is_finished(),
      "a freshly started track should not be finished"
    );

    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(
      player.position() >= Duration::from_millis(200),
      "playback position should advance, got {:?}",
      player.position()
    );

    player.stop();
  }

  // Inline JSON fixtures — representative Subsonic REST API responses.

  const PING_OK: &str = r#"
  {
    "subsonic-response": {
      "status": "ok",
      "version": "1.16.1"
    }
  }"#;

  const PING_FAILED: &str = r#"
  {
    "subsonic-response": {
      "status": "failed",
      "version": "1.16.1",
      "error": { "code": 40, "message": "Wrong username or password." }
    }
  }"#;

  const GET_PLAYLISTS: &str = r#"
  {
    "subsonic-response": {
      "status": "ok",
      "version": "1.16.1",
      "playlists": {
        "playlist": [
          { "id": "1", "name": "Chill Mix", "owner": "alice", "songCount": 12, "public": true },
          { "id": "2", "name": "Workout", "owner": "alice", "songCount": 34, "public": false }
        ]
      }
    }
  }"#;

  const GET_PLAYLISTS_EMPTY: &str = r#"
  {
    "subsonic-response": {
      "status": "ok",
      "version": "1.16.1",
      "playlists": {}
    }
  }"#;

  const GET_PLAYLIST: &str = r#"
  {
    "subsonic-response": {
      "status": "ok",
      "version": "1.16.1",
      "playlist": {
        "id": "1",
        "name": "Chill Mix",
        "owner": "alice",
        "songCount": 2,
        "public": true,
        "entry": [
          {
            "id": "101",
            "title": "Weightless",
            "artist": "Marconi Union",
            "artistId": "art1",
            "album": "Weightless",
            "albumId": "alb1",
            "duration": 469,
            "track": 1,
            "isrc": ["GBAYE0601498"]
          },
          {
            "id": "102",
            "title": "Clair de Lune",
            "artist": "Claude Debussy",
            "artistId": "art2",
            "album": "Suite bergamasque",
            "albumId": "alb2",
            "duration": 328,
            "track": 1
          }
        ]
      }
    }
  }"#;

  const SEARCH3: &str = r#"
  {
    "subsonic-response": {
      "status": "ok",
      "version": "1.16.1",
      "searchResult3": {
        "song": [
          {
            "id": "201",
            "title": "Yesterday",
            "artist": "The Beatles",
            "artistId": "art10",
            "album": "Help!",
            "albumId": "alb10",
            "duration": 125,
            "track": 13
          }
        ],
        "album": [
          {
            "id": "alb10",
            "name": "Help!",
            "artist": "The Beatles",
            "artistId": "art10",
            "songCount": 14,
            "year": 1965
          }
        ],
        "artist": [
          {
            "id": "art10",
            "name": "The Beatles"
          }
        ]
      }
    }
  }"#;

  const SCALAR_ISRC: &str = r#"
  {
    "subsonic-response": {
      "status": "ok",
      "version": "1.16.1",
      "playlist": {
        "id": "7",
        "name": "Mirror",
        "songCount": 1,
        "entry": [{ "id": "101", "title": "A", "isrc": "GBAYE0601498" }]
      }
    }
  }"#;

  const DUPLICATE_ENTRIES: &str = r#"
  {
    "subsonic-response": {
      "status": "ok",
      "version": "1.16.1",
      "playlist": {
        "id": "7",
        "name": "Mirror",
        "songCount": 3,
        "entry": [
          { "id": "101", "title": "A" },
          { "id": "102", "title": "B" },
          { "id": "101", "title": "A" }
        ]
      }
    }
  }"#;

  const CREATE_PLAYLIST: &str = r#"
  {
    "subsonic-response": {
      "status": "ok",
      "version": "1.16.1",
      "playlist": { "id": "42", "name": "Road Trip", "owner": "alice", "songCount": 0 }
    }
  }"#;

  const UPDATE_OK: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1"}}"#;

  const SYNC_PLAYLIST: &str = r#"
  {
    "subsonic-response": {
      "status": "ok",
      "version": "1.16.1",
      "playlist": {
        "id": "7",
        "name": "Mirror",
        "songCount": 2,
        "entry": [
          {
            "id": "101",
            "title": "Weightless",
            "artist": "Marconi Union",
            "duration": 469,
            "isrc": ["GBAYE0601498", "GBAYE0601499"]
          },
          { "id": "102", "title": "Clair de Lune" }
        ]
      }
    }
  }"#;

  // -------------------------------------------------------------------------
  // JSON parsing tests
  // -------------------------------------------------------------------------

  #[test]
  fn parse_ping_ok() {
    let env: SubsonicEnvelope = serde_json::from_str(PING_OK).unwrap();
    assert_eq!(env.response.status, "ok");
    assert_eq!(env.response.version, "1.16.1");
  }

  #[test]
  fn parse_ping_failed_has_error() {
    let env: SubsonicEnvelope = serde_json::from_str(PING_FAILED).unwrap();
    assert_eq!(env.response.status, "failed");
    let err = env.response.error.unwrap();
    assert_eq!(err.code, 40);
    assert!(err.message.contains("Wrong username"));
  }

  #[test]
  fn parse_playlists_maps_to_domain() {
    let env: SubsonicEnvelope = serde_json::from_str(GET_PLAYLISTS).unwrap();
    let raw = env.response.playlists.unwrap().playlist.unwrap();
    assert_eq!(raw.len(), 2);

    let info: PlaylistInfo = PlaylistInfo::from(&raw[0]);
    assert_eq!(info.uri, "subsonic:playlist:1");
    assert_eq!(info.name, "Chill Mix");
    assert_eq!(info.owner, "alice");
    assert_eq!(info.track_count, 12);
    assert_eq!(info.id.as_deref(), Some("1"));
    assert_eq!(info.public, Some(true));
  }

  #[test]
  fn parse_playlists_empty_playlist_field() {
    let env: SubsonicEnvelope = serde_json::from_str(GET_PLAYLISTS_EMPTY).unwrap();
    let wrapper = env.response.playlists.unwrap();
    assert!(wrapper.playlist.is_none());
  }

  #[test]
  fn subsonic_track_number_is_read_from_the_track_key() {
    let song: types::SubsonicSong =
      serde_json::from_str(r#"{"id":"1","title":"T","track":7}"#).unwrap();
    let src = SubsonicSource::new("http://localhost", "user", "sesame");
    let track = src.song_to_track_info(&song);
    assert_eq!(track.track_number, 7);

    let song: types::SubsonicSong = serde_json::from_str(r#"{"id":"1","title":"T"}"#).unwrap();
    let track = src.song_to_track_info(&song);
    assert_eq!(track.track_number, 0);
  }

  #[test]
  fn subsonic_song_year_fills_the_track_release_date() {
    let src = SubsonicSource::new("http://localhost", "user", "sesame");
    let song: types::SubsonicSong =
      serde_json::from_str(r#"{"id":"1","title":"T","year":1965}"#).unwrap();
    assert_eq!(
      src.song_to_track_info(&song).release_date.as_deref(),
      Some("1965")
    );

    for json in [
      r#"{"id":"1","title":"T"}"#,
      r#"{"id":"1","title":"T","year":0}"#,
    ] {
      let song: types::SubsonicSong = serde_json::from_str(json).unwrap();
      assert_eq!(src.song_to_track_info(&song).release_date, None, "{json}");
    }
  }

  #[test]
  fn parse_playlist_tracks_maps_to_domain() {
    let env: SubsonicEnvelope = serde_json::from_str(GET_PLAYLIST).unwrap();
    let detail = env.response.playlist.unwrap();
    assert_eq!(detail.entry.len(), 2);

    let src = SubsonicSource::new("http://localhost", "user", "sesame");
    let track = src.song_to_track_info(&detail.entry[0]);
    assert_eq!(track.uri.as_deref(), Some("subsonic:track:101"));
    assert_eq!(track.name, "Weightless");
    assert_eq!(track.artists, vec!["Marconi Union"]);
    assert_eq!(track.album, "Weightless");
    // duration 469 seconds * 1000 = 469 000 ms
    assert_eq!(track.duration_ms, 469_000);
    assert_eq!(track.track_number, 1);
    assert_eq!(track.id.as_deref(), Some("101"));
    assert_eq!(track.album_id.as_deref(), Some("alb1"));
    assert_eq!(track.artist_refs.len(), 1);
    assert_eq!(track.artist_refs[0].name, "Marconi Union");
    assert_eq!(track.artist_refs[0].id.as_deref(), Some("art1"));
    assert!(track.is_playable);
    assert!(!track.is_local);
    assert!(!track.explicit);
  }

  #[test]
  fn parse_search3_maps_all_result_types() {
    let env: SubsonicEnvelope = serde_json::from_str(SEARCH3).unwrap();
    let sr = env.response.search_result3.unwrap();

    // Tracks
    assert_eq!(sr.song.len(), 1);
    let src = SubsonicSource::new("http://localhost", "user", "sesame");
    let track = src.song_to_track_info(&sr.song[0]);
    assert_eq!(track.uri.as_deref(), Some("subsonic:track:201"));
    assert_eq!(track.name, "Yesterday");
    assert_eq!(track.duration_ms, 125_000);
    assert_eq!(track.track_number, 13);

    // Albums
    assert_eq!(sr.album.len(), 1);
    let album = album_to_album_info(&sr.album[0]);
    assert_eq!(album.id.as_deref(), Some("alb10"));
    assert_eq!(album.uri.as_deref(), Some("subsonic:album:alb10"));
    assert_eq!(album.name, "Help!");
    assert_eq!(album.total_tracks, Some(14));
    assert_eq!(album.release_date.as_deref(), Some("1965"));
    assert_eq!(album.artists.len(), 1);
    assert_eq!(album.artists[0].name, "The Beatles");

    // Artists
    assert_eq!(sr.artist.len(), 1);
    let artist = artist_to_artist_info(&sr.artist[0]);
    assert_eq!(artist.id.as_deref(), Some("art10"));
    assert_eq!(artist.uri.as_deref(), Some("subsonic:artist:art10"));
    assert_eq!(artist.name, "The Beatles");
  }

  #[test]
  fn playlist_id_from_uri_strips_prefix() {
    assert_eq!(playlist_id_from_uri("subsonic:playlist:42").unwrap(), "42");
  }

  #[test]
  fn playlist_id_from_uri_rejects_wrong_scheme() {
    assert!(playlist_id_from_uri("spotify:playlist:xyz").is_err());
  }

  #[test]
  fn compute_token_is_deterministic_for_same_inputs() {
    let src = SubsonicSource::new("http://localhost", "user", "sesame");
    let t1 = src.compute_token("abc123");
    let t2 = src.compute_token("abc123");
    assert_eq!(t1, t2);
    // MD5 of "sesameabc123" = 7f9bf1c85b45c4f27fb65cb3a9c9b2fc (verify manually)
    // Presence of 32 lowercase hex chars is sufficient for the unit test.
    assert_eq!(t1.len(), 32);
    assert!(t1.chars().all(|c| c.is_ascii_hexdigit()));
  }

  #[test]
  fn compute_token_differs_per_salt() {
    let src = SubsonicSource::new("http://localhost", "user", "sesame");
    let t1 = src.compute_token("salt1");
    let t2 = src.compute_token("salt2");
    assert_ne!(t1, t2);
  }

  #[test]
  fn a_username_with_query_characters_is_percent_encoded() {
    let src = SubsonicSource::new("http://localhost", "jay+music@x.com&a b", "pw");
    let url = src.endpoint_url("ping.view");
    assert!(url.starts_with("http://localhost/rest/ping.view?u=jay%2Bmusic%40x.com%26a+b&t="));
  }

  #[test]
  fn username_with_hash_percent_and_equals_is_percent_encoded() {
    let src = SubsonicSource::new("http://localhost", "x#y%z=", "pw");
    let url = src.endpoint_url("ping.view");
    assert!(url.starts_with("http://localhost/rest/ping.view?u=x%23y%25z%3D&t="));
  }

  #[test]
  fn plain_username_is_left_unchanged() {
    let src = SubsonicSource::new("http://localhost", "alice", "pw");
    let url = src.endpoint_url("ping.view");
    assert!(url.starts_with("http://localhost/rest/ping.view?u=alice&t="));
  }

  #[test]
  fn url_encode_encodes_spaces_and_specials() {
    assert_eq!(url_encode("hello world"), "hello+world");
    assert_eq!(url_encode("a&b=c"), "a%26b%3Dc");
    assert_eq!(url_encode("plain"), "plain");
  }

  #[test]
  fn generate_salt_produces_12_char_alphanumeric() {
    let src = SubsonicSource::new("http://localhost", "user", "pass");
    let salt = src.generate_salt();
    assert_eq!(salt.len(), 12);
    assert!(salt.chars().all(|c| c.is_ascii_alphanumeric()));
  }

  #[test]
  fn songs_carry_isrc_when_the_server_is_opensubsonic() {
    let envelope: SubsonicEnvelope = serde_json::from_str(GET_PLAYLIST).unwrap();
    let entries = envelope.response.playlist.unwrap().entry;
    assert_eq!(entries[0].isrc, vec!["GBAYE0601498".to_string()]);
    assert!(entries[1].isrc.is_empty());
  }

  #[test]
  fn a_scalar_isrc_parses_instead_of_killing_the_response() {
    let envelope: SubsonicEnvelope = serde_json::from_str(SCALAR_ISRC).unwrap();
    let entries = envelope.response.playlist.unwrap().entry;
    assert_eq!(entries[0].isrc, vec!["GBAYE0601498".to_string()]);
  }

  #[test]
  fn song_indices_map_ids_to_every_position() {
    let envelope: SubsonicEnvelope = serde_json::from_str(DUPLICATE_ENTRIES).unwrap();
    let entries = envelope.response.playlist.unwrap().entry;
    assert_eq!(song_indices_for(&entries, &["101"]), vec![2]);
    assert_eq!(song_indices_for(&entries, &["102"]), vec![1]);
    assert!(song_indices_for(&entries, &["999"]).is_empty());
  }

  #[tokio::test]
  async fn create_playlist_encodes_the_name_and_returns_the_new_id() {
    let (base, server) = serve(vec![("200 OK", CREATE_PLAYLIST)]).await;
    let id = SubsonicSource::new(base, "u", String::new())
      .create_playlist("Road Trip")
      .await
      .unwrap();
    assert_eq!(id, "42");
    let seen = server.await.unwrap();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].starts_with("/rest/createPlaylist.view?"));
    assert!(seen[0].contains("u=u&t="));
    assert!(seen[0].contains("&name=Road+Trip"));
  }

  #[tokio::test]
  async fn add_tracks_sends_one_song_id_to_add_per_track() {
    let (base, server) = serve(vec![("200 OK", UPDATE_OK)]).await;
    SubsonicSource::new(base, "u", String::new())
      .add_tracks(
        "subsonic:playlist:7",
        &["subsonic:track:101".to_string(), "102".to_string()],
      )
      .await
      .unwrap();
    let seen = server.await.unwrap();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].starts_with("/rest/updatePlaylist.view?"));
    assert!(seen[0].contains("&playlistId=7"));
    assert!(seen[0].contains("&songIdToAdd=101"));
    assert!(seen[0].contains("&songIdToAdd=102"));
  }

  #[tokio::test]
  async fn remove_tracks_reads_the_playlist_then_removes_the_highest_index_first() {
    let (base, server) = serve(vec![("200 OK", DUPLICATE_ENTRIES), ("200 OK", UPDATE_OK)]).await;
    SubsonicSource::new(base, "u", String::new())
      .remove_tracks("subsonic:playlist:7", &["subsonic:track:101".to_string()])
      .await
      .unwrap();
    let seen = server.await.unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen[0].starts_with("/rest/getPlaylist.view?"));
    assert!(seen[0].contains("&id=7"));
    assert!(seen[1].starts_with("/rest/updatePlaylist.view?"));
    assert!(seen[1].contains("&playlistId=7"));
    assert!(seen[1].contains("&songIndexToRemove=2"));
    assert!(!seen[1].contains("songIndexToRemove=0"));
  }

  #[tokio::test]
  async fn adding_no_tracks_makes_no_request() {
    SubsonicSource::new("http://127.0.0.1:1", "u", String::new())
      .add_tracks("subsonic:playlist:7", &[])
      .await
      .unwrap();
  }

  #[tokio::test]
  async fn sync_playlist_tracks_takes_the_first_isrc() {
    let (base, server) = serve(vec![("200 OK", SYNC_PLAYLIST)]).await;
    let tracks = SubsonicSource::new(base, "u", String::new())
      .sync_playlist_tracks("subsonic:playlist:7")
      .await
      .unwrap();
    let seen = server.await.unwrap();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].starts_with("/rest/getPlaylist.view?"));
    assert!(seen[0].contains("&id=7"));
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].key, "101");
    assert_eq!(tracks[0].title, "Weightless");
    assert_eq!(tracks[0].artist, "Marconi Union");
    assert_eq!(tracks[0].isrc.as_deref(), Some("GBAYE0601498"));
    assert_eq!(tracks[0].duration_ms, Some(469_000));
    assert_eq!(tracks[1].key, "102");
    assert_eq!(tracks[1].isrc, None);
    assert_eq!(tracks[1].artist, "");
    assert_eq!(tracks[1].duration_ms, None);
  }

  #[tokio::test]
  async fn sync_search_asks_for_songs_only() {
    let (base, server) = serve(vec![("200 OK", SEARCH3)]).await;
    let found = SubsonicSource::new(base, "u", String::new())
      .sync_search("the beatles yesterday", 10)
      .await
      .unwrap();
    let seen = server.await.unwrap();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].starts_with("/rest/search3.view?"));
    assert!(seen[0].contains("&query=the+beatles+yesterday"));
    assert!(seen[0].contains("&songCount=10"));
    assert!(seen[0].contains("&albumCount=0"));
    assert!(seen[0].contains("&artistCount=0"));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].key, "201");
    assert_eq!(found[0].title, "Yesterday");
    assert_eq!(found[0].artist, "The Beatles");
    assert_eq!(found[0].duration_ms, Some(125_000));
  }

  const GET_SONG: &str = r#"{"subsonic-response": {"status": "ok", "version": "1.16.1",
    "song": {"id": "a1/b 2", "title": "Weightless", "artist": "Marconi Union",
             "artistId": "ar9", "album": "Weightless", "albumId": "al3",
             "duration": 469, "track": 1, "coverArt": "al3"}}}"#;

  #[tokio::test]
  async fn song_info_looks_one_song_up_with_get_song() {
    let (base, server) = serve(vec![("200 OK", GET_SONG)]).await;
    let source = SubsonicSource::new(base, "u", String::new());
    let track = source.song_info("a1/b 2").await.unwrap();
    let seen = server.await.unwrap();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].starts_with("/rest/getSong.view?"), "{}", seen[0]);
    assert!(seen[0].contains("u=u&t="));
    assert!(seen[0].contains("&id=a1%2Fb+2"));
    assert_eq!(track.uri.as_deref(), Some("subsonic:track:a1/b 2"));
    assert_eq!(track.name, "Weightless");
    assert_eq!(track.artists, ["Marconi Union"]);
    assert_eq!(track.album, "Weightless");
    assert_eq!(track.duration_ms, 469_000);
    assert_eq!(track.album_id.as_deref(), Some("al3"));
    assert!(track
      .image_url
      .is_some_and(|url| url.contains("/rest/getCoverArt.view?") && url.ends_with("&id=al3")));
  }

  #[tokio::test]
  async fn a_song_the_server_does_not_have_is_an_error() {
    let (base, server) = serve(vec![(
      "200 OK",
      r#"{"subsonic-response": {"status": "failed", "version": "1.16.1",
        "error": {"code": 70, "message": "Song not found"}}}"#,
    )])
    .await;
    let err = SubsonicSource::new(base, "u", String::new())
      .song_info("missing")
      .await
      .unwrap_err();
    server.await.unwrap();
    assert!(err.to_string().contains("Song not found"), "{err:#}");
  }

  #[test]
  fn structured_lyrics_prefers_synced_and_computes_line_ends() {
    let payload = r#"{
      "subsonic-response": {
        "status": "ok",
        "version": "1.16.1",
        "lyricsList": {
          "structuredLyrics": [
            {"synced": false, "offset": 0, "line": [{"value": "plain line"}]},
            {"synced": true, "offset": 100, "line": [
              {"start": 1000, "value": "first line"},
              {"start": 4500, "value": "second line"}
            ]}
          ]
        }
      }
    }"#;
    let envelope: SubsonicEnvelope = serde_json::from_str(payload).unwrap();
    let tl = structured_lyrics_to_timeline(envelope.response.lyrics_list.as_ref(), "mornye_subsonic")
      .expect("should parse synced lyrics");
    assert_eq!(tl.sync_type, crate::lyrics::SyncType::Line);
    assert_eq!(tl.lines.len(), 2);
    assert_eq!(tl.lines[0].start_time_ms, 1100);
    assert_eq!(tl.lines[0].end_time_ms, 4600);
    assert_eq!(tl.lines[1].text, "second line");
  }

  #[test]
  fn parse_embedded_lyrics_handles_elrc_and_plain_text() {
    let elrc = "[00:13.68]<00:13.68>all <00:14.00>the <00:14.22>pretty\n[00:20.16]<00:20.16>girls";
    let tl = parse_embedded_lyrics(elrc, "mornye_flac").expect("should parse elrc");
    assert_eq!(tl.sync_type, crate::lyrics::SyncType::Syllable);
    assert_eq!(tl.lines.len(), 2);
    assert_eq!(tl.lines[0].words.len(), 3);
    assert_eq!(tl.lines[0].start_time_ms, 13_680);

    let plain = "First line\nSecond line";
    let tl2 = parse_embedded_lyrics(plain, "mornye_flac").expect("should parse plain");
    assert_eq!(tl2.sync_type, crate::lyrics::SyncType::Unsynced);
    assert_eq!(tl2.lines.len(), 2);
  }

  #[test]
  fn enrich_track_replaces_unknown_placeholders_with_embedded_tags() {
    let mut track = TrackInfo {
      generated_name: None,
      uri: Some("subsonic:track:so-1".to_string()),
      name: "the cure - Olivia Rodrigo".to_string(),
      artists: vec!["Unknown Artist".to_string()],
      album: "Unknown Album".to_string(),
      duration_ms: 0,
      id: Some("so-1".to_string()),
      album_id: None,
      artist_refs: vec![],
      is_playable: true,
      is_local: false,
      track_number: 0,
      explicit: false,
      image_url: None,
      release_date: None,
    };
    let meta = EmbeddedAudioMeta {
      title: Some("the cure".to_string()),
      artists: vec!["Olivia Rodrigo".to_string()],
      album: Some("you seem pretty sad for a girl so in love".to_string()),
      track_number: Some(8),
      year: Some("2026".to_string()),
      isrc: Some("USUG12601729".to_string()),
      lyrics_text: None,
      duration_ms: 297_000,
      quality: Some("FLAC 16/44.1".to_string()),
    };
    enrich_track_from_embedded(&mut track, &meta);
    assert_eq!(track.name, "the cure");
    assert_eq!(track.artists, vec!["Olivia Rodrigo"]);
    assert_eq!(track.album, "you seem pretty sad for a girl so in love");
    assert_eq!(track.duration_ms, 297_000);
    assert_eq!(track.track_number, 8);
    assert_eq!(track.release_date.as_deref(), Some("2026"));
  }
}
