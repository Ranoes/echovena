use crate::core::app::{DiscoverPlaylist, DiscoverShelf};
use crate::core::plugin_api::TrackInfo;
use crate::sources::lossless_relay::db::Database;
use crate::sources::lossless_relay::youtube_importer::YouTubeImporter;
use crate::sources::youtube_search::{InnerTubeClient, SearchScope};
use std::collections::{HashMap, HashSet};

pub struct PersonalizedDiscover {
  pub shelves: Vec<DiscoverShelf>,
  pub tracks_by_uri: HashMap<String, Vec<TrackInfo>>,
}

#[derive(Default)]
struct TasteProfile {
  top_artists: Vec<String>,
  seed_tracks: Vec<(String, String, Option<String>)>, // (title, artist, video_id)
  recent_titles: HashSet<String>,
}

fn load_taste_profile() -> TasteProfile {
  let mut artist_scores: HashMap<String, f64> = HashMap::new();
  let mut track_scores: HashMap<(String, String), (f64, Option<String>)> = HashMap::new();
  let mut recent_titles: HashSet<String> = HashSet::new();

  // 1. Recent listening history (`~/.local/share/echovena/listens.jsonl`)
  if let Some(data_dir) = crate::core::paths::app_data_dir() {
    let path = data_dir.join("listens.jsonl");
    if let Ok(text) = std::fs::read_to_string(&path) {
      let lines: Vec<&str> = text.lines().rev().take(120).collect();
      for (age_idx, line) in lines.into_iter().enumerate() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
          continue;
        };
        let title = v
          .get("track_name")
          .or_else(|| v.get("title"))
          .and_then(|x| x.as_str())
          .unwrap_or("")
          .trim()
          .to_string();
        let artist = v
          .get("artist_name")
          .or_else(|| v.get("artist"))
          .or_else(|| v.get("artists").and_then(|a| a.get(0)))
          .and_then(|x| x.as_str())
          .unwrap_or("")
          .trim()
          .to_string();
        let vid = v
          .get("video_id")
          .and_then(|x| x.as_str())
          .map(str::to_string)
          .or_else(|| {
            v.get("uri")
              .and_then(|x| x.as_str())
              .and_then(crate::infra::youtube::extract_youtube_video_id)
          });

        if !title.is_empty() {
          let weight = 1.0 + (120.0 - age_idx as f64) / 60.0;
          if age_idx < 15 {
            recent_titles.insert(title.to_lowercase());
          }
          if !artist.is_empty() && artist != "Unknown Artist" {
            *artist_scores.entry(artist.clone()).or_default() += weight;
          }
          let entry = track_scores
            .entry((title, artist))
            .or_insert((0.0, None));
          entry.0 += weight;
          if entry.1.is_none() {
            entry.1 = vid;
          }
        }
      }
    }
  }

  // 2. Favorites & downloaded library from SQLite
  if let Ok(db) = Database::open_default() {
    if let Ok(favs) = db.get_playlist_tracks("local:playlist:favorites") {
      for t in favs.into_iter().take(40) {
        if !t.artist.is_empty() && t.artist != "Unknown Artist" {
          *artist_scores.entry(t.artist.clone()).or_default() += 3.0;
        }
        let vid = crate::infra::youtube::extract_youtube_video_id(&t.source_track_id);
        let entry = track_scores
          .entry((t.clean_title, t.artist))
          .or_insert((0.0, None));
        entry.0 += 3.0;
        if entry.1.is_none() {
          entry.1 = vid;
        }
      }
    }
    if let Ok(dls) = db.list_downloaded_tracks() {
      for d in dls.into_iter().take(30) {
        if !d.artist.is_empty() && d.artist != "Unknown Artist" {
          *artist_scores.entry(d.artist.clone()).or_default() += 1.5;
        }
        let vid = crate::infra::youtube::extract_youtube_video_id(&d.source_track_id);
        let entry = track_scores
          .entry((d.title, d.artist))
          .or_insert((0.0, None));
        entry.0 += 1.5;
        if entry.1.is_none() {
          entry.1 = vid;
        }
      }
    }
  }

  let mut artists: Vec<(String, f64)> = artist_scores.into_iter().collect();
  artists.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
  let top_artists = artists.into_iter().take(4).map(|(a, _)| a).collect();

  type TrackScoreEntry = ((String, String), (f64, Option<String>));
  let mut tracks: Vec<TrackScoreEntry> = track_scores.into_iter().collect();
  tracks.sort_by(|a, b| {
    b.1 .0
      .partial_cmp(&a.1 .0)
      .unwrap_or(std::cmp::Ordering::Equal)
  });
  let seed_tracks = tracks
    .into_iter()
    .take(3)
    .map(|((title, artist), (_, vid))| (title, artist, vid))
    .collect();

  TasteProfile {
    top_artists,
    seed_tracks,
    recent_titles,
  }
}

fn dedup_tracks(tracks: Vec<TrackInfo>, seen: &mut HashSet<String>, limit: usize) -> Vec<TrackInfo> {
  let mut out = Vec::new();
  for t in tracks {
    let key = format!(
      "{}:{}",
      t.name.trim().to_lowercase(),
      t.artists.join(",").trim().to_lowercase()
    );
    if key.len() > 2 && seen.insert(key) {
      out.push(t);
      if out.len() >= limit {
        break;
      }
    }
  }
  out
}

async fn search_tracks(client: &InnerTubeClient, query: &str, limit: usize) -> Vec<TrackInfo> {
  client
    .search_full(query, SearchScope::Music)
    .await
    .map(|resp| {
      resp
        .items
        .into_iter()
        .filter(|i| i.video_id.is_some())
        .take(limit)
        .map(|i| i.to_track_info())
        .collect()
    })
    .unwrap_or_default()
}

/// Builds a Spotify/YouTube-style personalized discovery feed using local listening
/// history, Favorites, and InnerTube radio/search recommendations (zero API keys).
pub async fn build_personalized_discover(
  current_seed: Option<(String, String, String)>, // (video_id, title, artist)
) -> PersonalizedDiscover {
  let mut profile = load_taste_profile();
  if let Some((vid, title, artist)) = current_seed {
    if !title.is_empty() {
      profile
        .seed_tracks
        .insert(0, (title, artist.clone(), (!vid.is_empty()).then_some(vid)));
      if !artist.is_empty() && !profile.top_artists.contains(&artist) {
        profile.top_artists.insert(0, artist);
      }
    }
  }

  let importer = YouTubeImporter::new();
  let client = InnerTubeClient::new();
  let mut shelves: Vec<DiscoverShelf> = Vec::new();
  let mut tracks_by_uri: HashMap<String, Vec<TrackInfo>> = HashMap::new();
  let mut global_seen: HashSet<String> = HashSet::new();

  // Shelf 0: Mornye Server algorithmic recommendations (when configured & reachable)
  if let Some(mornye_tracks) = fetch_mornye_discover_tracks().await {
    let unique = dedup_tracks(mornye_tracks, &mut global_seen, 25);
    if !unique.is_empty() {
      let uri = "discover:mix:mornye".to_string();
      let shelf = DiscoverShelf {
        title: "Mornye Picks".to_string(),
        playlists: vec![DiscoverPlaylist {
          uri: uri.clone(),
          name: "Mornye Recommendations".to_string(),
          description: Some("Algorithmic picks from your Mornye server".to_string()),
          image_url: unique.first().and_then(|t| t.image_url.clone()),
        }],
      };
      tracks_by_uri.insert(uri, unique);
      shelves.push(shelf);
    }
  }

  // Shelf 1: Picked for you (radio from top seeds)
  if !profile.seed_tracks.is_empty() {
    let mut picked = Vec::new();
    let mut picked_playlists = Vec::new();

    for (idx, (title, artist, vid_opt)) in profile.seed_tracks.iter().take(2).enumerate() {
      let vid = if let Some(v) = vid_opt.clone() {
        Some(v)
      } else {
        let q = format!("{title} {artist}");
        client
          .search_full(&q, SearchScope::Music)
          .await
          .ok()
          .and_then(|r| r.items.into_iter().find_map(|i| i.video_id))
      };

      if let Some(vid) = vid {
        if let Ok(radio) = importer.fetch_youtube_radio_tracks(&vid).await {
          let filtered: Vec<TrackInfo> = radio
            .into_iter()
            .filter(|t| !profile.recent_titles.contains(&t.name.to_lowercase()))
            .collect();
          let unique = dedup_tracks(filtered, &mut global_seen, 20);
          if !unique.is_empty() {
            let uri = format!("discover:mix:seed{idx}");
            picked_playlists.push(DiscoverPlaylist {
              uri: uri.clone(),
              name: format!("More like {title}"),
              description: Some(format!("Radio inspired by {title} — {artist}")),
              image_url: unique.first().and_then(|t| t.image_url.clone()),
            });
            picked.extend(unique.iter().take(12).cloned());
            tracks_by_uri.insert(uri, unique);
          }
        }
      }
    }

    if !picked.is_empty() {
      let uri = "discover:mix:picked".to_string();
      picked_playlists.insert(
        0,
        DiscoverPlaylist {
          uri: uri.clone(),
          name: "Picked for you".to_string(),
          description: Some("Personalized mix from your listening history and Favorites".to_string()),
          image_url: picked.first().and_then(|t| t.image_url.clone()),
        },
      );
      tracks_by_uri.insert(uri, picked);
    }

    if !picked_playlists.is_empty() {
      shelves.push(DiscoverShelf {
        title: "Made for you".to_string(),
        playlists: picked_playlists,
      });
    }
  }

  // Shelf 2: Because you listened to <Artist>
  if !profile.top_artists.is_empty() {
    let mut artist_cards = Vec::new();
    for (idx, artist) in profile.top_artists.iter().take(2).enumerate() {
      let results = search_tracks(&client, artist, 18).await;
      let unique = dedup_tracks(results, &mut global_seen, 15);
      if !unique.is_empty() {
        let uri = format!("discover:mix:artist{idx}");
        artist_cards.push(DiscoverPlaylist {
          uri: uri.clone(),
          name: format!("{artist} Radio"),
          description: Some(format!("Because you listened to {artist}")),
          image_url: unique.first().and_then(|t| t.image_url.clone()),
        });
        tracks_by_uri.insert(uri, unique);
      }
    }
    if !artist_cards.is_empty() {
      shelves.push(DiscoverShelf {
        title: format!("Because you listened to {}", profile.top_artists[0]),
        playlists: artist_cards,
      });
    }
  }

  // Shelf 3: Trending & Mood mixes (always populated so Discover is rich for new users)
  let moods = [
    ("discover:mix:trending", "Trending Now", "Popular music trending right now", "top hits music 2026"),
    ("discover:mix:chill", "Chill & Focus", "Mellow beats and atmospheric tracks", "chill lo-fi indie mix"),
    ("discover:mix:energy", "Upbeat & Energy", "High-energy pop, rock, and electronic", "upbeat pop electronic hits"),
  ];
  let mut explore_cards = Vec::new();
  for (uri, name, desc, query) in moods {
    let results = search_tracks(&client, query, 18).await;
    if !results.is_empty() {
      explore_cards.push(DiscoverPlaylist {
        uri: uri.to_string(),
        name: name.to_string(),
        description: Some(desc.to_string()),
        image_url: results.first().and_then(|t| t.image_url.clone()),
      });
      tracks_by_uri.insert(uri.to_string(), results);
    }
  }
  if !explore_cards.is_empty() {
    shelves.push(DiscoverShelf {
      title: "Explore".to_string(),
      playlists: explore_cards,
    });
  }

  PersonalizedDiscover {
    shelves,
    tracks_by_uri,
  }
}

async fn fetch_mornye_discover_tracks() -> Option<Vec<TrackInfo>> {
  let registry = crate::config::providers::ProviderRegistry::load_or_create_default().ok()?;
  let cfg = registry
    .audio_providers
    .iter()
    .find(|p| p.enabled && p.provider_type == "mornye-rest-api")?;
  let candidates = cfg.candidate_urls();
  if candidates.is_empty() {
    return None;
  }
  let token = cfg
    .token_env
    .as_deref()
    .and_then(|name| std::env::var(name).ok())
    .filter(|s| !s.trim().is_empty());
  let client = crate::sources::lossless_relay::mornye_client::MornyeClient::connect(
    &candidates,
    token,
  )
  .await
  .ok()?;
  let recs = client.get_home_recommendations().await.ok()?;
  if recs.is_empty() {
    return None;
  }

  let db = Database::open_default().ok();
  let mut tracks = Vec::with_capacity(recs.len());
  for (idx, r) in recs.into_iter().enumerate() {
    let uri = if !r.external_url.trim().is_empty() {
      r.external_url.clone()
    } else if !r.isrc.is_empty() {
      format!("isrc:{}", r.isrc)
    } else {
      format!("mornye:rec:{}", r.id)
    };
    if !r.isrc.is_empty() {
      if let Some(ref db) = db {
        let _ = db.upsert_resolution(&crate::sources::lossless_relay::db::ResolutionEntry {
          source_track_id: uri.clone(),
          isrc: Some(r.isrc.clone()),
          qobuz_id: None,
          tidal_id: None,
          resolution_method: "mornye_discover".to_string(),
          match_confidence: 1.0,
          local_archive_path: None,
          resolved_at: chrono::Utc::now().timestamp(),
        });
      }
    }
    tracks.push(TrackInfo {
      generated_name: None,
      uri: Some(uri),
      name: r.title,
      artists: if r.artists.trim().is_empty() {
        Vec::new()
      } else {
        vec![r.artists]
      },
      album: r.album,
      duration_ms: r.duration_ms,
      id: Some(r.id),
      album_id: None,
      artist_refs: Vec::new(),
      is_playable: true,
      is_local: false,
      track_number: (idx + 1) as u32,
      explicit: r.is_explicit,
      image_url: r.cover_url,
      release_date: None,
    });
  }
  Some(tracks)
}
