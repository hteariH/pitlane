use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use serde::Serialize;

use crate::error::AppError;
use crate::history::{self, NewSession};
use crate::launcher::{self, Prepared};
use crate::race_out::SessionSummary;
use crate::state::lock;

const LOG_TAIL_LINES: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum GamePhase {
    Idle,
    Starting,
    Running,
    Finished,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GameStatus {
    pub phase: GamePhase,
    pub error: Option<String>,
    pub summary: Option<SessionSummary>,
    pub log_tail: Vec<String>,
}

impl Default for GameStatus {
    fn default() -> Self {
        Self {
            phase: GamePhase::Idle,
            error: None,
            summary: None,
            log_tail: Vec::new(),
        }
    }
}

#[derive(Default)]
pub struct GameState {
    status: Mutex<GameStatus>,
}

impl GameState {
    pub fn snapshot(&self) -> GameStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn set(&self, status: GameStatus) {
        if let Ok(mut s) = self.status.lock() {
            *s = status;
        }
    }

    fn busy(status: &GameStatus) -> bool {
        matches!(status.phase, GamePhase::Starting | GamePhase::Running)
    }

    pub fn try_begin(&self) -> bool {
        let Ok(mut s) = self.status.lock() else {
            return false;
        };
        if Self::busy(&s) {
            return false;
        }
        *s = GameStatus {
            phase: GamePhase::Starting,
            ..GameStatus::default()
        };
        true
    }

    pub fn clear(&self) -> bool {
        let Ok(mut s) = self.status.lock() else {
            return false;
        };
        if Self::busy(&s) {
            return false;
        }
        *s = GameStatus::default();
        true
    }
}

pub type Runner = Arc<dyn Fn(&Path, &Path, &dyn Fn()) -> Result<bool, AppError> + Send + Sync>;

pub fn production_runner() -> Runner {
    Arc::new(|exe: &Path, ac_root: &Path, on_started: &dyn Fn()| {
        launcher::ensure_steam(Duration::from_secs(30))?;
        launcher::run_game(exe, ac_root, on_started)
    })
}

pub struct SessionContext {
    pub state: Arc<GameState>,
    pub user_db: Arc<Mutex<Connection>>,
    pub runner: Runner,
}

fn unix_seconds(t: SystemTime) -> u32 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

pub fn run_session(ctx: &SessionContext, prepared: Prepared) {
    let started = SystemTime::now();
    let exe = launcher::acs_exe(&prepared.ac_root);
    let state = ctx.state.clone();
    let on_started = move || {
        state.set(GameStatus {
            phase: GamePhase::Running,
            ..GameStatus::default()
        })
    };
    let status = match (ctx.runner)(&exe, &prepared.ac_root, &on_started) {
        Err(e) => {
            log::error!("game session failed: {e}");
            GameStatus {
                phase: GamePhase::Failed,
                error: Some(e.to_string()),
                summary: None,
                log_tail: launcher::log_tail(&prepared.docs, LOG_TAIL_LINES),
            }
        }
        Ok(clean_exit) => {
            let summary = launcher::read_result(
                &prepared.docs,
                started,
                prepared.setup.mode,
                prepared.local_driver.as_deref(),
            )
            .unwrap_or_else(|e| {
                log::warn!("cannot read race results: {e}");
                None
            });
            if !clean_exit {
                log::warn!("the game exited with an error code");
            }
            if prepared.record_history {
                let recorded = lock(&ctx.user_db).and_then(|db| {
                    history::record(
                        &db,
                        &NewSession {
                            started_at: unix_seconds(started),
                            car_name: &prepared.car_name,
                            track_name: &prepared.track_name,
                            setup: &prepared.setup,
                            summary: summary.as_ref(),
                        },
                    )
                });
                if let Err(e) = recorded {
                    log::error!("cannot record the session: {e}");
                }
            }
            let log_tail = if summary.is_none() {
                launcher::log_tail(&prepared.docs, LOG_TAIL_LINES)
            } else {
                Vec::new()
            };
            GameStatus {
                phase: GamePhase::Finished,
                error: None,
                summary,
                log_tail,
            }
        }
    };
    ctx.state.set(status);
}

pub fn spawn_session(ctx: SessionContext, prepared: Prepared) {
    std::thread::spawn(move || run_session(&ctx, prepared));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ac_docs::AcDocs;
    use crate::drive::{DriveMode, DriveSetup, RaceOptions};
    use crate::fake_ac::FakeAc;
    use crate::{indexdb, scanner, userdb};

    struct Env {
        _tmp: tempfile::TempDir,
        prepared: Prepared,
        user_db: Arc<Mutex<Connection>>,
    }

    fn env(mode: DriveMode) -> Env {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let thumbs = tmp.path().join("thumbs");
        std::fs::create_dir_all(&thumbs).unwrap();
        let mut idx = indexdb::open(&tmp.path().join("index.db")).unwrap();
        scanner::scan(&ac.root, &mut idx, &thumbs, &|_, _| {}).unwrap();
        let docs = AcDocs::from_root(tmp.path().join("docs"));
        let setup = DriveSetup {
            car_id: Some("ks_mazda_mx5_cup".into()),
            track_id: Some("spa".into()),
            mode,
            race: RaceOptions {
                opponents: 2,
                grid_position: 3,
                ..RaceOptions::default()
            },
            ..DriveSetup::default()
        };
        let prepared = launcher::prepare(&ac.root, docs, &idx, &setup).unwrap();
        let user_db = Arc::new(Mutex::new(userdb::open_in_memory().unwrap()));
        Env {
            _tmp: tmp,
            prepared,
            user_db,
        }
    }

    fn ctx(e: &Env, runner: Runner) -> SessionContext {
        let state = Arc::new(GameState::default());
        assert!(state.try_begin());
        SessionContext {
            state,
            user_db: e.user_db.clone(),
            runner,
        }
    }

    fn write_log(docs: &AcDocs) {
        std::fs::create_dir_all(docs.log_txt().parent().unwrap()).unwrap();
        std::fs::write(docs.log_txt(), "line 1\nERROR: car not found\n").unwrap();
    }

    #[test]
    fn successful_session_reports_results_and_records_history() {
        let e = env(DriveMode::Race);
        let out = e.prepared.docs.race_out();
        let runner: Runner = Arc::new(move |_exe: &Path, _root: &Path, on_started: &dyn Fn()| {
            on_started();
            std::fs::create_dir_all(out.parent().unwrap()).unwrap();
            std::fs::write(
                &out,
                r#"{"players":[{},{},{}],"sessions":[{"type":3,"laps":[{"lap":0,"car":0,"time":95000}],"raceResult":[2,0,1]}]}"#,
            )
            .unwrap();
            Ok(true)
        });
        let c = ctx(&e, runner);
        run_session(&c, e.prepared.clone());
        let status = c.state.snapshot();
        assert_eq!(status.phase, GamePhase::Finished);
        let summary = status.summary.unwrap();
        assert_eq!(summary.position, Some(2));
        assert_eq!(summary.best_lap_ms, Some(95000));
        let recent = history::recent_setups(&lock(&e.user_db).unwrap(), 5).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].car_name, "Mazda MX-5 Cup");
        assert_eq!(recent[0].track_name, "Spa-Francorchamps");
        assert_eq!(recent[0].best_lap_ms, Some(95000));
    }

    #[test]
    fn session_without_results_shows_the_log() {
        let e = env(DriveMode::Practice);
        write_log(&e.prepared.docs);
        let c = ctx(
            &e,
            Arc::new(|_: &Path, _: &Path, on_started: &dyn Fn()| {
                on_started();
                Ok(false)
            }),
        );
        run_session(&c, e.prepared.clone());
        let status = c.state.snapshot();
        assert_eq!(status.phase, GamePhase::Finished);
        assert_eq!(status.summary, None);
        assert_eq!(status.log_tail, vec!["line 1", "ERROR: car not found"]);
        assert_eq!(
            history::recent_setups(&lock(&e.user_db).unwrap(), 5)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn runner_error_fails_without_history() {
        let e = env(DriveMode::Practice);
        write_log(&e.prepared.docs);
        let c = ctx(
            &e,
            Arc::new(|_: &Path, _: &Path, _: &dyn Fn()| {
                Err(AppError::Game("Steam did not start in time".into()))
            }),
        );
        run_session(&c, e.prepared.clone());
        let status = c.state.snapshot();
        assert_eq!(status.phase, GamePhase::Failed);
        assert_eq!(status.error.as_deref(), Some("Steam did not start in time"));
        assert_eq!(status.log_tail.len(), 2);
        assert!(
            history::recent_setups(&lock(&e.user_db).unwrap(), 5)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn state_transitions() {
        let s = GameState::default();
        assert!(s.clear());
        assert!(s.try_begin());
        assert_eq!(s.snapshot().phase, GamePhase::Starting);
        assert!(!s.try_begin());
        assert!(!s.clear());
        s.set(GameStatus {
            phase: GamePhase::Running,
            ..GameStatus::default()
        });
        assert!(!s.try_begin());
        s.set(GameStatus {
            phase: GamePhase::Finished,
            ..GameStatus::default()
        });
        assert!(s.clear());
        assert_eq!(s.snapshot(), GameStatus::default());
        s.set(GameStatus {
            phase: GamePhase::Failed,
            error: Some("x".into()),
            ..GameStatus::default()
        });
        assert!(s.try_begin());
        assert_eq!(s.snapshot().error, None);
    }

    #[test]
    fn online_session_skips_quick_drive_history() {
        let e = env(DriveMode::Practice);
        let mut prepared = e.prepared.clone();
        prepared.record_history = false;
        let c = ctx(
            &e,
            Arc::new(|_: &Path, _: &Path, on_started: &dyn Fn()| {
                on_started();
                Ok(true)
            }),
        );
        run_session(&c, prepared);
        assert_eq!(c.state.snapshot().phase, GamePhase::Finished);
        assert!(
            history::recent_setups(&lock(&e.user_db).unwrap(), 5)
                .unwrap()
                .is_empty()
        );
    }
}
