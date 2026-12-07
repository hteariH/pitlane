//! HTTP client for Kunos lobby hosts and direct AC server endpoints
//! (`/INFO`, `/JSON|<guid>`, `/api/details?guid=<guid>`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{Client, Response};
use serde::de::DeserializeOwned;

use crate::error::AppError;

use super::protocol::{EntryListRaw, LobbyServerRaw, ServerDetailsRaw, is_valid_host};

/// Official Kunos master lobby hosts tried in order when no custom lobby URL is configured.
pub const DEFAULT_LOBBY_HOSTS: &[&str] = &["http://93.57.10.21", "http://lobby.assettocorsa.net"];
pub const KUNOS_USER_AGENT: &str = "Assetto Corsa Launcher";
const LOBBY_TIMEOUT: Duration = Duration::from_secs(15);
const DIRECT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_REDIRECTS: usize = 5;
/// Upper bound for the (decompressed) lobby server list; the real Kunos list is a few MiB.
const MAX_LOBBY_BYTES: usize = 16 * 1024 * 1024;
/// Upper bound for the (decompressed) per-server `/INFO`, `/JSON|<guid>` and `/api/details`.
const MAX_DIRECT_BYTES: usize = 2 * 1024 * 1024;

/// True when a redirect from `origin` to `target` stays on the same host over HTTP(S) and
/// carries no embedded credentials. Lobby and server entries are untrusted, so cross-host
/// redirects are refused: they would allow SSRF into local/LAN services and leaking the
/// Steam GUID from `/JSON|<guid>` or `/api/details?guid=<guid>` to third parties.
fn is_allowed_redirect(origin: &reqwest::Url, target: &reqwest::Url) -> bool {
    matches!(target.scheme(), "http" | "https")
        && target.username().is_empty()
        && target.password().is_none()
        && target.host().is_some()
        && target.host() == origin.host()
}

pub fn build_client() -> Result<Client, AppError> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error("too many HTTP redirects");
        }
        let allowed = attempt
            .previous()
            .first()
            .is_some_and(|origin| is_allowed_redirect(origin, attempt.url()));
        if allowed {
            attempt.follow()
        } else {
            attempt.error("refused redirect to a different host")
        }
    });
    Client::builder()
        .user_agent(KUNOS_USER_AGENT)
        .connect_timeout(Duration::from_secs(5))
        .timeout(LOBBY_TIMEOUT)
        .redirect(policy)
        .gzip(true)
        .build()
        .map_err(|e| AppError::Online(format!("cannot initialize HTTP client: {e}")))
}

/// Reads the (decompressed) response body, failing once it exceeds `limit` bytes. Streaming
/// the chunks keeps a gzip bomb or a multi-GB payload from exhausting memory.
async fn read_body_limited(mut resp: Response, limit: usize) -> Result<Vec<u8>, String> {
    let too_large = || format!("response exceeds {} KiB limit", limit / 1024);
    if let Some(len) = resp.content_length()
        && len > limit as u64
    {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn read_json_limited<T: DeserializeOwned>(resp: Response, limit: usize) -> Result<T, String> {
    let bytes = read_body_limited(resp, limit).await?;
    let body = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    serde_json::from_slice(body).map_err(|e| e.to_string())
}

fn cache_key() -> u64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (secs / 30) % (24 * 60)
}

/// Validates and formats a lobby base host or direct list URL into the request URL.
pub fn lobby_request_url(entry: &str, guid: &str) -> Result<String, String> {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return Err("lobby URL is empty".into());
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };
    let parsed = reqwest::Url::parse(&candidate).map_err(|e| format!("invalid lobby URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host().is_none() {
        return Err("lobby URL must use http:// or https:// with a valid host".into());
    }
    // If the user gave a direct list path (e.g. `http://host:8090/servers.json` or `/list`),
    // fetch it directly without appending `/lobby.ashx/list`.
    if parsed.path() != "/" || parsed.query().is_some() {
        Ok(parsed.to_string())
    } else {
        let base = parsed.as_str().trim_end_matches('/');
        let g = if guid.is_empty() { "0" } else { guid };
        Ok(format!("{base}/lobby.ashx/list?guid={g}&r={}", cache_key()))
    }
}

/// Fetches the server list from `custom_url` (when configured) or from `hosts` in order.
pub async fn fetch_lobby(
    client: &Client,
    custom_url: Option<&str>,
    hosts: &[&str],
    guid: &str,
) -> Result<Vec<LobbyServerRaw>, String> {
    let mut candidates: Vec<String> = Vec::new();
    if let Some(custom) = custom_url.map(str::trim).filter(|s| !s.is_empty()) {
        candidates.push(lobby_request_url(custom, guid)?);
    } else {
        for host in hosts {
            candidates.push(lobby_request_url(host, guid)?);
        }
    }
    let mut last_err = "no lobby hosts configured".to_string();
    for url in candidates {
        match fetch_lobby_one(client, &url).await {
            Ok(servers) => return Ok(servers),
            Err(e) => {
                log::warn!("lobby fetch failed ({url}): {e}");
                last_err = e;
            }
        }
    }
    Err(last_err)
}

async fn fetch_lobby_one(client: &Client, url: &str) -> Result<Vec<LobbyServerRaw>, String> {
    let resp = client
        .get(url)
        .header("Cache-Control", "no-cache")
        .timeout(LOBBY_TIMEOUT)
        .send()
        .await
        .map_err(|e| format!("cannot reach lobby: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("lobby returned HTTP {}", status.as_u16()));
    }
    let bytes = read_body_limited(resp, MAX_LOBBY_BYTES)
        .await
        .map_err(|e| format!("cannot read lobby response: {e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if trimmed.starts_with("ERROR") || trimmed.starts_with("UNKNOWN") {
        let first = trimmed.lines().next().unwrap_or(trimmed);
        return Err(format!("lobby error: {first}"));
    }
    if !trimmed.starts_with('[') {
        return Err("lobby returned an unexpected response".into());
    }
    let list: Vec<LobbyServerRaw> =
        serde_json::from_str(trimmed).map_err(|e| format!("invalid lobby data: {e}"))?;
    Ok(list
        .into_iter()
        .filter(|s| is_valid_host(s.ip.trim()) && s.cport > 0)
        .map(|mut s| {
            s.ip = s.ip.trim().to_string();
            s
        })
        .collect())
}

pub async fn fetch_info(
    client: &Client,
    ip: &str,
    http_port: u16,
) -> Result<LobbyServerRaw, String> {
    let host = ip.trim();
    if !is_valid_host(host) || http_port == 0 {
        return Err(format!("invalid server address: {ip}:{http_port}"));
    }
    let url = format!("http://{host}:{http_port}/INFO");
    let resp = client
        .get(&url)
        .timeout(DIRECT_TIMEOUT)
        .send()
        .await
        .map_err(|e| format!("cannot reach {host}:{http_port}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "server returned HTTP {} for /INFO",
            resp.status().as_u16()
        ));
    }
    let mut info: LobbyServerRaw = read_json_limited(resp, MAX_DIRECT_BYTES)
        .await
        .map_err(|e| format!("invalid /INFO response: {e}"))?;
    // Direct /INFO responses may report a local IP or internal NAT port; keep the queried endpoint.
    info.ip = host.to_string();
    info.cport = http_port;
    info.loaded_directly = true;
    Ok(info)
}

pub async fn fetch_entry_list(
    client: &Client,
    ip: &str,
    http_port: u16,
    guid: &str,
) -> Result<EntryListRaw, String> {
    let host = ip.trim();
    if !is_valid_host(host) || http_port == 0 {
        return Err(format!("invalid server address: {ip}:{http_port}"));
    }
    let g = if guid.is_empty() { "-1" } else { guid };
    let url = format!("http://{host}:{http_port}/JSON|{g}");
    let resp = client
        .get(&url)
        .timeout(DIRECT_TIMEOUT)
        .send()
        .await
        .map_err(|e| format!("cannot reach {host}:{http_port}/JSON: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "server returned HTTP {} for /JSON",
            resp.status().as_u16()
        ));
    }
    read_json_limited(resp, MAX_DIRECT_BYTES)
        .await
        .map_err(|e| format!("invalid /JSON response: {e}"))
}

pub async fn fetch_extended_details(
    client: &Client,
    ip: &str,
    ext_port: u16,
    guid: &str,
) -> Option<ServerDetailsRaw> {
    let host = ip.trim();
    if !is_valid_host(host) || ext_port == 0 {
        return None;
    }
    let g = if guid.is_empty() { "-1" } else { guid };
    let url = format!("http://{host}:{ext_port}/api/details?guid={g}");
    let resp = client.get(&url).timeout(DIRECT_TIMEOUT).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    read_json_limited(resp, MAX_DIRECT_BYTES).await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Serves full raw HTTP responses keyed by request path prefix; counts accepted requests.
    async fn mock_raw(
        responses: Vec<(&'static str, String)>,
    ) -> (u16, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_task = Arc::clone(&hits);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                hits_task.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0_u8; 2048];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let raw = responses
                    .iter()
                    .find(|(prefix, _)| path.starts_with(prefix))
                    .map(|(_, raw)| raw.clone())
                    .unwrap_or_else(|| {
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_string()
                    });
                let _ = sock.write_all(raw.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });
        (port, hits, handle)
    }

    fn json_response(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    fn redirect_response(location: &str) -> String {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
    }

    async fn mock_http(
        responses: Vec<(&'static str, &'static str, String)>,
    ) -> (u16, tokio::task::JoinHandle<()>) {
        let raw = responses
            .into_iter()
            .map(|(prefix, status, body)| (prefix, json_response(status, &body)))
            .collect();
        let (port, _, handle) = mock_raw(raw).await;
        (port, handle)
    }

    const INFO_JSON: &str = r#"{"ip":"0.0.0.0","cport":8081,"port":9600,"name":"Redirected","track":"spa","clients":1,"maxclients":12}"#;

    #[test]
    fn redirects_must_stay_on_the_same_host_without_credentials() {
        let url = |s: &str| reqwest::Url::parse(s).unwrap();
        let origin = url("http://203.0.113.7:8081/JSON|76561198000000001");
        assert!(is_allowed_redirect(
            &origin,
            &url("http://203.0.113.7:8081/other")
        ));
        assert!(is_allowed_redirect(
            &origin,
            &url("https://203.0.113.7/JSON")
        ));
        assert!(!is_allowed_redirect(
            &origin,
            &url("http://127.0.0.1:8081/JSON")
        ));
        assert!(!is_allowed_redirect(
            &origin,
            &url("http://192.168.1.1/admin")
        ));
        assert!(!is_allowed_redirect(
            &origin,
            &url("https://tracker.example/?guid=1")
        ));
        assert!(!is_allowed_redirect(
            &origin,
            &url("http://user:pw@203.0.113.7/JSON")
        ));
        assert!(!is_allowed_redirect(
            &origin,
            &url("ftp://203.0.113.7/JSON")
        ));
    }

    #[tokio::test]
    async fn follows_same_host_redirect() {
        let (port, _, handle) = mock_raw(vec![
            ("/INFO", redirect_response("/moved/info")),
            ("/moved/info", json_response("200 OK", INFO_JSON)),
        ])
        .await;
        let client = build_client().unwrap();
        let info = fetch_info(&client, "127.0.0.1", port).await.unwrap();
        assert_eq!(info.name.as_deref(), Some("Redirected"));
        handle.abort();
    }

    #[tokio::test]
    async fn refuses_cross_host_redirect_without_leaking_guid() {
        let (target_port, target_hits, target) =
            mock_raw(vec![("/", json_response("200 OK", r#"{"Cars":[]}"#))]).await;
        let (port, _, origin) = mock_raw(vec![(
            "/JSON",
            redirect_response(&format!("http://localhost:{target_port}/collect")),
        )])
        .await;

        let client = build_client().unwrap();
        let err = fetch_entry_list(&client, "127.0.0.1", port, "76561198000000001")
            .await
            .unwrap_err();
        assert!(err.contains("/JSON"), "{err}");
        assert!(
            fetch_extended_details(&client, "127.0.0.1", port, "76561198000000001")
                .await
                .is_none()
        );
        assert_eq!(target_hits.load(Ordering::SeqCst), 0);

        origin.abort();
        target.abort();
    }

    #[tokio::test]
    async fn rejects_oversized_declared_and_streamed_bodies() {
        // Declared Content-Length above the cap is refused before reading the body.
        let declared = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n[",
            MAX_LOBBY_BYTES + 1
        );
        // No Content-Length: the body is streamed until close and must be capped while reading.
        let streamed = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{{\"name\":\"{}\"}}",
            "x".repeat(MAX_DIRECT_BYTES)
        );
        let (port, _, handle) = mock_raw(vec![
            ("/lobby.ashx/list", declared),
            ("/INFO", streamed.clone()),
            ("/JSON", streamed.clone()),
            ("/api/details", streamed),
        ])
        .await;

        let client = build_client().unwrap();
        let host = format!("http://127.0.0.1:{port}");
        let err = fetch_lobby(&client, None, &[&host], "").await.unwrap_err();
        assert!(err.contains("limit"), "{err}");
        let err = fetch_info(&client, "127.0.0.1", port).await.unwrap_err();
        assert!(err.contains("limit"), "{err}");
        let err = fetch_entry_list(&client, "127.0.0.1", port, "")
            .await
            .unwrap_err();
        assert!(err.contains("limit"), "{err}");
        assert!(
            fetch_extended_details(&client, "127.0.0.1", port, "")
                .await
                .is_none()
        );

        handle.abort();
    }

    #[tokio::test]
    async fn falls_back_across_lobby_hosts_when_first_errors() {
        let (bad_port, h1) = mock_http(vec![(
            "/lobby.ashx/list",
            "200 OK",
            "ERROR,UNKNOWN ERROR: 1064, DB".into(),
        )])
        .await;
        let (ok_port, h2) = mock_http(vec![(
            "/lobby.ashx/list",
            "200 OK",
            r#"[{"ip":"127.0.0.1","cport":8081,"port":9600,"name":"Track Day","track":"spa","cars":["ks_mazda_mx5_cup"],"clients":3,"maxclients":16}]"#.into(),
        )])
        .await;

        let client = build_client().unwrap();
        let h_bad = format!("http://127.0.0.1:{bad_port}");
        let h_ok = format!("http://127.0.0.1:{ok_port}");
        let list = fetch_lobby(&client, None, &[&h_bad, &h_ok], "76561198000000001")
            .await
            .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name.as_deref(), Some("Track Day"));

        h1.abort();
        h2.abort();
    }

    #[tokio::test]
    async fn fetches_info_entry_list_and_extended_details() {
        let (port, handle) = mock_http(vec![
            (
                "/INFO",
                "200 OK",
                r#"{"ip":"0.0.0.0","cport":8081,"port":9600,"name":"Wrapper \u21398081","track":"spa","cars":["ks_mazda_mx5_cup"],"clients":1,"maxclients":12,"pickup":true}"#.into(),
            ),
            (
                "/JSON",
                "200 OK",
                r#"{"Cars":[{"Model":"ks_mazda_mx5_cup","Skin":"01_red","DriverName":"Alice","DriverTeam":"RT","IsConnected":true},{"Model":"ks_mazda_mx5_cup","Skin":"02_blue","IsConnected":false}]}"#.into(),
            ),
            (
                "/api/details",
                "200 OK",
                r#"{"description":"Clean racing","ambientTemperature":24,"roadTemperature":32,"grip":98.5,"csp":{"requiredVersion":2144},"content":{"track":{"url":"https://example.com/spa.zip","version":"1.2"}}}"#.into(),
            ),
        ])
        .await;

        let client = build_client().unwrap();
        let info = fetch_info(&client, "127.0.0.1", port).await.unwrap();
        assert_eq!(info.ip, "127.0.0.1");
        assert!(info.loaded_directly);

        let entries = fetch_entry_list(&client, "127.0.0.1", port, "76561198000000001")
            .await
            .unwrap();
        assert_eq!(entries.cars.as_ref().unwrap().len(), 2);

        let details = fetch_extended_details(&client, "127.0.0.1", port, "76561198000000001")
            .await
            .unwrap();
        assert_eq!(details.description.as_deref(), Some("Clean racing"));
        assert_eq!(details.csp.unwrap().required_version, Some(2144));

        handle.abort();
    }
}
