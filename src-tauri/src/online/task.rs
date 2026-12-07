//! Background server list refresh + bounded parallel UDP ping, in-memory server table,
//! filtering/sorting, and server details assembly.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde::Serialize;
use tokio::task::JoinSet;

use super::client::{
    DEFAULT_LOBBY_HOSTS, build_client, fetch_entry_list, fetch_extended_details, fetch_info,
    fetch_lobby,
};
use super::content_check::{InstalledContent, check_server_content};
use super::ping::{MAX_PING_IN_FLIGHT, PING_TIMEOUT, PingTarget, ping_batch};
use super::protocol::{
    EntryCarRaw, EntryListRaw, FreeCarSlot, LobbyServerRaw, MissingContent, MissingKind,
    ServerDetails, ServerDetailsRaw, ServerListPage, ServerPlayer, ServerQuery, ServerSort,
    ServerSummary, is_valid_host, sanitize_http_url, server_id,
};
use super::store::{LobbyCache, SavedServer, load_cache, save_cache};
use crate::csp::{CspInfo, evaluate_requirement};

/// Maximum rows returned per page to keep WebView2 table rendering instant even with 9,000+ lobby servers.
const MAX_LIST_ROWS: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct OnlineStatus {
    pub loading: bool,
    pub pinging: bool,
    pub pinged: u32,
    pub total: u32,
    pub stale: bool,
    pub error: Option<String>,
    pub fetched_at: Option<u32>,
    pub servers_count: u32,
}

#[derive(Debug, Clone)]
pub struct CachedServer {
    pub raw: LobbyServerRaw,
    pub ping_ms: Option<u32>,
    pub csp_required: Option<u32>,
}

#[derive(Default)]
struct Inner {
    status: OnlineStatus,
    servers: HashMap<String, CachedServer>,
    generation: u64,
    cache_loaded: bool,
}

#[derive(Default)]
pub struct OnlineState {
    inner: Mutex<Inner>,
    generation: AtomicU64,
    http: OnceLock<Client>,
}

fn unix_seconds() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

impl OnlineState {
    pub fn client(&self) -> Result<Client, crate::error::AppError> {
        if let Some(c) = self.http.get() {
            return Ok(c.clone());
        }
        let c = build_client()?;
        Ok(self.http.get_or_init(|| c).clone())
    }

    pub fn snapshot_status(&self) -> OnlineStatus {
        self.inner
            .lock()
            .map(|s| s.status.clone())
            .unwrap_or_default()
    }

    pub fn needs_cache_load(&self) -> bool {
        self.inner.lock().map(|s| !s.cache_loaded).unwrap_or(false)
    }

    /// Populates the in-memory table from an already-read disposable lobby cache (no I/O under lock).
    pub fn apply_loaded_cache(&self, cache: Option<LobbyCache>) {
        let Ok(mut s) = self.inner.lock() else {
            return;
        };
        if s.cache_loaded {
            return;
        }
        s.cache_loaded = true;
        if let Some(cache) = cache {
            for mut raw in cache.servers {
                let host = raw.ip.trim().to_string();
                if !is_valid_host(&host) || raw.cport == 0 {
                    continue;
                }
                raw.ip = host;
                let id = raw.id();
                s.servers.entry(id).or_insert(CachedServer {
                    raw,
                    ping_ms: None,
                    csp_required: None,
                });
            }
            s.status.fetched_at = Some(cache.fetched_at);
            s.status.servers_count = s.servers.len() as u32;
        }
    }

    /// Ensures `lobby_cache.json` is loaded once off the async runtime and outside the mutex.
    pub async fn ensure_cache_loaded(self: &Arc<Self>, cache_path: PathBuf) {
        if !self.needs_cache_load() {
            return;
        }
        let loaded = tokio::task::spawn_blocking(move || load_cache(&cache_path))
            .await
            .ok()
            .flatten();
        self.apply_loaded_cache(loaded);
    }

    /// Begins a new refresh generation, returning its id (or None if already fetching the lobby).
    pub fn begin_refresh(&self) -> Option<u64> {
        let mut s = self.inner.lock().ok()?;
        if s.status.loading {
            return None;
        }
        s.generation += 1;
        let gen_id = s.generation;
        self.generation.store(gen_id, AtomicOrdering::Release);
        s.status.loading = true;
        s.status.pinging = false;
        s.status.pinged = 0;
        s.status.error = None;
        Some(gen_id)
    }

    /// Rolls back `loading` if launching the background refresh failed before spawning.
    pub fn cancel_refresh(&self, generation: u64, error: String) {
        if let Ok(mut s) = self.inner.lock()
            && s.generation == generation
        {
            s.status.loading = false;
            s.status.stale = s.status.fetched_at.is_some();
            s.status.error = Some(error);
        }
    }

    pub fn upsert_server(&self, raw: LobbyServerRaw, ping_ms: Option<u32>) {
        if let Ok(mut s) = self.inner.lock() {
            let id = raw.id();
            let prev = s.servers.get(&id).cloned();
            s.servers.insert(
                id,
                CachedServer {
                    raw,
                    ping_ms: ping_ms.or_else(|| prev.as_ref().and_then(|p| p.ping_ms)),
                    csp_required: prev.and_then(|p| p.csp_required),
                },
            );
            s.status.servers_count = s.servers.len() as u32;
        }
    }

    pub fn update_csp(&self, id: &str, csp_required: Option<u32>) {
        if let Ok(mut s) = self.inner.lock()
            && let Some(entry) = s.servers.get_mut(id)
        {
            entry.csp_required = csp_required;
        }
    }

    pub fn get_cached(&self, id: &str) -> Option<CachedServer> {
        self.inner.lock().ok()?.servers.get(id).cloned()
    }

    pub fn remove_server(&self, id: &str) {
        if let Ok(mut s) = self.inner.lock() {
            s.servers.remove(id);
            s.status.servers_count = s.servers.len() as u32;
        }
    }

    pub fn list_page(
        &self,
        query: &ServerQuery,
        installed: &InstalledContent,
        saved: &HashMap<String, SavedServer>,
        csp: &CspInfo,
    ) -> ServerListPage {
        let cached: Vec<CachedServer> = self
            .inner
            .lock()
            .map(|s| s.servers.values().cloned().collect())
            .unwrap_or_default();

        let mut by_id: HashMap<String, CachedServer> = HashMap::new();
        for entry in cached {
            by_id.insert(entry.raw.id(), entry);
        }
        // Include saved manual / favourite servers even if the lobby did not return them.
        for s in saved.values() {
            if (s.manual || s.favourite) && !by_id.contains_key(&s.id) {
                by_id.insert(
                    s.id.clone(),
                    CachedServer {
                        raw: LobbyServerRaw {
                            ip: s.ip.clone(),
                            cport: s.http_port,
                            name: if s.last_name.is_empty() {
                                None
                            } else {
                                Some(s.last_name.clone())
                            },
                            ..LobbyServerRaw::default()
                        },
                        ping_ms: None,
                        csp_required: None,
                    },
                );
            }
        }

        let mut countries_set = BTreeSet::new();
        let mut summaries = Vec::with_capacity(by_id.len());
        for entry in by_id.values() {
            let meta = saved.get(&entry.raw.id());
            let summary = summarize(
                &entry.raw,
                entry.ping_ms,
                entry.csp_required,
                installed,
                meta,
                csp,
            );
            if !summary.country.is_empty() {
                countries_set.insert(summary.country.clone());
            }
            summaries.push(summary);
        }

        let total_unfiltered = summaries.len() as u32;
        let needle = query.search.trim().to_lowercase();
        let country_filter = query
            .country
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());

        summaries.retain(|s| {
            if query.have_all_content && !s.has_all_content {
                return false;
            }
            if query.no_password && s.password {
                return false;
            }
            if query.non_empty && s.clients == 0 {
                return false;
            }
            if query.favourites_only && !s.favourite {
                return false;
            }
            if let Some(c) = country_filter
                && !s.country.eq_ignore_ascii_case(c)
            {
                return false;
            }
            if !needle.is_empty() {
                let hit = s.name.to_lowercase().contains(&needle)
                    || s.track_name.to_lowercase().contains(&needle)
                    || s.track_raw.to_lowercase().contains(&needle)
                    || s.id.to_lowercase().contains(&needle)
                    || s.cars.iter().any(|c| c.to_lowercase().contains(&needle));
                if !hit {
                    return false;
                }
            }
            true
        });

        summaries.sort_by(|a, b| compare_servers(a, b, query.sort));
        summaries.truncate(MAX_LIST_ROWS);

        ServerListPage {
            servers: summaries,
            countries: countries_set.into_iter().collect(),
            total_unfiltered,
        }
    }
}

fn compare_servers(a: &ServerSummary, b: &ServerSummary, sort: ServerSort) -> Ordering {
    let primary = match sort {
        ServerSort::Players => b
            .clients
            .cmp(&a.clients)
            .then_with(|| opt_ping_cmp(a.ping_ms, b.ping_ms)),
        ServerSort::Ping => {
            opt_ping_cmp(a.ping_ms, b.ping_ms).then_with(|| b.clients.cmp(&a.clients))
        }
        ServerSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    };
    primary
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.id.cmp(&b.id))
}

fn opt_ping_cmp(a: Option<u32>, b: Option<u32>) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => x.cmp(&y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

pub fn summarize(
    raw: &LobbyServerRaw,
    ping_ms: Option<u32>,
    csp_required: Option<u32>,
    installed: &InstalledContent,
    saved: Option<&SavedServer>,
    csp: &CspInfo,
) -> ServerSummary {
    let (name, _ext) = raw.clean_name_and_ext_port();
    let (country, country_code) = raw.country_pair();
    let cars: Vec<String> = raw
        .cars
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect();
    let track_raw = raw.track.clone().unwrap_or_default();
    let check = check_server_content(&track_raw, &cars, installed);
    ServerSummary {
        id: raw.id(),
        ip: raw.ip.clone(),
        http_port: raw.cport,
        udp_port: raw.port,
        name,
        track_raw,
        track_name: check.track.display_name,
        cars,
        clients: raw.clients,
        max_clients: raw.maxclients,
        ping_ms,
        password: raw.pass,
        country,
        country_code,
        has_all_content: check.has_all_content,
        missing_count: check.missing_count,
        favourite: saved.is_some_and(|s| s.favourite),
        manual: saved.is_some_and(|s| s.manual),
        csp_required,
        csp_status: evaluate_requirement(csp_required, csp),
    }
}

pub struct RefreshInput {
    pub state: Arc<OnlineState>,
    pub generation: u64,
    pub custom_lobby_url: Option<String>,
    pub guid: String,
    pub cache_path: PathBuf,
    pub manual_targets: Vec<(String, u16)>,
}

/// Runs the background lobby fetch + manual `/INFO` queries + bounded UDP ping sweep.
pub async fn run_refresh(input: RefreshInput) {
    let client = match input.state.client() {
        Ok(c) => c,
        Err(e) => {
            input.state.cancel_refresh(input.generation, e.to_string());
            return;
        }
    };

    let lobby_fut = fetch_lobby(
        &client,
        input.custom_lobby_url.as_deref(),
        DEFAULT_LOBBY_HOSTS,
        &input.guid,
    );
    let manuals_fut = async {
        let mut set = JoinSet::new();
        for (ip, port) in input.manual_targets {
            let c = client.clone();
            set.spawn(async move { fetch_info(&c, &ip, port).await.ok() });
        }
        let mut out = Vec::new();
        while let Some(res) = set.join_next().await {
            if let Ok(Some(info)) = res {
                out.push(info);
            }
        }
        out
    };
    let (lobby_res, manual_infos) = tokio::join!(lobby_fut, manuals_fut);

    // Write the disposable cache off the async runtime and outside the state mutex.
    let cache_to_save = match &lobby_res {
        Ok(list) => Some((
            unix_seconds(),
            LobbyCache {
                fetched_at: unix_seconds(),
                servers: list.clone(),
            },
        )),
        Err(_) => None,
    };
    if let Some((_, cache)) = cache_to_save.as_ref() {
        let path = input.cache_path.clone();
        let cache = cache.clone();
        if let Ok(Err(e)) = tokio::task::spawn_blocking(move || save_cache(&path, &cache)).await {
            log::warn!("cannot write lobby cache: {e}");
        }
    }

    let targets: Vec<PingTarget> = {
        let Ok(mut s) = input.state.inner.lock() else {
            return;
        };
        if s.generation != input.generation {
            return;
        }
        match lobby_res {
            Ok(list) => {
                let now = cache_to_save.map(|(t, _)| t).unwrap_or_else(unix_seconds);
                let prev_pings: HashMap<String, (Option<u32>, Option<u32>)> = s
                    .servers
                    .iter()
                    .map(|(k, v)| (k.clone(), (v.ping_ms, v.csp_required)))
                    .collect();
                s.servers.clear();
                for raw in list {
                    let id = raw.id();
                    let (ping_ms, csp_required) =
                        prev_pings.get(&id).copied().unwrap_or((None, None));
                    s.servers.insert(
                        id,
                        CachedServer {
                            raw,
                            ping_ms,
                            csp_required,
                        },
                    );
                }
                s.status.stale = false;
                s.status.error = None;
                s.status.fetched_at = Some(now);
            }
            Err(err) => {
                s.status.stale = s.status.fetched_at.is_some();
                s.status.error = Some(err);
            }
        }
        for info in manual_infos {
            let id = info.id();
            let prev = s.servers.get(&id).cloned();
            s.servers.insert(
                id,
                CachedServer {
                    raw: info,
                    ping_ms: prev.as_ref().and_then(|p| p.ping_ms),
                    csp_required: prev.and_then(|p| p.csp_required),
                },
            );
        }
        s.status.loading = false;
        s.status.servers_count = s.servers.len() as u32;
        let mut entries_for_ping: Vec<(&CachedServer, u32)> = s
            .servers
            .values()
            .filter(|e| e.raw.port > 0)
            .map(|e| (e, e.raw.clients))
            .collect();
        // Ping populated servers first so users see live latency on active lobbies within seconds.
        entries_for_ping.sort_by_key(|a| std::cmp::Reverse(a.1));
        let targets: Vec<PingTarget> = entries_for_ping
            .into_iter()
            .map(|(e, _)| PingTarget {
                id: e.raw.id(),
                ip: e.raw.ip.clone(),
                udp_port: e.raw.port,
            })
            .collect();
        s.status.pinging = !targets.is_empty();
        s.status.pinged = 0;
        s.status.total = targets.len() as u32;
        targets
    };

    if targets.is_empty() {
        return;
    }

    let state_cancel = input.state.clone();
    let state_cb = input.state.clone();
    let generation = input.generation;
    ping_batch(
        targets,
        MAX_PING_IN_FLIGHT,
        PING_TIMEOUT,
        move || state_cancel.generation.load(AtomicOrdering::Acquire) != generation,
        move |id, ms| {
            if let Ok(mut s) = state_cb.inner.lock()
                && s.generation == generation
            {
                if let Some(entry) = s.servers.get_mut(&id) {
                    entry.ping_ms = ms;
                }
                s.status.pinged = s.status.pinged.saturating_add(1);
            }
        },
    )
    .await;

    if let Ok(mut s) = input.state.inner.lock()
        && s.generation == generation
    {
        s.status.pinging = false;
    }
}

/// Fetches live details (`/INFO`, `/JSON|<guid>`, `/api/details`) for one server in parallel
/// and assembles the details DTO.
pub async fn load_server_details(
    state: &OnlineState,
    ip: &str,
    http_port: u16,
    guid: &str,
    installed: &InstalledContent,
    saved: Option<&SavedServer>,
    csp: &CspInfo,
) -> Result<ServerDetails, String> {
    let client = state.client().map_err(|e| e.to_string())?;
    let id = server_id(ip, http_port);
    let cached = state.get_cached(&id);

    let (info_res, entry_res) = tokio::join!(
        fetch_info(&client, ip, http_port),
        fetch_entry_list(&client, ip, http_port, guid)
    );

    let mut warning: Option<String> = None;
    let info_failed = info_res.is_err();
    let raw = match info_res {
        Ok(info) => {
            state.upsert_server(info.clone(), None);
            info
        }
        Err(e) => {
            if let Some(c) = &cached {
                warning = Some(e);
                c.raw.clone()
            } else {
                return Err(e);
            }
        }
    };

    let (_, ext_port) = raw.clean_name_and_ext_port();
    let details_port = ext_port.unwrap_or(http_port);
    // Avoid an extra 5s wait against the same port if both /INFO and /JSON already failed.
    let ext = if info_failed && entry_res.is_err() && details_port == http_port {
        None
    } else {
        fetch_extended_details(&client, ip, details_port, guid).await
    };

    let entries = match entry_res {
        Ok(e) => Some(e),
        Err(e) => {
            if warning.is_none() && ext.as_ref().and_then(|d| d.players.as_ref()).is_none() {
                warning = Some(e);
            }
            None
        }
    };

    let ping_ms = cached.as_ref().and_then(|c| c.ping_ms);
    let csp_required = ext
        .as_ref()
        .and_then(|d| d.csp.as_ref())
        .and_then(|c| c.required_version)
        .filter(|&v| v > 0);
    if ext.is_some() {
        state.update_csp(&id, csp_required);
    }

    Ok(assemble_details(
        &raw,
        ping_ms,
        entries.as_ref(),
        ext.as_ref(),
        installed,
        saved,
        csp,
        warning,
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn assemble_details(
    raw: &LobbyServerRaw,
    ping_ms: Option<u32>,
    entries: Option<&EntryListRaw>,
    ext: Option<&ServerDetailsRaw>,
    installed: &InstalledContent,
    saved: Option<&SavedServer>,
    csp: &CspInfo,
    warning: Option<String>,
) -> ServerDetails {
    let csp_required = ext
        .as_ref()
        .and_then(|d| d.csp.as_ref())
        .and_then(|c| c.required_version)
        .filter(|&v| v > 0);
    let summary = summarize(raw, ping_ms, csp_required, installed, saved, csp);
    let csp_status = summary.csp_status;
    let check = check_server_content(&summary.track_raw, &summary.cars, installed);

    let entry_cars: &[EntryCarRaw] = entries
        .and_then(|e| e.cars.as_deref())
        .or_else(|| ext.and_then(|d| d.players.as_ref()?.cars.as_deref()))
        .unwrap_or(&[]);

    let mut players = Vec::new();
    // Preserve car order for free slots: model_lower -> (car_id, free_count, skins)
    let mut free_map: HashMap<String, (String, u32, Vec<String>)> = HashMap::new();
    let mut free_order: Vec<String> = Vec::new();

    for slot in entry_cars {
        let model = slot.model.as_deref().unwrap_or("").trim();
        if model.is_empty() {
            continue;
        }
        let skin = slot.clean_skin();
        if slot.is_connected {
            let car_name = installed
                .car(model)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| model.to_string());
            players.push(ServerPlayer {
                name: slot
                    .driver_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Driver")
                    .to_string(),
                team: slot
                    .driver_team
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string(),
                car_id: model.to_string(),
                car_name,
                skin,
                is_me: slot.is_requested_guid,
            });
        } else {
            let key = model.to_lowercase();
            let entry = free_map.entry(key.clone()).or_insert_with(|| {
                free_order.push(key);
                (model.to_string(), 0, Vec::new())
            });
            entry.1 += 1;
            if !skin.is_empty() && !entry.2.contains(&skin) {
                entry.2.push(skin);
            }
        }
    }

    // If `/JSON` gave no slots (e.g. partial cached info), still list the server's cars so the
    // user sees what models run on it.
    if entry_cars.is_empty() {
        for car in &summary.cars {
            let key = car.to_lowercase();
            free_map.entry(key.clone()).or_insert_with(|| {
                free_order.push(key);
                let skins = installed
                    .car(car)
                    .map(|c| c.skins.clone())
                    .unwrap_or_default();
                (car.clone(), 0, skins)
            });
        }
    }

    let free_cars: Vec<FreeCarSlot> = free_order
        .into_iter()
        .filter_map(|key| free_map.remove(&key))
        .map(|(raw_car_id, free_slots, mut skins)| {
            let local = installed.car(&raw_car_id);
            let owned = local.is_some();
            let car_id = local.map(|c| c.id.clone()).unwrap_or(raw_car_id);
            let car_name = local
                .map(|c| c.name.clone())
                .unwrap_or_else(|| car_id.clone());
            if skins.is_empty()
                && let Some(c) = local
            {
                skins = c.skins.clone();
            }
            FreeCarSlot {
                car_id,
                car_name,
                owned,
                free_slots,
                skins,
            }
        })
        .collect();

    let content_cfg = ext.and_then(|d| d.content.as_ref());
    let mut missing = Vec::new();
    if !check.track.installed {
        let dl = content_cfg.and_then(|c| c.track.as_ref());
        missing.push(MissingContent {
            kind: MissingKind::Track,
            id: summary.track_raw.clone(),
            download_url: sanitize_http_url(dl.and_then(|d| d.url.as_deref())),
            version: dl.and_then(|d| d.version.clone()),
        });
    }
    for car_id in &check.missing_cars {
        let dl = content_cfg.and_then(|c| {
            let cars = c.cars.as_ref()?;
            cars.get(car_id).or_else(|| {
                cars.iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(car_id))
                    .map(|(_, v)| v)
            })
        });
        missing.push(MissingContent {
            kind: MissingKind::Car,
            id: car_id.clone(),
            download_url: sanitize_http_url(dl.and_then(|d| d.url.as_deref())),
            version: dl.and_then(|d| d.version.clone()),
        });
    }

    ServerDetails {
        summary,
        track_id: check.track.track_id,
        layout: check.track.layout,
        has_track: check.track.installed,
        pickup: raw.pickup,
        time_left_seconds: raw.timeleft.clamp(0, u32::MAX as i64) as u32,
        sessions: raw.sessions(),
        players,
        free_cars,
        missing,
        description: ext
            .and_then(|d| d.description.clone())
            .filter(|s| !s.trim().is_empty()),
        weather: ext.and_then(|d| d.current_weather_id.clone()),
        ambient_temp: ext.and_then(|d| d.ambient_temperature),
        road_temp: ext.and_then(|d| d.road_temperature),
        grip: ext.and_then(|d| d.grip),
        csp_required,
        csp_status,
        installed_csp_version: csp.version.clone(),
        installed_csp_build: csp.build,
        warning,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::FakeAc;
    use crate::{indexdb, scanner};

    fn sample_installed() -> (tempfile::TempDir, InstalledContent) {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let thumbs = tmp.path().join("thumbs");
        std::fs::create_dir_all(&thumbs).unwrap();
        let mut idx = indexdb::open(&tmp.path().join("index.db")).unwrap();
        scanner::scan(&ac.root, &mut idx, &thumbs, &|_, _| {}).unwrap();
        let installed = InstalledContent::from_index(&idx).unwrap();
        (tmp, installed)
    }

    #[test]
    fn filters_and_sorts_servers_including_manual_and_favourites() {
        let (_tmp, installed) = sample_installed();
        let state = OnlineState::default();
        state.upsert_server(
            LobbyServerRaw {
                ip: "1.1.1.1".into(),
                cport: 8081,
                port: 9600,
                name: Some("Spa Cup".into()),
                track: Some("spa".into()),
                cars: Some(vec!["ks_mazda_mx5_cup".into()]),
                clients: 8,
                maxclients: 24,
                country: Some(vec!["Germany".into(), "DE".into()]),
                ..LobbyServerRaw::default()
            },
            Some(35),
        );
        state.upsert_server(
            LobbyServerRaw {
                ip: "2.2.2.2".into(),
                cport: 8081,
                port: 9600,
                name: Some("Private Mod".into()),
                track: Some("missing_track".into()),
                cars: Some(vec!["missing_car".into()]),
                clients: 12,
                maxclients: 16,
                pass: true,
                country: Some(vec!["Italy".into(), "IT".into()]),
                ..LobbyServerRaw::default()
            },
            Some(20),
        );
        let mut saved = HashMap::new();
        saved.insert(
            "1.1.1.1:8081".into(),
            SavedServer {
                id: "1.1.1.1:8081".into(),
                ip: "1.1.1.1".into(),
                http_port: 8081,
                favourite: true,
                manual: false,
                last_name: "Spa Cup".into(),
            },
        );

        let csp = CspInfo::default();
        let all = state.list_page(&ServerQuery::default(), &installed, &saved, &csp);
        assert_eq!(all.total_unfiltered, 2);
        assert_eq!(all.countries, vec!["Germany", "Italy"]);
        // Default sort is Players descending.
        assert_eq!(all.servers[0].id, "2.2.2.2:8081");
        assert_eq!(all.servers[1].id, "1.1.1.1:8081");

        let by_ping = state.list_page(
            &ServerQuery {
                sort: ServerSort::Ping,
                ..ServerQuery::default()
            },
            &installed,
            &saved,
            &csp,
        );
        assert_eq!(by_ping.servers[0].id, "2.2.2.2:8081");

        let filtered = state.list_page(
            &ServerQuery {
                have_all_content: true,
                no_password: true,
                favourites_only: true,
                ..ServerQuery::default()
            },
            &installed,
            &saved,
            &csp,
        );
        assert_eq!(filtered.servers.len(), 1);
        assert_eq!(filtered.servers[0].name, "Spa Cup");
    }

    #[test]
    fn assembles_players_free_slots_and_missing_content_links() {
        let (_tmp, installed) = sample_installed();
        let raw = LobbyServerRaw {
            ip: "1.1.1.1".into(),
            cport: 8081,
            port: 9600,
            name: Some("Mixed Grid \u{2139}8081".into()),
            track: Some("spa".into()),
            cars: Some(vec!["ks_mazda_mx5_cup".into(), "mod_gt3".into()]),
            clients: 1,
            maxclients: 10,
            pickup: true,
            ..LobbyServerRaw::default()
        };
        let entries = EntryListRaw {
            cars: Some(vec![
                EntryCarRaw {
                    model: Some("ks_mazda_mx5_cup".into()),
                    skin: Some("01_red/csp_extra".into()),
                    driver_name: Some("Alice".into()),
                    driver_team: Some("Apex".into()),
                    is_connected: true,
                    is_requested_guid: false,
                    is_entry_list: true,
                },
                EntryCarRaw {
                    model: Some("ks_mazda_mx5_cup".into()),
                    skin: Some("02_blue".into()),
                    is_connected: false,
                    ..EntryCarRaw::default()
                },
                EntryCarRaw {
                    model: Some("mod_gt3".into()),
                    skin: Some("default".into()),
                    is_connected: false,
                    ..EntryCarRaw::default()
                },
            ]),
            features: None,
        };
        let mut car_dl = HashMap::new();
        car_dl.insert(
            "mod_gt3".into(),
            super::super::protocol::ContentDownloadRaw {
                url: Some("https://example.com/mod_gt3.zip".into()),
                version: Some("1.4".into()),
            },
        );
        let ext = ServerDetailsRaw {
            description: Some("Clean racing".into()),
            content: Some(super::super::protocol::ContentConfigRaw {
                cars: Some(car_dl),
                track: None,
            }),
            csp: Some(super::super::protocol::CspRaw {
                required_version: Some(2144),
            }),
            ..ServerDetailsRaw::default()
        };
        let csp_outdated = CspInfo {
            installed: true,
            enabled: true,
            version: Some("0.1.79".into()),
            build: Some(2100),
            ..CspInfo::default()
        };
        let details = assemble_details(
            &raw,
            Some(42),
            Some(&entries),
            Some(&ext),
            &installed,
            None,
            &csp_outdated,
            None,
        );
        assert_eq!(details.summary.name, "Mixed Grid");
        assert!(details.has_track);
        assert_eq!(details.players.len(), 1);
        assert_eq!(details.players[0].skin, "01_red");
        assert_eq!(details.free_cars.len(), 2);
        assert!(details.free_cars[0].owned);
        assert_eq!(details.free_cars[0].free_slots, 1);
        assert!(!details.free_cars[1].owned);
        assert_eq!(details.missing.len(), 1);
        assert_eq!(
            details.missing[0].download_url.as_deref(),
            Some("https://example.com/mod_gt3.zip")
        );
        assert_eq!(details.csp_required, Some(2144));
        assert_eq!(details.csp_status, crate::csp::CspCheck::Outdated);
        assert_eq!(details.installed_csp_version.as_deref(), Some("0.1.79"));
        assert_eq!(details.installed_csp_build, Some(2100));
    }
}
