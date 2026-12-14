use std::path::PathBuf;
use std::time::SystemTime;

use tauri::State;

use crate::ac_detect;
use crate::error::AppError;
use crate::favourites::ContentKind;
use crate::game_task::GamePhase;
use crate::launcher;
use crate::mods::backup_stamp;
use crate::mods::install::InstallChoice;
use crate::mods::manage::{self, DisabledItem};
use crate::mods::task::{self, Job, ModStatus};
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

/// Cheap in-process checks: refuses to touch content while a game session or a Custom Shaders
/// Patch job is in progress (both hold or rewrite files under the game folder).
fn ensure_app_idle(state: &AppState) -> Result<(), AppError> {
    if matches!(
        state.game.snapshot().phase,
        GamePhase::Starting | GamePhase::Running
    ) {
        return Err(AppError::Mod(
            "close Assetto Corsa before changing cars or tracks".into(),
        ));
    }
    if state.csp.is_busy() {
        return Err(AppError::Mod(
            "wait for the Custom Shaders Patch operation to finish".into(),
        ));
    }
    Ok(())
}

/// [`ensure_app_idle`] plus a process check, so a game started outside Pitlane (its
/// `acs.exe` keeps `.kn5` / `data.acd` files locked) is caught too.
async fn ensure_content_idle(state: &AppState) -> Result<(), AppError> {
    ensure_app_idle(state)?;
    if blocking(|| Ok(launcher::acs_running())).await? {
        return Err(AppError::Mod(
            "close Assetto Corsa before changing cars or tracks".into(),
        ));
    }
    Ok(())
}

/// Marks the previewed job as installing, then checks the game and CSP state again.
/// `launch_game` marks the game as starting before it looks at `mods.is_busy()`; marking the
/// install first here too means one of two racing commands always sees the other (CSP installs
/// already exclude mod jobs through `begin_manage`). A refused job goes back to being the preview.
fn take_install_job(state: &AppState, id: u32) -> Result<Job, AppError> {
    let Some((job, preview)) = state.mods.take_for_install(id) else {
        return Err(AppError::Mod("this preview is no longer available".into()));
    };
    if let Err(e) = ensure_app_idle(state) {
        state.mods.cancel_install(job, preview);
        return Err(e);
    }
    Ok(job)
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
    ensure_content_idle(&state).await?;
    let root = game_root(&state).await?;
    let job = take_install_job(&state, job)?;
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
    ensure_content_idle(&state).await?;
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
    ensure_content_idle(&state).await?;
    let root = game_root(&state).await?;
    let dir = root.clone();
    blocking(move || manage::delete(&dir, kind, &id, disabled, &manage::recycle)).await?;
    state.rescanner()(&root);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_task::GameStatus;
    use crate::paths::AppPaths;

    fn state() -> (tempfile::TempDir, AppState) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_roots(&tmp.path().join("roaming"), &tmp.path().join("local"));
        paths.ensure_dirs().unwrap();
        let state = AppState::new(
            crate::userdb::open_in_memory().unwrap(),
            crate::indexdb::open(&paths.index_db_path).unwrap(),
            paths,
        );
        (tmp, state)
    }

    fn mod_error(result: Result<(), AppError>) -> String {
        match result {
            Err(AppError::Mod(message)) => message,
            other => panic!("expected a mod error, got {other:?}"),
        }
    }

    #[test]
    fn content_changes_are_allowed_while_idle() {
        let (_tmp, state) = state();
        assert!(ensure_app_idle(&state).is_ok());
        for phase in [GamePhase::Idle, GamePhase::Finished, GamePhase::Failed] {
            state.game.set(GameStatus {
                phase,
                ..GameStatus::default()
            });
            assert!(ensure_app_idle(&state).is_ok(), "{phase:?}");
        }
    }

    #[test]
    fn content_changes_are_refused_while_the_game_starts_or_runs() {
        let (_tmp, state) = state();
        for phase in [GamePhase::Starting, GamePhase::Running] {
            state.game.set(GameStatus {
                phase,
                ..GameStatus::default()
            });
            assert!(mod_error(ensure_app_idle(&state)).contains("Assetto Corsa"));
        }
    }

    #[test]
    fn content_changes_are_refused_during_a_csp_job() {
        let (_tmp, state) = state();
        assert!(state.csp.begin_download("0.2.9".into(), 0));
        assert!(mod_error(ensure_app_idle(&state)).contains("Custom Shaders Patch"));
    }

    fn ready_preview(state: &AppState) -> u32 {
        let (id, _) = state.mods.begin_unpack().unwrap();
        let preview = crate::mods::install::ModPreview {
            job: id,
            items: vec![],
            unknown: vec![],
            executables: vec![],
        };
        state.mods.ready(
            Job {
                id,
                staging: PathBuf::from("staging"),
                items: vec![],
            },
            preview,
        );
        id
    }

    #[test]
    fn an_install_refused_after_marking_keeps_the_preview() {
        let (_tmp, state) = state();
        let id = ready_preview(&state);
        state.game.set(GameStatus {
            phase: GamePhase::Starting,
            ..GameStatus::default()
        });
        let Err(err) = take_install_job(&state, id) else {
            panic!("the install must be refused");
        };
        assert!(matches!(err, AppError::Mod(m) if m.contains("Assetto Corsa")));
        let status = state.mods.snapshot();
        assert_eq!(status.phase, task::ModPhase::Ready);
        assert_eq!(status.preview.map(|p| p.job), Some(id));
        assert!(!state.mods.is_busy());

        state.game.set(GameStatus::default());
        let job = take_install_job(&state, id).unwrap();
        assert_eq!(job.id, id);
        assert!(state.mods.is_busy(), "launch_game now sees the install");
    }

    #[test]
    fn the_async_check_stops_at_the_in_process_state_before_asking_the_os() {
        let (_tmp, state) = state();
        state.game.set(GameStatus {
            phase: GamePhase::Running,
            ..GameStatus::default()
        });
        let err = tauri::async_runtime::block_on(ensure_content_idle(&state)).unwrap_err();
        assert!(matches!(err, AppError::Mod(m) if m.contains("Assetto Corsa")));
        assert!(!state.mods.is_busy());
    }
}
