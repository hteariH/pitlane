use std::path::Path;

use tauri::State;

use crate::ac_detect::scannable_root;
use crate::ac_docs::AcDocs;
use crate::drive::{self, DriveSetup};
use crate::error::AppError;
use crate::game_task::{self, GameStatus, SessionContext};
use crate::history::{self, RecentSetup};
use crate::launcher;
use crate::settings;
use crate::state::{AppState, blocking, lock};
use crate::weather::{self, WeatherInfo};

#[tauri::command]
#[specta::specta]
pub async fn get_drive_setup(state: State<'_, AppState>) -> Result<DriveSetup, AppError> {
    let user = state.user_db.clone();
    blocking(move || drive::load(&*lock(&user)?)).await
}

#[tauri::command]
#[specta::specta]
pub async fn set_drive_setup(
    state: State<'_, AppState>,
    setup: DriveSetup,
) -> Result<(), AppError> {
    let user = state.user_db.clone();
    blocking(move || drive::save(&*lock(&user)?, &setup.normalized())).await
}

#[tauri::command]
#[specta::specta]
pub async fn list_weathers(state: State<'_, AppState>) -> Result<Vec<WeatherInfo>, AppError> {
    let user = state.user_db.clone();
    blocking(move || {
        let root = scannable_root(settings::load(&*lock(&user)?)?.ac_root);
        Ok(root
            .map(|r| weather::list_weathers(Path::new(&r)))
            .unwrap_or_default())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn recent_setups(
    state: State<'_, AppState>,
    limit: u32,
) -> Result<Vec<RecentSetup>, AppError> {
    let user = state.user_db.clone();
    blocking(move || history::recent_setups(&*lock(&user)?, limit)).await
}

#[tauri::command]
#[specta::specta]
pub async fn launch_game(state: State<'_, AppState>, setup: DriveSetup) -> Result<(), AppError> {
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
        let current = settings::load(&*lock(&user)?)?;
        drive::save(&*lock(&user)?, &setup)?;
        let root = scannable_root(current.ac_root)
            .ok_or_else(|| AppError::Game("the game folder is not set or not valid".into()))?;
        let docs = AcDocs::detect()?;
        let prepared = launcher::prepare(Path::new(&root), docs, &*lock(&idx)?, &setup)?;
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

#[tauri::command]
#[specta::specta]
pub async fn get_game_status(state: State<'_, AppState>) -> Result<GameStatus, AppError> {
    Ok(state.game.snapshot())
}

#[tauri::command]
#[specta::specta]
pub async fn clear_game_status(state: State<'_, AppState>) -> Result<bool, AppError> {
    Ok(state.game.clear())
}
