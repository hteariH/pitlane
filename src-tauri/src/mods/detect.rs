//! Finds cars, tracks, skins and weather folders in an unpacked source.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::ModKind;
use crate::content::{folder_name, lenient_json, str_field};
use crate::ini::IniDoc;

/// Files flagged in the preview: mods should never need to run anything.
pub const EXECUTABLE_EXTENSIONS: &[&str] = &["exe", "dll", "bat", "cmd", "ps1", "vbs", "scr"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    pub name: String,
    pub version: Option<String>,
    pub author: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedItem {
    pub kind: ModKind,
    /// Folder name = content id in the game.
    pub id: String,
    pub dir: PathBuf,
    pub info: Described,
    /// Skins only: the car taken from a `<car>/skins/<skin>` path.
    pub skin_car: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Detection {
    pub items: Vec<DetectedItem>,
    /// Top-most files and folders that belong to no item (skipped on install).
    pub unknown: Vec<PathBuf>,
    pub executables: Vec<PathBuf>,
}

fn children(dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let Ok(ty) = entry.file_type() else { continue };
            if ty.is_symlink() {
                continue;
            }
            if ty.is_dir() {
                dirs.push(entry.path());
            } else {
                files.push(entry.path());
            }
        }
    }
    dirs.sort();
    files.sort();
    (dirs, files)
}

fn lower_name(path: &Path) -> String {
    folder_name(path).to_lowercase()
}

fn is_track(dir: &Path) -> bool {
    let ui = dir.join("ui");
    if ui.join("ui_track.json").is_file()
        || children(&ui)
            .0
            .iter()
            .any(|layout| layout.join("ui_track.json").is_file())
    {
        return true;
    }
    let names: Vec<String> = children(dir).1.iter().map(|f| lower_name(f)).collect();
    names
        .iter()
        .any(|n| n.starts_with("models") && n.ends_with(".ini"))
        && names.iter().any(|n| n.ends_with(".kn5"))
}

fn is_car(dir: &Path) -> bool {
    dir.join("ui").join("ui_car.json").is_file()
        || dir.join("data.acd").is_file()
        || dir.join("data").join("car.ini").is_file()
}

fn is_skin(dir: &Path) -> bool {
    dir.join("ui_skin.json").is_file()
        || (dir.join("preview.jpg").is_file() && dir.join("livery.png").is_file())
}

fn weather_ini(dir: &Path) -> Option<IniDoc> {
    let bytes = std::fs::read(dir.join("weather.ini")).ok()?;
    let ini = IniDoc::parse(&String::from_utf8_lossy(&bytes));
    ini.section_names()
        .iter()
        .any(|s| s.eq_ignore_ascii_case("LAUNCHER"))
        .then_some(ini)
}

/// Tracks are checked first: they also have a `data` folder.
pub fn classify(dir: &Path) -> Option<ModKind> {
    if is_track(dir) {
        Some(ModKind::Track)
    } else if is_car(dir) {
        Some(ModKind::Car)
    } else if is_skin(dir) {
        Some(ModKind::Skin)
    } else if weather_ini(dir).is_some() {
        Some(ModKind::Weather)
    } else {
        None
    }
}

fn from_json(path: &Path, name_key: &str, fallback: &str) -> Described {
    let v = std::fs::read(path)
        .ok()
        .and_then(|b| lenient_json::parse(&b))
        .unwrap_or(Value::Null);
    Described {
        name: str_field(&v, name_key).unwrap_or_else(|| fallback.to_string()),
        version: str_field(&v, "version"),
        author: str_field(&v, "author"),
    }
}

/// Name, version and author of an item folder (incoming or already installed).
pub fn describe(kind: ModKind, dir: &Path) -> Described {
    let id = folder_name(dir);
    match kind {
        ModKind::Car => from_json(&dir.join("ui").join("ui_car.json"), "name", &id),
        ModKind::Skin => from_json(&dir.join("ui_skin.json"), "skinname", &id),
        ModKind::Track => {
            let ui = dir.join("ui");
            let json = std::iter::once(ui.join("ui_track.json"))
                .chain(children(&ui).0.into_iter().map(|l| l.join("ui_track.json")))
                .find(|p| p.is_file());
            match json {
                Some(path) => from_json(&path, "name", &id),
                None => Described {
                    name: id,
                    version: None,
                    author: None,
                },
            }
        }
        ModKind::Weather => Described {
            name: weather_ini(dir)
                .and_then(|ini| ini.get("LAUNCHER", "NAME").map(|n| n.trim().to_string()))
                .filter(|n| !n.is_empty())
                .unwrap_or(id),
            version: None,
            author: None,
        },
    }
}

/// `<car>/skins/<skin>` → `<car>`, unless `<car>` is the source's own top folder.
fn skin_car(root: &Path, dir: &Path) -> Option<String> {
    let skins = dir.parent()?;
    if lower_name(skins) != "skins" {
        return None;
    }
    let car = skins.parent()?;
    if car == root || car.parent() == Some(root) {
        return None;
    }
    Some(folder_name(car))
}

/// Returns whether `dir` holds an item, plus its leftovers when it does not.
fn visit(root: &Path, dir: &Path, found: &mut Detection) -> (bool, Vec<PathBuf>) {
    let (dirs, files) = children(dir);
    let mut any = false;
    let mut leftovers = files;
    for child in dirs {
        if let Some(kind) = classify(&child) {
            found.items.push(DetectedItem {
                kind,
                id: folder_name(&child),
                info: describe(kind, &child),
                skin_car: if kind == ModKind::Skin {
                    skin_car(root, &child)
                } else {
                    None
                },
                dir: child,
            });
            any = true;
        } else if visit(root, &child, found).0 {
            any = true;
        } else {
            leftovers.push(child);
        }
    }
    if any {
        found.unknown.append(&mut leftovers);
    }
    (any, leftovers)
}

fn collect_executables(dir: &Path, out: &mut Vec<PathBuf>) {
    let (dirs, files) = children(dir);
    for file in files {
        let ext = file
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if EXECUTABLE_EXTENSIONS.contains(&ext.as_str()) {
            out.push(file);
        }
    }
    for child in dirs {
        collect_executables(&child, out);
    }
}

/// Scans an unpacked source at any depth. `root` itself is never an item: the
/// installer unpacks every source into `root/<archive or folder name>/`.
pub fn detect(root: &Path) -> Detection {
    let mut found = Detection::default();
    let (any, leftovers) = visit(root, root, &mut found);
    if !any {
        found.unknown = leftovers;
    }
    found.unknown.sort();
    collect_executables(root, &mut found.executables);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::mods;

    fn kinds_and_ids(d: &Detection) -> Vec<(ModKind, &str)> {
        d.items.iter().map(|i| (i.kind, i.id.as_str())).collect()
    }

    #[test]
    fn finds_every_kind_at_any_depth() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().join("pack");
        mods::car(&top.join("content/cars"), "my_car", "My Car", Some("1.2")).unwrap();
        mods::track(&top.join("content/tracks"), "my_track", "My Track").unwrap();
        mods::weather(&top.join("extras"), "foggy", "Foggy Morning").unwrap();
        mods::skin(&top.join("content/cars/ks_bmw_m3/skins"), "red").unwrap();
        let d = detect(tmp.path());
        assert_eq!(
            kinds_and_ids(&d),
            vec![
                (ModKind::Skin, "red"),
                (ModKind::Car, "my_car"),
                (ModKind::Track, "my_track"),
                (ModKind::Weather, "foggy"),
            ]
        );
        let car = &d.items[1];
        assert_eq!(car.info.name, "My Car");
        assert_eq!(car.info.version.as_deref(), Some("1.2"));
        assert_eq!(car.info.author.as_deref(), Some("Mod Author"));
        assert_eq!(d.items[0].skin_car.as_deref(), Some("ks_bmw_m3"));
        assert_eq!(d.items[0].info.name, "Skin red");
        assert_eq!(d.items[2].info.name, "My Track");
        assert_eq!(d.items[3].info.name, "Foggy Morning");
        assert!(d.unknown.is_empty(), "{:?}", d.unknown);
    }

    #[test]
    fn does_not_look_inside_items() {
        let tmp = tempfile::tempdir().unwrap();
        mods::car(&tmp.path().join("my_car_v2"), "my_car", "My Car", None).unwrap();
        let d = detect(tmp.path());
        assert_eq!(kinds_and_ids(&d), vec![(ModKind::Car, "my_car")]);
    }

    #[test]
    fn a_source_that_is_itself_a_car_uses_its_top_folder_as_id() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().join("cool_car");
        std::fs::create_dir_all(top.join("data")).unwrap();
        std::fs::write(top.join("data/car.ini"), "[INFO]").unwrap();
        let d = detect(tmp.path());
        assert_eq!(kinds_and_ids(&d), vec![(ModKind::Car, "cool_car")]);
        assert_eq!(d.items[0].info.name, "cool_car");
    }

    #[test]
    fn track_rules_win_over_car_rules() {
        let tmp = tempfile::tempdir().unwrap();
        let track = tmp.path().join("top/old_track");
        std::fs::create_dir_all(track.join("data")).unwrap();
        std::fs::write(track.join("data/car.ini"), "").unwrap();
        std::fs::write(track.join("models_layout.ini"), "").unwrap();
        std::fs::write(track.join("OLD_TRACK.KN5"), "").unwrap();
        let layout = tmp.path().join("top/layouts_track/ui/gp");
        std::fs::create_dir_all(&layout).unwrap();
        std::fs::write(layout.join("ui_track.json"), r#"{"name":"GP"}"#).unwrap();
        let d = detect(tmp.path());
        assert_eq!(
            kinds_and_ids(&d),
            vec![
                (ModKind::Track, "layouts_track"),
                (ModKind::Track, "old_track")
            ]
        );
        assert_eq!(d.items[0].info.name, "GP");
    }

    #[test]
    fn skin_rules_and_target_car() {
        let tmp = tempfile::tempdir().unwrap();
        // livery + preview without ui_skin.json, directly under the source's own `skins` folder
        let loose = tmp.path().join("skinpack/skins/blue");
        std::fs::create_dir_all(&loose).unwrap();
        std::fs::write(loose.join("preview.jpg"), b"jpg").unwrap();
        std::fs::write(loose.join("livery.png"), b"png").unwrap();
        mods::skin(&tmp.path().join("skinpack/my_car/skins"), "green").unwrap();
        let d = detect(tmp.path());
        assert_eq!(
            kinds_and_ids(&d),
            vec![(ModKind::Skin, "green"), (ModKind::Skin, "blue")]
        );
        assert_eq!(d.items[0].skin_car.as_deref(), Some("my_car"));
        assert_eq!(d.items[1].skin_car, None);
    }

    #[test]
    fn weather_needs_a_launcher_section() {
        let tmp = tempfile::tempdir().unwrap();
        let fake = tmp.path().join("top/not_weather");
        std::fs::create_dir_all(&fake).unwrap();
        std::fs::write(fake.join("weather.ini"), "[CLOUDS]\nX=1\n").unwrap();
        let d = detect(tmp.path());
        assert!(d.items.is_empty());
        assert_eq!(d.unknown, vec![tmp.path().join("top")]);
    }

    #[test]
    fn reports_leftovers_next_to_items_and_executables_anywhere() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().join("pack");
        let car = mods::car(&top, "my_car", "My Car", None).unwrap();
        std::fs::write(top.join("readme.txt"), b"hi").unwrap();
        std::fs::create_dir_all(top.join("docs/img")).unwrap();
        std::fs::write(top.join("docs/img/a.png"), b"png").unwrap();
        std::fs::write(top.join("Install.BAT"), b"@echo off").unwrap();
        std::fs::write(car.join("helper.dll"), b"mz").unwrap();
        let d = detect(tmp.path());
        assert_eq!(kinds_and_ids(&d), vec![(ModKind::Car, "my_car")]);
        assert_eq!(
            d.unknown,
            vec![
                top.join("Install.BAT"),
                top.join("docs"),
                top.join("readme.txt")
            ]
        );
        assert_eq!(
            d.executables,
            vec![top.join("Install.BAT"), car.join("helper.dll")]
        );
    }
}
