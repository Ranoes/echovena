use crate::lyrics::{
    paxsenix_ttml::{needs_inter_span_space, parse_apple_music_ttml},
    KaraokeLine, KaraokeTimeline, KaraokeWord, SyncType, VocalRole,
};
use anyhow::{anyhow, Context, Result};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

const AMLL_RAW_BASE: &str = "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/main";
const AMLL_INDEX_URL: &str =
    "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/main/metadata/raw-lyrics-index.jsonl";
const INDEX_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const SPICY_DEFAULT_BASE: &str = "https://api.spicylyrics.org";
const LASTWAVE_DEFAULT_BASE: &str = "https://clashgram.org";
const ECHOVENA_USER_AGENT: &str = "EchoVena/2.0 (https://github.com/Ranoes/echovena)";

static INDEX_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

fn index_lock() -> &'static tokio::sync::Mutex<()> {
    INDEX_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn strip_spotify_prefix(id: &str) -> &str {
    id.trim()
        .strip_prefix("spotify:track:")
        .unwrap_or_else(|| id.trim())
}

/// Lowercase, strip parentheticals/feat markers and punctuation for fuzzy AMLL index matching.
fn normalize_meta(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_paren = 0usize;
    for ch in s.chars() {
        match ch {
            '(' | '[' | '（' | '【' => in_paren += 1,
            ')' | ']' | '）' | '】' => in_paren = in_paren.saturating_sub(1),
            _ if in_paren > 0 => {}
            _ if ch.is_alphanumeric() => {
                for lc in ch.to_lowercase() {
                    out.push(lc);
                }
            }
            _ => {}
        }
    }
    out
}

fn extract_meta_values<'a>(entry: &'a Value, target_key: &str) -> Vec<&'a str> {
    let Some(arr) = entry.get("metadata").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut values = Vec::new();
    for pair in arr {
        let Some(items) = pair.as_array() else {
            continue;
        };
        if items.first().and_then(Value::as_str) != Some(target_key) {
            continue;
        }
        if let Some(vals) = items.get(1).and_then(Value::as_array) {
            for v in vals {
                if let Some(s) = v.as_str() {
                    values.push(s);
                }
            }
        }
    }
    values
}

/// Scans AMLL `raw-lyrics-index.jsonl` contents and picks the best (newest) matching `rawLyricFile`.
/// Priority: 1. ISRC exact match, 2. Spotify ID exact match, 3. normalized title + artist match.
pub fn find_amll_raw_lyric_file(
    index_jsonl: &str,
    title: &str,
    artist: &str,
    isrc: Option<&str>,
    spotify_id: Option<&str>,
) -> Option<String> {
    let isrc_norm = isrc.map(str::trim).filter(|s| !s.is_empty());
    let sp_norm = spotify_id
        .map(strip_spotify_prefix)
        .filter(|s| !s.is_empty());
    let title_norm = normalize_meta(title);
    let artist_norm = normalize_meta(artist);

    let mut isrc_match: Option<String> = None;
    let mut spotify_match: Option<String> = None;
    let mut title_artist_match: Option<String> = None;

    for line in index_jsonl.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(raw_file) = entry.get("rawLyricFile").and_then(Value::as_str) else {
            continue;
        };

        if let Some(target_isrc) = isrc_norm {
            if extract_meta_values(&entry, "isrc")
                .iter()
                .any(|v| v.trim().eq_ignore_ascii_case(target_isrc))
            {
                isrc_match = Some(raw_file.to_string());
                continue;
            }
        }

        if let Some(target_sp) = sp_norm {
            if extract_meta_values(&entry, "spotifyId")
                .iter()
                .any(|v| strip_spotify_prefix(v) == target_sp)
            {
                spotify_match = Some(raw_file.to_string());
                continue;
            }
        }

        if !title_norm.is_empty() && !artist_norm.is_empty() {
            let titles = extract_meta_values(&entry, "musicName");
            let title_ok = titles.iter().any(|t| normalize_meta(t) == title_norm);
            if title_ok {
                let artists = extract_meta_values(&entry, "artists");
                let artist_ok = artists.iter().any(|a| {
                    let an = normalize_meta(a);
                    !an.is_empty()
                        && (an == artist_norm
                            || artist_norm.contains(&an)
                            || an.contains(&artist_norm))
                });
                if artist_ok {
                    title_artist_match = Some(raw_file.to_string());
                }
            }
        }
    }

    isrc_match.or(spotify_match).or(title_artist_match)
}

fn amll_index_cache_path() -> Option<PathBuf> {
    crate::core::paths::app_cache_dir().map(|d| d.join("lyrics").join("amll-raw-lyrics-index.jsonl"))
}

pub struct AmllTtmlClient {
    client: reqwest::Client,
    base_url: String,
    index_url: String,
}

impl Default for AmllTtmlClient {
    fn default() -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_millis(8000))
                .user_agent("EchoVena/2.0 (https://github.com/Ranoes/echovena)")
                .build()
                .unwrap_or_default(),
            base_url: AMLL_RAW_BASE.to_string(),
            index_url: AMLL_INDEX_URL.to_string(),
        }
    }
}

impl AmllTtmlClient {
    async fn load_or_refresh_index(&self) -> Result<String> {
        let Some(cache_path) = amll_index_cache_path() else {
            let resp = self.client.get(&self.index_url).send().await?;
            return Ok(resp.error_for_status()?.text().await?);
        };

        let _guard = index_lock().lock().await;

        let is_fresh = std::fs::metadata(&cache_path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|mtime| SystemTime::now().duration_since(mtime).ok())
            .is_some_and(|age| age < INDEX_MAX_AGE);

        if is_fresh {
            if let Ok(content) = std::fs::read_to_string(&cache_path) {
                if !content.is_empty() {
                    return Ok(content);
                }
            }
        }

        match self.client.get(&self.index_url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let text = resp.text().await?;
                if !text.is_empty() {
                    if let Some(parent) = cache_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let tmp_path = cache_path.with_extension("jsonl.tmp");
                    if std::fs::write(&tmp_path, text.as_bytes()).is_ok() {
                        let _ = std::fs::rename(&tmp_path, &cache_path);
                    }
                    return Ok(text);
                }
            }
            _ => {}
        }

        std::fs::read_to_string(&cache_path)
            .context("failed loading cached AMLL raw-lyrics-index.jsonl")
    }

    pub async fn fetch_ttml(
        &self,
        title: &str,
        artist: &str,
        isrc: Option<&str>,
        spotify_id: Option<&str>,
    ) -> Result<KaraokeTimeline> {
        // 1. Direct Spotify ID fast path
        if let Some(sp_id) = spotify_id
            .map(strip_spotify_prefix)
            .filter(|s| !s.is_empty())
        {
            let url = format!("{}/spotify-lyrics/{}.ttml", self.base_url, sp_id);
            if let Ok(resp) = self.client.get(&url).send().await {
                if resp.status().is_success() {
                    if let Ok(xml) = resp.text().await {
                        if let Ok(tl) = parse_apple_music_ttml(&xml, "amll_ttml") {
                            return Ok(tl);
                        }
                    }
                }
            }
        }

        // 2. Cached raw-lyrics JSONL index lookup
        let index_text = self.load_or_refresh_index().await?;
        let raw_file = find_amll_raw_lyric_file(&index_text, title, artist, isrc, spotify_id)
            .ok_or_else(|| anyhow!("no AMLL TTML match for '{title}' by '{artist}'"))?;

        let url = format!("{}/raw-lyrics/{}", self.base_url, raw_file);
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .context("failed fetching AMLL TTML file")?;
        if !resp.status().is_success() {
            return Err(anyhow!("AMLL TTML raw fetch returned {}", resp.status()));
        }
        let xml = resp.text().await?;
        parse_apple_music_ttml(&xml, "amll_ttml")
    }
}

/// Parses a Spicy Lyrics `/v1/lyrics/{id}` JSON payload into a unified `KaraokeTimeline`.
pub fn parse_spicy_lyrics_json(json_str: &str, provider_name: &str) -> Result<KaraokeTimeline> {
    let root: Value = serde_json::from_str(json_str).context("invalid Spicy Lyrics JSON")?;
    let body = root.get("Body").unwrap_or(&root);
    let type_str = body
        .get("Type")
        .and_then(Value::as_str)
        .unwrap_or("Line");
    let content = body
        .get("Content")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("missing Body.Content array in Spicy Lyrics JSON"))?;

    let mut lines = Vec::new();
    let mut has_syllables = false;

    for item in content {
        let vocal_type = item.get("Type").and_then(Value::as_str).unwrap_or("Vocal");
        if vocal_type.eq_ignore_ascii_case("instrumental") {
            continue;
        }
        let is_bg = item
            .get("IsPartOfBackground")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || item
                .get("OppositeAligned")
                .and_then(Value::as_bool)
                .unwrap_or(false);

        let role = if item
            .get("OppositeAligned")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            VocalRole::Lead2
        } else if is_bg {
            VocalRole::Background
        } else {
            VocalRole::Lead1
        };

        if let Some(lead) = item.get("Lead") {
            if let Some((line, syl)) = parse_spicy_vocal(lead, role.clone()) {
                has_syllables |= syl;
                lines.push(line);
            }
        } else if let Some((line, syl)) = parse_spicy_vocal(item, role) {
            has_syllables |= syl;
            lines.push(line);
        }

        if let Some(bg_list) = item.get("Background").and_then(Value::as_array) {
            for bg in bg_list {
                if let Some((line, syl)) = parse_spicy_vocal(bg, VocalRole::Background) {
                    has_syllables |= syl;
                    lines.push(line);
                }
            }
        }
    }

    if lines.is_empty() {
        return Err(anyhow!("no lyric lines in Spicy Lyrics payload"));
    }

    let sync_type = match type_str {
        "Syllable" if has_syllables => SyncType::Syllable,
        "Static" => SyncType::Unsynced,
        _ if has_syllables => SyncType::Syllable,
        _ => SyncType::Line,
    };

    let mut timeline = KaraokeTimeline {
        provider: provider_name.to_string(),
        sync_type,
        lines,
        raw_elrc: None,
    };
    timeline.ensure_romanization();
    Ok(timeline)
}

fn parse_spicy_vocal(vocal: &Value, role: VocalRole) -> Option<(KaraokeLine, bool)> {
    let line_start = (vocal.get("StartTime").and_then(Value::as_f64).unwrap_or(0.0) * 1000.0) as i64;
    let line_end = (vocal.get("EndTime").and_then(Value::as_f64).unwrap_or(0.0) * 1000.0) as i64;

    if let Some(syllables) = vocal.get("Syllables").and_then(Value::as_array) {
        let mut words = Vec::with_capacity(syllables.len());
        let mut text = String::new();
        for s in syllables {
            let wt = s.get("Text").and_then(Value::as_str).unwrap_or("");
            let ws = (s.get("StartTime").and_then(Value::as_f64).unwrap_or(0.0) * 1000.0) as i64;
            let we = (s.get("EndTime").and_then(Value::as_f64).unwrap_or(0.0) * 1000.0) as i64;
            let is_part = s.get("IsPartOfWord").and_then(Value::as_bool).unwrap_or(false);
            let mut chunk = wt.to_string();
            if !is_part && !chunk.ends_with(char::is_whitespace) && !chunk.is_empty() {
                chunk.push(' ');
            }
            text.push_str(&chunk);
            words.push(KaraokeWord::new(&chunk, ws, we));
        }
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return None;
        }
        let start = words.first().map(|w| w.start_time_ms).unwrap_or(line_start);
        let end = words.last().map(|w| w.end_time_ms).unwrap_or(line_end);
        let is_syl = words.len() > 1;
        return Some((
            KaraokeLine {
                text: trimmed,
                start_time_ms: start,
                end_time_ms: end,
                words,
                vocal_role: role,
                romanization: None,
                translation: None,
            },
            is_syl,
        ));
    }

    let text = vocal.get("Text").and_then(Value::as_str)?.trim().to_string();
    if text.is_empty() {
        return None;
    }
    Some((
        KaraokeLine {
            text,
            start_time_ms: line_start,
            end_time_ms: line_end,
            words: Vec::new(),
            vocal_role: role,
            romanization: None,
            translation: None,
        },
        false,
    ))
}

pub struct SpicyLyricsClient {
    client: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
}

impl Default for SpicyLyricsClient {
    fn default() -> Self {
        let api_key = std::env::var("SPICY_LYRICS_API_KEY")
            .or_else(|_| std::env::var("ECHOVENA_SPICY_LYRICS_KEY"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_millis(6000))
                .user_agent("EchoVena/2.0 (https://github.com/Ranoes/echovena)")
                .build()
                .unwrap_or_default(),
            base_url: SPICY_DEFAULT_BASE.to_string(),
            api_key,
        }
    }
}

impl SpicyLyricsClient {
    pub fn has_key(&self) -> bool {
        self.api_key.is_some()
    }

    pub async fn fetch_lyrics(
        &self,
        spotify_id: Option<&str>,
        isrc: Option<&str>,
    ) -> Result<KaraokeTimeline> {
        let key = self
            .api_key
            .as_deref()
            .ok_or_else(|| anyhow!("no spicy-lyrics key configured"))?;

        let track_id = spotify_id
            .map(strip_spotify_prefix)
            .filter(|s| !s.is_empty())
            .or_else(|| isrc.map(str::trim).filter(|s| !s.is_empty()))
            .ok_or_else(|| anyhow!("spicy-lyrics requires a spotify track ID or ISRC"))?;

        let url = format!("{}/v1/lyrics/{}", self.base_url.trim_end_matches('/'), track_id);
        let resp = self
            .client
            .get(&url)
            .bearer_auth(key)
            .send()
            .await
            .context("failed sending spicy-lyrics request")?;

        if !resp.status().is_success() {
            return Err(anyhow!("spicy-lyrics returned status {}", resp.status()));
        }

        let text = resp.text().await?;
        if text.trim_start().starts_with('<') {
            parse_apple_music_ttml(&text, "spicy_lyrics")
        } else {
            parse_spicy_lyrics_json(&text, "spicy_lyrics")
        }
    }
}

/// Parses a Lastwave Lyrics API (`clashgram.org/v1/lyrics`) JSON payload into a `KaraokeTimeline`.
pub fn parse_lastwave_json(json_str: &str, provider_name: &str) -> Result<KaraokeTimeline> {
    let root: Value = serde_json::from_str(json_str).context("invalid Lastwave JSON")?;
    let raw_lines = root
        .get("lines")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("missing lines array in Lastwave JSON"))?;

    let mut lines = Vec::with_capacity(raw_lines.len());
    for item in raw_lines {
        let start_ms = item.get("start").and_then(Value::as_i64).unwrap_or(0);
        let end_ms = item.get("end").and_then(Value::as_i64).unwrap_or(start_ms);
        let is_bg = item.get("isBg").and_then(Value::as_bool).unwrap_or(false);
        let vocalist = item.get("vocalist").and_then(Value::as_str).unwrap_or("v1");
        let vocal_role = if vocalist == "v2" {
            VocalRole::Lead2
        } else if is_bg {
            VocalRole::Background
        } else {
            VocalRole::Lead1
        };

        let mut words: Vec<KaraokeWord> = Vec::new();
        let mut line_text = String::new();
        if let Some(raw_words) = item.get("words").and_then(Value::as_array) {
            for w in raw_words {
                let wt = w.get("text").and_then(Value::as_str).unwrap_or("");
                if wt.is_empty() {
                    continue;
                }
                let ws = w.get("start").and_then(Value::as_i64).unwrap_or(start_ms);
                let we = w.get("end").and_then(Value::as_i64).unwrap_or(ws);
                if let Some(prev) = words.last_mut() {
                    if needs_inter_span_space(&prev.text, wt) {
                        prev.text.push(' ');
                        line_text.push(' ');
                    }
                }
                line_text.push_str(wt);
                words.push(KaraokeWord::new(wt, ws, we));
            }
        }

        if line_text.trim().is_empty() {
            line_text = item
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
        } else {
            line_text = line_text.trim().to_string();
        }

        if line_text.is_empty() {
            continue;
        }

        lines.push(KaraokeLine {
            text: line_text,
            start_time_ms: start_ms,
            end_time_ms: end_ms,
            words,
            vocal_role,
            romanization: None,
            translation: None,
        });
    }

    if lines.is_empty() {
        return Err(anyhow!("no lyric lines in Lastwave payload"));
    }

    // Derive sync tier from actual parsed data rather than trusting top-level syncType.
    let sync_type = if lines.iter().any(|l| l.words.len() > 1) {
        SyncType::Syllable
    } else if lines.iter().any(|l| l.start_time_ms > 0 || l.end_time_ms > 0) {
        SyncType::Line
    } else {
        SyncType::Unsynced
    };

    let mut timeline = KaraokeTimeline {
        provider: provider_name.to_string(),
        sync_type,
        lines,
        raw_elrc: None,
    };
    timeline.ensure_romanization();
    Ok(timeline)
}

pub struct LastwaveLyricsClient {
    client: reqwest::Client,
    base_url: String,
}

impl Default for LastwaveLyricsClient {
    fn default() -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_millis(5000))
                .user_agent(ECHOVENA_USER_AGENT)
                .build()
                .unwrap_or_default(),
            base_url: LASTWAVE_DEFAULT_BASE.to_string(),
        }
    }
}

impl LastwaveLyricsClient {
    pub async fn fetch_lyrics(
        &self,
        title: &str,
        artist: &str,
        duration_sec: Option<i64>,
        isrc: Option<&str>,
        spotify_id: Option<&str>,
        youtube_id: Option<&str>,
    ) -> Result<KaraokeTimeline> {
        let url = format!("{}/v1/lyrics", self.base_url.trim_end_matches('/'));
        let clean_title = title.trim();
        if clean_title.is_empty() {
            return Err(anyhow!("title is empty for Lastwave lookup"));
        }
        let clean_artist = artist.trim();
        let has_artist = !clean_artist.is_empty() && clean_artist != "Unknown Artist";

        let mut query: Vec<(&str, String)> = vec![("title", clean_title.to_string())];
        if has_artist {
            query.push(("artist", clean_artist.to_string()));
        }
        if let Some(d) = duration_sec.filter(|&d| d > 0) {
            query.push(("duration", d.to_string()));
        }
        if let Some(code) = isrc.map(str::trim).filter(|s| !s.is_empty()) {
            query.push(("isrc", code.to_string()));
        }
        if let Some(sp) = spotify_id
            .map(strip_spotify_prefix)
            .filter(|s| !s.is_empty())
        {
            query.push(("spotify_id", sp.to_string()));
        }
        if let Some(yt) = youtube_id.map(str::trim).filter(|s| s.len() == 11) {
            query.push(("youtube_id", yt.to_string()));
        }

        let resp = self
            .client
            .get(&url)
            .query(&query)
            .send()
            .await
            .context("failed sending Lastwave request")?;

        if resp.status().is_success() {
            let text = resp.text().await?;
            return parse_lastwave_json(&text, "lastwave");
        }

        // Retry once with clean title + artist only if duration/ID params missed.
        if query.len() > usize::from(has_artist) + 1 {
            let mut simple: Vec<(&str, &str)> = vec![("title", clean_title)];
            if has_artist {
                simple.push(("artist", clean_artist));
            }
            let retry = self
                .client
                .get(&url)
                .query(&simple)
                .send()
                .await
                .context("failed sending Lastwave fallback request")?;
            if retry.status().is_success() {
                let text = retry.text().await?;
                return parse_lastwave_json(&text, "lastwave");
            }
            return Err(anyhow!("Lastwave returned status {}", retry.status()));
        }

        Err(anyhow!("Lastwave returned status {}", resp.status()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_amll_index_matching_priority_and_newest() {
        let sample = r#"
{"metadata":[["album",["Idol"]],["artists",["YOASOBI"]],["musicName",["Idol"]],["spotifyId",["sp123"]]],"rawLyricFile":"old.ttml"}
{"metadata":[["album",["Idol"]],["artists",["YOASOBI"]],["musicName",["Idol"]],["spotifyId",["sp123"]],["isrc",["JPXS82300011"]]],"rawLyricFile":"new_isrc.ttml"}
{"metadata":[["album",["Idol"]],["artists",["YOASOBI"]],["musicName",["Idol (English Ver.)"]]],"rawLyricFile":"title_alt.ttml"}
"#;
        // ISRC beats everything
        assert_eq!(
            find_amll_raw_lyric_file(sample, "Other", "Other", Some("jpxs82300011"), None),
            Some("new_isrc.ttml".to_string())
        );
        // Spotify ID picks newest matching line
        assert_eq!(
            find_amll_raw_lyric_file(sample, "Other", "Other", None, Some("spotify:track:sp123")),
            Some("new_isrc.ttml".to_string())
        );
        // Normalized title + artist picks newest matching line
        assert_eq!(
            find_amll_raw_lyric_file(sample, "Idol", "YOASOBI", None, None),
            Some("title_alt.ttml".to_string())
        );
        // Non-matching returns None
        assert_eq!(
            find_amll_raw_lyric_file(sample, "NoSuchSong", "Nobody", None, None),
            None
        );
    }

    #[test]
    fn test_parse_spicy_lyrics_syllable_and_static() {
        let syllable_json = r#"{
            "Status": 200,
            "Body": {
                "Type": "Syllable",
                "Content": [
                    {
                        "Type": "Vocal",
                        "Lead": {
                            "Syllables": [
                                {"Text": "Hel", "StartTime": 1.0, "EndTime": 1.3, "IsPartOfWord": true},
                                {"Text": "lo", "StartTime": 1.3, "EndTime": 1.6, "IsPartOfWord": false},
                                {"Text": "world", "StartTime": 1.7, "EndTime": 2.2, "IsPartOfWord": false}
                            ]
                        },
                        "Background": [
                            {
                                "StartTime": 2.0,
                                "EndTime": 2.5,
                                "Text": "(world)"
                            }
                        ]
                    }
                ]
            }
        }"#;

        let tl = parse_spicy_lyrics_json(syllable_json, "spicy_lyrics").unwrap();
        assert_eq!(tl.sync_type, SyncType::Syllable);
        assert_eq!(tl.provider, "spicy_lyrics");
        assert_eq!(tl.lines.len(), 2);
        assert_eq!(tl.lines[0].text, "Hello world");
        assert_eq!(tl.lines[0].words.len(), 3);
        assert_eq!(tl.lines[0].words[0].start_time_ms, 1000);
        assert_eq!(tl.lines[1].vocal_role, VocalRole::Background);

        let static_json = r#"{
            "Status": 200,
            "Body": {
                "Type": "Static",
                "Content": [
                    {"Type": "Vocal", "Text": "Line one"},
                    {"Type": "Vocal", "Text": "Line two"}
                ]
            }
        }"#;
        let static_tl = parse_spicy_lyrics_json(static_json, "spicy_lyrics").unwrap();
        assert_eq!(static_tl.sync_type, SyncType::Unsynced);
        assert_eq!(static_tl.lines.len(), 2);
    }

    #[test]
    fn test_parse_lastwave_word_and_line_only() {
        let word_json = r#"{
            "id": 40288872,
            "syncType": "word",
            "lines": [
                {
                    "start": 820,
                    "end": 3546,
                    "text": "Couldn'tbeathersmile",
                    "isBg": false,
                    "vocalist": "v1",
                    "words": [
                        {"text": "Couldn", "start": 820, "end": 914},
                        {"text": "'", "start": 914, "end": 929},
                        {"text": "t", "start": 929, "end": 945},
                        {"text": "beat", "start": 1002, "end": 1237},
                        {"text": "her", "start": 1274, "end": 1387},
                        {"text": "smile", "start": 1422, "end": 1596}
                    ]
                }
            ]
        }"#;
        let tl = parse_lastwave_json(word_json, "lastwave").unwrap();
        assert_eq!(tl.sync_type, SyncType::Syllable);
        assert_eq!(tl.lines[0].text, "Couldn't beat her smile");
        assert_eq!(tl.lines[0].words.len(), 6);

        let line_only_json = r#"{
            "id": 40570215,
            "syncType": "word",
            "lines": [
                {"start": 8630, "end": 12130, "text": "Now he's thinkin' 'bout me", "isBg": false},
                {"start": 12130, "end": 14390, "text": "Is it that sweet? I guess so", "isBg": false}
            ]
        }"#;
        let line_tl = parse_lastwave_json(line_only_json, "lastwave").unwrap();
        assert_eq!(line_tl.sync_type, SyncType::Line);
        assert_eq!(line_tl.lines.len(), 2);
    }
}
