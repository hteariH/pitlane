//! Disable / enable (move to and from `<AC root>\_pitlane_disabled`) and delete to the Recycle Bin.

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::is_plain_name;
use crate::content::car::read_car;
use crate::content::track::read_track;
use crate::content::{Origin, folder_name};
use crate::error::AppError;
use crate::favourites::ContentKind;

/// Disabled content lives here, next to `content`. Content Manager uses other names, so
/// the two never clash.
pub const DISABLED_DIR: &str = "_pitlane_disabled";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DisabledItem {
    pub kind: ContentKind,
    pub id: String,
    pub name: String,
}

fn kind_folder(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Car => "cars",
        ContentKind::Track => "tracks",
    }
}

pub fn content_dir(ac_root: &Path, kind: ContentKind, id: &str) -> PathBuf {
    ac_root.join("content").join(kind_folder(kind)).join(id)
}

pub fn disabled_dir(ac_root: &Path, kind: ContentKind, id: &str) -> PathBuf {
    ac_root.join(DISABLED_DIR).join(kind_folder(kind)).join(id)
}

fn mod_error(msg: impl Into<String>) -> AppError {
    AppError::Mod(msg.into())
}

fn display_name(kind: ContentKind, dir: &Path) -> String {
    match kind {
        ContentKind::Car => read_car(dir).name,
        ContentKind::Track => read_track(dir)
            .into_iter()
            .next()
            .map_or_else(|| folder_name(dir), |t| t.name),
    }
}

fn origin(kind: ContentKind, dir: &Path) -> Origin {
    match kind {
        ContentKind::Car => read_car(dir).origin,
        ContentKind::Track => {
            if read_track(dir).iter().any(|t| t.origin == Origin::Kunos) {
                Origin::Kunos
            } else {
                Origin::Mod
            }
        }
    }
}

/// Checks the id and that the folder exists and is not original Kunos content.
fn existing_mod_dir(dir: PathBuf, kind: ContentKind, id: &str) -> Result<PathBuf, AppError> {
    if !is_plain_name(id) {
        return Err(mod_error(format!("invalid content id: {id}")));
    }
    if !dir.is_dir() {
        return Err(mod_error(format!("{id} was not found")));
    }
    if origin(kind, &dir) == Origin::Kunos {
        return Err(mod_error(format!(
            "{id} is original Kunos content and cannot be changed"
        )));
    }
    Ok(dir)
}

fn rename(from: &Path, to: &Path, what: &str) -> Result<(), AppError> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_error(what, e))?;
    }
    std::fs::rename(from, to).map_err(|e| io_error(what, e))
}

fn io_error(what: &str, e: io::Error) -> AppError {
    if e.kind() == io::ErrorKind::PermissionDenied {
        mod_error(format!("cannot {what}: the game folder is not writable"))
    } else {
        mod_error(format!("cannot {what}: {e}"))
    }
}

/// Moves `content/<kind>/<id>` to `_pitlane_disabled/<kind>/<id>` (same volume: a rename).
pub fn disable(ac_root: &Path, kind: ContentKind, id: &str) -> Result<(), AppError> {
    let from = existing_mod_dir(content_dir(ac_root, kind, id), kind, id)?;
    let to = disabled_dir(ac_root, kind, id);
    if to.exists() {
        return Err(mod_error(format!("a disabled copy of {id} already exists")));
    }
    rename(&from, &to, &format!("disable {id}"))
}

/// Moves a disabled item back; refuses if the id was installed again meanwhile.
pub fn enable(ac_root: &Path, kind: ContentKind, id: &str) -> Result<(), AppError> {
    let from = existing_mod_dir(disabled_dir(ac_root, kind, id), kind, id)?;
    let to = content_dir(ac_root, kind, id);
    if to.exists() {
        return Err(mod_error(format!(
            "{id} is installed again; uninstall one of the copies first"
        )));
    }
    rename(&from, &to, &format!("enable {id}"))
}

/// Moves the folder to the Recycle Bin (never a permanent delete).
pub fn delete(
    ac_root: &Path,
    kind: ContentKind,
    id: &str,
    disabled: bool,
    recycle: &dyn Fn(&Path) -> Result<(), AppError>,
) -> Result<(), AppError> {
    let dir = if disabled {
        disabled_dir(ac_root, kind, id)
    } else {
        content_dir(ac_root, kind, id)
    };
    let dir = existing_mod_dir(dir, kind, id)?;
    recycle(&dir)
}

pub fn recycle(path: &Path) -> Result<(), AppError> {
    trash::delete(path).map_err(|e| {
        mod_error(format!(
            "cannot move {} to the Recycle Bin: {e}",
            path.display()
        ))
    })
}

/// Cars and tracks currently in `_pitlane_disabled`, sorted by name.
pub fn list_disabled(ac_root: &Path) -> Vec<DisabledItem> {
    let mut items = Vec::new();
    for kind in [ContentKind::Car, ContentKind::Track] {
        let Ok(entries) = std::fs::read_dir(ac_root.join(DISABLED_DIR).join(kind_folder(kind)))
        else {
            continue;
        };
        for dir in entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            items.push(DisabledItem {
                kind,
                id: folder_name(&dir),
                name: display_name(kind, &dir),
            });
        }
    }
    items.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::{FakeAc, mods};
    use std::cell::RefCell;

    fn game() -> (tempfile::TempDir, FakeAc) {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        mods::track(&ac.root.join("content/tracks"), "mod_track", "Mod Track").unwrap();
        (tmp, ac)
    }

    #[test]
    fn disable_enable_round_trip_and_listing() {
        let (_t, ac) = game();
        disable(&ac.root, ContentKind::Car, "rss_formula_hybrid_2023").unwrap();
        disable(&ac.root, ContentKind::Track, "mod_track").unwrap();
        assert!(!content_dir(&ac.root, ContentKind::Car, "rss_formula_hybrid_2023").exists());
        assert!(
            ac.root
                .join("_pitlane_disabled/cars/rss_formula_hybrid_2023/ui/ui_car.json")
                .is_file()
        );
        assert_eq!(
            list_disabled(&ac.root),
            vec![
                DisabledItem {
                    kind: ContentKind::Car,
                    id: "rss_formula_hybrid_2023".into(),
                    name: "Formula Hybrid 2023".into()
                },
                DisabledItem {
                    kind: ContentKind::Track,
                    id: "mod_track".into(),
                    name: "Mod Track".into()
                },
            ]
        );
        enable(&ac.root, ContentKind::Car, "rss_formula_hybrid_2023").unwrap();
        assert!(content_dir(&ac.root, ContentKind::Car, "rss_formula_hybrid_2023").is_dir());
        assert_eq!(list_disabled(&ac.root).len(), 1);
    }

    #[test]
    fn kunos_content_and_bad_ids_are_refused() {
        let (_t, ac) = game();
        for (kind, id) in [
            (ContentKind::Car, "ks_mazda_mx5_cup"),
            (ContentKind::Track, "spa"),
        ] {
            let err = disable(&ac.root, kind, id).unwrap_err();
            assert!(err.to_string().contains("original Kunos content"), "{err}");
        }
        for id in ["..", "a/b", "missing"] {
            assert!(
                matches!(
                    disable(&ac.root, ContentKind::Car, id),
                    Err(AppError::Mod(_))
                ),
                "{id}"
            );
        }
        assert!(content_dir(&ac.root, ContentKind::Car, "ks_mazda_mx5_cup").is_dir());

        // Multi-layout track where the first layout is unreadable still counts as Kunos if another layout is Kunos.
        let multi = ac.root.join("content/tracks/monza_multi/ui");
        std::fs::create_dir_all(multi.join("a_broken")).unwrap();
        std::fs::write(multi.join("a_broken/ui_track.json"), b"{bad json").unwrap();
        std::fs::create_dir_all(multi.join("b_gp")).unwrap();
        std::fs::write(
            multi.join("b_gp/ui_track.json"),
            r#"{"name":"Monza GP","author":"Kunos"}"#,
        )
        .unwrap();
        let err = disable(&ac.root, ContentKind::Track, "monza_multi").unwrap_err();
        assert!(err.to_string().contains("original Kunos content"), "{err}");
    }

    #[test]
    fn enable_refuses_when_the_id_came_back() {
        let (_t, ac) = game();
        disable(&ac.root, ContentKind::Track, "mod_track").unwrap();
        mods::track(&ac.root.join("content/tracks"), "mod_track", "Mod Track v2").unwrap();
        let err = enable(&ac.root, ContentKind::Track, "mod_track").unwrap_err();
        assert!(err.to_string().contains("installed again"), "{err}");
        assert!(disabled_dir(&ac.root, ContentKind::Track, "mod_track").is_dir());
        let again = disable(&ac.root, ContentKind::Track, "mod_track").unwrap_err();
        assert!(again.to_string().contains("already exists"), "{again}");
    }

    #[test]
    fn delete_recycles_enabled_and_disabled_items() {
        let (_t, ac) = game();
        let recycled = RefCell::new(Vec::new());
        let fake_recycle = |p: &Path| {
            recycled.borrow_mut().push(p.to_path_buf());
            std::fs::remove_dir_all(p).map_err(AppError::from)
        };
        delete(
            &ac.root,
            ContentKind::Car,
            "broken_mod",
            false,
            &fake_recycle,
        )
        .unwrap();
        disable(&ac.root, ContentKind::Track, "mod_track").unwrap();
        delete(
            &ac.root,
            ContentKind::Track,
            "mod_track",
            true,
            &fake_recycle,
        )
        .unwrap();
        assert_eq!(
            *recycled.borrow(),
            vec![
                content_dir(&ac.root, ContentKind::Car, "broken_mod"),
                disabled_dir(&ac.root, ContentKind::Track, "mod_track"),
            ]
        );
        assert!(
            delete(
                &ac.root,
                ContentKind::Car,
                "ks_mazda_mx5_cup",
                false,
                &fake_recycle
            )
            .is_err()
        );
    }
}
