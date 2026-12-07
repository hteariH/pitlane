//! Public Custom Shaders Patch catalog parser and background streaming downloader.
//!
//! Fetches the public version listing from `https://acstuff.club/patch/`, streams the
//! chosen `.zip` archive into `%LOCALAPPDATA%\Pitlane\tmp` with progress reporting and
//! instant cancellation, then delegates installation (with automatic rollback snapshot) to
//! [`super::install::install_from_zip`].

use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use reqwest::Client;
use serde::Serialize;
use tokio::io::AsyncWriteExt;
use tokio::sync::Notify;

pub const CSP_CATALOG_URL: &str = "https://acstuff.club/patch/";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const CATALOG_TIMEOUT: Duration = Duration::from_secs(15);
const CHUNK_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REDIRECTS: usize = 5;
const MAX_CATALOG_BYTES: usize = 512 * 1024;
const MAX_CSP_ZIP_BYTES: u64 = 512 * 1024 * 1024;

static DOWNLOAD_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CspRelease {
    pub version: String,
    pub size_mb: Option<String>,
    pub tag: Option<String>,
    pub recommended: bool,
    pub latest: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum CspJobPhase {
    #[default]
    Idle,
    Downloading,
    Installing,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CspJobStatus {
    pub phase: CspJobPhase,
    pub version: Option<String>,
    /// Kilobytes downloaded so far.
    pub downloaded_kb: u32,
    /// Expected total kilobytes (from HTTP Content-Length or catalog estimate; 0 if unknown).
    pub total_kb: u32,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct CspJobState {
    status: Mutex<CspJobStatus>,
    cancel: AtomicBool,
    cancel_notify: Notify,
    cached_releases: Mutex<Vec<CspRelease>>,
}

impl CspJobState {
    pub fn snapshot(&self) -> CspJobStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn is_busy(&self) -> bool {
        self.status
            .lock()
            .map(|s| matches!(s.phase, CspJobPhase::Downloading | CspJobPhase::Installing))
            .unwrap_or(false)
    }

    pub fn cache_releases(&self, releases: &[CspRelease]) {
        if let Ok(mut guard) = self.cached_releases.lock() {
            *guard = releases.to_vec();
        }
    }

    pub fn estimated_kb(&self, version: &str) -> u32 {
        self.cached_releases
            .lock()
            .ok()
            .and_then(|list| {
                list.iter()
                    .find(|r| r.version == version)
                    .and_then(|r| parse_size_kb(r.size_mb.as_deref()))
            })
            .unwrap_or(0)
    }

    pub fn begin_download(&self, version: String, estimated_total_kb: u32) -> bool {
        let Ok(mut s) = self.status.lock() else {
            return false;
        };
        if matches!(s.phase, CspJobPhase::Downloading | CspJobPhase::Installing) {
            return false;
        }
        self.cancel.store(false, Ordering::Release);
        *s = CspJobStatus {
            phase: CspJobPhase::Downloading,
            version: Some(version),
            downloaded_kb: 0,
            total_kb: estimated_total_kb,
            error: None,
        };
        true
    }

    pub fn set_progress(&self, downloaded_kb: u32, total_kb: Option<u32>) {
        if let Ok(mut s) = self.status.lock()
            && s.phase == CspJobPhase::Downloading
        {
            s.downloaded_kb = downloaded_kb;
            if let Some(total) = total_kb.filter(|&v| v > 0) {
                s.total_kb = total;
            }
        }
    }

    /// Atomically transitions `Downloading` -> `Installing` under the status mutex,
    /// returning `false` (and resetting to `Idle`) if cancellation was requested in the meantime.
    pub fn try_begin_installing(&self) -> bool {
        let Ok(mut s) = self.status.lock() else {
            return false;
        };
        if s.phase != CspJobPhase::Downloading || self.cancel.load(Ordering::Acquire) {
            *s = CspJobStatus::default();
            return false;
        }
        s.phase = CspJobPhase::Installing;
        true
    }

    pub fn finish_ok(&self) {
        if let Ok(mut s) = self.status.lock() {
            s.phase = CspJobPhase::Done;
            s.error = None;
        }
    }

    pub fn finish_err(&self, err: String) {
        if let Ok(mut s) = self.status.lock() {
            s.phase = CspJobPhase::Failed;
            s.error = Some(err);
        }
    }

    pub fn finish_cancelled(&self) {
        if let Ok(mut s) = self.status.lock() {
            *s = CspJobStatus::default();
        }
    }

    pub fn request_cancel(&self) -> bool {
        let should_notify = {
            let Ok(s) = self.status.lock() else {
                return false;
            };
            if s.phase == CspJobPhase::Downloading {
                self.cancel.store(true, Ordering::Release);
                true
            } else {
                false
            }
        };
        if should_notify {
            self.cancel_notify.notify_waiters();
        }
        should_notify
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    /// Resolves immediately if already cancelled, or as soon as `request_cancel()` is called.
    pub async fn wait_cancelled(&self) {
        let notified = self.cancel_notify.notified();
        if self.is_cancelled() {
            return;
        }
        notified.await;
    }

    pub fn clear(&self) -> bool {
        let Ok(mut s) = self.status.lock() else {
            return false;
        };
        if matches!(s.phase, CspJobPhase::Downloading | CspJobPhase::Installing) {
            return false;
        }
        *s = CspJobStatus::default();
        true
    }
}

/// Validates a CSP version identifier (e.g. `0.2.11`, `0.3.1-preview1`).
/// Rejects leading/trailing whitespace, path separators, `..`, and query characters.
pub fn is_valid_csp_version(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > 32 || raw != raw.trim() {
        return false;
    }
    let bytes = raw.as_bytes();
    if !bytes[0].is_ascii_digit() || matches!(bytes[bytes.len() - 1], b'.' | b'-') {
        return false;
    }
    if raw.contains("..") {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'.' || *b == b'-')
}

/// Parses a human-readable megabyte size like `"119.12 MB"` into kilobytes.
pub fn parse_size_kb(raw: Option<&str>) -> Option<u32> {
    let text = raw?.trim();
    let num_str = text.split_whitespace().next()?;
    let mb: f64 = num_str.parse().ok()?;
    if !mb.is_finite() || mb <= 0.0 || mb > 4096.0 {
        return None;
    }
    Some((mb * 1024.0).round() as u32)
}

fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// Parses the public `https://acstuff.club/patch/` HTML page into available CSP releases
/// ordered newest-first.
pub fn parse_catalog_html(html: &str) -> Vec<CspRelease> {
    let mut recommended_ver: Option<String> = None;
    let mut latest_ver: Option<String> = None;
    let mut highlighted_order: Vec<String> = Vec::new();

    // 1. Parse highlighted download links: `href="?get=<version>"`
    let mut cursor = html;
    while let Some(pos) = cursor.find("href=\"?get=") {
        let rest = &cursor[pos + "href=\"?get=".len()..];
        let Some(quote_end) = rest.find('"') else {
            break;
        };
        let ver = rest[..quote_end].trim();
        let after_quote = &rest[quote_end + 1..];
        let label = after_quote
            .find('>')
            .and_then(|gt| {
                let inner = &after_quote[gt + 1..];
                inner.find("</a>").map(|end| strip_html_tags(&inner[..end]))
            })
            .unwrap_or_default()
            .to_ascii_lowercase();
        if is_valid_csp_version(ver) {
            if label.contains("recommended") {
                recommended_ver = Some(ver.to_string());
            }
            if label.contains("latest") {
                latest_ver = Some(ver.to_string());
            }
            if !highlighted_order.iter().any(|v| v == ver) {
                highlighted_order.push(ver.to_string());
            }
        }
        cursor = after_quote;
    }

    // 2. Parse `<ul class="previous-versions">` entries: `href="?info=<ver>"... (119.12 MB, <span class="tag ...">recommended</span>)`
    let mut releases: Vec<CspRelease> = Vec::new();
    let list_slice = html
        .find("class=\"previous-versions\"")
        .and_then(|start| {
            let sub = &html[start..];
            sub.find("</ul>").map(|end| &sub[..end])
        })
        .unwrap_or(html);

    let mut li_cursor = list_slice;
    while let Some(pos) = li_cursor.find("href=\"?info=") {
        let rest = &li_cursor[pos + "href=\"?info=".len()..];
        let Some(quote_end) = rest.find('"') else {
            break;
        };
        let ver = rest[..quote_end].trim();
        let after_quote = &rest[quote_end + 1..];
        let item_end = after_quote.find("</li>").unwrap_or(after_quote.len());
        let item_body = &after_quote[..item_end];

        if is_valid_csp_version(ver) && !releases.iter().any(|r| r.version == ver) {
            let size_mb = item_body.find('(').and_then(|open| {
                let tail = &item_body[open + 1..];
                let mb_end = tail.find("MB")?;
                let candidate = tail[..mb_end + 2].trim();
                parse_size_kb(Some(candidate)).map(|_| candidate.to_string())
            });
            let tag = item_body.find("class=\"tag").and_then(|tag_pos| {
                let tail = &item_body[tag_pos..];
                let gt = tail.find('>')?;
                let inner = &tail[gt + 1..];
                let end = inner.find("</span>")?;
                let text = strip_html_tags(&inner[..end]);
                (!text.is_empty()).then_some(text)
            });
            let is_recommended = recommended_ver.as_deref() == Some(ver)
                || (recommended_ver.is_none()
                    && tag
                        .as_deref()
                        .is_some_and(|t| t.eq_ignore_ascii_case("recommended")));
            let is_latest = latest_ver.as_deref() == Some(ver);
            releases.push(CspRelease {
                version: ver.to_string(),
                size_mb,
                tag,
                recommended: is_recommended,
                latest: is_latest,
            });
        }
        li_cursor = &after_quote[item_end..];
    }

    // `previous-versions` is ordered oldest-first in HTML (CSS reverses it visually).
    releases.reverse();

    // Ensure highlighted versions from `#get` are present even if omitted from `previous-versions`.
    for ver in highlighted_order.into_iter().rev() {
        if !releases.iter().any(|r| r.version == ver) {
            let is_rec = recommended_ver.as_deref() == Some(ver.as_str());
            let is_lat = latest_ver.as_deref() == Some(ver.as_str());
            releases.insert(
                0,
                CspRelease {
                    version: ver,
                    size_mb: None,
                    tag: is_rec.then(|| "recommended".to_string()),
                    recommended: is_rec,
                    latest: is_lat,
                },
            );
        }
    }

    // If `latest` wasn't explicitly labeled, mark the newest entry as latest.
    if !releases.is_empty() && !releases.iter().any(|r| r.latest) {
        releases[0].latest = true;
    }

    releases
}

fn is_disallowed_ipv4(v4: Ipv4Addr) -> bool {
    let [a, b, ..] = v4.octets();
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || v4.is_multicast()
        // `0.0.0.0/8` ("this network"; `0.x.y.z` reaches local hosts on some stacks).
        || a == 0
        // `100.64.0.0/10` carrier-grade NAT shared address space.
        || (a == 100 && (b & 0xc0) == 64)
}

fn is_disallowed_redirect_host(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str() else {
        return true;
    };
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") || lower.ends_with(".local") {
        return true;
    }
    let ip_str = lower.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = ip_str.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => is_disallowed_ipv4(v4),
            IpAddr::V6(v6) => {
                // `::ffff:a.b.c.d` routes to the embedded IPv4 address.
                v6.to_ipv4_mapped().is_some_and(is_disallowed_ipv4)
                    || v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
    }
    false
}

fn build_client(require_https: bool) -> Result<Client, String> {
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error("too many HTTP redirects");
        }
        let target = attempt.url();
        if !target.username().is_empty() || target.password().is_some() {
            return attempt.error("redirect URL contains credentials");
        }
        if require_https {
            if target.scheme() != "https" {
                return attempt.error("refused redirect from HTTPS to insecure HTTP");
            }
            if is_disallowed_redirect_host(target) {
                return attempt.error("refused redirect to a local or private network address");
            }
        }
        attempt.follow()
    });
    Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(policy)
        .user_agent(format!("Pitlane/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("could not initialize HTTP client: {e}"))
}

pub async fn fetch_catalog(base_url: &str) -> Result<Vec<CspRelease>, String> {
    let parsed = reqwest::Url::parse(base_url).map_err(|e| format!("invalid CSP URL: {e}"))?;
    let require_https = parsed.scheme() == "https";
    let client = build_client(require_https)?;
    let resp = client
        .get(parsed)
        .timeout(CATALOG_TIMEOUT)
        .send()
        .await
        .map_err(|e| format!("could not load CSP version list: {e}"))?;
    if require_https && resp.url().scheme() != "https" {
        return Err("refused insecure CSP catalog response".into());
    }
    if !resp.status().is_success() {
        return Err(format!(
            "CSP server returned HTTP {}",
            resp.status().as_u16()
        ));
    }
    if let Some(len) = resp.content_length()
        && len > MAX_CATALOG_BYTES as u64
    {
        return Err("CSP version page is unexpectedly large".into());
    }
    let mut bytes = Vec::new();
    let mut resp = resp;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("could not read CSP version list: {e}"))?
    {
        if bytes.len().saturating_add(chunk.len()) > MAX_CATALOG_BYTES {
            return Err("CSP version page is unexpectedly large".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let html = String::from_utf8_lossy(&bytes);
    let releases = parse_catalog_html(&html);
    if releases.is_empty() {
        return Err("no CSP versions were found on the download page".into());
    }
    Ok(releases)
}

pub enum DownloadOutcome {
    Downloaded,
    Cancelled,
}

fn is_rejected_content_type(ct: &str) -> bool {
    let lower = ct.trim().to_ascii_lowercase();
    lower.starts_with("text/")
        || lower.starts_with("application/xhtml+xml")
        || lower.starts_with("application/json")
}

/// Streams `GET {base_url}?get={version}` to `dest_path`, updating `job_state` progress and
/// honouring instant cancellation and size/format checks. Guarantees `dest_path` is removed
/// on every error or cancellation path.
pub async fn download_archive(
    base_url: &str,
    version: &str,
    dest_path: &Path,
    job_state: &CspJobState,
) -> Result<DownloadOutcome, String> {
    if !is_valid_csp_version(version) {
        return Err(format!("invalid CSP version: {version}"));
    }
    let mut url = reqwest::Url::parse(base_url).map_err(|e| format!("invalid CSP URL: {e}"))?;
    let require_https = url.scheme() == "https";
    url.query_pairs_mut().append_pair("get", version);

    let client = build_client(require_https)?;
    let resp = tokio::select! {
        biased;
        () = job_state.wait_cancelled() => return Ok(DownloadOutcome::Cancelled),
        res = tokio::time::timeout(CHUNK_TIMEOUT, client.get(url).send()) => {
            res.map_err(|_| "timed out connecting to CSP download server".to_string())?
                .map_err(|e| format!("could not start CSP download: {e}"))?
        }
    };

    if require_https && resp.url().scheme() != "https" {
        return Err("refused insecure CSP download response".into());
    }
    if !resp.status().is_success() {
        return Err(format!(
            "CSP download failed with HTTP {}",
            resp.status().as_u16()
        ));
    }
    if let Some(ct) = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        && is_rejected_content_type(ct)
    {
        return Err(format!(
            "CSP v{version} is not available for direct download (server returned {ct})"
        ));
    }
    let total_kb = match resp.content_length() {
        Some(len) if len > MAX_CSP_ZIP_BYTES => {
            return Err("CSP archive exceeds maximum allowed download size (512 MiB)".into());
        }
        Some(len) if len > 0 => Some((len / 1024).max(1) as u32),
        _ => None,
    };
    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("cannot prepare download folder: {e}"))?;
    }

    let result = stream_zip_to_file(resp, dest_path, version, total_kb, job_state).await;
    if !matches!(result, Ok(DownloadOutcome::Downloaded)) {
        let _ = tokio::fs::remove_file(dest_path).await;
    }
    result
}

async fn stream_zip_to_file(
    mut resp: reqwest::Response,
    dest_path: &Path,
    version: &str,
    total_kb: Option<u32>,
    job_state: &CspJobState,
) -> Result<DownloadOutcome, String> {
    let mut file = tokio::fs::File::create(dest_path)
        .await
        .map_err(|e| format!("cannot create temporary CSP archive: {e}"))?;
    let mut total_bytes: u64 = 0;
    let mut header = [0u8; 4];
    let mut header_len = 0usize;

    loop {
        let next = tokio::select! {
            biased;
            () = job_state.wait_cancelled() => return Ok(DownloadOutcome::Cancelled),
            res = tokio::time::timeout(CHUNK_TIMEOUT, resp.chunk()) => {
                res.map_err(|_| "CSP download stalled (timed out)".to_string())?
                    .map_err(|e| format!("CSP download interrupted: {e}"))?
            }
        };
        let Some(chunk) = next else {
            break;
        };
        if header_len < 4 {
            let take = (4 - header_len).min(chunk.len());
            header[header_len..header_len + take].copy_from_slice(&chunk[..take]);
            header_len += take;
            if header_len == 4 && header != [b'P', b'K', 0x03, 0x04] {
                return Err(format!(
                    "downloaded file for CSP v{version} is not a valid zip archive"
                ));
            }
        }
        total_bytes = total_bytes.saturating_add(chunk.len() as u64);
        if total_bytes > MAX_CSP_ZIP_BYTES {
            return Err("CSP archive exceeds maximum allowed download size (512 MiB)".into());
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("failed writing CSP download: {e}"))?;
        job_state.set_progress((total_bytes / 1024) as u32, total_kb);
    }

    if job_state.is_cancelled() {
        return Ok(DownloadOutcome::Cancelled);
    }
    if header_len < 4 || header != [b'P', b'K', 0x03, 0x04] {
        return Err(format!(
            "downloaded file for CSP v{version} is not a valid zip archive"
        ));
    }

    file.flush()
        .await
        .map_err(|e| format!("failed finalizing CSP download: {e}"))?;
    Ok(DownloadOutcome::Downloaded)
}

pub fn temp_download_path(tmp_dir: &Path, version: &str) -> std::path::PathBuf {
    let seq = DOWNLOAD_SEQ.fetch_add(1, Ordering::Relaxed);
    tmp_dir.join(format!("csp-download-{version}-{seq}.zip"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const SAMPLE_HTML: &str = r#"
<div class="piece" id="get">
  <h3>Download:</h3>
  <ul>
    <li><a download="v0.2.11.zip" href="?get=0.2.11" style="color:#0f0">v0.2.11 (recommended version)</a></li>
    <li><a href="?get=0.3.1">v0.3.1 (latest version)</a></li>
  </ul>
</div>
<div class="piece" id="changelog">
  <ul class="previous-versions" style="display:none">
    <li><a target="_blank" href="?info=0.1.79">v0.1.79</a> (80.74 MB, <span class="tag tag-recommended">recommended</span>)</li>
    <li><a target="_blank" href="?info=0.2.10">v0.2.10</a> (119.12 MB, <span class="tag tag-buggy">buggy</span>)</li>
    <li><a target="_blank" href="?info=0.2.11">v0.2.11</a> (119.12 MB, <span class="tag tag-recommended">recommended</span>)</li>
    <li><a target="_blank" href="?info=0.3.1">v0.3.1</a> (140.76 MB, <span class="tag tag-untested">untested</span>)</li>
  </ul>
</div>
"#;

    #[test]
    fn validates_csp_version_strings() {
        assert!(is_valid_csp_version("0.2.11"));
        assert!(is_valid_csp_version("0.3.1-preview1"));
        assert!(!is_valid_csp_version(""));
        assert!(!is_valid_csp_version(" 0.2.11 "));
        assert!(!is_valid_csp_version("../evil"));
        assert!(!is_valid_csp_version("0.2..11"));
        assert!(!is_valid_csp_version("0.2.11&foo=bar"));
        assert!(!is_valid_csp_version("v0.2.11"));
    }

    #[test]
    fn parses_real_acstuff_catalog_html_newest_first() {
        let list = parse_catalog_html(SAMPLE_HTML);
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].version, "0.3.1");
        assert!(list[0].latest);
        assert!(!list[0].recommended);
        assert_eq!(list[0].size_mb.as_deref(), Some("140.76 MB"));
        assert_eq!(list[0].tag.as_deref(), Some("untested"));

        assert_eq!(list[1].version, "0.2.11");
        assert!(list[1].recommended);
        assert!(!list[1].latest);
        assert_eq!(list[1].size_mb.as_deref(), Some("119.12 MB"));
        assert_eq!(list[1].tag.as_deref(), Some("recommended"));

        assert_eq!(list[2].version, "0.2.10");
        assert_eq!(list[2].tag.as_deref(), Some("buggy"));

        assert_eq!(list[3].version, "0.1.79");
        assert!(!list[3].recommended);
    }

    #[test]
    fn atomic_cancel_blocks_transition_to_installing() {
        let state = CspJobState::default();
        assert!(state.begin_download("0.2.11".into(), 100));
        assert!(state.request_cancel());
        assert!(!state.try_begin_installing());
        assert_eq!(state.snapshot().phase, CspJobPhase::Idle);
    }

    #[test]
    fn blocks_local_and_private_redirect_hosts() {
        assert!(is_disallowed_redirect_host(
            &reqwest::Url::parse("https://127.0.0.1/patch").unwrap()
        ));
        assert!(is_disallowed_redirect_host(
            &reqwest::Url::parse("https://localhost/patch").unwrap()
        ));
        assert!(is_disallowed_redirect_host(
            &reqwest::Url::parse("https://192.168.1.5/patch").unwrap()
        ));
        assert!(!is_disallowed_redirect_host(
            &reqwest::Url::parse("https://acstuff.club/patch/").unwrap()
        ));
    }

    #[test]
    fn blocks_mapped_ipv6_cgnat_and_this_network_redirect_hosts() {
        let blocked = |s: &str| is_disallowed_redirect_host(&reqwest::Url::parse(s).unwrap());
        for url in [
            "https://[::ffff:127.0.0.1]/patch",
            "https://[::ffff:10.0.0.1]/patch",
            "https://[::ffff:169.254.169.254]/latest/meta-data",
            "https://[::ffff:192.168.0.1]/patch",
            "https://100.64.0.1/patch",
            "https://100.127.255.254/patch",
            "https://0.0.0.0/patch",
            "https://0.1.2.3/patch",
            "https://[::1]/patch",
            "https://[fd00::1]/patch",
        ] {
            assert!(blocked(url), "{url}");
        }
        for url in [
            "https://100.63.255.255/patch",
            "https://100.128.0.1/patch",
            "https://1.1.1.1/patch",
            "https://[::ffff:1.1.1.1]/patch",
            "https://[2606:4700::1111]/patch",
        ] {
            assert!(!blocked(url), "{url}");
        }
    }

    #[tokio::test]
    async fn fetches_catalog_and_downloads_zip_from_mock_server() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_src = tmp.path().join("sample.zip");
        crate::fake_ac::mods::zip_entries(
            &zip_src,
            &[
                ("dwrite.dll", b"fake-dll"),
                (
                    "extension/config/data_manifest.ini",
                    b"[VERSION]\nSHADERS_PATCH=0.2.11\nSHADERS_PATCH_BUILD=3462\n",
                ),
            ],
        )
        .unwrap();
        let zip_bytes = std::fs::read(&zip_src).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let zip_for_server = zip_bytes.clone();
        let server = tokio::spawn(async move {
            for _ in 0..3 {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut req = [0u8; 1024];
                let n = sock.read(&mut req).await.unwrap_or(0);
                let line = String::from_utf8_lossy(&req[..n]);
                let first = line.lines().next().unwrap_or("");
                if first.contains("?get=0.2.11") {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        zip_for_server.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(&zip_for_server).await;
                } else if first.contains("?get=9.9.9") {
                    let body = b"<html>Not found</html>";
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(body).await;
                } else {
                    let body = SAMPLE_HTML.as_bytes();
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(body).await;
                }
            }
        });

        let base_url = format!("http://{addr}/patch/");
        let releases = fetch_catalog(&base_url).await.unwrap();
        assert_eq!(releases.len(), 4);

        let job = CspJobState::default();
        assert!(job.begin_download("0.2.11".into(), 100));
        let dest = tmp.path().join("downloaded.zip");
        let outcome = download_archive(&base_url, "0.2.11", &dest, &job)
            .await
            .unwrap();
        assert!(matches!(outcome, DownloadOutcome::Downloaded));
        assert_eq!(std::fs::read(&dest).unwrap(), zip_bytes);

        // HTML error page is rejected and does not leave a corrupt zip behind.
        let bad_dest = tmp.path().join("bad.zip");
        let err = download_archive(&base_url, "9.9.9", &bad_dest, &job)
            .await
            .err()
            .unwrap();
        assert!(err.contains("text/html"), "{err}");
        assert!(!bad_dest.exists());

        server.abort();
    }
}
