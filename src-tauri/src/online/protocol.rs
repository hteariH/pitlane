//! Wire formats for Kunos lobby, AC server `/INFO`, `/JSON|<guid>`, `/api/details`,
//! plus the exported frontend DTOs and parsers.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::csp::CspCheck;

#[derive(Deserialize)]
#[serde(untagged)]
enum IntOrStr {
    Int(i64),
    Str(String),
}

fn deserialize_opt_vec_i32<'de, D>(de: D) -> Result<Option<Vec<i32>>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<Vec<IntOrStr>>::deserialize(de)?;
    Ok(opt.map(|items| {
        items
            .into_iter()
            .filter_map(|v| match v {
                IntOrStr::Int(n) => i32::try_from(n).ok(),
                IntOrStr::Str(s) => s.trim().parse::<i32>().ok(),
            })
            .collect()
    }))
}

fn deserialize_opt_vec_i64<'de, D>(de: D) -> Result<Option<Vec<i64>>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<Vec<IntOrStr>>::deserialize(de)?;
    Ok(opt.map(|items| {
        items
            .into_iter()
            .filter_map(|v| match v {
                IntOrStr::Int(n) => Some(n),
                IntOrStr::Str(s) => s.trim().parse::<i64>().ok(),
            })
            .collect()
    }))
}

/// Canonical server identifier (`<ip>:<http_port>`), matching Kunos/AC conventions.
pub fn server_id(ip: &str, http_port: u16) -> String {
    format!("{}:{http_port}", ip.trim())
}

/// True if `host` is a safe IPv4 literal or DNS hostname (no scheme, path, `@`, whitespace, etc.).
pub fn is_valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.starts_with('-')
        && !host.ends_with('-')
        && !host.contains("..")
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Parses an address entered by the user (`ip:port`, `http://ip:port/…`, or bare `ip`
/// defaulting to HTTP port `8081`).
pub fn parse_address(raw: &str) -> Result<(String, u16), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("enter a server address (IP:port)".into());
    }
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .unwrap_or(trimmed);
    let authority = without_scheme.split('/').next().unwrap_or("").trim();
    if authority.is_empty() {
        return Err("enter a server address (IP:port)".into());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => {
            let port: u16 = p
                .parse()
                .ok()
                .filter(|&v| v > 0)
                .ok_or_else(|| format!("invalid port: {p}"))?;
            (h.trim(), port)
        }
        None => (authority, 8081),
    };
    if !is_valid_host(host) {
        return Err(format!("invalid host: {host}"));
    }
    Ok((host.to_string(), port))
}

/// Strips the AC Server Wrapper / AssettoServer ` ℹ<port>` suffix from a server name,
/// returning `(clean_name, Option<ext_port>)`.
pub fn split_extended_port(raw_name: &str) -> (String, Option<u16>) {
    if let Some((left, right)) = raw_name.rsplit_once('\u{2139}') {
        let digits: String = right
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(port) = digits.parse::<u16>()
            && port > 0
        {
            return (left.trim_end().to_string(), Some(port));
        }
    }
    (raw_name.trim().to_string(), None)
}

/// Only allows valid `http://` and `https://` URLs with a host for external download links.
/// Embedded credentials are rejected: `https://trusted.example@evil.example/` would
/// otherwise display a trusted-looking prefix while pointing at another host.
pub fn sanitize_http_url(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.contains(char::is_whitespace) {
        return None;
    }
    let parsed = reqwest::Url::parse(s).ok()?;
    if matches!(parsed.scheme(), "http" | "https")
        && parsed.host().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none()
    {
        Some(parsed.to_string())
    } else {
        None
    }
}

/// Wire entry returned by `/lobby.ashx/list` and `/INFO`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LobbyServerRaw {
    pub ip: String,
    /// HTTP port (`cport`).
    #[serde(default)]
    pub cport: u16,
    /// UDP game port.
    #[serde(default)]
    pub port: u16,
    /// TCP game port.
    #[serde(default)]
    pub tport: u16,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub track: Option<String>,
    #[serde(default)]
    pub cars: Option<Vec<String>>,
    #[serde(default)]
    pub clients: u32,
    #[serde(default)]
    pub maxclients: u32,
    #[serde(default)]
    pub pass: bool,
    #[serde(default)]
    pub country: Option<Vec<String>>,
    #[serde(default)]
    pub session: i32,
    #[serde(default, deserialize_with = "deserialize_opt_vec_i32")]
    pub sessiontypes: Option<Vec<i32>>,
    #[serde(default, deserialize_with = "deserialize_opt_vec_i64")]
    pub durations: Option<Vec<i64>>,
    #[serde(default)]
    pub timeleft: i64,
    #[serde(default)]
    pub timeofday: i32,
    #[serde(default)]
    pub timed: bool,
    #[serde(default)]
    pub extra: bool,
    #[serde(default)]
    pub pickup: bool,
    #[serde(default)]
    pub pit: bool,
    /// Set to true when loaded directly from `/INFO` (durations are in minutes vs seconds).
    #[serde(skip)]
    pub loaded_directly: bool,
}

impl LobbyServerRaw {
    pub fn id(&self) -> String {
        server_id(&self.ip, self.cport)
    }

    pub fn clean_name_and_ext_port(&self) -> (String, Option<u16>) {
        let raw = self.name.as_deref().unwrap_or("").trim();
        let (clean, ext) = split_extended_port(raw);
        let name = if clean.is_empty() { self.id() } else { clean };
        (name, ext)
    }

    pub fn country_pair(&self) -> (String, String) {
        match self.country.as_deref() {
            Some([name, code, ..]) => (name.trim().to_string(), code.trim().to_uppercase()),
            Some([name]) => (name.trim().to_string(), String::new()),
            _ => (String::new(), String::new()),
        }
    }

    pub fn sessions(&self) -> Vec<ServerSession> {
        let types = self.sessiontypes.as_deref().unwrap_or(&[]);
        let durations = self.durations.as_deref().unwrap_or(&[]);
        let active_type = if self.loaded_directly {
            usize::try_from(self.session)
                .ok()
                .and_then(|idx| types.get(idx))
                .copied()
        } else {
            Some(self.session)
        };
        types
            .iter()
            .enumerate()
            .map(|(i, &ty)| {
                let kind = SessionKind::from_code(ty);
                let raw_dur = durations.get(i).copied().unwrap_or(0).max(0) as u32;
                let (duration_seconds, laps) = if kind == SessionKind::Race && !self.timed {
                    (0, raw_dur)
                } else if self.loaded_directly && raw_dur < 6000 {
                    (raw_dur.saturating_mul(60), 0)
                } else {
                    (raw_dur, 0)
                };
                ServerSession {
                    kind,
                    duration_seconds,
                    laps,
                    active: active_type == Some(ty),
                }
            })
            .collect()
    }
}

/// Wire entry returned by `/JSON|<guid>`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EntryListRaw {
    #[serde(rename = "Cars")]
    pub cars: Option<Vec<EntryCarRaw>>,
    #[serde(rename = "Features")]
    pub features: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EntryCarRaw {
    #[serde(rename = "Model")]
    pub model: Option<String>,
    #[serde(rename = "Skin")]
    pub skin: Option<String>,
    #[serde(rename = "DriverName")]
    pub driver_name: Option<String>,
    #[serde(rename = "DriverTeam")]
    pub driver_team: Option<String>,
    #[serde(rename = "IsConnected")]
    pub is_connected: bool,
    #[serde(rename = "IsRequestedGUID")]
    pub is_requested_guid: bool,
    #[serde(rename = "IsEntryList")]
    pub is_entry_list: bool,
}

impl EntryCarRaw {
    /// Strips any `/<csp-params>` suffix appended to skin ids by AssettoServer/CSP.
    pub fn clean_skin(&self) -> String {
        let raw = self.skin.as_deref().unwrap_or("").trim();
        raw.split('/').next().unwrap_or("").to_string()
    }
}

/// Wire entry returned by `/api/details?guid=<guid>` (AC Server Wrapper / AssettoServer).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServerDetailsRaw {
    pub description: Option<String>,
    pub ambient_temperature: Option<f32>,
    pub road_temperature: Option<f32>,
    pub current_weather_id: Option<String>,
    pub grip: Option<f32>,
    pub content: Option<ContentConfigRaw>,
    pub csp: Option<CspRaw>,
    pub players: Option<EntryListRaw>,
    pub features: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContentConfigRaw {
    pub cars: Option<HashMap<String, ContentDownloadRaw>>,
    pub track: Option<ContentDownloadRaw>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContentDownloadRaw {
    pub url: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CspRaw {
    pub required_version: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum SessionKind {
    Booking,
    Practice,
    Qualify,
    Race,
    Other,
}

impl SessionKind {
    pub fn from_code(code: i32) -> Self {
        match code {
            0 => Self::Booking,
            1 => Self::Practice,
            2 => Self::Qualify,
            3 => Self::Race,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ServerSession {
    pub kind: SessionKind,
    pub duration_seconds: u32,
    pub laps: u32,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ServerSummary {
    pub id: String,
    pub ip: String,
    pub http_port: u16,
    pub udp_port: u16,
    pub name: String,
    /// Raw AC track string (e.g. `ks_nordschleife-endurance` or `spa`).
    pub track_raw: String,
    /// Resolved local track display name if installed, else formatted raw id.
    pub track_name: String,
    pub cars: Vec<String>,
    pub clients: u32,
    pub max_clients: u32,
    pub ping_ms: Option<u32>,
    pub password: bool,
    pub country: String,
    pub country_code: String,
    pub has_all_content: bool,
    pub missing_count: u32,
    pub favourite: bool,
    pub manual: bool,
    pub csp_required: Option<u32>,
    pub csp_status: CspCheck,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ServerPlayer {
    pub name: String,
    pub team: String,
    pub car_id: String,
    pub car_name: String,
    pub skin: String,
    pub is_me: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FreeCarSlot {
    pub car_id: String,
    pub car_name: String,
    pub owned: bool,
    pub free_slots: u32,
    pub skins: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum MissingKind {
    Car,
    Track,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct MissingContent {
    pub kind: MissingKind,
    pub id: String,
    pub download_url: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ServerDetails {
    pub summary: ServerSummary,
    pub track_id: String,
    pub layout: String,
    pub has_track: bool,
    pub pickup: bool,
    pub time_left_seconds: u32,
    pub sessions: Vec<ServerSession>,
    pub players: Vec<ServerPlayer>,
    pub free_cars: Vec<FreeCarSlot>,
    pub missing: Vec<MissingContent>,
    pub description: Option<String>,
    pub weather: Option<String>,
    pub ambient_temp: Option<f32>,
    pub road_temp: Option<f32>,
    pub grip: Option<f32>,
    pub csp_required: Option<u32>,
    pub csp_status: CspCheck,
    pub installed_csp_version: Option<String>,
    pub installed_csp_build: Option<u32>,
    /// Non-null when the live `/INFO` or `/JSON` query failed and partial info is shown.
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ServerSort {
    #[default]
    Players,
    Ping,
    Name,
}

#[derive(Debug, Clone, Default, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", default)]
pub struct ServerQuery {
    pub search: String,
    pub have_all_content: bool,
    pub no_password: bool,
    pub non_empty: bool,
    pub favourites_only: bool,
    pub country: Option<String>,
    pub sort: ServerSort,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ServerListPage {
    pub servers: Vec<ServerSummary>,
    pub countries: Vec<String>,
    pub total_unfiltered: u32,
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct JoinServerRequest {
    pub ip: String,
    pub http_port: u16,
    pub udp_port: u16,
    pub server_name: String,
    pub track_id: String,
    pub layout: String,
    pub car_id: String,
    pub skin_id: String,
    pub password: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_addresses_with_and_without_ports_and_schemes() {
        assert_eq!(
            parse_address("192.168.1.10:8081").unwrap(),
            ("192.168.1.10".into(), 8081)
        );
        assert_eq!(
            parse_address("http://example.com:9000/INFO").unwrap(),
            ("example.com".into(), 9000)
        );
        assert_eq!(
            parse_address("10.0.0.5").unwrap(),
            ("10.0.0.5".into(), 8081)
        );
        assert!(parse_address("").is_err());
        assert!(parse_address("1.2.3.4:0").is_err());
        assert!(parse_address("1.2.3.4:abc").is_err());
        assert!(parse_address("bad host:8081").is_err());
    }

    #[test]
    fn splits_extended_port_from_wrapper_server_name() {
        assert_eq!(
            split_extended_port("Nordschleife Track Day \u{2139}8082"),
            ("Nordschleife Track Day".into(), Some(8082))
        );
        assert_eq!(
            split_extended_port("Plain Server"),
            ("Plain Server".into(), None)
        );
    }

    #[test]
    fn sanitizes_download_urls() {
        assert_eq!(
            sanitize_http_url(Some(" https://example.com/mod.zip ")),
            Some("https://example.com/mod.zip".into())
        );
        assert_eq!(sanitize_http_url(Some("file:///C:/evil.exe")), None);
        assert_eq!(sanitize_http_url(Some("javascript:alert(1)")), None);
        assert_eq!(sanitize_http_url(Some("https://a.com/has space")), None);
        assert_eq!(
            sanitize_http_url(Some("https://racedepartment.com@evil.example/mod.zip")),
            None
        );
        assert_eq!(
            sanitize_http_url(Some("https://user:secret@example.com/mod.zip")),
            None
        );
        assert_eq!(
            sanitize_http_url(Some("http://:pw@example.com/mod.zip")),
            None
        );
    }

    #[test]
    fn normalizes_sessions_from_lobby_and_direct_info() {
        let mut raw = LobbyServerRaw {
            session: 1,
            sessiontypes: Some(vec![1, 2, 3]),
            durations: Some(vec![15, 10, 5]),
            loaded_directly: true,
            ..LobbyServerRaw::default()
        };
        let s = raw.sessions();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].kind, SessionKind::Practice);
        assert_eq!(s[0].duration_seconds, 900);
        assert!(!s[0].active);
        assert_eq!(s[1].kind, SessionKind::Qualify);
        assert_eq!(s[1].duration_seconds, 600);
        assert!(s[1].active);
        assert_eq!(s[2].kind, SessionKind::Race);
        assert_eq!(s[2].laps, 5);

        raw.loaded_directly = false;
        raw.session = 3;
        raw.timed = true;
        raw.durations = Some(vec![900, 600, 1200]);
        let lobby_s = raw.sessions();
        assert!(lobby_s[2].active);
        assert_eq!(lobby_s[2].duration_seconds, 1200);
        assert_eq!(lobby_s[2].laps, 0);
    }

    #[test]
    fn deserializes_stringified_sessiontypes_and_durations_from_kunos_lobby() {
        let json = r#"{"ip":"51.77.43.82","port":19296,"cport":18296,"tport":19296,"name":"Test","clients":2,"maxclients":32,"track":"spa","cars":["ks_mazda_mx5_cup"],"timeofday":-120,"session":1,"sessiontypes":["1","3"],"durations":["10080","10"],"timeleft":216858,"country":["Poland","PL"],"pass":false,"pickup":true,"timed":false}"#;
        let raw: LobbyServerRaw = serde_json::from_str(json).unwrap();
        assert_eq!(raw.sessiontypes.as_deref(), Some(&[1, 3][..]));
        assert_eq!(raw.durations.as_deref(), Some(&[10080, 10][..]));
        let sessions = raw.sessions();
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].kind, SessionKind::Practice);
        assert_eq!(sessions[0].duration_seconds, 10080);
        assert_eq!(sessions[1].kind, SessionKind::Race);
        assert_eq!(sessions[1].laps, 10);
    }
}
