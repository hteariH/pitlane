use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use rayon::prelude::*;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::content::car::{car_signature, read_car};
use crate::content::track::{read_track, track_signature};
use crate::content::{CarRecord, CarSpecs, TrackRecord, origin_of};
use crate::error::AppError;
use crate::thumbs::{THUMB_MAX_SIDE, ensure_outline_thumb, ensure_thumb};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanStats {
    pub cars: u32,
    pub tracks: u32,
    pub updated: u32,
    pub removed: u32,
}

struct ScannedCar {
    record: CarRecord,
    signature: i64,
    skin_thumbs: Vec<Option<String>>,
}

struct ScannedTrack {
    id: String,
    records: Vec<(TrackRecord, Option<String>, Option<String>)>,
    signature: i64,
}

fn list_dirs(dir: &Path) -> Result<Vec<std::path::PathBuf>, AppError> {
    let mut out: Vec<_> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    Ok(out)
}

fn signatures(conn: &Connection, sql: &str) -> Result<HashMap<String, i64>, AppError> {
    let mut st = conn.prepare(sql)?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

const ROOT_KEY: &str = "ac_root";

fn stored_root(conn: &Connection) -> Result<Option<String>, AppError> {
    Ok(conn
        .query_row("SELECT value FROM meta WHERE key = ?1", [ROOT_KEY], |r| {
            r.get(0)
        })
        .optional()?)
}

fn thumb_for(
    thumbs_dir: &Path,
    src: Option<&std::path::PathBuf>,
    ensure: fn(&Path, &Path, u32) -> Result<String, crate::error::AppError>,
) -> Option<String> {
    let src = src?;
    match ensure(thumbs_dir, src, THUMB_MAX_SIDE) {
        Ok(key) => Some(key),
        Err(e) => {
            log::warn!("thumbnail failed: {e}");
            None
        }
    }
}

fn tags_json(tags: &[String]) -> Result<String, AppError> {
    Ok(serde_json::to_string(tags)?)
}

fn write_car(tx: &Transaction, car: &ScannedCar) -> Result<(), AppError> {
    let c = &car.record;
    tx.execute("DELETE FROM skins WHERE car_id = ?1", [&c.id])?;
    tx.execute(
        "INSERT OR REPLACE INTO cars (id, name, brand, class, tags, bhp, torque, weight, topspeed, year, author,
           origin, has_problem, thumb, dir, signature)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            c.id,
            c.name,
            c.brand,
            c.class,
            tags_json(&c.tags)?,
            c.specs.bhp,
            c.specs.torque,
            c.specs.weight,
            c.specs.topspeed,
            c.year,
            c.author,
            c.origin.as_str(),
            c.has_problem,
            car.skin_thumbs.iter().flatten().next(),
            c.dir.display().to_string(),
            car.signature,
        ],
    )?;
    for (position, (skin, thumb)) in c.skins.iter().zip(&car.skin_thumbs).enumerate() {
        tx.execute(
            "INSERT INTO skins (car_id, id, name, number, driver, thumb, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![c.id, skin.id, skin.name, skin.number, skin.driver, thumb, position as i64],
        )?;
    }
    Ok(())
}

fn write_track(tx: &Transaction, track: &ScannedTrack) -> Result<(), AppError> {
    tx.execute("DELETE FROM tracks WHERE id = ?1", [&track.id])?;
    for (t, thumb, outline) in &track.records {
        tx.execute(
            "INSERT INTO tracks (id, layout, name, country, city, length, pitboxes, tags, author, origin,
               has_problem, thumb, dir, signature, outline)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                t.id,
                t.layout,
                t.name,
                t.country,
                t.city,
                t.length,
                t.pitboxes,
                tags_json(&t.tags)?,
                t.author,
                t.origin.as_str(),
                t.has_problem,
                thumb,
                t.dir.display().to_string(),
                track.signature,
                outline,
            ],
        )?;
    }
    Ok(())
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".into()
    }
}

fn scan_car_safe(
    dir: &Path,
    id: &str,
    known_signature: Option<i64>,
    thumbs_dir: &Path,
    sig_fn: &(dyn Fn(&Path) -> i64 + Sync),
    reader: &(dyn Fn(&Path) -> CarRecord + Sync),
) -> Option<ScannedCar> {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let signature = sig_fn(dir);
        if known_signature == Some(signature) {
            return None;
        }
        let record = reader(dir);
        let skin_thumbs = record
            .skins
            .iter()
            .map(|s| thumb_for(thumbs_dir, s.preview.as_ref(), ensure_thumb))
            .collect();
        Some(ScannedCar {
            record,
            signature,
            skin_thumbs,
        })
    }));
    match result {
        Ok(scanned) => scanned,
        Err(payload) => {
            log::error!(
                "panic while scanning car {} ({}): {}",
                id,
                dir.display(),
                panic_message(payload)
            );
            Some(ScannedCar {
                record: CarRecord {
                    id: id.to_string(),
                    name: id.to_string(),
                    brand: None,
                    class: None,
                    tags: Vec::new(),
                    specs: CarSpecs::default(),
                    year: None,
                    author: None,
                    origin: origin_of(id, None),
                    has_problem: true,
                    dir: dir.to_path_buf(),
                    skins: Vec::new(),
                },
                signature: 0,
                skin_thumbs: Vec::new(),
            })
        }
    }
}

fn scan_track_safe(
    dir: &Path,
    id: String,
    known_signature: Option<i64>,
    thumbs_dir: &Path,
    sig_fn: &(dyn Fn(&Path) -> i64 + Sync),
    reader: &(dyn Fn(&Path) -> Vec<TrackRecord> + Sync),
) -> Option<ScannedTrack> {
    let id_for_closure = id.clone();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let signature = sig_fn(dir);
        if known_signature == Some(signature) {
            return None;
        }
        let records = reader(dir)
            .into_iter()
            .map(|t| {
                let thumb = thumb_for(thumbs_dir, t.preview.as_ref(), ensure_thumb);
                let outline = thumb_for(thumbs_dir, t.outline.as_ref(), ensure_outline_thumb);
                (t, thumb, outline)
            })
            .collect();
        Some(ScannedTrack {
            id: id_for_closure,
            records,
            signature,
        })
    }));
    match result {
        Ok(scanned) => scanned,
        Err(payload) => {
            log::error!(
                "panic while scanning track {} ({}): {}",
                id,
                dir.display(),
                panic_message(payload)
            );
            let fallback = TrackRecord {
                id: id.clone(),
                layout: String::new(),
                name: id.clone(),
                country: None,
                city: None,
                length: None,
                pitboxes: None,
                tags: Vec::new(),
                author: None,
                origin: origin_of(&id, None),
                has_problem: true,
                dir: dir.to_path_buf(),
                preview: None,
                outline: None,
            };
            Some(ScannedTrack {
                id,
                records: vec![(fallback, None, None)],
                signature: 0,
            })
        }
    }
}

pub fn scan(
    ac_root: &Path,
    conn: &mut Connection,
    thumbs_dir: &Path,
    progress: &(dyn Fn(u32, u32) + Sync),
) -> Result<ScanStats, AppError> {
    let content = ac_root.join("content");
    let car_dirs = list_dirs(&content.join("cars"))?;
    let tracks_root = content.join("tracks");
    let track_dirs = if tracks_root.is_dir() {
        list_dirs(&tracks_root)?
    } else {
        log::warn!("{} is missing, indexing no tracks", tracks_root.display());
        Vec::new()
    };
    let total = (car_dirs.len() + track_dirs.len()) as u32;
    let done = AtomicU32::new(0);
    let tick = || progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
    progress(0, total);

    let root_text = ac_root.display().to_string();
    let root_changed = stored_root(conn)?.as_deref() != Some(root_text.as_str());
    let (known_cars, known_tracks) = if root_changed {
        // Rows from another folder point at the wrong `dir`; rebuild them all.
        (HashMap::new(), HashMap::new())
    } else {
        (
            signatures(conn, "SELECT id, signature FROM cars")?,
            signatures(conn, "SELECT id, MAX(signature) FROM tracks GROUP BY id")?,
        )
    };

    let cars: Vec<ScannedCar> = car_dirs
        .par_iter()
        .filter_map(|dir| {
            let id = crate::content::folder_name(dir);
            let result = scan_car_safe(
                dir,
                &id,
                known_cars.get(&id).copied(),
                thumbs_dir,
                &car_signature,
                &read_car,
            );
            tick();
            result
        })
        .collect();

    let tracks: Vec<ScannedTrack> = track_dirs
        .par_iter()
        .filter_map(|dir| {
            let id = crate::content::folder_name(dir);
            let known = known_tracks.get(&id).copied();
            let result = scan_track_safe(dir, id, known, thumbs_dir, &track_signature, &read_track);
            tick();
            result
        })
        .collect();

    let present_cars: std::collections::HashSet<String> = car_dirs
        .iter()
        .map(|d| crate::content::folder_name(d))
        .collect();
    let present_tracks: std::collections::HashSet<String> = track_dirs
        .iter()
        .map(|d| crate::content::folder_name(d))
        .collect();

    let tx = conn.transaction()?;
    let mut removed = 0u32;
    if root_changed {
        log::info!("game folder changed to {root_text}, clearing the index");
        tx.execute_batch("DELETE FROM cars; DELETE FROM skins; DELETE FROM tracks;")?;
        tx.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
            params![ROOT_KEY, root_text],
        )?;
    }
    for id in known_cars.keys().filter(|id| !present_cars.contains(*id)) {
        tx.execute("DELETE FROM cars WHERE id = ?1", [id])?;
        tx.execute("DELETE FROM skins WHERE car_id = ?1", [id])?;
        removed += 1;
    }
    for id in known_tracks
        .keys()
        .filter(|id| !present_tracks.contains(*id))
    {
        tx.execute("DELETE FROM tracks WHERE id = ?1", [id])?;
        removed += 1;
    }
    for car in &cars {
        write_car(&tx, car)?;
    }
    for track in &tracks {
        write_track(&tx, track)?;
    }
    tx.commit()?;

    let stats = ScanStats {
        cars: car_dirs.len() as u32,
        tracks: track_dirs.len() as u32,
        updated: (cars.len() + tracks.len()) as u32,
        removed,
    };
    log::info!("content scan finished: {stats:?}");
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::{FakeAc, FakeSkin};
    use crate::indexdb;

    struct Env {
        _tmp: tempfile::TempDir,
        ac: FakeAc,
        conn: Connection,
        thumbs: std::path::PathBuf,
    }

    fn env() -> Env {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let thumbs = tmp.path().join("thumbs");
        std::fs::create_dir_all(&thumbs).unwrap();
        let conn = indexdb::open(&tmp.path().join("index.db")).unwrap();
        Env {
            _tmp: tmp,
            ac,
            conn,
            thumbs,
        }
    }

    fn count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn tracks_get_outline_thumbnails() {
        let mut e = env();
        scan(&e.ac.root, &mut e.conn, &e.thumbs, &|_, _| {}).unwrap();
        let outline: Option<String> = e
            .conn
            .query_row("SELECT outline FROM tracks WHERE id = 'spa'", [], |r| {
                r.get(0)
            })
            .unwrap();
        let outline = outline.expect("outline thumb");
        assert!(outline.ends_with(".png"), "{outline}");
        assert!(e.thumbs.join(outline).is_file());
    }

    #[test]
    fn full_scan_indexes_everything_with_thumbnails() {
        let mut e = env();
        let calls = std::sync::Mutex::new(Vec::new());
        let stats = scan(&e.ac.root, &mut e.conn, &e.thumbs, &|d, t| {
            calls.lock().unwrap().push((d, t))
        })
        .unwrap();
        assert_eq!(
            stats,
            ScanStats {
                cars: 5,
                tracks: 2,
                updated: 7,
                removed: 0
            }
        );
        assert_eq!(count(&e.conn, "cars"), 5);
        assert_eq!(count(&e.conn, "tracks"), 3); // spa + 2 nordschleife layouts
        assert_eq!(count(&e.conn, "skins"), 5);

        let (thumb, tags, origin): (Option<String>, String, String) = e
            .conn
            .query_row(
                "SELECT thumb, tags, origin FROM cars WHERE id = 'ks_porsche_911_gt3_r'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        let thumb = thumb.expect("car thumb from first skin");
        assert!(e.thumbs.join(&thumb).is_file());
        assert_eq!(tags, r#"["GT3","rwd","semislicks"]"#);
        assert_eq!(origin, "kunos");

        let no_preview: Option<String> = e
            .conn
            .query_row(
                "SELECT thumb FROM cars WHERE id = 'wrc_citroen_ds3'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(no_preview.is_none());

        let last = *calls.lock().unwrap().last().unwrap();
        assert_eq!(last, (7, 7));
    }

    #[test]
    fn rescan_skips_unchanged_updates_changed_and_removes_deleted() {
        let mut e = env();
        scan(&e.ac.root, &mut e.conn, &e.thumbs, &|_, _| {}).unwrap();

        std::thread::sleep(std::time::Duration::from_millis(20));
        e.ac.car(
            "ks_mazda_mx5_cup",
            Some(br#"{"name":"Mazda MX-5 Cup (updated)","brand":"Mazda"}"#),
            &[FakeSkin {
                id: "00_red",
                ui_skin_json: None,
                preview: true,
            }],
        )
        .unwrap();
        std::fs::remove_dir_all(e.ac.root.join("content/cars/broken_mod")).unwrap();
        std::fs::remove_dir_all(e.ac.root.join("content/tracks/spa")).unwrap();

        let stats = scan(&e.ac.root, &mut e.conn, &e.thumbs, &|_, _| {}).unwrap();
        assert_eq!(
            stats,
            ScanStats {
                cars: 4,
                tracks: 1,
                updated: 1,
                removed: 2
            }
        );
        let name: String = e
            .conn
            .query_row(
                "SELECT name FROM cars WHERE id = 'ks_mazda_mx5_cup'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(name, "Mazda MX-5 Cup (updated)");
        assert_eq!(count(&e.conn, "cars"), 4);
        assert_eq!(count(&e.conn, "tracks"), 2);
    }

    fn dirs(conn: &Connection) -> Vec<String> {
        let mut st = conn
            .prepare("SELECT dir FROM cars UNION ALL SELECT dir FROM tracks")
            .unwrap();
        st.query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn moved_install_reindexes_from_new_root() {
        let mut e = env();
        scan(&e.ac.root, &mut e.conn, &e.thumbs, &|_, _| {}).unwrap();

        // Moving the folder keeps every mtime, so signatures alone would skip all items.
        let moved = e.ac.root.with_file_name("ac_moved");
        std::fs::rename(&e.ac.root, &moved).unwrap();
        let stats = scan(&moved, &mut e.conn, &e.thumbs, &|_, _| {}).unwrap();

        assert_eq!((stats.cars, stats.tracks, stats.updated), (5, 2, 7));
        let all = dirs(&e.conn);
        assert_eq!(all.len(), 8);
        let prefix = moved.display().to_string();
        for dir in &all {
            assert!(dir.starts_with(&prefix), "{dir} is not under {prefix}");
        }
        assert_eq!(count(&e.conn, "skins"), 5);
    }

    #[test]
    fn missing_tracks_folder_counts_as_empty() {
        let mut e = env();
        std::fs::remove_dir_all(e.ac.root.join("content/tracks")).unwrap();
        let stats = scan(&e.ac.root, &mut e.conn, &e.thumbs, &|_, _| {}).unwrap();
        assert_eq!((stats.cars, stats.tracks), (5, 0));
        assert_eq!(count(&e.conn, "tracks"), 0);
    }

    #[test]
    fn missing_content_folder_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let mut conn = indexdb::open(&tmp.path().join("index.db")).unwrap();
        assert!(scan(&tmp.path().join("nope"), &mut conn, tmp.path(), &|_, _| {}).is_err());
    }

    #[test]
    fn catches_panics_per_item_and_marks_problem() {
        let tmp = tempfile::tempdir().unwrap();
        let car = scan_car_safe(
            &tmp.path().join("broken_car"),
            "broken_car",
            None,
            tmp.path(),
            &|_| panic!("signature panic"),
            &|_| panic!("corrupted decoder state"),
        )
        .unwrap();
        assert_eq!(car.record.id, "broken_car");
        assert!(car.record.has_problem);
        assert_eq!(car.signature, 0);

        let track = scan_track_safe(
            &tmp.path().join("broken_track"),
            "broken_track".into(),
            None,
            tmp.path(),
            &|_| 99,
            &|_| panic!("bad track layout"),
        )
        .unwrap();
        assert_eq!(track.id, "broken_track");
        assert_eq!(track.records.len(), 1);
        assert!(track.records[0].0.has_problem);
    }
}
