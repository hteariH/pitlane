use std::path::PathBuf;
use std::time::SystemTime;

use tauri::State;

use crate::ac_detect;
use crate::error::AppError;
use crate::favourites::ContentKind;
use crate::mods::backup_stamp;
use crate::mods::install::InstallChoice;
use crate::mods::manage::{self, DisabledItem};
use crate::mods::task::{self, ModStatus};
use crate::settings;
use crate::state::{AppState, blocking, lock};

/// The saved game folder, if it is set and valid.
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
        .ok_or_else(|| AppError::Mod("the game folder is not set or not valid".into()))
}

/// Unpacks and inspects dropped archives or folders in the background; poll
/// [`get_mod_status`] for the preview. Returns the job id.
#[tauri::command]
#[specta::specta]
pub async fn analyze_mods(state: State<'_, AppState>, paths: Vec<String>) -> Result<u32, AppError> {
    if paths.is_empty() {
        return Err(AppError::Mod("nothing to install".into()));
    }
    let root = game_root(&state).await?;
    let Some((job, replaced)) = state.mods.begin_unpack() else {
        return Err(AppError::Mod("another mod operation is running".into()));
    };
    let mods = state.mods.clone();
    let staging = state.paths.tmp_dir.join(format!("job-{job}"));
    let sources: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    log::info!("mod job {job}: analyzing {sources:?}");
    std::thread::spawn(move || {
        if let Some(old) = replaced
            && let Err(e) = std::fs::remove_dir_all(&old)
        {
            log::warn!("cannot delete {}: {e}", old.display());
        }
        task::run_analyze(&mods, job, &sources, &staging, &root);
    });
    Ok(job)
}

#[tauri::command]
#[specta::specta]
pub async fn get_mod_status(state: State<'_, AppState>) -> Result<ModStatus, AppError> {
    Ok(state.mods.snapshot())
}

/// Installs the previewed job in the background with one choice per item, then rescans.
#[tauri::command]
#[specta::specta]
pub async fn install_mods(
    state: State<'_, AppState>,
    job: u32,
    choices: Vec<InstallChoice>,
) -> Result<(), AppError> {
    let root = game_root(&state).await?;
    let Some(job) = state.mods.begin_install(job) else {
        return Err(AppError::Mod("this preview is no longer available".into()));
    };
    let mods = state.mods.clone();
    let backup_root = state
        .paths
        .mod_backups_dir
        .join(backup_stamp(SystemTime::now()));
    let rescan = state.rescanner();
    std::thread::spawn(move || {
        task::run_install(&mods, job, &choices, &root, &backup_root, &|| rescan(&root));
    });
    Ok(())
}

/// Drops a preview, result or failure and deletes its staging files. False while busy.
#[tauri::command]
#[specta::specta]
pub async fn discard_mods(state: State<'_, AppState>) -> Result<bool, AppError> {
    let Some(staging) = state.mods.dismiss() else {
        return Ok(false);
    };
    if let Some(dir) = staging {
        blocking(move || {
            if let Err(e) = std::fs::remove_dir_all(&dir) {
                log::warn!("cannot delete {}: {e}", dir.display());
            }
            Ok(())
        })
        .await?;
    }
    Ok(true)
}

#[tauri::command]
#[specta::specta]
pub async fn list_disabled(state: State<'_, AppState>) -> Result<Vec<DisabledItem>, AppError> {
    let Some(root) = saved_root(&state).await? else {
        return Ok(Vec::new());
    };
    blocking(move || Ok(manage::list_disabled(&root))).await
}

/// Disables (moves to `_pitlane_disabled`) or enables a mod car or track, then rescans.
#[tauri::command]
#[specta::specta]
pub async fn set_content_enabled(
    state: State<'_, AppState>,
    kind: ContentKind,
    id: String,
    enabled: bool,
) -> Result<(), AppError> {
    let _guard = state
        .mods
        .begin_manage()
        .ok_or_else(|| AppError::Mod("another mod operation is running".into()))?;
    let root = game_root(&state).await?;
    let dir = root.clone();
    blocking(move || {
        if enabled {
            manage::enable(&dir, kind, &id)
        } else {
            manage::disable(&dir, kind, &id)
        }
    })
    .await?;
    state.rescanner()(&root);
    Ok(())
}

/// Moves a mod car or track (enabled or disabled) to the Recycle Bin, then rescans.
#[tauri::command]
#[specta::specta]
pub async fn delete_content(
    state: State<'_, AppState>,
    kind: ContentKind,
    id: String,
    disabled: bool,
) -> Result<(), AppError> {
    let _guard = state
        .mods
        .begin_manage()
        .ok_or_else(|| AppError::Mod("another mod operation is running".into()))?;
    let root = game_root(&state).await?;
    let dir = root.clone();
    blocking(move || manage::delete(&dir, kind, &id, disabled, &manage::recycle)).await?;
    state.rescanner()(&root);
    Ok(())
}
