//! The background mod job: unpack + detect (preview), then install. One job at a time;
//! the UI polls [`ModStatus`].

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use super::ModFailure;
use super::archive::{Limits, unpack};
use super::detect::{DetectedItem, Detection, detect};
use super::install::{InstallChoice, InstallResult, ModPreview, build_preview, install};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ModPhase {
    Idle,
    Unpacking,
    Ready,
    Installing,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ModStatus {
    pub phase: ModPhase,
    /// Files unpacked or items installed so far, of `total`.
    pub done: u32,
    pub total: u32,
    pub preview: Option<ModPreview>,
    pub result: Option<InstallResult>,
    pub error: Option<ModFailure>,
}

impl Default for ModStatus {
    fn default() -> Self {
        Self {
            phase: ModPhase::Idle,
            done: 0,
            total: 0,
            preview: None,
            result: None,
            error: None,
        }
    }
}

/// Staged items of a previewed job, kept in the backend until install or discard.
pub struct Job {
    pub id: u32,
    pub staging: PathBuf,
    pub items: Vec<DetectedItem>,
}

#[derive(Default)]
struct Inner {
    status: ModStatus,
    job: Option<Job>,
    last_id: u32,
    manage_ops: u32,
}

#[derive(Default)]
pub struct ModState {
    inner: Mutex<Inner>,
}

/// Guard for a short content-management operation (enable / disable / delete).
/// While held, no other mod operation can start.
pub struct ManageGuard {
    state: Arc<ModState>,
}

impl Drop for ManageGuard {
    fn drop(&mut self) {
        self.state.with(|s| {
            s.manage_ops = s.manage_ops.saturating_sub(1);
        });
    }
}

fn busy(phase: ModPhase) -> bool {
    matches!(phase, ModPhase::Unpacking | ModPhase::Installing)
}

impl ModState {
    pub fn snapshot(&self) -> ModStatus {
        self.inner
            .lock()
            .map(|s| s.status.clone())
            .unwrap_or_default()
    }

    /// True while a mod unpack/install or a content/CSP management operation is in progress.
    pub fn is_busy(&self) -> bool {
        self.inner
            .lock()
            .map(|s| busy(s.status.phase) || s.manage_ops > 0)
            .unwrap_or(false)
    }

    fn with<T>(&self, f: impl FnOnce(&mut Inner) -> T) -> Option<T> {
        self.inner.lock().ok().map(|mut s| f(&mut s))
    }

    /// Starts a short content-management operation (enable / disable / delete).
    /// Returns None while a mod job or another management operation is running.
    pub fn begin_manage(self: &Arc<Self>) -> Option<ManageGuard> {
        let ok = self
            .with(|s| {
                if busy(s.status.phase) || s.manage_ops > 0 {
                    return false;
                }
                s.manage_ops += 1;
                true
            })
            .unwrap_or(false);
        ok.then(|| ManageGuard {
            state: self.clone(),
        })
    }

    /// Starts a new job. Returns its id and the staging folder of a replaced preview
    /// (to delete), or None while another mod operation is running.
    pub fn begin_unpack(&self) -> Option<(u32, Option<PathBuf>)> {
        self.with(|s| {
            if busy(s.status.phase) || s.manage_ops > 0 {
                return None;
            }
            s.last_id += 1;
            s.status = ModStatus {
                phase: ModPhase::Unpacking,
                ..ModStatus::default()
            };
            Some((s.last_id, s.job.take().map(|j| j.staging)))
        })
        .flatten()
    }

    pub fn progress(&self, done: u32, total: u32) {
        self.with(|s| {
            if busy(s.status.phase) {
                s.status.done = done;
                s.status.total = total;
            }
        });
    }

    pub fn ready(&self, job: Job, preview: ModPreview) {
        self.with(|s| {
            s.status = ModStatus {
                phase: ModPhase::Ready,
                preview: Some(preview),
                ..ModStatus::default()
            };
            s.job = Some(job);
        });
    }

    pub fn fail(&self, failure: ModFailure) {
        self.with(|s| {
            s.status = ModStatus {
                phase: ModPhase::Failed,
                error: Some(failure),
                ..ModStatus::default()
            };
        });
    }

    /// Takes the previewed job `id` for installation, with its preview so a refused install can
    /// be undone with [`Self::cancel_install`]; None if it is not the current preview or another
    /// management operation is running.
    pub fn take_for_install(&self, id: u32) -> Option<(Job, ModPreview)> {
        self.with(|s| {
            if s.status.phase != ModPhase::Ready
                || s.manage_ops > 0
                || s.job.as_ref().map(|j| j.id) != Some(id)
            {
                return None;
            }
            let preview = s.status.preview.take()?;
            s.status = ModStatus {
                phase: ModPhase::Installing,
                ..ModStatus::default()
            };
            s.job.take().map(|job| (job, preview))
        })
        .flatten()
    }

    /// Undoes [`Self::take_for_install`] before any file was touched: the job becomes the
    /// current preview again. Nothing else can start meanwhile, because Installing is busy.
    pub fn cancel_install(&self, job: Job, preview: ModPreview) {
        self.ready(job, preview);
    }

    pub fn finish(&self, result: InstallResult) {
        self.with(|s| {
            s.status = ModStatus {
                phase: ModPhase::Done,
                result: Some(result),
                ..ModStatus::default()
            };
        });
    }

    /// Back to Idle (discards a preview). Returns the staging folder to delete, if any;
    /// None while busy.
    pub fn dismiss(&self) -> Option<Option<PathBuf>> {
        self.with(|s| {
            if busy(s.status.phase) {
                return None;
            }
            s.status = ModStatus::default();
            Some(s.job.take().map(|j| j.staging))
        })
        .flatten()
    }
}

/// Unpacks every source into `staging/<n>/<archive stem or folder name>` and detects its content.
pub fn analyze(
    job: u32,
    sources: &[PathBuf],
    staging: &Path,
    ac_root: &Path,
    limits: Limits,
    progress: &dyn Fn(u32, u32),
) -> Result<(Vec<DetectedItem>, ModPreview), ModFailure> {
    let mut all = Detection::default();
    for (n, source) in sources.iter().enumerate() {
        let top = if source.is_dir() {
            source.file_name()
        } else {
            source.file_stem()
        }
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "source".to_string());
        let source_root = staging.join(n.to_string());
        unpack(source, &source_root.join(top), limits, progress)?;
        let found = detect(&source_root);
        all.items.extend(found.items);
        all.unknown.extend(found.unknown);
        all.executables.extend(found.executables);
    }
    let preview = build_preview(job, staging, &all, ac_root);
    Ok((all.items, preview))
}

pub fn run_analyze(
    state: &ModState,
    job: u32,
    sources: &[PathBuf],
    staging: &Path,
    ac_root: &Path,
) {
    let _ = std::fs::remove_dir_all(staging);
    let progress = |done, total| state.progress(done, total);
    match analyze(job, sources, staging, ac_root, Limits::default(), &progress) {
        Ok((items, preview)) => {
            log::info!("mod job {job}: {} item(s) found", items.len());
            state.ready(
                Job {
                    id: job,
                    staging: staging.to_path_buf(),
                    items,
                },
                preview,
            );
        }
        Err(failure) => {
            log::warn!("mod job {job} failed: {failure}");
            let _ = std::fs::remove_dir_all(staging);
            state.fail(failure);
        }
    }
}

/// Installs, deletes the staging folder, starts a rescan (also after a partial failure),
/// then publishes the outcome.
pub fn run_install(
    state: &ModState,
    job: Job,
    choices: &[InstallChoice],
    ac_root: &Path,
    backup_root: &Path,
    rescan: &dyn Fn(),
) {
    let progress = |done, total| state.progress(done, total);
    let result = install(&job.items, choices, ac_root, backup_root, &progress);
    if let Err(e) = std::fs::remove_dir_all(&job.staging) {
        log::warn!("cannot delete {}: {e}", job.staging.display());
    }
    rescan();
    match result {
        Ok(r) => {
            log::info!("mod job {} installed: {r:?}", job.id);
            state.finish(r);
        }
        Err(failure) => {
            log::error!("mod job {} failed: {failure}", job.id);
            state.fail(failure);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::{FakeAc, mods};
    use crate::mods::ModErrorCode;
    use crate::mods::install::ModAction;
    use std::cell::Cell;

    #[test]
    fn state_transitions() {
        let s = ModState::default();
        let (id, old) = s.begin_unpack().unwrap();
        assert_eq!((id, old), (1, None));
        assert_eq!(s.snapshot().phase, ModPhase::Unpacking);
        assert!(s.begin_unpack().is_none(), "one job at a time");
        assert!(s.dismiss().is_none(), "cannot dismiss while busy");
        s.progress(3, 10);
        assert_eq!((s.snapshot().done, s.snapshot().total), (3, 10));
        let preview = ModPreview {
            job: id,
            items: vec![],
            unknown: vec![],
            executables: vec![],
        };
        s.ready(
            Job {
                id,
                staging: PathBuf::from("st1"),
                items: vec![],
            },
            preview.clone(),
        );
        assert_eq!(s.snapshot().preview, Some(preview));
        assert!(s.take_for_install(99).is_none(), "wrong job id");
        let (id2, old) = s.begin_unpack().unwrap();
        assert_eq!(
            (id2, old),
            (2, Some(PathBuf::from("st1"))),
            "a new drop replaces the preview"
        );
        s.ready(
            Job {
                id: id2,
                staging: PathBuf::from("st2"),
                items: vec![],
            },
            ModPreview {
                job: id2,
                items: vec![],
                unknown: vec![],
                executables: vec![],
            },
        );
        let job = s.take_for_install(id2).map(|(job, _)| job).unwrap();
        assert_eq!(job.staging, PathBuf::from("st2"));
        assert_eq!(s.snapshot().phase, ModPhase::Installing);
        assert!(s.take_for_install(id2).is_none());
        s.finish(InstallResult {
            installed: 1,
            ..InstallResult::default()
        });
        assert_eq!(s.snapshot().result.unwrap().installed, 1);
        assert_eq!(s.dismiss(), Some(None));
        assert_eq!(s.snapshot(), ModStatus::default());
    }

    #[test]
    fn analyze_then_install_end_to_end() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let src = tmp.path().join("src");
        mods::car(&src, "zip_car", "Zip Car", Some("1.0")).unwrap();
        std::fs::write(src.join("setup.exe"), b"mz").unwrap();
        let zip = tmp.path().join("Zip Car Pack.zip");
        mods::zip_dir(&src, &zip).unwrap();
        let folder = tmp.path().join("loose_weather");
        mods::weather(&folder, "rainy", "Rainy").unwrap();

        let state = ModState::default();
        let (job, _) = state.begin_unpack().unwrap();
        let staging = tmp.path().join("tmp").join(format!("job-{job}"));
        run_analyze(&state, job, &[zip, folder.clone()], &staging, &ac.root);
        let status = state.snapshot();
        assert_eq!(status.phase, ModPhase::Ready, "{:?}", status.error);
        let preview = status.preview.unwrap();
        let rows: Vec<_> = preview
            .items
            .iter()
            .map(|i| (i.kind, i.id.as_str(), i.path.as_str()))
            .collect();
        assert_eq!(
            rows,
            vec![
                (crate::mods::ModKind::Car, "zip_car", "Zip Car Pack/zip_car"),
                (
                    crate::mods::ModKind::Weather,
                    "rainy",
                    "loose_weather/rainy"
                ),
            ]
        );
        assert_eq!(preview.executables, vec!["Zip Car Pack/setup.exe"]);
        assert!(
            folder.join("rainy/weather.ini").is_file(),
            "dropped folders are copied"
        );

        let job = state.take_for_install(job).map(|(job, _)| job).unwrap();
        let rescans = Cell::new(0);
        let choices: Vec<InstallChoice> = preview
            .items
            .iter()
            .map(|i| InstallChoice {
                index: i.index,
                action: i.default_action,
                skin_car: None,
            })
            .collect();
        assert!(choices.iter().all(|c| c.action == ModAction::Install));
        run_install(
            &state,
            job,
            &choices,
            &ac.root,
            &tmp.path().join("backups"),
            &|| rescans.set(rescans.get() + 1),
        );
        let status = state.snapshot();
        assert_eq!(status.phase, ModPhase::Done, "{:?}", status.error);
        assert_eq!(status.result.unwrap().installed, 2);
        assert_eq!(rescans.get(), 1);
        assert!(
            ac.root
                .join("content/cars/zip_car/ui/ui_car.json")
                .is_file()
        );
        assert!(ac.root.join("content/weather/rainy/weather.ini").is_file());
        assert!(!staging.exists());
    }

    #[test]
    fn sample_downloads_cover_every_case() {
        use crate::mods::ModKind::{Car, Skin, Track, Weather};
        use crate::mods::install::ModAction::{Install, Keep};
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let downloads = tmp.path().join("downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        let created = mods::sample_downloads(&downloads).unwrap();
        let names: Vec<_> = created
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec![
                "Evil.zip",
                "GT Pack.zip",
                "Hill Climb.7z",
                "Lonely Skin.zip",
                "Mazda Liveries.rar",
                "Night Weather"
            ]
        );
        let analyze_one = |name: &str| {
            analyze(
                1,
                &[downloads.join(name)],
                &tmp.path().join("tmp").join(name),
                &ac.root,
                Limits::default(),
                &|_, _| {},
            )
        };
        let rows = |name: &str| {
            let (_, preview) = analyze_one(name).unwrap();
            preview
                .items
                .into_iter()
                .map(|i| (i.kind, i.id, i.skin_car, i.default_action))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            rows("GT Pack.zip"),
            vec![
                (Car, "gt_pack_car".to_string(), None, Install),
                // Zip entries are dated 2020 and the installed copy has no version: Keep.
                (Car, "rss_formula_hybrid_2023".to_string(), None, Keep),
            ]
        );
        assert_eq!(
            rows("Hill Climb.7z"),
            vec![(Track, "hill_climb".to_string(), None, Install)]
        );
        assert_eq!(
            rows("Mazda Liveries.rar"),
            vec![(
                Skin,
                "pitlane_blue".to_string(),
                Some("ks_mazda_mx5_cup".to_string()),
                Install
            )]
        );
        assert_eq!(
            rows("Lonely Skin.zip"),
            vec![(Skin, "lonely_livery".to_string(), None, Install)]
        );
        assert_eq!(
            rows("Night Weather"),
            vec![(Weather, "night_fog".to_string(), None, Install)]
        );
        let (_, gt) = analyze_one("GT Pack.zip").unwrap();
        assert_eq!(gt.unknown, vec!["GT Pack/readme.txt", "GT Pack/tools"]);
        assert_eq!(gt.executables, vec!["GT Pack/tools/setup.exe"]);
        assert_eq!(
            analyze_one("Evil.zip").unwrap_err().code,
            ModErrorCode::UnsafePath
        );
    }

    #[test]
    fn failed_analysis_cleans_up() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let zip = tmp.path().join("evil.zip");
        mods::zip_entries(&zip, &[("../../evil.txt", b"x")]).unwrap();
        let state = ModState::default();
        let (job, _) = state.begin_unpack().unwrap();
        let staging = tmp.path().join("tmp/job-1");
        run_analyze(&state, job, &[zip], &staging, &ac.root);
        let status = state.snapshot();
        assert_eq!(status.phase, ModPhase::Failed);
        assert_eq!(status.error.unwrap().code, ModErrorCode::UnsafePath);
        assert!(!staging.exists());
    }

    #[test]
    fn manage_guard_blocks_concurrent_mod_operations() {
        let state = Arc::new(ModState::default());
        let guard = state.begin_manage().expect("idle allows manage");
        assert!(state.begin_manage().is_none());
        assert!(state.begin_unpack().is_none());
        drop(guard);

        let (id, _) = state.begin_unpack().expect("manage finished");
        assert!(state.begin_manage().is_none());
        state.ready(
            Job {
                id,
                staging: PathBuf::from("staging"),
                items: Vec::new(),
            },
            ModPreview {
                job: id,
                items: Vec::new(),
                unknown: Vec::new(),
                executables: Vec::new(),
            },
        );
        // While a preview is open, manage is allowed and blocks starting install until done.
        let guard = state.begin_manage().expect("ready allows manage");
        assert!(state.take_for_install(id).is_none());
        drop(guard);

        let _job = state
            .take_for_install(id)
            .map(|(job, _)| job)
            .expect("install starts");
        assert!(state.begin_manage().is_none());
        state.finish(InstallResult::default());
        assert!(state.begin_manage().is_some());
    }
}
