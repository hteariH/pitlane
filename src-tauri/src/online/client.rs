//! HTTP client for Kunos lobby hosts and direct AC server endpoints
//! (`/INFO`, `/JSON|<guid>`, `/api/details?guid=<guid>`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Client;

use crate::error::AppError;

use super::protocol::{EntryListRaw, LobbyServerRaw, ServerDetailsRaw, is_valid_host};

/// Official Kunos master lobby hosts tried in order when no custom lobby URL is configured.
pub const DEFAULT_LOBBY_HOSTS: &[&str] = &["http://93.57.10.21", "http://lobby.assettocorsa.net"];
pub const KUNOS_USER_AGENT: &str = "Assetto Corsa Launcher";
const LOBBY_TIMEOUT: Duration = Duration::from_secs(15);
const DIRECT_TIMEOUT: Duration = Duration::from_secs(5);

pub fn build_client() -> Result<Client, AppError> {
    Client::builder()
        .user_agent(KUNOS_USER_AGENT)
        .connect_timeout(Duration::from_secs(5))
        .timeout(LOBBY_TIMEOUT)
        .gzip(true)
        .build()
        .map_err(|e| AppError::Online(format!("cannot initialize HTTP client: {e}")))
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
    let text = resp
        .text()
        .await
        .map_err(|e| format!("cannot read lobby response: {e}"))?;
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
    let mut info: LobbyServerRaw = resp
        .json()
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
    resp.json()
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
    resp.json().await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn mock_http(
        responses: Vec<(&'static str, &'static str, String)>,
    ) -> (u16, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = [0_u8; 2048];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let (status, body) = responses
                    .iter()
                    .find(|(prefix, _, _)| path.starts_with(prefix))
                    .map(|(_, st, b)| (*st, b.as_str()))
                    .unwrap_or(("404 Not Found", "not found"));
                let raw = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(raw.as_bytes()).await;
            }
        });
        (port, handle)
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
