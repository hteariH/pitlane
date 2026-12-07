use std::path::Path;

use super::*;

pub fn read_car(dir: &Path) -> CarRecord {
    let id = folder_name(dir);
    let json = std::fs::read(dir.join("ui").join("ui_car.json"))
        .ok()
        .and_then(|b| lenient_json::parse(&b));
    let has_problem = json.is_none();
    let v = json.unwrap_or(Value::Null);
    let specs = v.get("specs").cloned().unwrap_or(Value::Null);
    let author = str_field(&v, "author");
    CarRecord {
        name: str_field(&v, "name").unwrap_or_else(|| id.clone()),
        brand: str_field(&v, "brand"),
        class: str_field(&v, "class"),
        tags: tags_field(&v),
        specs: CarSpecs {
            bhp: str_field(&specs, "bhp"),
            torque: str_field(&specs, "torque"),
            weight: str_field(&specs, "weight"),
            topspeed: str_field(&specs, "topspeed"),
        },
        year: int_field(&v, "year"),
        origin: origin_of(&id, author.as_deref()),
        author,
        has_problem,
        dir: dir.to_path_buf(),
        skins: read_skins(dir),
        id,
    }
}

fn skin_dirs(car_dir: &Path) -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<_> = std::fs::read_dir(car_dir.join("skins"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs
}

fn read_skins(car_dir: &Path) -> Vec<SkinRecord> {
    skin_dirs(car_dir)
        .into_iter()
        .map(|dir| {
            let id = folder_name(&dir);
            let v = std::fs::read(dir.join("ui_skin.json"))
                .ok()
                .and_then(|b| lenient_json::parse(&b))
                .unwrap_or(Value::Null);
            SkinRecord {
                name: str_field(&v, "skinname").unwrap_or_else(|| id.clone()),
                number: str_field(&v, "number"),
                driver: str_field(&v, "drivername"),
                preview: existing(dir.join("preview.jpg")),
                id,
            }
        })
        .collect()
}

pub fn car_signature(dir: &Path) -> i64 {
    let mut sig = mtime_ms(&dir.join("ui").join("ui_car.json")).max(mtime_ms(&dir.join("skins")));
    for skin in skin_dirs(dir) {
        sig = sig
            .max(mtime_ms(&skin))
            .max(mtime_ms(&skin.join("ui_skin.json")))
            .max(mtime_ms(&skin.join("preview.jpg")));
    }
    sig
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::FakeAc;

    fn sample() -> (tempfile::TempDir, FakeAc) {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(tmp.path()).unwrap();
        (tmp, ac)
    }

    #[test]
    fn reads_kunos_car_with_skins() {
        let (_t, ac) = sample();
        let car = read_car(&ac.root.join("content/cars/ks_porsche_911_gt3_r"));
        assert_eq!(car.id, "ks_porsche_911_gt3_r");
        assert_eq!(car.name, "Porsche 911 GT3 R 2016");
        assert_eq!(car.brand.as_deref(), Some("Porsche"));
        assert_eq!(car.class.as_deref(), Some("race"));
        assert_eq!(car.tags, vec!["GT3", "rwd", "semislicks"]);
        assert_eq!(car.specs.bhp.as_deref(), Some("500bhp"));
        assert_eq!(car.specs.topspeed.as_deref(), Some("290km/h"));
        assert_eq!(car.year, Some(2016));
        assert_eq!(car.origin, Origin::Kunos);
        assert!(!car.has_problem);
        // skins sorted by folder id; name from ui_skin.json or folder id
        let ids: Vec<_> = car.skins.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["01_white", "07_yellow"]);
        assert_eq!(car.skins[0].name, "01_white");
        assert_eq!(car.skins[1].name, "Yellow #7");
        assert_eq!(car.skins[1].number.as_deref(), Some("7"));
        assert_eq!(car.skins[1].driver.as_deref(), Some("A. Driver"));
        assert!(
            car.skins[1]
                .preview
                .as_ref()
                .unwrap()
                .ends_with("preview.jpg")
        );
    }

    #[test]
    fn tolerant_mod_files() {
        let (_t, ac) = sample();
        let rss = read_car(&ac.root.join("content/cars/rss_formula_hybrid_2023"));
        assert_eq!(rss.name, "Formula Hybrid 2023");
        assert_eq!(rss.origin, Origin::Mod);
        assert_eq!(rss.tags, vec!["open wheeler", "hybrid"]);
        assert!(!rss.has_problem);

        let ds3 = read_car(&ac.root.join("content/cars/wrc_citroen_ds3"));
        assert_eq!(ds3.name, "Citro\u{eb}n DS3 R5");
        assert!(ds3.skins[0].preview.is_none());
    }

    #[test]
    fn broken_or_missing_ui_json_is_flagged() {
        let (_t, ac) = sample();
        let broken = read_car(&ac.root.join("content/cars/broken_mod"));
        assert_eq!(broken.name, "broken_mod");
        assert!(broken.has_problem);
        assert!(broken.skins.is_empty());

        let dir = ac.car("no_ui", None, &[]).unwrap();
        assert!(read_car(&dir).has_problem);
    }

    #[test]
    fn signature_changes_when_a_skin_preview_changes() {
        let (_t, ac) = sample();
        let dir = ac.root.join("content/cars/ks_mazda_mx5_cup");
        let before = car_signature(&dir);
        assert!(before > 0);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dir.join("skins/00_red/preview.jpg"), b"changed").unwrap();
        assert!(car_signature(&dir) > before);
    }
}
