use crate::sources::lossless_relay::db::{ImportedPlaylist, PlaylistTrack};
use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, USER_AGENT};
use serde::Deserialize;
use std::sync::Arc;
use tokio::sync::Mutex;

const SPOTIFY_WEB_TOKEN_URL: &str =
    "https://open.spotify.com/get_access_token?reason=transport&productType=web_player";
const SPOTIFY_API_BASE: &str = "https://api.spotify.com/v1";
const DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpotifyResource {
    Track(String),
    Album(String),
    Playlist(String),
}

/// Parses Spotify web URLs or URIs into a canonical resource type and ID
pub fn parse_spotify_url(input: &str) -> Option<SpotifyResource> {
    let trimmed = input.trim();

    // URI format: spotify:track:..., spotify:album:..., spotify:playlist:...
    if let Some(rest) = trimmed.strip_prefix("spotify:") {
        let parts: Vec<&str> = rest.split(':').collect();
        if parts.len() >= 2 {
            return match parts[0] {
                "track" => Some(SpotifyResource::Track(parts[1].to_string())),
                "album" => Some(SpotifyResource::Album(parts[1].to_string())),
                "playlist" => Some(SpotifyResource::Playlist(parts[1].to_string())),
                _ => None,
            };
        }
    }

    // Web URL format: https://open.spotify.com/{type}/{id}...
    if trimmed.contains("open.spotify.com/") {
        let url_path = trimmed
            .split('?')
            .next()?
            .trim_start_matches("http://")
            .trim_start_matches("https://")
            .trim_start_matches("open.spotify.com/");

        let parts: Vec<&str> = url_path.split('/').filter(|s| !s.is_empty()).collect();
        for (i, part) in parts.iter().enumerate() {
            if *part == "track" || *part == "album" || *part == "playlist" {
                if let Some(id) = parts.get(i + 1) {
                    let id = id.to_string();
                    return match *part {
                        "track" => Some(SpotifyResource::Track(id)),
                        "album" => Some(SpotifyResource::Album(id)),
                        "playlist" => Some(SpotifyResource::Playlist(id)),
                        _ => None,
                    };
                }
            }
        }
    }

    None
}

#[derive(Debug, Clone, Deserialize)]
struct WebTokenResponse {
    #[serde(rename = "accessToken")]
    access_token: String,
    #[serde(rename = "accessTokenExpirationTimestampMs")]
    expiration_timestamp_ms: i64,
}

#[derive(Clone)]
pub struct SpotifyScraper {
    client: reqwest::Client,
    cached_token: Arc<Mutex<Option<(String, i64)>>>,
}

impl Default for SpotifyScraper {
    fn default() -> Self {
        Self::new()
    }
}

impl SpotifyScraper {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder().build().unwrap(),
            cached_token: Arc::new(Mutex::new(None)),
        }
    }

    pub fn with_client(client: reqwest::Client) -> Self {
        Self {
            client,
            cached_token: Arc::new(Mutex::new(None)),
        }
    }

    /// Fetches a valid anonymous bearer token, using cached token if not expired
    pub async fn get_token(&self) -> Result<String> {
        let mut cache = self.cached_token.lock().await;
        let now_ms = Utc::now().timestamp_millis();

        if let Some((token, expires_at)) = &*cache {
            if now_ms + 60_000 < *expires_at {
                return Ok(token.clone());
            }
        }

        let resp = self
            .client
            .get(SPOTIFY_WEB_TOKEN_URL)
            .header(USER_AGENT, DEFAULT_USER_AGENT)
            .send()
            .await
            .context("failed to request spotify anonymous token")?;

        if !resp.status().is_success() {
            return Err(anyhow!(
                "spotify web token endpoint returned HTTP {}",
                resp.status()
            ));
        }

        let token_data: WebTokenResponse = resp
            .json()
            .await
            .context("failed to parse spotify web token response")?;

        *cache = Some((
            token_data.access_token.clone(),
            token_data.expiration_timestamp_ms,
        ));

        Ok(token_data.access_token)
    }

    fn auth_headers(token: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {}", token)).unwrap(),
        );
        headers.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_USER_AGENT));
        headers
    }

    /// Fetches the public embed entity JSON from `open.spotify.com/embed/{kind}/{id}` (`__NEXT_DATA__`).
    /// Works with zero login even when `get_access_token` returns 403 Forbidden.
    pub async fn fetch_embed_entity(&self, kind: &str, id: &str) -> Result<serde_json::Value> {
        let url = format!("https://open.spotify.com/embed/{kind}/{id}");
        let resp = self
            .client
            .get(&url)
            .header(USER_AGENT, DEFAULT_USER_AGENT)
            .send()
            .await
            .with_context(|| format!("failed to fetch spotify embed page for {kind}/{id}"))?;

        if !resp.status().is_success() {
            return Err(anyhow!(
                "spotify embed page for {kind}/{id} returned HTTP {}",
                resp.status()
            ));
        }

        let html = resp
            .text()
            .await
            .context("failed to read spotify embed html")?;
        extract_embed_entity(&html)
    }

    async fn resolve_bearer_token(&self) -> Option<String> {
        #[cfg(feature = "spotify-session")]
        {
            if let Ok(Some(tok)) = crate::infra::spotify::credentials::refresh_saved_spotify_oauth().await {
                return Some(tok);
            }
        }
        None
    }

    /// Fetches a single track's full metadata including ISRC when OAuth is available,
    /// falling back to the public Spotify embed page and legacy web token.
    pub async fn fetch_track(&self, track_id: &str) -> Result<PlaylistTrack> {
        if let Some(token) = self.resolve_bearer_token().await {
            if let Ok(track) = self.fetch_track_with_token(track_id, &token).await {
                return Ok(track);
            }
        }
        if let Ok(entity) = self.fetch_embed_entity("track", track_id).await {
            if let Ok(track) = parse_embed_track_entity(track_id, &entity) {
                return Ok(track);
            }
        }
        let token = self.get_token().await?;
        self.fetch_track_with_token(track_id, &token).await
    }

    async fn fetch_track_with_token(&self, track_id: &str, token: &str) -> Result<PlaylistTrack> {
        let url = format!("{}/tracks/{}", SPOTIFY_API_BASE, track_id);

        let resp = self
            .client
            .get(&url)
            .headers(Self::auth_headers(token))
            .send()
            .await
            .context("failed to query spotify track endpoint")?;

        if !resp.status().is_success() {
            return Err(anyhow!("spotify track api returned HTTP {}", resp.status()));
        }

        let raw: SpotifyTrackApi = resp.json().await.context("failed to parse track json")?;

        let isrc = raw.external_ids.and_then(|ids| ids.isrc);
        let artist_names = raw
            .artists
            .iter()
            .map(|a| a.name.clone())
            .collect::<Vec<_>>()
            .join(", ");
        let cover_art = raw
            .album
            .as_ref()
            .and_then(|a| a.images.first().map(|img| img.url.clone()));
        let album_name = raw.album.as_ref().map(|a| a.name.clone());

        Ok(PlaylistTrack {
            playlist_id: "direct_track".to_string(),
            position: 0,
            source_track_id: format!("spotify:track:{}", track_id),
            raw_title: raw.name.clone(),
            clean_title: raw.name,
            artist: artist_names,
            album: album_name,
            duration_ms: raw.duration_ms,
            isrc,
            cover_art_url: cover_art,
        })
    }

    /// Fetches an album and its full list of tracks (OAuth API -> Embed __NEXT_DATA__ -> legacy token).
    pub async fn fetch_album(
        &self,
        album_id: &str,
    ) -> Result<(ImportedPlaylist, Vec<PlaylistTrack>)> {
        if let Some(token) = self.resolve_bearer_token().await {
            if let Ok(album) = self.fetch_album_with_token(album_id, &token).await {
                return Ok(album);
            }
        }
        if let Ok(entity) = self.fetch_embed_entity("album", album_id).await {
            if let Ok(album) = parse_embed_collection_entity("album", album_id, &entity) {
                return Ok(album);
            }
        }
        let token = self.get_token().await?;
        self.fetch_album_with_token(album_id, &token).await
    }

    async fn fetch_album_with_token(
        &self,
        album_id: &str,
        token: &str,
    ) -> Result<(ImportedPlaylist, Vec<PlaylistTrack>)> {
        let url = format!("{}/albums/{}", SPOTIFY_API_BASE, album_id);

        let resp = self
            .client
            .get(&url)
            .headers(Self::auth_headers(token))
            .send()
            .await
            .context("failed to query spotify album endpoint")?;

        if !resp.status().is_success() {
            return Err(anyhow!("spotify album api returned HTTP {}", resp.status()));
        }

        let album_raw: SpotifyAlbumApi = resp.json().await.context("failed to parse album json")?;

        let cover_art = album_raw.images.first().map(|img| img.url.clone());
        let artist_name = album_raw
            .artists
            .iter()
            .map(|a| a.name.clone())
            .collect::<Vec<_>>()
            .join(", ");

        let playlist_record = ImportedPlaylist {
            id: format!("spotify:album:{}", album_id),
            platform: "spotify".to_string(),
            title: album_raw.name.clone(),
            author: Some(artist_name.clone()),
            source_url: format!("https://open.spotify.com/album/{}", album_id),
            cover_art_url: cover_art.clone(),
            snapshot_id: None,
            track_count: album_raw.total_tracks as i64,
            last_synced_at: Utc::now().timestamp(),
        };

        let mut tracks = Vec::new();
        let mut offset = 0;
        let limit = 50;

        loop {
            let page_url = format!(
                "{}/albums/{}/tracks?limit={}&offset={}",
                SPOTIFY_API_BASE, album_id, limit, offset
            );

            let page_resp = self
                .client
                .get(&page_url)
                .headers(Self::auth_headers(token))
                .send()
                .await
                .context("failed to query album tracks page")?;

            if !page_resp.status().is_success() {
                break;
            }

            let page: SpotifyTrackPage = page_resp
                .json()
                .await
                .context("failed to parse album track page json")?;

            let page_items_count = page.items.len();
            for item in page.items {
                let artists = item
                    .artists
                    .iter()
                    .map(|a| a.name.clone())
                    .collect::<Vec<_>>()
                    .join(", ");

                tracks.push(PlaylistTrack {
                    playlist_id: playlist_record.id.clone(),
                    position: tracks.len() as i64,
                    source_track_id: format!("spotify:track:{}", item.id),
                    raw_title: item.name.clone(),
                    clean_title: item.name,
                    artist: artists,
                    album: Some(album_raw.name.clone()),
                    duration_ms: item.duration_ms,
                    isrc: None,
                    cover_art_url: cover_art.clone(),
                });
            }

            offset += page_items_count;
            if page_items_count < limit || offset >= page.total {
                break;
            }
        }

        Ok((playlist_record, tracks))
    }

    /// Fetches a playlist and all its tracks (OAuth API -> Embed __NEXT_DATA__ -> legacy token).
    pub async fn fetch_playlist(
        &self,
        playlist_id: &str,
    ) -> Result<(ImportedPlaylist, Vec<PlaylistTrack>)> {
        if let Some(token) = self.resolve_bearer_token().await {
            if let Ok(pl) = self.fetch_playlist_with_token(playlist_id, &token).await {
                return Ok(pl);
            }
        }
        if let Ok(entity) = self.fetch_embed_entity("playlist", playlist_id).await {
            if let Ok(pl) = parse_embed_collection_entity("playlist", playlist_id, &entity) {
                return Ok(pl);
            }
        }
        let token = self.get_token().await?;
        self.fetch_playlist_with_token(playlist_id, &token).await
    }

    async fn fetch_playlist_with_token(
        &self,
        playlist_id: &str,
        token: &str,
    ) -> Result<(ImportedPlaylist, Vec<PlaylistTrack>)> {
        let url = format!("{}/playlists/{}", SPOTIFY_API_BASE, playlist_id);

        let resp = self
            .client
            .get(&url)
            .headers(Self::auth_headers(token))
            .send()
            .await
            .context("failed to query spotify playlist endpoint")?;

        if !resp.status().is_success() {
            return Err(anyhow!(
                "spotify playlist api returned HTTP {}",
                resp.status()
            ));
        }

        let pl_raw: SpotifyPlaylistApi =
            resp.json().await.context("failed to parse playlist json")?;

        let cover_art = pl_raw.images.first().map(|img| img.url.clone());
        let author = pl_raw.owner.map(|o| o.display_name.unwrap_or(o.id));

        let playlist_record = ImportedPlaylist {
            id: format!("spotify:playlist:{}", playlist_id),
            platform: "spotify".to_string(),
            title: pl_raw.name,
            author,
            source_url: format!("https://open.spotify.com/playlist/{}", playlist_id),
            cover_art_url: cover_art,
            snapshot_id: Some(pl_raw.snapshot_id),
            track_count: pl_raw.tracks.total as i64,
            last_synced_at: Utc::now().timestamp(),
        };

        let mut tracks = Vec::new();
        let mut offset = 0;
        let limit = 100;

        loop {
            let page_url = format!(
                "{}/playlists/{}/tracks?limit={}&offset={}",
                SPOTIFY_API_BASE, playlist_id, limit, offset
            );

            let page_resp = self
                .client
                .get(&page_url)
                .headers(Self::auth_headers(token))
                .send()
                .await
                .context("failed to query playlist tracks page")?;

            if !page_resp.status().is_success() {
                break;
            }

            let page: SpotifyPlaylistTrackPage = page_resp
                .json()
                .await
                .context("failed to parse playlist track page json")?;

            let page_items_count = page.items.len();
            for item in page.items {
                if let Some(track) = item.track {
                    if track.id.is_empty() {
                        continue;
                    }

                    let artists = track
                        .artists
                        .iter()
                        .map(|a| a.name.clone())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let track_cover = track
                        .album
                        .as_ref()
                        .and_then(|a| a.images.first().map(|img| img.url.clone()));
                    let album_name = track.album.as_ref().map(|a| a.name.clone());
                    let isrc = track.external_ids.and_then(|ids| ids.isrc);

                    tracks.push(PlaylistTrack {
                        playlist_id: playlist_record.id.clone(),
                        position: tracks.len() as i64,
                        source_track_id: format!("spotify:track:{}", track.id),
                        raw_title: track.name.clone(),
                        clean_title: track.name,
                        artist: artists,
                        album: album_name,
                        duration_ms: track.duration_ms,
                        isrc,
                        cover_art_url: track_cover,
                    });
                }
            }

            offset += page_items_count;
            if page_items_count < limit || offset >= page.total {
                break;
            }
        }

        Ok((playlist_record, tracks))
    }
}

fn extract_embed_entity(html: &str) -> Result<serde_json::Value> {
    let marker = html
        .find("id=\"__NEXT_DATA__\"")
        .or_else(|| html.find("id='__NEXT_DATA__'"))
        .ok_or_else(|| anyhow!("__NEXT_DATA__ script tag missing in spotify embed html"))?;
    let json_start = html[marker..]
        .find('>')
        .map(|i| marker + i + 1)
        .ok_or_else(|| anyhow!("malformed __NEXT_DATA__ opening tag"))?;
    let json_end = html[json_start..]
        .find("</script>")
        .map(|i| json_start + i)
        .ok_or_else(|| anyhow!("missing </script> terminator for __NEXT_DATA__"))?;
    let root: serde_json::Value = serde_json::from_str(html[json_start..json_end].trim())
        .context("failed parsing spotify embed __NEXT_DATA__ json")?;
    root.pointer("/props/pageProps/state/data/entity")
        .cloned()
        .ok_or_else(|| anyhow!("spotify embed __NEXT_DATA__ missing entity payload"))
}

fn embed_cover_art(entity: &serde_json::Value) -> Option<String> {
    entity
        .pointer("/coverArt/sources/0/url")
        .or_else(|| entity.pointer("/visualIdentity/image/0/url"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

fn parse_embed_collection_entity(
    kind: &str,
    id: &str,
    entity: &serde_json::Value,
) -> Result<(ImportedPlaylist, Vec<PlaylistTrack>)> {
    let title = entity
        .get("name")
        .or_else(|| entity.get("title"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("spotify embed {kind} entity missing title"))?;
    let author = entity
        .get("subtitle")
        .and_then(|v| v.as_str())
        .map(|s| s.replace('\u{00a0}', " ").trim().to_string())
        .filter(|s| !s.is_empty());
    let cover_art = embed_cover_art(entity);
    let playlist_id = format!("spotify:{kind}:{id}");
    let album_name = (kind == "album").then(|| title.clone());

    let raw_list = entity
        .get("trackList")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("spotify embed {kind} entity missing trackList"))?;

    let mut tracks = Vec::with_capacity(raw_list.len());
    for (idx, item) in raw_list.iter().enumerate() {
        let Some(track_title) = item
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let uri = item
            .get("uri")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let source_track_id = if uri.starts_with("spotify:track:") {
            uri
        } else {
            format!("spotify:embed:{kind}:{id}:{idx}")
        };
        let artist = item
            .get("subtitle")
            .and_then(|v| v.as_str())
            .map(|s| s.replace('\u{00a0}', " ").trim().to_string())
            .unwrap_or_else(|| "Unknown Artist".to_string());
        let duration_ms = item.get("duration").and_then(|v| v.as_i64()).unwrap_or(0);
        tracks.push(PlaylistTrack {
            playlist_id: playlist_id.clone(),
            position: tracks.len() as i64,
            source_track_id,
            raw_title: track_title.to_string(),
            clean_title: track_title.to_string(),
            artist,
            album: album_name.clone(),
            duration_ms,
            isrc: None,
            cover_art_url: cover_art.clone(),
        });
    }

    let playlist_record = ImportedPlaylist {
        id: playlist_id,
        platform: "spotify".to_string(),
        title,
        author,
        source_url: format!("https://open.spotify.com/{kind}/{id}"),
        cover_art_url: cover_art,
        snapshot_id: None,
        track_count: tracks.len() as i64,
        last_synced_at: Utc::now().timestamp(),
    };
    Ok((playlist_record, tracks))
}

fn parse_embed_track_entity(id: &str, entity: &serde_json::Value) -> Result<PlaylistTrack> {
    let title = entity
        .get("name")
        .or_else(|| entity.get("title"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("spotify embed track entity missing title"))?;
    let artist = entity
        .get("artists")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .or_else(|| {
            entity
                .get("subtitle")
                .and_then(|v| v.as_str())
                .map(|s| s.replace('\u{00a0}', " ").trim().to_string())
        })
        .unwrap_or_else(|| "Unknown Artist".to_string());
    let duration_ms = entity.get("duration").and_then(|v| v.as_i64()).unwrap_or(0);
    let cover_art = embed_cover_art(entity);
    Ok(PlaylistTrack {
        playlist_id: "direct_track".to_string(),
        position: 0,
        source_track_id: format!("spotify:track:{id}"),
        raw_title: title.clone(),
        clean_title: title,
        artist,
        album: None,
        duration_ms,
        isrc: None,
        cover_art_url: cover_art,
    })
}

// Internal Spotify API DTOs

#[derive(Debug, Deserialize)]
struct SpotifyArtist {
    name: String,
}

#[derive(Debug, Deserialize)]
struct SpotifyImage {
    url: String,
}

#[derive(Debug, Deserialize)]
struct SpotifyExternalIds {
    isrc: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SpotifyAlbumRef {
    name: String,
    #[serde(default)]
    images: Vec<SpotifyImage>,
}

#[derive(Debug, Deserialize)]
struct SpotifyTrackApi {
    id: String,
    name: String,
    duration_ms: i64,
    #[serde(default)]
    artists: Vec<SpotifyArtist>,
    album: Option<SpotifyAlbumRef>,
    external_ids: Option<SpotifyExternalIds>,
}

#[derive(Debug, Deserialize)]
struct SpotifyAlbumApi {
    name: String,
    total_tracks: usize,
    #[serde(default)]
    artists: Vec<SpotifyArtist>,
    #[serde(default)]
    images: Vec<SpotifyImage>,
}

#[derive(Debug, Deserialize)]
struct SpotifyTrackPage {
    total: usize,
    #[serde(default)]
    items: Vec<SpotifyTrackApi>,
}

#[derive(Debug, Deserialize)]
struct SpotifyPlaylistOwner {
    id: String,
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SpotifyPlaylistTrackItem {
    track: Option<SpotifyTrackApi>,
}

#[derive(Debug, Deserialize)]
struct SpotifyPlaylistTrackPage {
    total: usize,
    #[serde(default)]
    items: Vec<SpotifyPlaylistTrackItem>,
}

#[derive(Debug, Deserialize)]
struct SpotifyPlaylistApi {
    name: String,
    snapshot_id: String,
    owner: Option<SpotifyPlaylistOwner>,
    #[serde(default)]
    images: Vec<SpotifyImage>,
    tracks: SpotifyTracksSummary,
}

#[derive(Debug, Deserialize)]
struct SpotifyTracksSummary {
    total: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_spotify_urls_and_uris() {
        assert_eq!(
            parse_spotify_url("https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT?si=abc"),
            Some(SpotifyResource::Track("4cOdK2wGLETKBW3PvgPWqT".to_string()))
        );

        assert_eq!(
            parse_spotify_url("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"),
            Some(SpotifyResource::Playlist(
                "37i9dQZF1DXcBWIGoYBM5M".to_string()
            ))
        );

        assert_eq!(
            parse_spotify_url("https://open.spotify.com/album/4m2880jivSbbyEGAKfITCa"),
            Some(SpotifyResource::Album("4m2880jivSbbyEGAKfITCa".to_string()))
        );

        assert_eq!(
            parse_spotify_url("spotify:track:4cOdK2wGLETKBW3PvgPWqT"),
            Some(SpotifyResource::Track("4cOdK2wGLETKBW3PvgPWqT".to_string()))
        );

        assert_eq!(
            parse_spotify_url("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"),
            Some(SpotifyResource::Playlist(
                "37i9dQZF1DXcBWIGoYBM5M".to_string()
            ))
        );

        assert_eq!(parse_spotify_url("https://youtube.com/watch?v=123"), None);
    }

    #[test]
    fn test_parse_embed_next_data_playlist_and_track() {
        let playlist_html = r#"<html><head></head><body><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":{"name":"Today's Top Hits","subtitle":"Spotify","coverArt":{"sources":[{"url":"https://i.scdn.co/cover.jpg"}]},"trackList":[{"uri":"spotify:track:abc123","title":"the cure","subtitle":"Olivia\u00a0Rodrigo","duration":215000},{"uri":"spotify:track:def456","title":"Birds of a Feather","subtitle":"Billie Eilish","duration":210000}]}}}}}}</script></body></html>"#;
        let entity = extract_embed_entity(playlist_html).unwrap();
        let (pl, tracks) = parse_embed_collection_entity("playlist", "37i9dQZF1DXcBWIGoYBM5M", &entity).unwrap();
        assert_eq!(pl.title, "Today's Top Hits");
        assert_eq!(pl.author.as_deref(), Some("Spotify"));
        assert_eq!(pl.cover_art_url.as_deref(), Some("https://i.scdn.co/cover.jpg"));
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].clean_title, "the cure");
        assert_eq!(tracks[0].artist, "Olivia Rodrigo");
        assert_eq!(tracks[0].source_track_id, "spotify:track:abc123");
        assert_eq!(tracks[0].duration_ms, 215000);

        let track_html = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":{"name":"the cure","artists":[{"name":"Olivia Rodrigo"}],"duration":215000}}}}}}</script>"#;
        let track_entity = extract_embed_entity(track_html).unwrap();
        let track = parse_embed_track_entity("abc123", &track_entity).unwrap();
        assert_eq!(track.clean_title, "the cure");
        assert_eq!(track.artist, "Olivia Rodrigo");
        assert_eq!(track.duration_ms, 215000);
    }
}
