use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;

use crate::error::AppError;
use crate::paths::AppPaths;
use crate::watcher::{ContentWatcher, DEBOUNCE, OnChange};

/// Starts (or queues) a background scan of a game folder; usable from any thread.
pub type Rescan = Arc<dyn Fn(&Path) + Send + Sync>;

pub struct AppState {
    pub user_db: Arc<Mutex<Connection>>,
    pub index_db: Arc<Mutex<Connection>>,
    pub paths: AppPaths,
    pub scan: Arc<crate::scan_task::ScanState>,
    pub game: Arc<crate::game_task::GameState>,
    pub runner: crate::game_task::Runner,
    pub mods: Arc<crate::mods::task::ModState>,
    pub csp: Arc<crate::csp::catalog::CspJobState>,
    pub online: Arc<crate::online::task::OnlineState>,
    pub watcher: Arc<ContentWatcher>,
}

impl AppState {
    pub fn new(user_db: Connection, index_db: Connection, paths: AppPaths) -> Self {
        Self {
            user_db: Arc::new(Mutex::new(user_db)),
            index_db: Arc::new(Mutex::new(index_db)),
            paths,
            scan: Arc::new(crate::scan_task::ScanState::default()),
            game: Arc::new(crate::game_task::GameState::default()),
            runner: crate::game_task::production_runner(),
            mods: Arc::new(crate::mods::task::ModState::default()),
            csp: Arc::new(crate::csp::catalog::CspJobState::default()),
            online: Arc::new(crate::online::task::OnlineState::default()),
            watcher: Arc::new(ContentWatcher::default()),
        }
    }

    pub fn rescanner(&self) -> Rescan {
        let scan = self.scan.clone();
        let index_db_path = self.paths.index_db_path.clone();
        let thumbs_dir = self.paths.thumbs_dir.clone();
        Arc::new(move |root: &Path| {
            crate::scan_task::spawn_scan(
                scan.clone(),
                root.to_path_buf(),
                index_db_path.clone(),
                thumbs_dir.clone(),
            );
        })
    }

    /// Watches the content folders of `ac_root` and rescans after changes settle;
    /// `None` stops watching. Called at startup and whenever the game folder changes.
    pub fn watch_content(&self, ac_root: Option<String>) {
        let root = ac_root.map(PathBuf::from);
        let on_change: OnChange = {
            let rescan = self.rescanner();
            let root = root.clone();
            Arc::new(move || {
                if let Some(root) = &root {
                    log::info!("content changed on disk, rescanning");
                    rescan(root);
                }
            })
        };
        if let Err(e) = self.watcher.watch(root.as_deref(), DEBOUNCE, on_change) {
            log::warn!("cannot watch the content folders: {e}");
        }
    }

    /// Starts a background scan of the game folder, or queues it behind a running scan.
    /// False if no folder is given.
    pub fn start_scan(&self, ac_root: Option<String>) -> bool {
        let Some(root) = ac_root else { return false };
        crate::scan_task::spawn_scan(
            self.scan.clone(),
            std::path::PathBuf::from(root),
            self.paths.index_db_path.clone(),
            self.paths.thumbs_dir.clone(),
        )
    }
}

pub fn lock(m: &Mutex<Connection>) -> Result<MutexGuard<'_, Connection>, AppError> {
    m.lock().map_err(|_| AppError::Poisoned)
}

/// Runs blocking work (SQLite, file system) off the async runtime's worker threads.
pub async fn blocking<T, F>(f: F) -> Result<T, AppError>
where
    F: FnOnce() -> Result<T, AppError> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocking_returns_closure_result() {
        let v = tauri::async_runtime::block_on(blocking(|| Ok::<_, AppError>(41 + 1))).unwrap();
        assert_eq!(v, 42);
    }

    #[test]
    fn blocking_propagates_errors() {
        let err = tauri::async_runtime::block_on(blocking(|| {
            Err::<(), _>(AppError::Format("bad".into()))
        }))
        .unwrap_err();
        assert!(matches!(err, AppError::Format(m) if m == "bad"));
    }

    #[test]
    fn watch_content_follows_the_game_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = crate::fake_ac::FakeAc::create(&tmp.path().join("ac")).unwrap();
        let paths = AppPaths::from_roots(&tmp.path().join("roaming"), &tmp.path().join("local"));
        paths.ensure_dirs().unwrap();
        let state = AppState::new(
            crate::userdb::open_in_memory().unwrap(),
            crate::indexdb::open(&paths.index_db_path).unwrap(),
            paths,
        );
        state.watch_content(Some(ac.root.display().to_string()));
        assert_eq!(state.watcher.watched_root(), Some(ac.root.clone()));
        state.watch_content(None);
        assert_eq!(state.watcher.watched_root(), None);
    }

    #[test]
    fn lock_reports_poisoned_mutex() {
        let m = std::sync::Arc::new(Mutex::new(Connection::open_in_memory().unwrap()));
        let m2 = m.clone();
        let _ = std::thread::spawn(move || {
            let _g = m2.lock().unwrap();
            panic!("poison");
        })
        .join();
        assert!(matches!(lock(&m), Err(AppError::Poisoned)));
    }
}
