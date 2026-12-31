//! 1:1 Spotify library & playlist export over `librespot` `spclient`
//! (`collection2v2`, `playlist/v2`, and `extended-metadata`).
//!
//! Works for both Free and Premium accounts without touching the rate-limited
//! public Web API (`api.spotify.com/v1`).

use super::json::image_url;
use super::metadata::get_many;
use super::router::retry_read;
use super::session::SpotifySession;
use crate::sources::lossless_relay::db::{ImportedPlaylist, PlaylistTrack};
use anyhow::{Context, Result};
use chrono::Utc;
use librespot_metadata::Track;
use librespot_protocol::playlist4_external::{ListAttributes, SelectedListContent};
use protobuf::Message;
use reqwest::Method;
use std::collections::HashMap;
use std::sync::Arc;

const COLLECTION_PAGE_SIZE: i32 = 300;
const COLLECTION_MAX_PAGES: usize = 200;
const ROOTLIST_LENGTH: usize = 100_000;
const PLAYLIST_PAGE_SIZE: usize = 300;

fn hex_revision(bytes: &[u8]) -> String {
  bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn playlist_cover_url(attributes: &ListAttributes) -> Option<String> {
  if !attributes.picture_size.is_empty() {
    let rank = |name: &str| match name {
      "xlarge" => 1280,
      "large" => 640,
      "default" => 300,
      _ => 64,
    };
    return attributes
      .picture_size
      .iter()
      .max_by_key(|pic| rank(pic.target_name()))
      .map(|pic| pic.url().to_string())
      .filter(|url| !url.is_empty());
  }
  if attributes.has_picture() && !attributes.picture().is_empty() {
    return Some(format!(
      "https://i.scdn.co/image/{}",
      hex_revision(attributes.picture())
    ));
  }
  None
}

fn track_to_playlist_track(playlist_id: &str, position: i64, track: &Track) -> PlaylistTrack {
  let artists = track
    .artists
    .iter()
    .map(|artist| artist.name.as_str())
    .collect::<Vec<_>>()
    .join(", ");
  let album = (!track.album.name.is_empty()).then(|| track.album.name.clone());
  let isrc = track
    .external_ids
    .iter()
    .find(|external| external.external_type == "isrc")
    .map(|external| external.id.clone());
  let cover_art_url = track
    .album
    .covers
    .iter()
    .max_by_key(|img| img.width)
    .map(|img| image_url(&img.id));
  PlaylistTrack {
    playlist_id: playlist_id.to_string(),
    position,
    source_track_id: track.id.to_uri(),
    raw_title: track.name.clone(),
    clean_title: track.name.clone(),
    artist: artists,
    album,
    duration_ms: i64::from(track.duration.max(0)),
    isrc,
    cover_art_url,
  }
}

fn local_uri_to_playlist_track(playlist_id: &str, position: i64, uri: &str) -> PlaylistTrack {
  let decode = |part: &str| {
    url::form_urlencoded::parse(format!("x={part}").as_bytes())
      .next()
      .map(|(_, value)| value.into_owned())
      .unwrap_or_default()
  };
  let parts: Vec<&str> = uri.splitn(6, ':').collect();
  let part = |index: usize| {
    parts
      .get(index)
      .map(|segment| decode(segment))
      .unwrap_or_default()
  };
  let artist = part(2);
  let album_raw = part(3);
  let title = part(4);
  let seconds: i64 = part(5).parse().unwrap_or(0);
  PlaylistTrack {
    playlist_id: playlist_id.to_string(),
    position,
    source_track_id: uri.to_string(),
    raw_title: title.clone(),
    clean_title: title,
    artist,
    album: (!album_raw.is_empty()).then_some(album_raw),
    duration_ms: seconds.max(0) * 1000,
    isrc: None,
    cover_art_url: None,
  }
}

/// Fetches the user's Spotify Liked Songs 1:1 via `collection2v2` + `extended-metadata`.
pub async fn fetch_liked_songs_spclient(
  session: &SpotifySession,
) -> Result<(ImportedPlaylist, Vec<PlaylistTrack>)> {
  let playlist_id = "spotify:personal:liked_songs".to_string();
  let spclient = session.session().spclient();
  let mut entries: Vec<(String, i64)> = Vec::new();
  let mut token = String::new();

  for _ in 0..COLLECTION_MAX_PAGES {
    let page = retry_read(|| spclient.get_collection_page("collection", &token, COLLECTION_PAGE_SIZE))
      .await
      .context("spclient collection2v2 /collection request failed")?;
    for item in &page.items {
      if !item.is_removed && item.uri.starts_with("spotify:track:") {
        entries.push((item.uri.clone(), i64::from(item.added_at)));
      }
    }
    if page.next_page_token.is_empty() {
      break;
    }
    token = page.next_page_token;
  }

  entries.sort_by_key(|(_, added_at)| std::cmp::Reverse(*added_at));
  let uris: Vec<String> = entries.iter().map(|(uri, _)| uri.clone()).collect();
  let metadata = get_many::<Track>(session, &uris)
    .await
    .context("spclient extended-metadata failed for Liked Songs")?;

  let mut tracks = Vec::with_capacity(metadata.len());
  for track in metadata.into_iter().flatten() {
    let pos = tracks.len() as i64;
    tracks.push(track_to_playlist_track(&playlist_id, pos, &track));
  }

  let first_id = tracks
    .first()
    .map(|t| t.source_track_id.as_str())
    .unwrap_or("");
  let playlist_record = ImportedPlaylist {
    id: playlist_id,
    platform: "spotify".to_string(),
    title: "Liked Songs".to_string(),
    author: Some("Personal Library".to_string()),
    source_url: "https://open.spotify.com/collection/tracks".to_string(),
    cover_art_url: None,
    snapshot_id: Some(format!("liked:{}:{}", tracks.len(), first_id)),
    track_count: tracks.len() as i64,
    last_synced_at: Utc::now().timestamp(),
  };

  Ok((playlist_record, tracks))
}

/// Fetches the user's Spotify playlists via `spclient` rootlist.
pub async fn fetch_user_playlists_spclient(
  session: &SpotifySession,
) -> Result<Vec<ImportedPlaylist>> {
  let spclient = session.session().spclient();
  let bytes = retry_read(|| spclient.get_rootlist(0, Some(ROOTLIST_LENGTH)))
    .await
    .context("spclient get_rootlist failed")?;
  let content = SelectedListContent::parse_from_bytes(&bytes)
    .context("failed parsing rootlist protobuf")?;

  let now = Utc::now().timestamp();
  let mut playlists = Vec::new();
  for (index, item) in content.contents.items.iter().enumerate() {
    let uri = item.uri();
    if !uri.starts_with("spotify:playlist:") {
      continue;
    }
    let meta = content.contents.meta_items.get(index);
    if let Some(meta) = meta {
      if meta.status_code() >= 400 {
        continue;
      }
    }
    let clean_id = uri.rsplit(':').next().unwrap_or_default();
    if clean_id.is_empty() {
      continue;
    }
    let (title, author, cover_art_url, snapshot_id, track_count) = match meta {
      Some(meta) => {
        let name = meta.attributes.name().trim();
        let title = if name.is_empty() {
          "Untitled Playlist".to_string()
        } else {
          name.to_string()
        };
        let owner = meta.owner_username();
        let author = (!owner.is_empty()).then(|| owner.to_string());
        let cover = playlist_cover_url(&meta.attributes);
        let rev = meta.revision();
        let snapshot = (!rev.is_empty()).then(|| hex_revision(rev));
        let count = i64::from(meta.length().max(0));
        (title, author, cover, snapshot, count)
      }
      None => ("Untitled Playlist".to_string(), None, None, None, 0),
    };

    playlists.push(ImportedPlaylist {
      id: format!("spotify:playlist:{clean_id}"),
      platform: "spotify".to_string(),
      title,
      author,
      source_url: format!("https://open.spotify.com/playlist/{clean_id}"),
      cover_art_url,
      snapshot_id,
      track_count,
      last_synced_at: now,
    });
  }

  Ok(playlists)
}

/// Fetches a Spotify playlist's tracks in exact order via `playlist/v2` + `extended-metadata`.
pub async fn fetch_playlist_tracks_spclient(
  session: &SpotifySession,
  raw_playlist_id: &str,
) -> Result<Vec<PlaylistTrack>> {
  let clean_id = raw_playlist_id
    .strip_prefix("spotify:playlist:")
    .unwrap_or(raw_playlist_id);
  let canonical_pl_id = format!("spotify:playlist:{clean_id}");
  let spclient = session.session().spclient();

  let mut uris: Vec<String> = Vec::new();
  let mut from: usize = 0;

  loop {
    let endpoint = format!(
      "/playlist/v2/playlist/{clean_id}?decorate=revision,attributes,length,owner&from={from}&length={PLAYLIST_PAGE_SIZE}"
    );
    let bytes = retry_read(|| spclient.request(&Method::GET, &endpoint, None, None))
      .await
      .with_context(|| format!("spclient playlist/v2 request failed for {clean_id}"))?;
    let content = SelectedListContent::parse_from_bytes(&bytes)
      .with_context(|| format!("failed parsing playlist/v2 protobuf for {clean_id}"))?;

    let items = &content.contents.items;
    if items.is_empty() {
      break;
    }
    for item in items {
      uris.push(item.uri().to_string());
    }
    from += items.len();
    let total = content.length().max(0) as usize;
    if from >= total {
      break;
    }
  }

  let track_uris: Vec<String> = uris
    .iter()
    .filter(|uri| uri.starts_with("spotify:track:"))
    .cloned()
    .collect();
  let metadata = get_many::<Track>(session, &track_uris)
    .await
    .with_context(|| format!("spclient extended-metadata failed for playlist {clean_id}"))?;
  let mut resolved: HashMap<String, Arc<Track>> = HashMap::new();
  for (uri, maybe_track) in track_uris.into_iter().zip(metadata) {
    if let Some(track) = maybe_track {
      resolved.insert(uri, track);
    }
  }

  let mut tracks = Vec::with_capacity(uris.len());
  for uri in uris {
    let pos = tracks.len() as i64;
    if uri.starts_with("spotify:local:") {
      tracks.push(local_uri_to_playlist_track(&canonical_pl_id, pos, &uri));
    } else if let Some(track) = resolved.get(&uri) {
      tracks.push(track_to_playlist_track(&canonical_pl_id, pos, track));
    }
  }

  Ok(tracks)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn hex_revision_encodes_lowercase_bytes() {
    assert_eq!(hex_revision(&[0x00, 0x0a, 0xff]), "000aff");
    assert_eq!(hex_revision(&[]), "");
  }

  #[test]
  fn local_uri_decodes_form_encoded_fields() {
    let uri = "spotify:local:Daft+Punk:Discovery:One+More+Time:320";
    let track = local_uri_to_playlist_track("spotify:playlist:abc", 7, uri);
    assert_eq!(track.playlist_id, "spotify:playlist:abc");
    assert_eq!(track.position, 7);
    assert_eq!(track.source_track_id, uri);
    assert_eq!(track.artist, "Daft Punk");
    assert_eq!(track.album.as_deref(), Some("Discovery"));
    assert_eq!(track.clean_title, "One More Time");
    assert_eq!(track.raw_title, "One More Time");
    assert_eq!(track.duration_ms, 320_000);
    assert_eq!(track.isrc, None);
    assert_eq!(track.cover_art_url, None);
  }
}
