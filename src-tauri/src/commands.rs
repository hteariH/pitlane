use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::State;
use tauri_plugin_opener::OpenerExt;

use crate::ac_detect::{self, AcRootCheck};
use crate::env_check::{self, EnvCheck};
use crate::error::AppError;
use crate::settings::{self as settings_store, Settings};
use crate::state::{AppState, blocking, lock};
use crate::updater::{self, UpdateStatus};
use crate::userdata::{self, UserDataSummary};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub logs_dir: String,
    pub backups_dir: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum AppDir {
    Logs,
    Backups,
}

#[tauri::command]
#[specta::specta]
pub async fn get_app_info(state: State<'_, AppState>) -> Result<AppInfo, AppError> {
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: state.paths.data_dir.display().to_string(),
        logs_dir: state.paths.logs_dir.display().to_string(),
        backups_dir: state.paths.backups_dir.display().to_string(),
    })
}

/// Opens one of Pitlane's own diagnostic folders (logs or backups) in Explorer without
/// exposing an arbitrary path-opening capability to the webview.
#[tauri::command]
#[specta::specta]
pub async fn open_app_dir(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    kind: AppDir,
) -> Result<(), AppError> {
    let dir = match kind {
        AppDir::Logs => state.paths.logs_dir.clone(),
        AppDir::Backups => state.paths.backups_dir.clone(),
    };
    blocking(move || {
        std::fs::create_dir_all(&dir)?;
        app.opener()
            .open_path(dir.to_string_lossy(), None::<&str>)
            .map_err(|e| AppError::Io(format!("could not open folder: {e}")))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn export_user_data(
    state: State<'_, AppState>,
    path: String,
) -> Result<UserDataSummary, AppError> {
    let db = state.user_db.clone();
    let dst = PathBuf::from(path);
    blocking(move || {
        let (json, summary) = {
            let conn = lock(&db)?;
            userdata::export_to_json(&conn)?
        };
        userdata::write_json_atomic(&dst, &json)?;
        Ok(summary)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn import_user_data(
    state: State<'_, AppState>,
    path: String,
) -> Result<UserDataSummary, AppError> {
    let db = state.user_db.clone();
    let src = PathBuf::from(path);
    let (summary, ac_root) = blocking(move || {
        let snap = userdata::read_and_validate_file(&src)?;
        let mut conn = lock(&db)?;
        let summary = userdata::apply_snapshot(&mut conn, &snap)?;
        let current = settings_store::load(&conn)?;
        Ok((summary, ac_detect::scannable_root(current.ac_root)))
    })
    .await?;
    state.watch_content(ac_root);
    state.csp.clear();
    Ok(summary)
}

#[tauri::command]
#[specta::specta]
pub async fn check_for_updates() -> Result<UpdateStatus, AppError> {
    let endpoint = option_env!("PITLANE_RELEASES_API_URL");
    updater::check_latest_release(env!("CARGO_PKG_VERSION"), endpoint)
        .await
        .map_err(AppError::Online)
}

#[tauri::command]
#[specta::specta]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, AppError> {
    let db = state.user_db.clone();
    blocking(move || settings_store::load(&*lock(&db)?)).await
}

#[tauri::command]
#[specta::specta]
pub async fn set_settings(state: State<'_, AppState>, settings: Settings) -> Result<(), AppError> {
    let db = state.user_db.clone();
    let ac_root = blocking(move || {
        settings_store::save(&*lock(&db)?, &settings)?;
        log::info!("settings saved: {settings:?}");
        Ok(ac_detect::scannable_root(settings.ac_root))
    })
    .await?;
    // The frontend starts the rescan itself; the watcher follows the folder here.
    state.watch_content(ac_root);
    state.csp.clear();
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn detect_ac_root() -> Result<Option<String>, AppError> {
    blocking(|| Ok(ac_detect::detect().map(|p| p.display().to_string()))).await
}

#[tauri::command]
#[specta::specta]
pub async fn check_ac_root(path: String) -> Result<AcRootCheck, AppError> {
    blocking(move || Ok(ac_detect::check_root(std::path::Path::new(&path)))).await
}

/// First-run environment check (Steam client, Visual C++ runtime); informational only.
#[tauri::command]
#[specta::specta]
pub async fn check_environment() -> Result<EnvCheck, AppError> {
    blocking(|| Ok(env_check::check())).await
}
