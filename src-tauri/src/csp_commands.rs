use std::path::PathBuf;

use tauri::State;

use crate::ac_detect;
use crate::csp::catalog::{
    self, CSP_CATALOG_URL, CspJobStatus, CspRelease, DownloadOutcome, is_valid_csp_version,
    temp_download_path,
};
use crate::csp::{CspInfo, detect, install};
use crate::error::AppError;
use crate::game_task::GamePhase;
use crate::launcher;
use crate::settings;
use crate::state::{AppState, blocking, lock};

async fn saved_root(state: &AppState) -> Result<Option<PathBuf>, AppError> {
    let user = state.user_db.clone();
    blocking(move || {
        let saved = settings::load(&*lock(&user)?)?.ac_root;
        Ok(ac_detect::scannable_root(saved).map(PathBuf::from))
    })
    .await
}

async fn game_root(state: &AppState) -> Result<PathBuf, AppError> {
    saved_root(state)
        .await?
        .ok_or_else(|| AppError::Csp("the game folder is not set or not valid".into()))
}

fn ensure_game_idle(state: &AppState) -> Result<(), AppError> {
    let phase = state.game.snapshot().phase;
    if matches!(phase, GamePhase::Starting | GamePhase::Running) {
        return Err(AppError::Csp(
            "close Assetto Corsa before changing Custom Shaders Patch".into(),
        ));
    }
    Ok(())
}

fn ensure_no_csp_download(state: &AppState) -> Result<(), AppError> {
    if state.csp.is_busy() {
        return Err(AppError::Csp(
            "a Custom Shaders Patch download is already in progress".into(),
        ));
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn get_csp_info(state: State<'_, AppState>) -> Result<CspInfo, AppError> {
    let Some(root) = saved_root(&state).await? else {
        return Ok(CspInfo::default());
    };
    let backups = state.paths.csp_backups_dir.clone();
    blocking(move || Ok(detect::detect(&root, &backups))).await
}

#[tauri::command]
#[specta::specta]
pub async fn list_csp_releases(state: State<'_, AppState>) -> Result<Vec<CspRelease>, AppError> {
    let releases = catalog::fetch_catalog(CSP_CATALOG_URL)
        .await
        .map_err(AppError::Csp)?;
    state.csp.cache_releases(&releases);
    Ok(releases)
}

#[tauri::command]
#[specta::specta]
pub async fn get_csp_job_status(state: State<'_, AppState>) -> Result<CspJobStatus, AppError> {
    Ok(state.csp.snapshot())
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_csp_download(state: State<'_, AppState>) -> Result<bool, AppError> {
    Ok(state.csp.request_cancel())
}

#[tauri::command]
#[specta::specta]
pub async fn clear_csp_job_status(state: State<'_, AppState>) -> Result<bool, AppError> {
    Ok(state.csp.clear())
}

/// Downloads a public Custom Shaders Patch release from `https://acstuff.club/patch/`
/// in the background and installs it with an automatic rollback snapshot.
#[tauri::command]
#[specta::specta]
pub async fn download_and_install_csp(
    state: State<'_, AppState>,
    version: String,
) -> Result<(), AppError> {
    let ver = version.trim().to_string();
    if !is_valid_csp_version(&ver) {
        return Err(AppError::Csp(format!("invalid CSP version: {version}")));
    }
    if state.mods.is_busy() {
        return Err(AppError::Csp("another mod operation is running".into()));
    }
    ensure_game_idle(&state)?;
    let root = game_root(&state).await?;
    let acs_busy = blocking(|| Ok(launcher::acs_running())).await?;
    if acs_busy {
        return Err(AppError::Csp(
            "close Assetto Corsa before changing Custom Shaders Patch".into(),
        ));
    }
    let estimated_kb = state.csp.estimated_kb(&ver);
    if !state.csp.begin_download(ver.clone(), estimated_kb) {
        return Err(AppError::Csp(
            "a Custom Shaders Patch download is already in progress".into(),
        ));
    }

    let csp_state = state.csp.clone();
    let mods_state = state.mods.clone();
    let game_state = state.game.clone();
    let user_db = state.user_db.clone();
    let tmp = state.paths.tmp_dir.clone();
    let backups = state.paths.csp_backups_dir.clone();

    tauri::async_runtime::spawn(async move {
        let zip_path = temp_download_path(&tmp, &ver);
        match catalog::download_archive(CSP_CATALOG_URL, &ver, &zip_path, &csp_state).await {
            Ok(DownloadOutcome::Cancelled) => {
                csp_state.finish_cancelled();
                return;
            }
            Err(e) => {
                let _ = tokio::fs::remove_file(&zip_path).await;
                csp_state.finish_err(e);
                return;
            }
            Ok(DownloadOutcome::Downloaded) => {}
        }

        // Atomic transition checks whether cancel was requested right as the final chunk landed.
        if !csp_state.try_begin_installing() {
            let _ = tokio::fs::remove_file(&zip_path).await;
            return;
        }
        let Some(_guard) = mods_state.begin_manage() else {
            let _ = tokio::fs::remove_file(&zip_path).await;
            csp_state.finish_err("another mod operation is running".into());
            return;
        };
        if matches!(
            game_state.snapshot().phase,
            GamePhase::Starting | GamePhase::Running
        ) {
            let _ = tokio::fs::remove_file(&zip_path).await;
            csp_state.finish_err("close Assetto Corsa before changing Custom Shaders Patch".into());
            return;
        }

        let zip_for_install = zip_path.clone();
        let install_res = blocking(move || {
            let current_root =
                ac_detect::scannable_root(settings::load(&*lock(&user_db)?)?.ac_root)
                    .map(PathBuf::from);
            if current_root.as_ref() != Some(&root) {
                return Err(AppError::Csp(
                    "the game folder changed during the download; try again".into(),
                ));
            }
            if launcher::acs_running() {
                return Err(AppError::Csp(
                    "close Assetto Corsa before changing Custom Shaders Patch".into(),
                ));
            }
            install::install_from_zip(&root, &zip_for_install, &tmp, &backups).map(|_| ())
        })
        .await;
        let _ = tokio::fs::remove_file(&zip_path).await;

        match install_res {
            Ok(()) => csp_state.finish_ok(),
            Err(e) => csp_state.finish_err(e.to_string()),
        }
    });

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn install_csp(
    state: State<'_, AppState>,
    archive_path: String,
) -> Result<CspInfo, AppError> {
    let _guard = state
        .mods
        .begin_manage()
        .ok_or_else(|| AppError::Csp("another mod operation is running".into()))?;
    ensure_no_csp_download(&state)?;
    ensure_game_idle(&state)?;
    let root = game_root(&state).await?;
    let tmp = state.paths.tmp_dir.clone();
    let backups = state.paths.csp_backups_dir.clone();
    let archive = PathBuf::from(archive_path);
    let info = blocking(move || {
        if launcher::acs_running() {
            return Err(AppError::Csp(
                "close Assetto Corsa before changing Custom Shaders Patch".into(),
            ));
        }
        install::install_from_zip(&root, &archive, &tmp, &backups)
    })
    .await?;
    state.csp.clear();
    Ok(info)
}

#[tauri::command]
#[specta::specta]
pub async fn set_csp_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<CspInfo, AppError> {
    let _guard = state
        .mods
        .begin_manage()
        .ok_or_else(|| AppError::Csp("another mod operation is running".into()))?;
    ensure_no_csp_download(&state)?;
    ensure_game_idle(&state)?;
    let root = game_root(&state).await?;
    let backups = state.paths.csp_backups_dir.clone();
    let info = blocking(move || {
        if launcher::acs_running() {
            return Err(AppError::Csp(
                "close Assetto Corsa before changing Custom Shaders Patch".into(),
            ));
        }
        install::set_enabled(&root, &backups, enabled)
    })
    .await?;
    state.csp.clear();
    Ok(info)
}

#[tauri::command]
#[specta::specta]
pub async fn rollback_csp(
    state: State<'_, AppState>,
    backup_id: String,
) -> Result<CspInfo, AppError> {
    let _guard = state
        .mods
        .begin_manage()
        .ok_or_else(|| AppError::Csp("another mod operation is running".into()))?;
    ensure_no_csp_download(&state)?;
    ensure_game_idle(&state)?;
    let root = game_root(&state).await?;
    let backups = state.paths.csp_backups_dir.clone();
    let info = blocking(move || {
        if launcher::acs_running() {
            return Err(AppError::Csp(
                "close Assetto Corsa before changing Custom Shaders Patch".into(),
            ));
        }
        install::rollback(&root, &backups, &backup_id)
    })
    .await?;
    state.csp.clear();
    Ok(info)
}
