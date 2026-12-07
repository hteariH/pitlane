use std::path::Path;

use tauri::State;

use crate::ac_detect::scannable_root;
use crate::ac_docs::AcDocs;
use crate::csp::{CspInfo, detect as csp_detect};
use crate::drive;
use crate::error::AppError;
use crate::game_task::{self, GameStatus, SessionContext};
use crate::launcher;
use crate::online::client::fetch_info;
use crate::online::content_check::InstalledContent;
use crate::online::ping::{PING_TIMEOUT, ping_one};
use crate::online::protocol::{
    JoinServerRequest, ServerDetails, ServerListPage, ServerQuery, ServerSummary, is_valid_host,
    parse_address, server_id,
};
use crate::online::steam::{self, OnlineIdentity};
use crate::online::store;
use crate::online::task::{self, OnlineStatus, RefreshInput, load_server_details, summarize};
use crate::settings;
use crate::state::{AppState, blocking, lock};

#[tauri::command]
#[specta::specta]
pub async fn get_online_identity() -> Result<Option<OnlineIdentity>, AppError> {
    blocking(|| Ok(steam::detect())).await
}

#[tauri::command]
#[specta::specta]
pub async fn get_online_status(state: State<'_, AppState>) -> Result<OnlineStatus, AppError> {
    state
        .online
        .ensure_cache_loaded(state.paths.lobby_cache_path.clone())
        .await;
    Ok(state.online.snapshot_status())
}

/// Fetches the server list from the lobby (or custom lobby URL) plus manual servers,
/// then pings them in the background with bounded concurrency. Returns false if already refreshing.
#[tauri::command]
#[specta::specta]
pub async fn refresh_servers(state: State<'_, AppState>) -> Result<bool, AppError> {
    state
        .online
        .ensure_cache_loaded(state.paths.lobby_cache_path.clone())
        .await;
    let Some(generation) = state.online.begin_refresh() else {
        return Ok(false);
    };
    let user = state.user_db.clone();
    let setup = blocking(move || {
        let db = lock(&user)?;
        let current = settings::load(&db)?;
        let saved = store::list_saved(&db)?;
        let manuals: Vec<(String, u16)> = saved
            .values()
            .filter(|s| s.manual && is_valid_host(&s.ip) && s.http_port > 0)
            .map(|s| (s.ip.clone(), s.http_port))
            .collect();
        let guid = steam::detect().map(|i| i.guid).unwrap_or_default();
        Ok((current.lobby_url, manuals, guid))
    })
    .await;

    let (custom_lobby_url, manual_targets, guid) = match setup {
        Ok(v) => v,
        Err(e) => {
            state.online.cancel_refresh(generation, e.to_string());
            return Err(e);
        }
    };

    let input = RefreshInput {
        state: state.online.clone(),
        generation,
        custom_lobby_url,
        guid,
        cache_path: state.paths.lobby_cache_path.clone(),
        manual_targets,
    };
    tauri::async_runtime::spawn(task::run_refresh(input));
    Ok(true)
}

#[tauri::command]
#[specta::specta]
pub async fn list_servers(
    state: State<'_, AppState>,
    query: ServerQuery,
) -> Result<ServerListPage, AppError> {
    state
        .online
        .ensure_cache_loaded(state.paths.lobby_cache_path.clone())
        .await;
    let (online, idx, user) = (
        state.online.clone(),
        state.index_db.clone(),
        state.user_db.clone(),
    );
    blocking(move || {
        let installed = InstalledContent::from_index_summary(&*lock(&idx)?)?;
        let (saved, ac_root) = {
            let db = lock(&user)?;
            (store::list_saved(&db)?, settings::load(&db)?.ac_root)
        };
        let csp = scannable_root(ac_root)
            .map(|root| csp_detect::detect_installed(Path::new(&root)))
            .unwrap_or_default();
        Ok(online.list_page(&query, &installed, &saved, &csp))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn get_server_details(
    state: State<'_, AppState>,
    ip: String,
    http_port: u16,
) -> Result<ServerDetails, AppError> {
    let host = ip.trim().to_string();
    if !is_valid_host(&host) || http_port == 0 {
        return Err(AppError::Online(format!(
            "invalid server address: {ip}:{http_port}"
        )));
    }
    let (idx, user) = (state.index_db.clone(), state.user_db.clone());
    let id = server_id(&host, http_port);
    let id_for_db = id.clone();
    let (installed, saved, guid, csp) = blocking(move || {
        let installed = InstalledContent::from_index(&*lock(&idx)?)?;
        let (saved, ac_root) = {
            let db = lock(&user)?;
            (
                store::list_saved(&db)?.remove(&id_for_db),
                settings::load(&db)?.ac_root,
            )
        };
        let guid = steam::detect().map(|i| i.guid).unwrap_or_default();
        let csp = scannable_root(ac_root)
            .map(|root| csp_detect::detect_installed(Path::new(&root)))
            .unwrap_or_default();
        Ok((installed, saved, guid, csp))
    })
    .await?;

    load_server_details(
        &state.online,
        &host,
        http_port,
        &guid,
        &installed,
        saved.as_ref(),
        &csp,
    )
    .await
    .map_err(AppError::Online)
}

/// Adds a server by `IP:port` (defaulting to HTTP port 8081), queries `/INFO` and pings it,
/// and persists it in `user.db`.
#[tauri::command]
#[specta::specta]
pub async fn add_server(
    state: State<'_, AppState>,
    address: String,
) -> Result<ServerSummary, AppError> {
    let (ip, http_port) = parse_address(&address).map_err(AppError::Online)?;
    let client = state.online.client()?;
    let info = fetch_info(&client, &ip, http_port)
        .await
        .map_err(AppError::Online)?;
    let ping_ms = if info.port > 0 {
        ping_one(&ip, info.port, PING_TIMEOUT).await
    } else {
        None
    };
    let (clean_name, _) = info.clean_name_and_ext_port();
    state.online.upsert_server(info.clone(), ping_ms);
    let csp_required = state
        .online
        .get_cached(&info.id())
        .and_then(|c| c.csp_required);

    let (user, idx) = (state.user_db.clone(), state.index_db.clone());
    let ip_db = ip.clone();
    let name_db = clean_name.clone();
    blocking(move || {
        let (saved, ac_root) = {
            let db = lock(&user)?;
            let id = store::upsert_manual(&db, &ip_db, http_port, &name_db)?;
            (
                store::list_saved(&db)?.remove(&id),
                settings::load(&db)?.ac_root,
            )
        };
        let installed = InstalledContent::from_index_summary(&*lock(&idx)?)?;
        let csp: CspInfo = scannable_root(ac_root)
            .map(|root| csp_detect::detect_installed(Path::new(&root)))
            .unwrap_or_default();
        Ok(summarize(
            &info,
            ping_ms,
            csp_required,
            &installed,
            saved.as_ref(),
            &csp,
        ))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn remove_manual_server(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    let user = state.user_db.clone();
    let id_db = id.clone();
    let still_favourite = blocking(move || {
        let db = lock(&user)?;
        store::remove_manual(&db, &id_db)?;
        Ok(store::favourite_ids(&db)?.contains(&id_db))
    })
    .await?;
    if !still_favourite {
        state.online.remove_server(&id);
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn set_server_favourite(
    state: State<'_, AppState>,
    ip: String,
    http_port: u16,
    name: String,
    on: bool,
) -> Result<(), AppError> {
    let host = ip.trim().to_string();
    if !is_valid_host(&host) || http_port == 0 {
        return Err(AppError::Online(format!(
            "invalid server address: {ip}:{http_port}"
        )));
    }
    let user = state.user_db.clone();
    blocking(move || store::set_favourite(&*lock(&user)?, &host, http_port, &name, on)).await
}

#[tauri::command]
#[specta::specta]
pub async fn join_server(
    state: State<'_, AppState>,
    request: JoinServerRequest,
) -> Result<(), AppError> {
    if !state.game.try_begin() {
        return Err(AppError::Game("the game is already running".into()));
    }
    if state.mods.is_busy() || state.csp.is_busy() {
        state.game.set(GameStatus::default());
        return Err(AppError::Game(
            "wait for the mod or CSP operation to finish before starting the game".into(),
        ));
    }
    let (user, idx, backups) = (
        state.user_db.clone(),
        state.index_db.clone(),
        state.paths.backups_dir.clone(),
    );
    let prepared = blocking(move || {
        if launcher::acs_running() {
            return Err(AppError::Game("Assetto Corsa is already running".into()));
        }
        let (current, drive_setup) = {
            let db = lock(&user)?;
            (settings::load(&db)?, drive::load(&db)?)
        };
        let root = scannable_root(current.ac_root)
            .ok_or_else(|| AppError::Game("the game folder is not set or not valid".into()))?;
        let docs = AcDocs::detect()?;
        let identity = steam::detect();
        let assists = drive_setup.effective_assists();
        let prepared = launcher::prepare_online(
            Path::new(&root),
            docs,
            &*lock(&idx)?,
            &request,
            identity.as_ref(),
            &assists,
        )?;
        launcher::write_files(&prepared, &backups)?;
        Ok(prepared)
    })
    .await;
    match prepared {
        Ok(prepared) => {
            game_task::spawn_session(
                SessionContext {
                    state: state.game.clone(),
                    user_db: state.user_db.clone(),
                    runner: state.runner.clone(),
                },
                prepared,
            );
            Ok(())
        }
        Err(e) => {
            state.game.set(GameStatus::default());
            Err(e)
        }
    }
}
