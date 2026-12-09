//! GitHub Releases provider normalized to `Release`.

use serde::Deserialize;

use crate::{
    domain::version::ProductVersion,
    error::{AppError, AppResult},
};

#[derive(Debug, Clone)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Minisign signature shipped inline (Tauri updater manifests), base64.
    pub signature: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: ProductVersion,
    pub prerelease: bool,
    pub date: Option<String>,
    pub notes: Option<String>,
    pub url: String,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn asset(&self, pred: impl Fn(&str) -> bool) -> Option<&Asset> {
        self.assets.iter().find(|a| pred(&a.name))
    }

    pub fn asset_named(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<String>,
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Clone)]
pub struct GitHubReleases {
    pub api_base: String,
    /// `owner/repo`.
    pub repo: String,
}

impl GitHubReleases {
    pub fn from_slug(repo: &str) -> Self {
        Self { api_base: "https://api.github.com".into(), repo: repo.into() }
    }

    /// Newest release for the channel: `stable` excludes prereleases, `nightly` includes them.
    pub async fn latest(&self, client: &reqwest::Client, channel: &str) -> AppResult<Option<Release>> {
        let url = format!("{}/repos/{}/releases?per_page=30", self.api_base, self.repo);
        let Some(body) = cached_get(client, &url).await? else {
            return Ok(None);
        };
        let releases: Vec<GhRelease> = serde_json::from_str(&body)?;
        Ok(pick(releases, channel))
    }
}

/// Unauthenticated GitHub API calls are limited to 60 per hour. Responses are cached per URL:
/// reused as-is for a few minutes, then revalidated with `If-None-Match` (a 304 does not count
/// against the limit), and served stale when the limit is reached.
struct CacheEntry {
    etag: Option<String>,
    body: String,
    fetched: std::time::Instant,
}

const FRESH_FOR: std::time::Duration = std::time::Duration::from_secs(10 * 60);

fn cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, CacheEntry>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, CacheEntry>>> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Optional token from the environment (`GITHUB_TOKEN` or `GH_TOKEN`) raises the limit to 5000/h.
fn token() -> Option<String> {
    ["GITHUB_TOKEN", "GH_TOKEN"].iter().find_map(|k| std::env::var(k).ok()).filter(|t| !t.trim().is_empty())
}

/// GET with caching; `None` when the resource does not exist.
async fn cached_get(client: &reqwest::Client, url: &str) -> AppResult<Option<String>> {
    let (etag, stale) = {
        let map = cache().lock().unwrap_or_else(|e| e.into_inner());
        match map.get(url) {
            Some(e) if e.fetched.elapsed() < FRESH_FOR => return Ok(Some(e.body.clone())),
            Some(e) => (e.etag.clone(), Some(e.body.clone())),
            None => (None, None),
        }
    };
    let mut req = client.get(url).header("Accept", "application/vnd.github+json");
    if let Some(tag) = &etag {
        req = req.header("If-None-Match", tag);
    }
    if let Some(t) = token() {
        req = req.bearer_auth(t.trim());
    }
    let res = req.send().await?;
    let status = res.status();
    let store = |etag: Option<String>, body: &str| {
        cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(url.to_string(), CacheEntry { etag, body: body.to_string(), fetched: std::time::Instant::now() });
    };
    if status == reqwest::StatusCode::NOT_MODIFIED {
        if let Some(body) = stale {
            store(etag, &body);
            return Ok(Some(body));
        }
    }
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let limited = status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || (status == reqwest::StatusCode::FORBIDDEN && res.headers().get("x-ratelimit-remaining").is_some_and(|v| v == "0"));
    if limited {
        if let Some(body) = stale {
            return Ok(Some(body));
        }
        let reset = res
            .headers()
            .get("x-ratelimit-reset")
            .and_then(|v| v.to_str().ok()?.parse::<i64>().ok())
            .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
            .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string());
        let message = match reset {
            Some(at) => format!("GitHub limits update checks; try again after {at}"),
            None => "GitHub limits update checks; try again later".into(),
        };
        return Err(AppError::new(crate::error::ErrorCode::NetworkError, message));
    }
    let res = res.error_for_status()?;
    let new_etag = res.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_string);
    let body = res.text().await?;
    store(new_etag, &body);
    Ok(Some(body))
}

/// Tauri updater manifest (`latest.json`): `{ version, notes, pub_date, platforms: { key: { url, signature } } }`.
#[derive(Deserialize)]
struct Manifest {
    version: String,
    notes: Option<String>,
    pub_date: Option<String>,
    #[serde(default)]
    platforms: std::collections::HashMap<String, ManifestPlatform>,
}

#[derive(Deserialize)]
struct ManifestPlatform {
    url: String,
    signature: String,
}

/// Tauri manifest key prefix for this system (`windows-x86_64`, `linux-aarch64`, `darwin-aarch64`):
/// every bundle for it (`-nsis`, `-appimage`, `-app`, …) becomes an asset; the installer's
/// asset suffix then picks one.
fn platform_prefix() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    format!("{os}-{}", std::env::consts::ARCH)
}

pub async fn tauri_manifest(client: &reqwest::Client, url: &str, page: &str) -> AppResult<Option<Release>> {
    let res = client.get(url).send().await?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let m: Manifest = res.error_for_status()?.json().await?;
    Ok(from_manifest(m, page, &platform_prefix()))
}

fn from_manifest(m: Manifest, page: &str, prefix: &str) -> Option<Release> {
    let version = ProductVersion::parse(&m.version)?;
    let mut keys: Vec<&String> =
        m.platforms.keys().filter(|k| *k == prefix || k.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('-'))).collect();
    keys.sort();
    let mut assets: Vec<Asset> = keys
        .into_iter()
        .map(|k| &m.platforms[k])
        .map(|p| Asset {
            name: p.url.rsplit('/').next().unwrap_or_default().replace("%2B", "+"),
            url: p.url.clone(),
            size: 0,
            signature: Some(p.signature.clone()),
        })
        .collect();
    // `darwin-aarch64` and `darwin-aarch64-app` usually name the same file.
    assets.dedup_by(|a, b| a.url == b.url);
    Some(Release {
        prerelease: version.is_prerelease(),
        version,
        date: m.pub_date,
        notes: m.notes.filter(|n| !n.trim().is_empty()),
        url: page.to_string(),
        assets,
    })
}

fn pick(releases: Vec<GhRelease>, channel: &str) -> Option<Release> {
    let include_pre = channel == "nightly";
    releases
        .into_iter()
        .filter(|r| !r.draft && (include_pre || !r.prerelease))
        .filter_map(|r| {
            let version = ProductVersion::parse(&r.tag_name)?;
            Some(Release {
                prerelease: r.prerelease || version.is_prerelease(),
                version,
                date: r.published_at,
                notes: r.body.filter(|b| !b.trim().is_empty()),
                url: r.html_url,
                assets: r
                    .assets
                    .into_iter()
                    .map(|a| Asset { name: a.name, url: a.browser_download_url, size: a.size, signature: None })
                    .collect(),
            })
        })
        .filter(|r| include_pre || !r.prerelease)
        .max_by(|a, b| a.version.cmp(&b.version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{
        matchers::{method, path},
        Mock, MockServer, ResponseTemplate,
    };

    fn body() -> serde_json::Value {
        serde_json::json!([
            { "tag_name": "v0.1.59-nightly.20261207", "prerelease": true, "html_url": "https://x/n", "published_at": "2026-12-07T00:00:00Z",
              "assets": [{ "name": "OpenIDEA_0.1.59-nightly.20261207_x64-setup.exe", "browser_download_url": "https://x/a", "size": 1 }] },
            { "tag_name": "v0.1.58", "prerelease": false, "html_url": "https://x/58", "body": "Notes 58", "assets": [] },
            { "tag_name": "v0.1.9", "prerelease": false, "html_url": "https://x/9", "assets": [] },
            { "tag_name": "v0.2.0", "draft": true, "html_url": "https://x/d", "assets": [] }
        ])
    }

    #[tokio::test]
    async fn picks_latest_per_channel() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/o/r/releases"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body()))
            .mount(&server)
            .await;
        let gh = GitHubReleases { api_base: server.uri(), repo: "o/r".into() };
        let client = super::super::client();

        let stable = gh.latest(&client, "stable").await.unwrap().unwrap();
        assert_eq!(stable.version.as_str(), "0.1.58");
        assert_eq!(stable.notes.as_deref(), Some("Notes 58"));

        let nightly = gh.latest(&client, "nightly").await.unwrap().unwrap();
        assert_eq!(nightly.version.as_str(), "0.1.59-nightly.20261207");
        assert!(nightly.asset(|n| n.ends_with("_x64-setup.exe")).is_some());
    }

    #[tokio::test]
    async fn revalidates_with_etag_and_serves_stale_when_rate_limited() {
        let server = MockServer::start().await;
        // Own repo name: mock servers reuse ports, and the response cache is process-wide.
        let gh = GitHubReleases { api_base: server.uri(), repo: "o/etag".into() };
        let url = format!("{}/repos/o/etag/releases?per_page=30", server.uri());
        let client = super::super::client();
        Mock::given(method("GET"))
            .and(path("/repos/o/etag/releases"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body()).insert_header("etag", "\"v1\""))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        assert!(gh.latest(&client, "stable").await.unwrap().is_some());
        // Fresh: served from memory, no request.
        assert!(gh.latest(&client, "stable").await.unwrap().is_some());
        assert_eq!(server.received_requests().await.unwrap().len(), 1);

        // Expired: revalidated with the ETag; a 304 reuses the cached body.
        let expire = || cache().lock().unwrap().get_mut(&url).unwrap().fetched -= FRESH_FOR;
        expire();
        Mock::given(wiremock::matchers::header("If-None-Match", "\"v1\""))
            .respond_with(ResponseTemplate::new(304))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        assert_eq!(gh.latest(&client, "stable").await.unwrap().unwrap().version.as_str(), "0.1.58");

        // Rate limited: the last known answer is used instead of an error.
        expire();
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403).insert_header("x-ratelimit-remaining", "0"))
            .mount(&server)
            .await;
        assert_eq!(gh.latest(&client, "stable").await.unwrap().unwrap().version.as_str(), "0.1.58");

        // Nothing cached: a clear error.
        let other = GitHubReleases { api_base: server.uri(), repo: "o/other".into() };
        assert!(other.latest(&client, "stable").await.unwrap_err().message.contains("GitHub limits"));
    }

    #[tokio::test]
    async fn reads_tauri_manifest() {
        let server = MockServer::start().await;
        let body = serde_json::json!({
            "version": "0.1.59-nightly.20261208", "notes": "Fixes", "pub_date": "2026-12-08T00:00:00Z",
            "platforms": {
                "windows-x86_64-nsis": { "url": "https://x/download/nightly/OpenIDEA_0.1.59-nightly.20261208_x64-setup.exe", "signature": "c2ln" },
                "darwin-aarch64": { "url": "https://x/mac.tar.gz", "signature": "x" }
            }
        });
        Mock::given(path("/latest.json")).respond_with(ResponseTemplate::new(200).set_body_json(body)).mount(&server).await;
        let r = tauri_manifest(&super::super::client(), &format!("{}/latest.json", server.uri()), "https://page").await.unwrap().unwrap();
        assert!(r.version.is_nightly());
        assert_eq!(r.notes.as_deref(), Some("Fixes"));
        if platform_prefix() == "windows-x86_64" {
            assert_eq!(r.assets.len(), 1, "only this system's bundles");
            let a = r.asset(|n| n.ends_with("_x64-setup.exe")).unwrap();
            assert_eq!(a.signature.as_deref(), Some("c2ln"));
        }
    }

    #[test]
    fn keeps_bundles_of_the_given_platform() {
        let json = serde_json::json!({
            "version": "0.1.58",
            "platforms": {
                "darwin-aarch64": { "url": "https://x/OpenIDEA_aarch64.app.tar.gz", "signature": "a" },
                "darwin-aarch64-app": { "url": "https://x/OpenIDEA_aarch64.app.tar.gz", "signature": "a" },
                "darwin-x86_64-app": { "url": "https://x/OpenIDEA_x64.app.tar.gz", "signature": "b" },
                "linux-aarch64-appimage": { "url": "https://x/OpenIDEA_0.1.58_aarch64.AppImage", "signature": "c" },
                "linux-aarch64-deb": { "url": "https://x/OpenIDEA_0.1.58_arm64.deb", "signature": "d" }
            }
        });
        let m = || serde_json::from_value::<Manifest>(json.clone()).unwrap();
        let mac = from_manifest(m(), "p", "darwin-aarch64").unwrap();
        assert_eq!(mac.assets.len(), 1, "the same file under two keys counts once");
        let linux = from_manifest(m(), "p", "linux-aarch64").unwrap();
        assert!(linux.asset(|n| n.ends_with("_aarch64.AppImage")).is_some_and(|a| a.signature.as_deref() == Some("c")));
        assert_eq!(linux.assets.len(), 2);
    }

    #[tokio::test]
    async fn missing_repo_is_none_and_rate_limit_is_error() {
        let server = MockServer::start().await;
        Mock::given(path("/repos/o/missing/releases")).respond_with(ResponseTemplate::new(404)).mount(&server).await;
        Mock::given(path("/repos/o/limited/releases")).respond_with(ResponseTemplate::new(403)).mount(&server).await;
        let client = super::super::client();
        let missing = GitHubReleases { api_base: server.uri(), repo: "o/missing".into() };
        assert!(missing.latest(&client, "stable").await.unwrap().is_none());
        let limited = GitHubReleases { api_base: server.uri(), repo: "o/limited".into() };
        assert!(limited.latest(&client, "stable").await.is_err());
    }
}
