//! Release update check against a GitHub Releases API endpoint (`releases/latest`).
//!
//! Configured at build time via `PITLANE_RELEASES_API_URL` (e.g.
//! `https://api.github.com/repos/<owner>/<repo>/releases/latest`). When unset,
//! reports `NotConfigured` without making any network requests.

use std::time::Duration;

use serde::{Deserialize, Serialize};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_RESPONSE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UpdateStatus {
    #[serde(rename_all = "camelCase")]
    NotConfigured { current_version: String },
    #[serde(rename_all = "camelCase")]
    UpToDate { current_version: String },
    #[serde(rename_all = "camelCase")]
    UpdateAvailable {
        current_version: String,
        latest_version: String,
        release_url: String,
        notes: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

fn parse_u32_digits(part: &str) -> Option<u32> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse::<u32>().ok()
}

/// Parses `v1.2.3`, `1.2.3+build-45`, or `1.2.3-rc.1` into `(major, minor, patch, is_stable)`.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32, bool)> {
    let trimmed = raw.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    // Strip build metadata (`+...`) before splitting prerelease (`-...`).
    let without_build = without_v.split('+').next().unwrap_or(without_v);
    let (core, is_stable) = match without_build.split_once('-') {
        Some((left, pre)) if !pre.is_empty() => (left, false),
        Some(_) => return None,
        None => (without_build, true),
    };
    let mut parts = core.split('.');
    let major = parse_u32_digits(parts.next()?)?;
    let minor = parse_u32_digits(parts.next()?)?;
    let patch = parse_u32_digits(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, is_stable))
}

/// True when `candidate` is strictly newer than `current` (stable > prerelease for same core).
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) = (parse_semver(current), parse_semver(candidate)) else {
        return false;
    };
    cand > cur
}

fn sanitize_https_url(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.contains(char::is_whitespace) {
        return None;
    }
    let parsed = reqwest::Url::parse(s).ok()?;
    if parsed.scheme() == "https"
        && parsed.host().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none()
    {
        Some(parsed.to_string())
    } else {
        None
    }
}

fn evaluate_release_json(current_version: &str, json: &str) -> Result<UpdateStatus, String> {
    let rel: GitHubRelease =
        serde_json::from_str(json).map_err(|e| format!("invalid release metadata: {e}"))?;
    if rel.draft || rel.prerelease {
        return Ok(UpdateStatus::UpToDate {
            current_version: current_version.to_string(),
        });
    }
    let trimmed = rel.tag_name.trim();
    let latest = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
        .to_string();
    if !is_newer_version(current_version, &latest) {
        return Ok(UpdateStatus::UpToDate {
            current_version: current_version.to_string(),
        });
    }
    let release_url = sanitize_https_url(&rel.html_url)
        .ok_or_else(|| "release URL is not a valid HTTPS link".to_string())?;
    let notes = rel
        .body
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(UpdateStatus::UpdateAvailable {
        current_version: current_version.to_string(),
        latest_version: latest,
        release_url,
        notes,
    })
}

async fn read_bounded_text(mut resp: reqwest::Response) -> Result<String, String> {
    if let Some(len) = resp.content_length()
        && len > MAX_RESPONSE_BYTES as u64
    {
        return Err("update response is too large".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("could not read update response: {e}"))?
    {
        if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err("update response is too large".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|e| format!("update response is not valid UTF-8: {e}"))
}

pub async fn check_latest_release(
    current_version: &str,
    api_url: Option<&str>,
) -> Result<UpdateStatus, String> {
    let Some(url) = api_url.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(UpdateStatus::NotConfigured {
            current_version: current_version.to_string(),
        });
    };
    let parsed = sanitize_https_url(url)
        .ok_or_else(|| "update endpoint must be a valid HTTPS URL".to_string())?;
    let client = reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(CHECK_TIMEOUT)
        .user_agent(format!("Pitlane/{current_version}"))
        .build()
        .map_err(|e| format!("could not initialize HTTP client: {e}"))?;
    let resp = client
        .get(&parsed)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("could not reach update server: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "update server returned HTTP {}",
            resp.status().as_u16()
        ));
    }
    let body = read_bounded_text(resp).await?;
    evaluate_release_json(current_version, &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_including_prereleases_and_build_metadata() {
        assert!(is_newer_version("0.1.0", "0.2.0"));
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(is_newer_version("0.1.0-rc.1", "0.1.0"));
        assert!(is_newer_version("0.1.0-rc.1", "0.1.0+build-45"));
        assert!(!is_newer_version("0.1.0", "0.1.0+build-45"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
        assert!(!is_newer_version("0.1.0", "0.1.0-rc.1"));
        assert!(!is_newer_version("0.1.0", "vv0.2.0"));
        assert!(!is_newer_version("0.1.0", "+0.2.0"));
        assert!(!is_newer_version("0.1.0", "not-a-version"));
    }

    #[test]
    fn parses_github_release_response_safely() {
        let newer = r#"{
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/example/pitlane/releases/tag/v0.2.0",
            "body": "Bug fixes and polish.",
            "draft": false,
            "prerelease": false
        }"#;
        assert_eq!(
            evaluate_release_json("0.1.0", newer).unwrap(),
            UpdateStatus::UpdateAvailable {
                current_version: "0.1.0".into(),
                latest_version: "0.2.0".into(),
                release_url: "https://github.com/example/pitlane/releases/tag/v0.2.0".into(),
                notes: Some("Bug fixes and polish.".into()),
            }
        );

        let same = r#"{
            "tag_name": "v0.1.0",
            "html_url": "https://github.com/example/pitlane/releases/tag/v0.1.0",
            "draft": false,
            "prerelease": false
        }"#;
        assert_eq!(
            evaluate_release_json("0.1.0", same).unwrap(),
            UpdateStatus::UpToDate {
                current_version: "0.1.0".into(),
            }
        );

        let insecure = r#"{
            "tag_name": "v0.2.0",
            "html_url": "http://evil.example/payload.exe",
            "draft": false,
            "prerelease": false
        }"#;
        assert!(evaluate_release_json("0.1.0", insecure).is_err());

        let with_userinfo = r#"{
            "tag_name": "v0.2.0",
            "html_url": "https://user@github.com/example/pitlane",
            "draft": false,
            "prerelease": false
        }"#;
        assert!(evaluate_release_json("0.1.0", with_userinfo).is_err());

        let draft = r#"{
            "tag_name": "v0.9.0",
            "html_url": "https://github.com/example/pitlane/releases/tag/v0.9.0",
            "draft": true,
            "prerelease": false
        }"#;
        assert_eq!(
            evaluate_release_json("0.1.0", draft).unwrap(),
            UpdateStatus::UpToDate {
                current_version: "0.1.0".into(),
            }
        );
    }

    #[tokio::test]
    async fn reports_not_configured_without_endpoint() {
        let status = check_latest_release("0.1.0", None).await.unwrap();
        assert_eq!(
            status,
            UpdateStatus::NotConfigured {
                current_version: "0.1.0".into(),
            }
        );
    }
}
