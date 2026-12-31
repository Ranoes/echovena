use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_millis(1500);
const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_millis(2000);
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Basic server information returned by `GET /api/v1/info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MornyeInfo {
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub multiuser: Option<bool>,
    #[serde(default)]
    pub authenticated: Option<bool>,
}

/// Extension entry returned by `GET /api/v1/extensions`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MornyeExtension {
    #[serde(default, alias = "provider")]
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, alias = "installed")]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MornyeSearchTrack {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artists: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub isrc: String,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub track_number: u32,
    #[serde(default)]
    pub release_date: String,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub external_url: String,
    #[serde(default)]
    pub is_explicit: bool,
}

#[derive(Debug, Deserialize)]
struct MornyeSearchResponse {
    #[serde(default)]
    tracks: Vec<MornyeSearchTrack>,
}

/// Download job status returned by `POST /api/v1/downloads` and `GET /api/v1/downloads/{id}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MornyeDownloadJob {
    pub id: String,
    pub status: String,
    #[serde(default)]
    pub progress: Option<f64>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub files: Option<Vec<String>>,
}

impl MornyeDownloadJob {
    pub fn is_completed(&self) -> bool {
        matches!(
            self.status.to_ascii_lowercase().as_str(),
            "completed" | "done" | "finished" | "succeeded" | "success"
        )
    }

    pub fn is_failed(&self) -> bool {
        matches!(
            self.status.to_ascii_lowercase().as_str(),
            "failed" | "cancelled" | "canceled" | "error"
        )
    }
}

#[derive(Debug, Deserialize)]
struct ExtensionsWrapper {
    extensions: Vec<MornyeExtension>,
}

#[derive(Debug, Deserialize)]
struct ProvidersWrapper {
    providers: Vec<MornyeExtension>,
}

#[derive(Debug, Serialize)]
struct DownloadRequest<'a> {
    url: &'a str,
    quality: &'a str,
}

#[derive(Debug, Serialize)]
struct ResolveRequest<'a> {
    url: &'a str,
}

/// Probes candidate Mornye base URLs in order (e.g. LAN first, Tailscale fallback)
/// via `GET {url}/healthz` (which is exempt from `--web-token`).
pub async fn resolve_active_base_url(candidate_urls: &[String]) -> Result<String> {
    resolve_active_base_url_with_timeout(candidate_urls, DEFAULT_CONNECT_TIMEOUT, DEFAULT_PROBE_TIMEOUT).await
}

/// Probes candidate base URLs with configurable connect and total probe timeouts.
pub async fn resolve_active_base_url_with_timeout(
    candidate_urls: &[String],
    connect_timeout: Duration,
    probe_timeout: Duration,
) -> Result<String> {
    probe_urls(candidate_urls, "/healthz", connect_timeout, probe_timeout).await
}

/// Probes candidate OpenSubsonic/Mornye URLs in order: checks `/healthz` first, then
/// falls back to `/rest/ping.view?v=1.16.1&c=echovena&f=json` for non-Mornye Subsonic servers.
pub async fn resolve_subsonic_base_url(candidate_urls: &[String]) -> Result<String> {
    resolve_subsonic_base_url_with_timeout(candidate_urls, DEFAULT_CONNECT_TIMEOUT, DEFAULT_PROBE_TIMEOUT).await
}

/// Probes candidate Subsonic/Mornye URLs with configurable timeouts.
pub async fn resolve_subsonic_base_url_with_timeout(
    candidate_urls: &[String],
    connect_timeout: Duration,
    probe_timeout: Duration,
) -> Result<String> {
    if candidate_urls.is_empty() {
        return Err(anyhow!("no candidate Subsonic/Mornye base URLs configured"));
    }

    let client = Client::builder()
        .connect_timeout(connect_timeout)
        .timeout(probe_timeout)
        .build()
        .context("failed to build endpoint probe HTTP client")?;

    let mut tried = Vec::new();
    for raw in candidate_urls {
        let base = raw.trim().trim_end_matches('/');
        if base.is_empty() {
            continue;
        }
        tried.push(base.to_string());

        let health_url = format!("{base}/healthz");
        if let Ok(resp) = client.get(&health_url).send().await {
            if resp.status().is_success() {
                return Ok(base.to_string());
            }
        }

        let ping_url = format!("{base}/rest/ping.view?v=1.16.1&c=echovena&f=json");
        if let Ok(resp) = client.get(&ping_url).send().await {
            if resp.status().is_success() {
                return Ok(base.to_string());
            }
        }
    }

    Err(anyhow!(
        "no Subsonic/Mornye server reachable (tried: {})",
        tried.join(", ")
    ))
}

async fn probe_urls(
    candidate_urls: &[String],
    path: &str,
    connect_timeout: Duration,
    probe_timeout: Duration,
) -> Result<String> {
    if candidate_urls.is_empty() {
        return Err(anyhow!("no candidate Mornye base URLs configured"));
    }

    let client = Client::builder()
        .connect_timeout(connect_timeout)
        .timeout(probe_timeout)
        .build()
        .context("failed to build Mornye probe HTTP client")?;

    let mut tried = Vec::new();
    for raw in candidate_urls {
        let base = raw.trim().trim_end_matches('/');
        if base.is_empty() {
            continue;
        }
        tried.push(base.to_string());

        let probe_url = format!("{base}{path}");
        if let Ok(resp) = client.get(&probe_url).send().await {
            if resp.status().is_success() {
                return Ok(base.to_string());
            }
        }
    }

    Err(anyhow!(
        "no Mornye server reachable at {} (tried: {})",
        path,
        tried.join(", ")
    ))
}

/// Client for a self-hosted Mornye-Python server's versioned `/api/v1` REST API.
#[derive(Clone)]
pub struct MornyeClient {
    client: Client,
    base_url: String,
    web_token: Option<String>,
}

impl MornyeClient {
    /// Creates a new client targeting a resolved `base_url` with an optional `--web-token`.
    pub fn new(base_url: impl Into<String>, web_token: Option<String>) -> Self {
        let client = Client::builder()
            .connect_timeout(DEFAULT_CONNECT_TIMEOUT)
            .timeout(DEFAULT_REQUEST_TIMEOUT)
            .build()
            .unwrap_or_else(|_| Client::new());

        let token = web_token.and_then(|t| {
            let trimmed = t.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        });

        Self {
            client,
            base_url: base_url.into().trim().trim_end_matches('/').to_string(),
            web_token: token,
        }
    }

    /// Resolves the first reachable base URL from `candidate_urls` and constructs a client.
    pub async fn connect(
        candidate_urls: &[String],
        web_token: Option<String>,
    ) -> Result<Self> {
        let active_url = resolve_active_base_url(candidate_urls).await?;
        Ok(Self::new(active_url, web_token))
    }

    /// Returns the active base URL currently targeted by this client.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if let Some(ref token) = self.web_token {
            req.query(&[("token", token.as_str())])
        } else {
            req
        }
    }

    /// `GET /api/v1/info`
    pub async fn get_info(&self) -> Result<MornyeInfo> {
        let url = format!("{}/api/v1/info", self.base_url);
        let resp = self
            .apply_auth(self.client.get(&url))
            .send()
            .await
            .with_context(|| format!("failed GET {}", url))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(anyhow!("Mornye /api/v1/info returned HTTP {}", status));
        }
        resp.json::<MornyeInfo>()
            .await
            .context("failed to parse Mornye /api/v1/info JSON")
    }

    /// `GET /api/v1/extensions` — defensively handles both a raw JSON array and `{"extensions": [...]}`.
    pub async fn get_extensions(&self) -> Result<Vec<MornyeExtension>> {
        let url = format!("{}/api/v1/extensions", self.base_url);
        let resp = self
            .apply_auth(self.client.get(&url))
            .send()
            .await
            .with_context(|| format!("failed GET {}", url))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(anyhow!("Mornye /api/v1/extensions returned HTTP {}", status));
        }

        let body = resp
            .text()
            .await
            .context("failed reading Mornye /api/v1/extensions response body")?;

        if let Ok(list) = serde_json::from_str::<Vec<MornyeExtension>>(&body) {
            return Ok(list);
        }
        if let Ok(wrapper) = serde_json::from_str::<ExtensionsWrapper>(&body) {
            return Ok(wrapper.extensions);
        }
        if let Ok(wrapper) = serde_json::from_str::<ProvidersWrapper>(&body) {
            return Ok(wrapper.providers);
        }

        Err(anyhow!(
            "failed to parse Mornye /api/v1/extensions payload as array or wrapper object"
        ))
    }

    /// `GET /api/v1/search?q=...&limit=...` — searches Spotify/Mornye catalog without needing the web dashboard.
    pub async fn search_catalog_tracks(&self, query: &str, limit: usize) -> Result<Vec<MornyeSearchTrack>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let endpoint = format!("{}/api/v1/search", self.base_url);
        let limit_str = limit.clamp(1, 50).to_string();
        let resp = self
            .apply_auth(
                self.client
                    .get(&endpoint)
                    .query(&[("q", trimmed), ("limit", limit_str.as_str())]),
            )
            .send()
            .await
            .with_context(|| format!("failed GET {}", endpoint))?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Mornye /api/v1/search returned HTTP {}: {}",
                status,
                body
            ));
        }

        let body = resp
            .text()
            .await
            .context("failed reading Mornye /api/v1/search response body")?;
        if let Ok(wrapped) = serde_json::from_str::<MornyeSearchResponse>(&body) {
            return Ok(wrapped.tracks);
        }
        if let Ok(list) = serde_json::from_str::<Vec<MornyeSearchTrack>>(&body) {
            return Ok(list);
        }
        Err(anyhow!("failed to parse Mornye /api/v1/search response JSON"))
    }

    /// `POST /api/get_home_recommendations` — fetches algorithmic recommendations from the Mornye server.
    pub async fn get_home_recommendations(&self) -> Result<Vec<MornyeSearchTrack>> {
        let endpoint = format!("{}/api/get_home_recommendations", self.base_url);
        let resp = self
            .apply_auth(
                self.client
                    .post(&endpoint)
                    .timeout(Duration::from_secs(4))
                    .json(&serde_json::json!({})),
            )
            .send()
            .await
            .with_context(|| format!("failed POST {}", endpoint))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(anyhow!("Mornye home recommendations returned HTTP {}", status));
        }

        let value: serde_json::Value = resp
            .json()
            .await
            .context("failed parsing Mornye home recommendations JSON")?;
        Ok(parse_mornye_recommendation_tracks(&value))
    }

    /// `POST /api/v1/downloads` — expects `202 Accepted` (or `200 OK`) with a download job object.
    pub async fn submit_download(&self, url: &str, quality: &str) -> Result<MornyeDownloadJob> {
        let endpoint = format!("{}/api/v1/downloads", self.base_url);
        let resp = self
            .apply_auth(self.client.post(&endpoint).json(&DownloadRequest { url, quality }))
            .send()
            .await
            .with_context(|| format!("failed POST {}", endpoint))?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Mornye /api/v1/downloads returned HTTP {}: {}",
                status,
                body
            ));
        }

        resp.json::<MornyeDownloadJob>()
            .await
            .context("failed to parse Mornye download job response")
    }

    /// `GET /api/v1/downloads/{job_id}`
    pub async fn get_download_job(&self, job_id: &str) -> Result<MornyeDownloadJob> {
        let endpoint = format!("{}/api/v1/downloads/{}", self.base_url, job_id);
        let resp = self
            .apply_auth(self.client.get(&endpoint))
            .send()
            .await
            .with_context(|| format!("failed GET {}", endpoint))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(anyhow!(
                "Mornye /api/v1/downloads/{} returned HTTP {}",
                job_id,
                status
            ));
        }

        resp.json::<MornyeDownloadJob>()
            .await
            .context("failed to parse Mornye download job status")
    }

    /// Polls `GET /api/v1/downloads/{job_id}` until the job finishes or `max_wait` elapses.
    pub async fn wait_for_download(
        &self,
        job_id: &str,
        poll_interval: Duration,
        max_wait: Duration,
    ) -> Result<MornyeDownloadJob> {
        let deadline = Instant::now() + max_wait;
        loop {
            let job = self.get_download_job(job_id).await?;
            if job.is_completed() {
                return Ok(job);
            }
            if job.is_failed() {
                let reason = job.error.as_deref().unwrap_or("unknown error");
                return Err(anyhow!("Mornye download job {} {}: {}", job.id, job.status, reason));
            }
            if Instant::now() >= deadline {
                return Err(anyhow!(
                    "Mornye download job {} timed out after {:?} (last status: {})",
                    job.id,
                    max_wait,
                    job.status
                ));
            }
            tokio::time::sleep(poll_interval).await;
        }
    }

    /// `POST /api/v1/resolve` — resolves a URL into track metadata without downloading.
    pub async fn resolve_url(&self, target_url: &str) -> Result<serde_json::Value> {
        let endpoint = format!("{}/api/v1/resolve", self.base_url);
        let resp = self
            .apply_auth(
                self.client
                    .post(&endpoint)
                    .json(&ResolveRequest { url: target_url }),
            )
            .send()
            .await
            .with_context(|| format!("failed POST {}", endpoint))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(anyhow!("Mornye /api/v1/resolve returned HTTP {}", status));
        }
        resp.json::<serde_json::Value>()
            .await
            .context("failed to parse Mornye /api/v1/resolve JSON")
    }

    /// `GET /api/v1/search?q=...` — searches Spotify tracks through Mornye.
    pub async fn search_tracks(&self, query: &str) -> Result<serde_json::Value> {
        let endpoint = format!("{}/api/v1/search", self.base_url);
        let resp = self
            .apply_auth(self.client.get(&endpoint).query(&[("q", query)]))
            .send()
            .await
            .with_context(|| format!("failed GET {}", endpoint))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(anyhow!("Mornye /api/v1/search returned HTTP {}", status));
        }
        resp.json::<serde_json::Value>()
            .await
            .context("failed to parse Mornye /api/v1/search JSON")
    }
}

fn value_to_mornye_track(v: &serde_json::Value) -> Option<MornyeSearchTrack> {
    let title = v
        .get("title")
        .or_else(|| v.get("name"))
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();
    let id = v
        .get("id")
        .or_else(|| v.get("track_id"))
        .and_then(|x| {
            x.as_str()
                .map(str::to_string)
                .or_else(|| x.as_i64().map(|n| n.to_string()))
        })
        .unwrap_or_else(|| title.clone());
    let artists = v
        .get("artists")
        .or_else(|| v.get("artist"))
        .map(|a| {
            if let Some(s) = a.as_str() {
                s.to_string()
            } else if let Some(arr) = a.as_array() {
                arr.iter()
                    .filter_map(|el| el.as_str().or_else(|| el.get("name").and_then(|n| n.as_str())))
                    .collect::<Vec<_>>()
                    .join(", ")
            } else {
                String::new()
            }
        })
        .unwrap_or_default();
    let album = v
        .get("album")
        .and_then(|a| a.as_str().or_else(|| a.get("name").and_then(|n| n.as_str())))
        .unwrap_or("")
        .to_string();
    let isrc = v
        .get("isrc")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let duration_ms = v
        .get("duration_ms")
        .and_then(|x| x.as_u64())
        .or_else(|| v.get("duration").and_then(|x| x.as_u64()).map(|s| s * 1000))
        .unwrap_or(0);
    let cover_url = v
        .get("cover_url")
        .or_else(|| v.get("cover"))
        .or_else(|| v.get("thumbnail"))
        .and_then(|x| x.as_str())
        .map(str::to_string);
    let external_url = v
        .get("external_url")
        .or_else(|| v.get("url"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();

    Some(MornyeSearchTrack {
        id,
        title,
        artists,
        album,
        isrc,
        duration_ms,
        track_number: 0,
        release_date: String::new(),
        cover_url,
        external_url,
        is_explicit: false,
    })
}

fn collect_recommendation_tracks(value: &serde_json::Value, out: &mut Vec<MornyeSearchTrack>) {
    match value {
        serde_json::Value::Array(arr) => {
            for item in arr {
                if let Some(t) = value_to_mornye_track(item) {
                    out.push(t);
                } else {
                    collect_recommendation_tracks(item, out);
                }
            }
        }
        serde_json::Value::Object(map) => {
            for key in ["tracks", "items", "recommendations", "sections", "shelves", "cards", "data"] {
                if let Some(child) = map.get(key) {
                    collect_recommendation_tracks(child, out);
                }
            }
        }
        _ => {}
    }
}

fn parse_mornye_recommendation_tracks(value: &serde_json::Value) -> Vec<MornyeSearchTrack> {
    let mut out = Vec::new();
    collect_recommendation_tracks(value, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn http_response(status: &str, content_type: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[tokio::test]
    async fn test_failover_lan_refused_to_tailscale_healthz() {
        // Reserve a port then immediately drop it so connections to the "LAN" URL fail.
        let dead_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_addr = dead_listener.local_addr().unwrap();
        drop(dead_listener);
        let lan_url = format!("http://{}", dead_addr);

        let ts_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ts_addr = ts_listener.local_addr().unwrap();
        let ts_url = format!("http://{}", ts_addr);

        let server = tokio::spawn(async move {
            let (mut stream, _) = ts_listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            assert!(req.starts_with("GET /healthz "));
            let resp = http_response("200 OK", "application/json", r#"{"ok":true}"#);
            stream.write_all(resp.as_bytes()).await.unwrap();
        });

        let active = resolve_active_base_url(&[lan_url, ts_url.clone()])
            .await
            .unwrap();
        assert_eq!(active, ts_url);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn test_submit_and_wait_for_download_forwards_token() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{}", addr);

        let server = tokio::spawn(async move {
            // 1. POST /api/v1/downloads?token=secret-tok -> 202 Accepted
            let (mut s1, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let n = s1.read(&mut buf).await.unwrap();
            let req1 = String::from_utf8_lossy(&buf[..n]);
            assert!(req1.starts_with("POST /api/v1/downloads?token=secret-tok "));
            assert!(req1.contains("\"quality\":\"LOSSLESS\""));
            let resp1 = http_response(
                "202 Accepted",
                "application/json",
                r#"{"id":"job-42","status":"queued"}"#,
            );
            s1.write_all(resp1.as_bytes()).await.unwrap();

            // 2. First poll -> running
            let (mut s2, _) = listener.accept().await.unwrap();
            let mut buf2 = [0u8; 1024];
            let n2 = s2.read(&mut buf2).await.unwrap();
            let req2 = String::from_utf8_lossy(&buf2[..n2]);
            assert!(req2.starts_with("GET /api/v1/downloads/job-42?token=secret-tok "));
            let resp2 = http_response(
                "200 OK",
                "application/json",
                r#"{"id":"job-42","status":"running","progress":0.5}"#,
            );
            s2.write_all(resp2.as_bytes()).await.unwrap();

            // 3. Second poll -> completed
            let (mut s3, _) = listener.accept().await.unwrap();
            let mut buf3 = [0u8; 1024];
            let n3 = s3.read(&mut buf3).await.unwrap();
            let req3 = String::from_utf8_lossy(&buf3[..n3]);
            assert!(req3.starts_with("GET /api/v1/downloads/job-42?token=secret-tok "));
            let resp3 = http_response(
                "200 OK",
                "application/json",
                r#"{"id":"job-42","status":"completed","progress":1.0,"files":["/downloads/song.flac"]}"#,
            );
            s3.write_all(resp3.as_bytes()).await.unwrap();
        });

        let client = MornyeClient::new(base_url, Some("secret-tok".to_string()));
        let submitted = client
            .submit_download("https://open.spotify.com/track/abc", "LOSSLESS")
            .await
            .unwrap();
        assert_eq!(submitted.id, "job-42");
        assert_eq!(submitted.status, "queued");

        let finished = client
            .wait_for_download("job-42", Duration::from_millis(10), Duration::from_secs(2))
            .await
            .unwrap();
        assert!(finished.is_completed());
        assert_eq!(
            finished.files.as_deref(),
            Some(&["/downloads/song.flac".to_string()][..])
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn test_get_info_and_extensions_array_and_wrapper() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{}", addr);

        let server = tokio::spawn(async move {
            // /api/v1/info
            let (mut s1, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = s1.read(&mut buf).await.unwrap();
            let resp1 = http_response(
                "200 OK",
                "application/json",
                r#"{"version":"4.1.0","multiuser":false,"authenticated":true}"#,
            );
            s1.write_all(resp1.as_bytes()).await.unwrap();

            // /api/v1/extensions (array)
            let (mut s2, _) = listener.accept().await.unwrap();
            let _ = s2.read(&mut buf).await.unwrap();
            let resp2 = http_response(
                "200 OK",
                "application/json",
                r#"[{"id":"tidal-web","name":"Tidal","enabled":true,"status":"ok"}]"#,
            );
            s2.write_all(resp2.as_bytes()).await.unwrap();

            // /api/v1/extensions (wrapper object)
            let (mut s3, _) = listener.accept().await.unwrap();
            let _ = s3.read(&mut buf).await.unwrap();
            let resp3 = http_response(
                "200 OK",
                "application/json",
                r#"{"extensions":[{"id":"qobuz-web","name":"Qobuz","enabled":true}]}"#,
            );
            s3.write_all(resp3.as_bytes()).await.unwrap();

            // /api/v1/extensions (live Mornye v2.4.7 providers wrapper)
            let (mut s4, _) = listener.accept().await.unwrap();
            let _ = s4.read(&mut buf).await.unwrap();
            let resp4 = http_response(
                "200 OK",
                "application/json",
                r#"{"providers":[{"provider":"ext:tidal-web","version":"1.2.26","installed":true}],"totals":{"extensions":1}}"#,
            );
            s4.write_all(resp4.as_bytes()).await.unwrap();
        });

        let client = MornyeClient::new(base_url, None);
        let info = client.get_info().await.unwrap();
        assert_eq!(info.version.as_deref(), Some("4.1.0"));
        assert_eq!(info.multiuser, Some(false));
        assert_eq!(info.authenticated, Some(true));

        let exts_arr = client.get_extensions().await.unwrap();
        assert_eq!(exts_arr.len(), 1);
        assert_eq!(exts_arr[0].id, "tidal-web");

        let exts_wrap = client.get_extensions().await.unwrap();
        assert_eq!(exts_wrap.len(), 1);
        assert_eq!(exts_wrap[0].id, "qobuz-web");

        let exts_providers = client.get_extensions().await.unwrap();
        assert_eq!(exts_providers.len(), 1);
        assert_eq!(exts_providers[0].id, "ext:tidal-web");
        assert_eq!(exts_providers[0].enabled, Some(true));
        assert_eq!(exts_providers[0].version.as_deref(), Some("1.2.26"));

        server.await.unwrap();
    }

    #[tokio::test]
    async fn test_search_tracks_parses_live_mornye_schema() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{}", addr);

        let server = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let n = s.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            assert!(req.starts_with("GET /api/v1/search?"));
            assert!(req.contains("q=espresso"));
            assert!(req.contains("token=tok"));
            let resp = http_response(
                "200 OK",
                "application/json",
                r#"{"tracks":[{"id":"1QUyotJH8XoTEan8aZdsiV","title":"Espresso","artists":"Sabrina Carpenter","album":"Short n' Sweet","isrc":"","duration_ms":175459,"track_number":0,"release_date":"","cover_url":"https://i.scdn.co/cover.jpg","external_url":"https://open.spotify.com/track/1QUyotJH8XoTEan8aZdsiV","is_explicit":false}]}"#,
            );
            s.write_all(resp.as_bytes()).await.unwrap();
        });

        let client = MornyeClient::new(base_url, Some("tok".to_string()));
        let tracks = client.search_catalog_tracks("espresso", 20).await.unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "Espresso");
        assert_eq!(tracks[0].artists, "Sabrina Carpenter");
        assert_eq!(
            tracks[0].external_url,
            "https://open.spotify.com/track/1QUyotJH8XoTEan8aZdsiV"
        );
        server.await.unwrap();
    }
}
