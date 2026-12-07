//! Developer helpers compiled only with the `dev-tools` feature.

use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::ac_docs::AcDocs;
use crate::drive::{DriveMode, DriveSetup, RaceOptions};
use crate::error::AppError;
use crate::game_task::{GameState, SessionContext, production_runner, run_session};
use crate::state::lock;
use crate::{history, indexdb, launcher, scanner, userdb};

/// quick_drive writes game config and starts the game, so it must never touch the real
/// Documents folder or Steam: both overrides are mandatory.
fn require_scratch_env(is_set: impl Fn(&str) -> bool) -> Result<(), AppError> {
    for var in ["PITLANE_AC_DOCS", "PITLANE_SKIP_STEAM"] {
        if !is_set(var) {
            return Err(AppError::Internal(format!(
                "quick_drive refuses to run without {var} (PITLANE_AC_DOCS must point to a                  scratch folder, never the real Documents)"
            )));
        }
    }
    Ok(())
}

pub fn quick_drive(ac_root: &Path, work: &Path) -> Result<String, AppError> {
    require_scratch_env(|var| std::env::var_os(var).is_some())?;
    let thumbs = work.join("thumbs");
    std::fs::create_dir_all(&thumbs)?;
    let mut idx = indexdb::open(&work.join("index.db"))?;
    scanner::scan(ac_root, &mut idx, &thumbs, &|_, _| {})?;
    let user_db = Arc::new(Mutex::new(userdb::open(&work.join("user.db"))?));
    let setup = DriveSetup {
        car_id: Some("ks_mazda_mx5_cup".into()),
        track_id: Some("spa".into()),
        mode: DriveMode::Race,
        race: RaceOptions {
            opponents: 3,
            grid_position: 2,
            ..RaceOptions::default()
        },
        ..DriveSetup::default()
    };
    let prepared = launcher::prepare(ac_root, AcDocs::detect()?, &idx, &setup)?;
    launcher::write_files(&prepared, &work.join("backups"))?;
    let state = Arc::new(GameState::default());
    if !state.try_begin() {
        return Err(AppError::Internal("fresh game state is busy".into()));
    }
    let ctx = SessionContext {
        state: state.clone(),
        user_db: user_db.clone(),
        runner: production_runner(),
    };
    run_session(&ctx, prepared);
    let recent = history::recent_setups(&*lock(&user_db)?, 5)?;
    Ok(format!(
        "{:#?}\nrecent setups: {}",
        state.snapshot(),
        recent.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_env_is_required() {
        assert!(require_scratch_env(|_| true).is_ok());
        let docs_missing = require_scratch_env(|v| v != "PITLANE_AC_DOCS").unwrap_err();
        assert!(docs_missing.to_string().contains("PITLANE_AC_DOCS"));
        let steam_missing = require_scratch_env(|v| v != "PITLANE_SKIP_STEAM").unwrap_err();
        assert!(steam_missing.to_string().contains("PITLANE_SKIP_STEAM"));
    }
}
