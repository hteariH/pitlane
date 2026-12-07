//! Preview (targets, conflicts, default actions) and installation with backups.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::detect::{Described, DetectedItem, Detection, describe};
use super::{ModErrorCode, ModFailure, ModKind, fsops, is_plain_name};
use crate::content::{Origin, folder_name, origin_of};

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ItemInfo {
    pub name: String,
    pub version: Option<String>,
    pub author: Option<String>,
    /// Newest file in the folder, Unix milliseconds.
    pub modified_ms: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ModAction {
    /// Put the item in place (an existing folder is backed up first).
    Install,
    /// Same as Install; offered when the item already exists.
    Replace,
    /// Leave the installed item alone.
    Keep,
    Skip,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PreviewItem {
    pub index: u32,
    pub kind: ModKind,
    pub id: String,
    /// Where the item sits in its archive or folder, `/`-separated.
    pub path: String,
    pub incoming: ItemInfo,
    /// The installed item with the same id, if any.
    pub existing: Option<ItemInfo>,
    pub skin_car: Option<String>,
    pub default_action: ModAction,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ModPreview {
    pub job: u32,
    pub items: Vec<PreviewItem>,
    pub unknown: Vec<String>,
    pub executables: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct InstallChoice {
    pub index: u32,
    pub action: ModAction,
    /// Skins: the car to install into (overrides the detected one).
    pub skin_car: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub installed: u32,
    pub replaced: u32,
    pub kept: u32,
    pub skipped: u32,
    /// Where replaced items were moved, if any were replaced.
    pub backup_dir: Option<String>,
}

fn kind_folder(kind: ModKind) -> &'static str {
    match kind {
        ModKind::Car | ModKind::Skin => "cars",
        ModKind::Track => "tracks",
        ModKind::Weather => "weather",
    }
}

/// Where an item goes in the game. Skins need their car.
pub fn target_dir(
    ac_root: &Path,
    kind: ModKind,
    id: &str,
    skin_car: Option<&str>,
) -> Option<PathBuf> {
    let base = ac_root.join("content").join(kind_folder(kind));
    match kind {
        ModKind::Skin => Some(base.join(skin_car?).join("skins").join(id)),
        _ => Some(base.join(id)),
    }
}

pub fn item_info(info: &Described, dir: &Path) -> ItemInfo {
    ItemInfo {
        name: info.name.clone(),
        version: info.version.clone(),
        author: info.author.clone(),
        modified_ms: fsops::newest_mtime_ms(dir) as f64,
    }
}

fn version_numbers(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect()
}

/// Numeric comparison of version strings ("1.10" > "1.9", "v2" = "2.0"); None if either has no number.
pub fn compare_versions(a: Option<&str>, b: Option<&str>) -> Option<Ordering> {
    let (a, b) = (version_numbers(a?), version_numbers(b?));
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    Some(
        (0..a.len().max(b.len()))
            .map(|i| at(&a, i).cmp(&at(&b, i)))
            .find(|o| o.is_ne())
            .unwrap_or(Ordering::Equal),
    )
}

/// Replace when the incoming item is newer (by version, else by newest file), otherwise Keep.
pub fn default_action(incoming: &ItemInfo, existing: Option<&ItemInfo>) -> ModAction {
    let Some(existing) = existing else {
        return ModAction::Install;
    };
    let newer = match compare_versions(incoming.version.as_deref(), existing.version.as_deref()) {
        Some(Ordering::Greater) => true,
        Some(Ordering::Less) => false,
        _ => incoming.modified_ms > existing.modified_ms,
    };
    if newer {
        ModAction::Replace
    } else {
        ModAction::Keep
    }
}

/// `staging/<n>/<top>/a/b` → `<top>/a/b`.
pub fn display_path(staging: &Path, path: &Path) -> String {
    path.strip_prefix(staging)
        .unwrap_or(path)
        .components()
        .skip(1)
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Kunos cars and tracks are never replaced (skins and weather are not protected).
fn existing_is_kunos(kind: ModKind, id: &str, existing: Option<&ItemInfo>) -> bool {
    matches!(kind, ModKind::Car | ModKind::Track)
        && existing.is_some_and(|e| origin_of(id, e.author.as_deref()) == Origin::Kunos)
}

pub fn build_preview(
    job: u32,
    staging: &Path,
    detection: &Detection,
    ac_root: &Path,
) -> ModPreview {
    let items = detection
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let incoming = item_info(&item.info, &item.dir);
            let existing = target_dir(ac_root, item.kind, &item.id, item.skin_car.as_deref())
                .filter(|t| t.is_dir())
                .map(|t| item_info(&describe(item.kind, &t), &t));
            PreviewItem {
                index: i as u32,
                kind: item.kind,
                id: item.id.clone(),
                path: display_path(staging, &item.dir),
                default_action: if existing_is_kunos(item.kind, &item.id, existing.as_ref()) {
                    ModAction::Keep
                } else {
                    default_action(&incoming, existing.as_ref())
                },
                incoming,
                existing,
                skin_car: item.skin_car.clone(),
            }
        })
        .collect();
    let paths = |list: &[PathBuf]| list.iter().map(|p| display_path(staging, p)).collect();
    ModPreview {
        job,
        items,
        unknown: paths(&detection.unknown),
        executables: paths(&detection.executables),
    }
}

fn move_failure(target: &Path, e: io::Error) -> ModFailure {
    if e.kind() == io::ErrorKind::PermissionDenied {
        ModFailure::new(ModErrorCode::NotWritable, target.display().to_string())
    } else {
        ModFailure::new(ModErrorCode::Other, format!("{}: {e}", target.display()))
    }
}

fn kind_rank(kind: ModKind) -> u8 {
    match kind {
        ModKind::Car => 0,
        ModKind::Track => 1,
        ModKind::Weather => 2,
        ModKind::Skin => 3,
    }
}

struct Planned<'a> {
    item: &'a DetectedItem,
    target: PathBuf,
    car: Option<String>,
}

/// Installs the chosen items: cars first, skins last. Items without a choice are skipped.
/// Existing folders are moved to `backup_root/<kind>/[<car>/]<id>` before the new one moves in.
pub fn install(
    items: &[DetectedItem],
    choices: &[InstallChoice],
    ac_root: &Path,
    backup_root: &Path,
    progress: &dyn Fn(u32, u32),
) -> Result<InstallResult, ModFailure> {
    install_with(
        items,
        choices,
        ac_root,
        backup_root,
        progress,
        &|a, b| std::fs::rename(a, b),
        &|p| std::fs::remove_dir_all(p),
    )
}

type RenameFn<'a> = &'a dyn Fn(&Path, &Path) -> io::Result<()>;
type RemoveFn<'a> = &'a dyn Fn(&Path) -> io::Result<()>;

/// The failure plus the place where the user's original folder ended up.
fn with_location(mut failure: ModFailure, original: &Path) -> ModFailure {
    failure.detail = format!(
        "{}; the original folder is at {}",
        failure.detail,
        original.display()
    );
    failure
}

fn old_sibling(target: &Path) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".pitlane-old-{stamp}"));
    target.with_file_name(name)
}

fn install_with(
    items: &[DetectedItem],
    choices: &[InstallChoice],
    ac_root: &Path,
    backup_root: &Path,
    progress: &dyn Fn(u32, u32),
    rename: RenameFn,
    remove: RemoveFn,
) -> Result<InstallResult, ModFailure> {
    let mut result = InstallResult::default();
    let mut planned = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let choice = choices.iter().find(|c| c.index as usize == i);
        match choice.map_or(ModAction::Skip, |c| c.action) {
            ModAction::Keep => result.kept += 1,
            ModAction::Skip => result.skipped += 1,
            ModAction::Install | ModAction::Replace => {
                let car = choice
                    .and_then(|c| c.skin_car.clone())
                    .or_else(|| item.skin_car.clone())
                    .filter(|c| is_plain_name(c));
                let no_car = || ModFailure::new(ModErrorCode::NoCar, item.info.name.clone());
                let target =
                    target_dir(ac_root, item.kind, &item.id, car.as_deref()).ok_or_else(no_car)?;
                planned.push(Planned { item, target, car });
            }
        }
    }
    planned.sort_by_key(|p| kind_rank(p.item.kind));

    let mut seen = HashSet::new();
    for p in &planned {
        let key = p.target.display().to_string().to_lowercase();
        if !seen.insert(key) {
            return Err(ModFailure::new(
                ModErrorCode::DuplicateTarget,
                p.target.display().to_string(),
            ));
        }
    }
    for p in &planned {
        if matches!(p.item.kind, ModKind::Car | ModKind::Track) && p.target.is_dir() {
            let existing = describe(p.item.kind, &p.target);
            if origin_of(&p.item.id, existing.author.as_deref()) == Origin::Kunos {
                return Err(ModFailure::new(
                    ModErrorCode::KunosProtected,
                    p.item.info.name.clone(),
                ));
            }
        }
    }

    let incoming_cars: HashSet<&str> = planned
        .iter()
        .filter(|p| p.item.kind == ModKind::Car)
        .map(|p| p.item.id.as_str())
        .collect();
    for p in planned.iter().filter(|p| p.item.kind == ModKind::Skin) {
        let car = p.car.as_deref().unwrap_or_default();
        let car_dir = ac_root.join("content").join("cars").join(car);
        if !car_dir.is_dir() && !incoming_cars.contains(car) {
            return Err(ModFailure::new(
                ModErrorCode::NoCar,
                p.item.info.name.clone(),
            ));
        }
    }

    let mut probed: Vec<PathBuf> = Vec::new();
    for p in &planned {
        let dir = ac_root.join("content").join(kind_folder(p.item.kind));
        if probed.contains(&dir) {
            continue;
        }
        if std::fs::create_dir_all(&dir).is_err() || !fsops::probe_writable(&dir) {
            return Err(ModFailure::new(
                ModErrorCode::NotWritable,
                dir.display().to_string(),
            ));
        }
        probed.push(dir);
    }

    let total = planned.len() as u32;
    progress(0, total);
    for (n, p) in planned.iter().enumerate() {
        // The old folder is first renamed next to the target (same volume, cheap), so a
        // failure never leaves the game folder half-deleted.
        let old = if p.target.exists() {
            let old = old_sibling(&p.target);
            rename(&p.target, &old).map_err(|e| move_failure(&p.target, e))?;
            Some(old)
        } else {
            None
        };
        match fsops::move_dir_outcome(&p.item.dir, &p.target, rename, remove) {
            Ok(fsops::MoveOutcome::Moved) => {}
            Ok(fsops::MoveOutcome::SourceNotRemoved(e)) => log::warn!(
                "{} was installed but its staging copy was not removed: {e}",
                p.target.display()
            ),
            Err(e) => {
                let failure = move_failure(&p.target, e);
                return Err(match &old {
                    Some(old) => match rename(old, &p.target) {
                        Ok(()) => failure,
                        Err(restore) => {
                            log::error!("cannot restore {}: {restore}", p.target.display());
                            with_location(failure, old)
                        }
                    },
                    None => failure,
                });
            }
        }
        if let Some(old) = &old {
            let mut dst = backup_root.join(p.item.kind.as_str());
            if let Some(car) = p.car.as_deref().filter(|_| p.item.kind == ModKind::Skin) {
                dst.push(car);
            }
            dst.push(&p.item.id);
            match fsops::move_dir_outcome(old, &dst, rename, remove) {
                Ok(fsops::MoveOutcome::Moved) => {}
                Ok(fsops::MoveOutcome::SourceNotRemoved(e)) => log::warn!(
                    "{} was backed up to {} but not removed: {e}",
                    old.display(),
                    dst.display()
                ),
                Err(e) => return Err(with_location(move_failure(&dst, e), old)),
            }
            result.replaced += 1;
        } else {
            result.installed += 1;
        }
        log::info!(
            "installed {} {} into {}",
            p.item.kind.as_str(),
            folder_name(&p.target),
            p.target.display()
        );
        progress(n as u32 + 1, total);
    }
    if result.replaced > 0 {
        result.backup_dir = Some(backup_root.display().to_string());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::{FakeAc, mods};
    use crate::mods::detect::detect;
    use std::time::{Duration, UNIX_EPOCH};

    fn info(version: Option<&str>, modified_ms: f64) -> ItemInfo {
        ItemInfo {
            name: "X".into(),
            version: version.map(String::from),
            author: None,
            modified_ms,
        }
    }

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(
            compare_versions(Some("1.10"), Some("1.9")),
            Some(Ordering::Greater)
        );
        assert_eq!(
            compare_versions(Some("v2"), Some("2.0")),
            Some(Ordering::Equal)
        );
        assert_eq!(
            compare_versions(Some("1.0a"), Some("1.0.1")),
            Some(Ordering::Less)
        );
        assert_eq!(compare_versions(Some("beta"), Some("1.0")), None);
        assert_eq!(compare_versions(None, Some("1.0")), None);
    }

    #[test]
    fn default_actions() {
        assert_eq!(default_action(&info(None, 1.0), None), ModAction::Install);
        assert_eq!(
            default_action(&info(Some("1.2"), 1.0), Some(&info(Some("1.1"), 9.0))),
            ModAction::Replace
        );
        assert_eq!(
            default_action(&info(Some("1.0"), 9.0), Some(&info(Some("1.1"), 1.0))),
            ModAction::Keep
        );
        assert_eq!(
            default_action(&info(None, 9.0), Some(&info(Some("1.1"), 1.0))),
            ModAction::Replace
        );
        assert_eq!(
            default_action(&info(Some("1.1"), 1.0), Some(&info(Some("1.1"), 1.0))),
            ModAction::Keep
        );
    }

    struct Env {
        tmp: tempfile::TempDir,
        ac: FakeAc,
        staging: PathBuf,
        backups: PathBuf,
    }

    /// Game with an installed `old_car` (v1.0, files from 2001) and a staged pack:
    /// new_car, old_car v2.0, a skin for ks_mazda_mx5_cup, a loose skin, a weather, a readme.
    fn env() -> Env {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let installed = mods::car(
            &ac.root.join("content/cars"),
            "old_car",
            "Old Car",
            Some("1.0"),
        )
        .unwrap();
        for file in [
            "data.acd",
            "ui/ui_car.json",
            "skins/default/ui_skin.json",
            "skins/default/preview.jpg",
        ] {
            std::fs::File::options()
                .write(true)
                .open(installed.join(file))
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000_000))
                .unwrap();
        }
        let staging = tmp.path().join("staging");
        let top = staging.join("0").join("pack");
        mods::car(&top.join("cars"), "new_car", "New Car", None).unwrap();
        mods::car(&top.join("cars"), "old_car", "Old Car", Some("2.0")).unwrap();
        mods::skin(&top.join("cars/ks_mazda_mx5_cup/skins"), "blue").unwrap();
        mods::skin(&top.join("loose"), "green").unwrap();
        mods::weather(&top.join("weather"), "foggy", "Foggy").unwrap();
        std::fs::write(top.join("readme.txt"), b"hi").unwrap();
        let backups = tmp.path().join("backups/20261206-120000");
        Env {
            tmp,
            ac,
            staging,
            backups,
        }
    }

    fn choice(index: u32, action: ModAction) -> InstallChoice {
        InstallChoice {
            index,
            action,
            skin_car: None,
        }
    }

    #[test]
    fn preview_shows_targets_conflicts_and_defaults() {
        let e = env();
        let d = detect(&e.staging.join("0"));
        let p = build_preview(7, &e.staging, &d, &e.ac.root);
        assert_eq!(p.job, 7);
        let rows: Vec<_> = p
            .items
            .iter()
            .map(|i| (i.kind, i.id.as_str(), i.path.as_str(), i.default_action))
            .collect();
        assert_eq!(
            rows,
            vec![
                (
                    ModKind::Skin,
                    "blue",
                    "pack/cars/ks_mazda_mx5_cup/skins/blue",
                    ModAction::Install
                ),
                (
                    ModKind::Car,
                    "new_car",
                    "pack/cars/new_car",
                    ModAction::Install
                ),
                (
                    ModKind::Car,
                    "old_car",
                    "pack/cars/old_car",
                    ModAction::Replace
                ),
                (
                    ModKind::Skin,
                    "green",
                    "pack/loose/green",
                    ModAction::Install
                ),
                (
                    ModKind::Weather,
                    "foggy",
                    "pack/weather/foggy",
                    ModAction::Install
                ),
            ]
        );
        assert_eq!(p.items[0].skin_car.as_deref(), Some("ks_mazda_mx5_cup"));
        let old = p.items[2].existing.as_ref().unwrap();
        assert_eq!(old.version.as_deref(), Some("1.0"));
        assert_eq!(old.modified_ms, 1_000_000_000_000.0);
        assert_eq!(p.items[2].incoming.version.as_deref(), Some("2.0"));
        assert!(p.items[1].existing.is_none());
        assert_eq!(p.unknown, vec!["pack/readme.txt"]);
        assert!(p.executables.is_empty());
    }

    #[test]
    fn installs_replaces_with_backup_and_counts() {
        let e = env();
        let d = detect(&e.staging.join("0"));
        let choices = vec![
            choice(0, ModAction::Install),
            choice(1, ModAction::Install),
            choice(2, ModAction::Replace),
            InstallChoice {
                index: 3,
                action: ModAction::Install,
                skin_car: Some("new_car".into()),
            },
        ];
        let r = install(&d.items, &choices, &e.ac.root, &e.backups, &|_, _| {}).unwrap();
        assert_eq!(
            r,
            InstallResult {
                installed: 3,
                replaced: 1,
                kept: 0,
                skipped: 1,
                backup_dir: Some(e.backups.display().to_string()),
            }
        );
        let cars = e.ac.root.join("content/cars");
        assert!(cars.join("new_car/ui/ui_car.json").is_file());
        assert!(cars.join("new_car/skins/green/ui_skin.json").is_file());
        assert!(
            cars.join("ks_mazda_mx5_cup/skins/blue/ui_skin.json")
                .is_file()
        );
        assert!(
            std::fs::read_to_string(cars.join("old_car/ui/ui_car.json"))
                .unwrap()
                .contains("2.0")
        );
        assert!(
            std::fs::read_to_string(e.backups.join("car/old_car/ui/ui_car.json"))
                .unwrap()
                .contains("1.0")
        );
        assert!(
            !e.ac.root.join("content/weather/foggy").exists(),
            "no choice = skipped"
        );
        assert!(
            !e.staging.join("0/pack/cars/new_car").exists(),
            "moved, not copied"
        );
    }

    #[test]
    fn keep_and_skip_change_nothing() {
        let e = env();
        let d = detect(&e.staging.join("0"));
        let r = install(
            &d.items,
            &[choice(2, ModAction::Keep), choice(1, ModAction::Skip)],
            &e.ac.root,
            &e.backups,
            &|_, _| {},
        )
        .unwrap();
        assert_eq!(
            (r.installed, r.replaced, r.kept, r.skipped, r.backup_dir),
            (0, 0, 1, 4, None)
        );
        assert!(
            std::fs::read_to_string(e.ac.root.join("content/cars/old_car/ui/ui_car.json"))
                .unwrap()
                .contains("1.0")
        );
    }

    #[test]
    fn a_skin_needs_an_existing_or_incoming_car() {
        let e = env();
        let d = detect(&e.staging.join("0"));
        for car in [None, Some("no_such_car"), Some("../evil")] {
            let choices = vec![
                choice(1, ModAction::Install),
                InstallChoice {
                    index: 3,
                    action: ModAction::Install,
                    skin_car: car.map(String::from),
                },
            ];
            let err = install(&d.items, &choices, &e.ac.root, &e.backups, &|_, _| {}).unwrap_err();
            assert_eq!(
                err,
                ModFailure::new(ModErrorCode::NoCar, "Skin green"),
                "{car:?}"
            );
        }
        assert!(
            !e.ac.root.join("content/cars/new_car").exists(),
            "nothing moved"
        );
    }

    #[test]
    fn unwritable_content_folder_is_reported_before_moving() {
        let e = env();
        let weather = e.ac.root.join("content/weather");
        std::fs::remove_dir_all(&weather).unwrap();
        std::fs::write(&weather, b"a file where the folder should be").unwrap();
        let d = detect(&e.staging.join("0"));
        let err = install(
            &d.items,
            &[choice(1, ModAction::Install), choice(4, ModAction::Install)],
            &e.ac.root,
            &e.backups,
            &|_, _| {},
        )
        .unwrap_err();
        assert_eq!(err.code, ModErrorCode::NotWritable);
        assert!(err.detail.ends_with(r"content\weather"), "{}", err.detail);
        assert!(!e.ac.root.join("content/cars/new_car").exists());
    }

    #[test]
    fn failed_move_restores_the_backup() {
        let e = env();
        let d = detect(&e.staging.join("0"));
        std::fs::remove_dir_all(&d.items[2].dir).unwrap();
        let err = install(
            &d.items,
            &[choice(2, ModAction::Replace)],
            &e.ac.root,
            &e.backups,
            &|_, _| {},
        )
        .unwrap_err();
        assert_eq!(err.code, ModErrorCode::Other);
        assert!(
            std::fs::read_to_string(e.ac.root.join("content/cars/old_car/ui/ui_car.json"))
                .unwrap()
                .contains("1.0")
        );
        drop(e.tmp);
    }

    fn cross_device_staging(a: &Path, b: &Path) -> io::Result<()> {
        if a.components().any(|c| c.as_os_str() == "staging") {
            Err(io::Error::from(io::ErrorKind::CrossesDevices))
        } else {
            std::fs::rename(a, b)
        }
    }

    #[test]
    fn staging_delete_failure_after_copy_still_counts_as_installed() {
        let e = env();
        let d = detect(&e.staging.join("0"));
        let r = install_with(
            &d.items,
            &[choice(1, ModAction::Install), choice(2, ModAction::Replace)],
            &e.ac.root,
            &e.backups,
            &|_, _| {},
            &cross_device_staging,
            &|_| Err(io::Error::other("locked")),
        )
        .unwrap();
        assert_eq!((r.installed, r.replaced), (1, 1));
        let cars = e.ac.root.join("content/cars");
        assert!(cars.join("new_car/ui/ui_car.json").is_file());
        assert!(
            std::fs::read_to_string(cars.join("old_car/ui/ui_car.json"))
                .unwrap()
                .contains("2.0")
        );
        assert!(e.backups.join("car/old_car/ui/ui_car.json").is_file());
    }

    #[test]
    fn failed_copy_into_the_game_restores_the_old_folder() {
        let e = env();
        let d = detect(&e.staging.join("0"));
        std::fs::remove_dir_all(&d.items[2].dir).unwrap();
        let err = install_with(
            &d.items,
            &[choice(2, ModAction::Replace)],
            &e.ac.root,
            &e.backups,
            &|_, _| {},
            &cross_device_staging,
            &|p| std::fs::remove_dir_all(p),
        )
        .unwrap_err();
        assert_eq!(err.code, ModErrorCode::Other);
        let cars = e.ac.root.join("content/cars");
        assert!(
            std::fs::read_to_string(cars.join("old_car/ui/ui_car.json"))
                .unwrap()
                .contains("1.0")
        );
        let leftovers = std::fs::read_dir(&cars)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("pitlane-old"))
            .count();
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn failed_restore_reports_where_the_original_is() {
        let e = env();
        let d = detect(&e.staging.join("0"));
        std::fs::remove_dir_all(&d.items[2].dir).unwrap();
        let target = e.ac.root.join("content/cars/old_car");
        let err = install_with(
            &d.items,
            &[choice(2, ModAction::Replace)],
            &e.ac.root,
            &e.backups,
            &|_, _| {},
            &|a, b| {
                if b == target {
                    Err(io::Error::other("busy"))
                } else {
                    std::fs::rename(a, b)
                }
            },
            &|p| std::fs::remove_dir_all(p),
        )
        .unwrap_err();
        let old = std::fs::read_dir(e.ac.root.join("content/cars"))
            .unwrap()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().contains("pitlane-old"))
            .unwrap()
            .path();
        assert!(old.join("ui/ui_car.json").is_file());
        assert!(
            err.detail
                .contains(old.file_name().unwrap().to_str().unwrap()),
            "{}",
            err.detail
        );
    }

    #[test]
    fn failed_backup_leaves_the_old_folder_beside_the_new_one_and_says_where() {
        let e = env();
        let d = detect(&e.staging.join("0"));
        let backups = e.backups.clone();
        let err = install_with(
            &d.items,
            &[choice(2, ModAction::Replace)],
            &e.ac.root,
            &e.backups,
            &|_, _| {},
            &|a, b| {
                if b.starts_with(&backups) {
                    Err(io::Error::other("disk full"))
                } else {
                    std::fs::rename(a, b)
                }
            },
            &|p| std::fs::remove_dir_all(p),
        )
        .unwrap_err();
        let cars = e.ac.root.join("content/cars");
        assert!(
            std::fs::read_to_string(cars.join("old_car/ui/ui_car.json"))
                .unwrap()
                .contains("2.0")
        );
        let old = std::fs::read_dir(&cars)
            .unwrap()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().contains("pitlane-old"))
            .unwrap()
            .path();
        assert!(old.join("ui/ui_car.json").is_file());
        assert!(
            err.detail
                .contains(old.file_name().unwrap().to_str().unwrap()),
            "{}",
            err.detail
        );
    }

    #[test]
    fn two_items_with_one_target_are_refused() {
        let e = env();
        mods::car(
            &e.staging.join("0/pack2/cars"),
            "new_car",
            "New Car Again",
            None,
        )
        .unwrap();
        let d = detect(&e.staging.join("0"));
        let dups: Vec<u32> = d
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.id == "new_car")
            .map(|(i, _)| i as u32)
            .collect();
        assert_eq!(dups.len(), 2);
        let choices: Vec<_> = dups
            .iter()
            .map(|&i| choice(i, ModAction::Install))
            .collect();
        let err = install(&d.items, &choices, &e.ac.root, &e.backups, &|_, _| {}).unwrap_err();
        assert_eq!(err.code, ModErrorCode::DuplicateTarget);
        assert!(
            err.detail.ends_with(r"content\cars\new_car"),
            "{}",
            err.detail
        );
        assert!(!e.ac.root.join("content/cars/new_car").exists());
    }

    #[test]
    fn kunos_cars_default_to_keep_and_are_never_replaced() {
        let e = env();
        let ks = e.ac.root.join("content/cars/ks_mazda_mx5_cup");
        assert!(ks.is_dir());
        mods::car(
            &e.staging.join("1/pack/cars"),
            "ks_mazda_mx5_cup",
            "Mazda",
            Some("99.0"),
        )
        .unwrap();
        let d = detect(&e.staging.join("1"));
        let p = build_preview(1, &e.staging, &d, &e.ac.root);
        assert_eq!(p.items[0].default_action, ModAction::Keep);
        let err = install(
            &d.items,
            &[choice(0, ModAction::Replace)],
            &e.ac.root,
            &e.backups,
            &|_, _| {},
        )
        .unwrap_err();
        assert_eq!(err.code, ModErrorCode::KunosProtected);
        assert!(ks.join("ui/ui_car.json").is_file());
        assert!(!e.backups.exists());
    }

    #[test]
    fn a_skin_may_be_added_to_a_kunos_car() {
        let e = env();
        let d = detect(&e.staging.join("0"));
        let r = install(
            &d.items,
            &[choice(0, ModAction::Install)],
            &e.ac.root,
            &e.backups,
            &|_, _| {},
        )
        .unwrap();
        assert_eq!(r.installed, 1);
    }
}
