//! Watches the game's content folders and asks for a rescan after changes settle.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer};

use crate::error::AppError;

pub const DEBOUNCE: Duration = Duration::from_secs(2);
const WATCHED: [&str; 3] = ["cars", "tracks", "weather"];

pub type OnChange = Arc<dyn Fn() + Send + Sync>;

struct Active {
    root: PathBuf,
    _debouncer: Debouncer<RecommendedWatcher>,
}

#[derive(Default)]
pub struct ContentWatcher {
    active: Mutex<Option<Active>>,
}

pub fn wants_rescan(result: &DebounceEventResult) -> bool {
    match result {
        Ok(DebouncedEventBatch::Events(events)) => !events.is_empty(),
        Ok(_) => true,
        Err(e) => {
            log::warn!("content watcher error: {e}");
            false
        }
    }
}

impl ContentWatcher {
    #[cfg(test)]
    pub fn watched_root(&self) -> Option<PathBuf> {
        self.active
            .lock()
            .ok()
            .and_then(|a| a.as_ref().map(|a| a.root.clone()))
    }

    /// Watches `content/{cars,tracks,weather}` of `root` (recursively), replacing any
    /// earlier watch; `None` stops watching. Returns false if nothing changed.
    /// A folder that fails to watch is logged and skipped; an error is returned only if
    /// no folder could be watched. A content folder missing at watch time is not picked
    /// up until the game folder changes or the app restarts (Pitlane's own installs
    /// rescan directly).
    pub fn watch(
        &self,
        root: Option<&Path>,
        debounce: Duration,
        on_change: OnChange,
    ) -> Result<bool, AppError> {
        let mut active = self.active.lock().map_err(|_| AppError::Poisoned)?;
        if active.as_ref().map(|a| a.root.as_path()) == root {
            return Ok(false);
        }
        *active = None;
        let Some(root) = root else {
            log::info!("content watcher stopped");
            return Ok(true);
        };
        let mut debouncer = new_debouncer(debounce, move |result: DebounceEventResult| {
            if wants_rescan(&result) {
                on_change();
            }
        })
        .map_err(|e| AppError::Io(e.to_string()))?;
        let (mut watched, mut failed) = (0, 0);
        let mut last_error = None;
        for folder in WATCHED {
            let dir = root.join("content").join(folder);
            if !dir.is_dir() {
                continue;
            }
            match debouncer.watcher().watch(&dir, RecursiveMode::Recursive) {
                Ok(()) => watched += 1,
                Err(e) => {
                    log::warn!("cannot watch {}: {e}", dir.display());
                    failed += 1;
                    last_error = Some(AppError::Io(format!("{}: {e}", dir.display())));
                }
            }
        }
        if let (0, true, Some(e)) = (watched, failed > 0, last_error) {
            return Err(e);
        }
        log::info!("watching content in {}", root.display());
        *active = Some(Active {
            root: root.to_path_buf(),
            _debouncer: debouncer,
        });
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::FakeAc;
    use notify_debouncer_mini::{DebouncedEvent, DebouncedEventKind};
    use std::sync::mpsc;

    #[test]
    fn rescan_decisions() {
        assert!(!wants_rescan(&Ok(DebouncedEventBatch::Events(vec![]))));
        assert!(wants_rescan(&Ok(DebouncedEventBatch::Events(vec![
            DebouncedEvent::new(PathBuf::from("x"), DebouncedEventKind::Any)
        ]))));
        assert!(wants_rescan(&Ok(DebouncedEventBatch::Rescan)));
        assert!(!wants_rescan(&Err(
            notify_debouncer_mini::notify::Error::generic("boom")
        )));
    }

    #[test]
    fn reports_changes_and_switches_roots() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::create(&tmp.path().join("ac")).unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let on_change: OnChange = Arc::new(move || {
            let _ = tx.lock().unwrap().send(());
        });
        let watcher = ContentWatcher::default();
        let short = Duration::from_millis(200);
        assert!(
            watcher
                .watch(Some(&ac.root), short, on_change.clone())
                .unwrap()
        );
        assert!(
            !watcher
                .watch(Some(&ac.root), short, on_change.clone())
                .unwrap(),
            "same root: no restart"
        );
        assert_eq!(watcher.watched_root(), Some(ac.root.clone()));

        std::fs::create_dir_all(ac.root.join("content/cars/new_car/ui")).unwrap();
        std::fs::write(ac.root.join("content/cars/new_car/ui/ui_car.json"), b"{}").unwrap();
        rx.recv_timeout(Duration::from_secs(10))
            .expect("a change is reported");

        assert!(watcher.watch(None, short, on_change).unwrap());
        assert_eq!(watcher.watched_root(), None);
    }
}
