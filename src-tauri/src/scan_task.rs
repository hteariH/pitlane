use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::error::AppError;
use crate::indexdb;
use crate::scanner::{self, ScanStats};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ScanStatus {
    pub running: bool,
    pub done: u32,
    pub total: u32,
    pub cars: u32,
    pub tracks: u32,
    pub error: Option<String>,
}

#[derive(Default)]
struct Inner {
    status: ScanStatus,
    /// Folder requested while a scan was running; the latest request wins.
    pending: Option<PathBuf>,
}

#[derive(Default)]
pub struct ScanState {
    inner: Mutex<Inner>,
}

/// What [`ScanState::request`] did with a scan request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// No scan was running; the caller must run one now.
    Started,
    /// A scan is running; this folder is scanned when it finishes.
    Queued,
}

impl ScanState {
    pub fn snapshot(&self) -> ScanStatus {
        self.inner
            .lock()
            .map(|s| s.status.clone())
            .unwrap_or_default()
    }

    fn update(&self, f: impl FnOnce(&mut ScanStatus)) {
        if let Ok(mut s) = self.inner.lock() {
            f(&mut s.status);
        }
    }

    /// Marks a scan of `root` as started, or queues it behind the running one.
    /// None if the state is unusable (poisoned lock).
    pub fn request(&self, root: PathBuf) -> Option<Request> {
        let mut s = self.inner.lock().ok()?;
        if s.status.running {
            s.pending = Some(root);
            return Some(Request::Queued);
        }
        s.status = ScanStatus {
            running: true,
            cars: s.status.cars,
            tracks: s.status.tracks,
            ..ScanStatus::default()
        };
        Some(Request::Started)
    }

    /// Records a finished scan. Returns the queued folder to scan next, in which
    /// case the status stays `running` so the UI keeps polling.
    pub fn finish(&self, result: Result<ScanStats, AppError>) -> Option<PathBuf> {
        let mut s = self.inner.lock().ok()?;
        match result {
            Ok(stats) => {
                s.status.cars = stats.cars;
                s.status.tracks = stats.tracks;
                s.status.error = None;
            }
            Err(e) => {
                log::error!("content scan failed: {e}");
                s.status.error = Some(e.to_string());
            }
        }
        let next = s.pending.take();
        if next.is_some() {
            s.status.done = 0;
            s.status.total = 0;
            s.status.error = None;
        } else {
            s.status.running = false;
        }
        next
    }
}

/// Scans `root`, then every folder queued meanwhile, until none is pending.
pub fn run_scans(state: &ScanState, root: PathBuf, index_db_path: &Path, thumbs_dir: &Path) {
    let mut root = root;
    loop {
        log::info!("scanning content in {}", root.display());
        let result = indexdb::open(index_db_path).and_then(|mut conn| {
            scanner::scan(&root, &mut conn, thumbs_dir, &|done, total| {
                state.update(|s| {
                    s.done = done;
                    s.total = total;
                })
            })
        });
        match state.finish(result) {
            Some(next) => root = next,
            None => break,
        }
    }
}

/// Starts a background scan of `ac_root`, or queues it if a scan is running.
/// False only if the scan state is unusable.
pub fn spawn_scan(
    state: Arc<ScanState>,
    ac_root: PathBuf,
    index_db_path: PathBuf,
    thumbs_dir: PathBuf,
) -> bool {
    match state.request(ac_root.clone()) {
        Some(Request::Started) => {
            std::thread::spawn(move || run_scans(&state, ac_root, &index_db_path, &thumbs_dir));
            true
        }
        Some(Request::Queued) => {
            log::info!("scan running, queued {}", ac_root.display());
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::FakeAc;

    fn wait_idle(state: &ScanState) -> ScanStatus {
        for _ in 0..200 {
            let s = state.snapshot();
            if !s.running {
                return s;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("scan did not finish");
    }

    #[test]
    fn background_scan_reports_progress_and_result() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let thumbs = tmp.path().join("thumbs");
        std::fs::create_dir_all(&thumbs).unwrap();
        let state = Arc::new(ScanState::default());
        assert!(spawn_scan(
            state.clone(),
            ac.root.clone(),
            tmp.path().join("index.db"),
            thumbs.clone()
        ));
        let s = wait_idle(&state);
        assert_eq!(
            (s.done, s.total, s.cars, s.tracks, s.error.clone()),
            (7, 7, 5, 2, None)
        );
    }

    #[test]
    fn failed_scan_reports_error() {
        let tmp = tempfile::tempdir().unwrap();
        let state = Arc::new(ScanState::default());
        assert!(spawn_scan(
            state.clone(),
            tmp.path().join("missing"),
            tmp.path().join("index.db"),
            tmp.path().into()
        ));
        let s = wait_idle(&state);
        assert!(s.error.is_some());
    }

    #[test]
    fn request_while_running_is_queued_and_latest_wins() {
        let state = ScanState::default();
        assert_eq!(state.request(PathBuf::from("a")), Some(Request::Started));
        assert_eq!(state.request(PathBuf::from("b")), Some(Request::Queued));
        assert_eq!(state.request(PathBuf::from("c")), Some(Request::Queued));

        let stats = scanner::ScanStats {
            cars: 3,
            tracks: 1,
            ..Default::default()
        };
        assert_eq!(state.finish(Ok(stats)), Some(PathBuf::from("c")));
        let s = state.snapshot();
        assert!(s.running, "running stays true across the hand-off");
        assert_eq!((s.done, s.total, s.cars, s.tracks), (0, 0, 3, 1));

        assert_eq!(state.finish(Ok(stats)), None);
        assert!(!state.snapshot().running);
        assert_eq!(state.request(PathBuf::from("d")), Some(Request::Started));
    }

    #[test]
    fn queued_root_is_scanned_after_the_running_one() {
        let tmp = tempfile::tempdir().unwrap();
        let first = FakeAc::sample(&tmp.path().join("first")).unwrap();
        let second = FakeAc::create(&tmp.path().join("second")).unwrap();
        second
            .car("only_car", Some(br#"{"name":"Only"}"#), &[])
            .unwrap();
        second
            .track("only_track", &[("", r#"{"name":"Only Track"}"#)])
            .unwrap();
        let thumbs = tmp.path().join("thumbs");
        std::fs::create_dir_all(&thumbs).unwrap();
        let index = tmp.path().join("index.db");

        let state = Arc::new(ScanState::default());
        assert_eq!(state.request(first.root.clone()), Some(Request::Started));
        // The folder changes while the first scan runs.
        assert_eq!(state.request(second.root.clone()), Some(Request::Queued));
        run_scans(&state, first.root.clone(), &index, &thumbs);

        let s = state.snapshot();
        assert_eq!(
            (s.running, s.done, s.total, s.cars, s.tracks, s.error),
            (false, 2, 2, 1, 1, None)
        );
        let conn = indexdb::open(&index).unwrap();
        let mut st = conn
            .prepare("SELECT dir FROM cars UNION ALL SELECT dir FROM tracks")
            .unwrap();
        let dirs: Vec<String> = st
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(dirs.len(), 2);
        let prefix = second.root.display().to_string();
        assert!(dirs.iter().all(|d| d.starts_with(&prefix)), "{dirs:?}");
    }

    #[test]
    fn spawn_scan_queues_while_running() {
        let tmp = tempfile::tempdir().unwrap();
        let state = Arc::new(ScanState::default());
        assert_eq!(state.request(tmp.path().join("a")), Some(Request::Started));
        assert!(spawn_scan(
            state.clone(),
            tmp.path().join("b"),
            tmp.path().join("index.db"),
            tmp.path().into()
        ));
        assert_eq!(
            state.finish(Ok(Default::default())),
            Some(tmp.path().join("b"))
        );
    }
}
