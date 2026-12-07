//! Checks server tracks and cars against the local `index.db` snapshot.

use std::collections::{HashMap, HashSet};

use rusqlite::Connection;

use crate::error::AppError;

#[derive(Debug, Clone)]
pub struct InstalledCar {
    pub id: String,
    pub name: String,
    pub skins: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct InstalledTrack {
    pub id: String,
    pub layout: String,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct InstalledContent {
    /// Lowercase car id -> car info + skin ids.
    cars: HashMap<String, InstalledCar>,
    /// `(lowercase track id, lowercase layout)` -> track info.
    tracks: HashMap<(String, String), InstalledTrack>,
    /// Lowercase track id -> first available track info (for id-only fallback).
    track_ids: HashSet<String>,
}

impl InstalledContent {
    pub fn from_index(conn: &Connection) -> Result<Self, AppError> {
        Self::load(conn, true)
    }

    /// Loads only car and track ids/names (skipping skins) for fast list filtering.
    pub fn from_index_summary(conn: &Connection) -> Result<Self, AppError> {
        Self::load(conn, false)
    }

    fn load(conn: &Connection, include_skins: bool) -> Result<Self, AppError> {
        let mut out = Self::default();
        {
            let mut st = conn.prepare("SELECT id, name FROM cars")?;
            let rows =
                st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (id, name) = row?;
                out.cars.insert(
                    id.to_lowercase(),
                    InstalledCar {
                        id,
                        name,
                        skins: Vec::new(),
                    },
                );
            }
        }
        if include_skins {
            let mut st =
                conn.prepare("SELECT car_id, id FROM skins ORDER BY car_id, position, id")?;
            let rows =
                st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (car_id, skin_id) = row?;
                if let Some(car) = out.cars.get_mut(&car_id.to_lowercase()) {
                    car.skins.push(skin_id);
                }
            }
        }
        {
            let mut st = conn.prepare("SELECT id, layout, name FROM tracks")?;
            let rows = st.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (id, layout, name) = row?;
                out.track_ids.insert(id.to_lowercase());
                out.tracks.insert(
                    (id.to_lowercase(), layout.to_lowercase()),
                    InstalledTrack { id, layout, name },
                );
            }
        }
        Ok(out)
    }

    pub fn car(&self, car_id: &str) -> Option<&InstalledCar> {
        self.cars.get(&car_id.to_lowercase())
    }

    pub fn has_car(&self, car_id: &str) -> bool {
        self.cars.contains_key(&car_id.to_lowercase())
    }

    /// Resolves a server's raw track identifier (e.g. `spa`, `ks_nordschleife-endurance`,
    /// `ks_nordschleife/endurance`) against the local index.
    pub fn resolve_track(&self, raw: &str) -> ResolvedTrack {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return ResolvedTrack {
                track_id: String::new(),
                layout: String::new(),
                display_name: String::new(),
                installed: false,
            };
        }
        let lower = trimmed.to_lowercase();
        if let Some(tr) = self.tracks.get(&(lower.clone(), String::new())) {
            return ResolvedTrack {
                track_id: tr.id.clone(),
                layout: tr.layout.clone(),
                display_name: tr.name.clone(),
                installed: true,
            };
        }
        if let Some((a, b)) = trimmed.split_once('/') {
            let key = (a.to_lowercase(), b.to_lowercase());
            if let Some(tr) = self.tracks.get(&key) {
                return ResolvedTrack {
                    track_id: tr.id.clone(),
                    layout: tr.layout.clone(),
                    display_name: tr.name.clone(),
                    installed: true,
                };
            }
            return ResolvedTrack {
                track_id: a.to_string(),
                layout: b.to_string(),
                display_name: trimmed.to_string(),
                installed: false,
            };
        }
        // Try splitting on `-` right-to-left so track folders containing `-` still match.
        for (idx, _) in trimmed.rmatch_indices('-') {
            let (left, right) = (&trimmed[..idx], &trimmed[idx + 1..]);
            if left.is_empty() || right.is_empty() {
                continue;
            }
            let key = (left.to_lowercase(), right.to_lowercase());
            if let Some(tr) = self.tracks.get(&key) {
                return ResolvedTrack {
                    track_id: tr.id.clone(),
                    layout: tr.layout.clone(),
                    display_name: tr.name.clone(),
                    installed: true,
                };
            }
        }
        // Fallback when not installed: if left side is a known track folder, split there.
        for (idx, _) in trimmed.rmatch_indices('-') {
            let (left, right) = (&trimmed[..idx], &trimmed[idx + 1..]);
            if !left.is_empty()
                && !right.is_empty()
                && self.track_ids.contains(&left.to_lowercase())
            {
                return ResolvedTrack {
                    track_id: left.to_string(),
                    layout: right.to_string(),
                    display_name: trimmed.to_string(),
                    installed: false,
                };
            }
        }
        ResolvedTrack {
            track_id: trimmed.to_string(),
            layout: String::new(),
            display_name: trimmed.to_string(),
            installed: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTrack {
    pub track_id: String,
    pub layout: String,
    pub display_name: String,
    pub installed: bool,
}

#[derive(Debug, Clone)]
pub struct ContentCheckResult {
    pub track: ResolvedTrack,
    pub missing_cars: Vec<String>,
    pub has_all_content: bool,
    pub missing_count: u32,
}

pub fn check_server_content(
    raw_track: &str,
    cars: &[String],
    installed: &InstalledContent,
) -> ContentCheckResult {
    let track = installed.resolve_track(raw_track);
    let mut seen = HashSet::new();
    let mut missing_cars = Vec::new();
    for car in cars {
        let trimmed = car.trim();
        if trimmed.is_empty() || !seen.insert(trimmed.to_lowercase()) {
            continue;
        }
        if !installed.has_car(trimmed) {
            missing_cars.push(trimmed.to_string());
        }
    }
    let missing_count = missing_cars.len() as u32 + u32::from(!track.installed);
    let has_all_content = missing_count == 0;
    ContentCheckResult {
        track,
        missing_cars,
        has_all_content,
        missing_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::FakeAc;
    use crate::{indexdb, scanner};

    #[test]
    fn resolves_tracks_and_checks_missing_cars_against_index() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let thumbs = tmp.path().join("thumbs");
        std::fs::create_dir_all(&thumbs).unwrap();
        let mut idx = indexdb::open(&tmp.path().join("index.db")).unwrap();
        scanner::scan(&ac.root, &mut idx, &thumbs, &|_, _| {}).unwrap();

        let installed = InstalledContent::from_index(&idx).unwrap();
        let ok = check_server_content(
            "ks_nordschleife-endurance",
            &["ks_mazda_mx5_cup".into()],
            &installed,
        );
        assert!(ok.track.installed);
        assert_eq!(ok.track.track_id, "ks_nordschleife");
        assert_eq!(ok.track.layout, "endurance");
        assert!(ok.has_all_content);
        assert_eq!(ok.missing_count, 0);

        let slash = installed.resolve_track("ks_nordschleife/endurance");
        assert!(slash.installed);
        assert_eq!(slash.track_id, "ks_nordschleife");
        assert_eq!(slash.layout, "endurance");

        let missing = check_server_content(
            "unknown_track",
            &[
                "ks_mazda_mx5_cup".into(),
                "missing_gt3".into(),
                "MISSING_GT3".into(),
            ],
            &installed,
        );
        assert!(!missing.track.installed);
        assert!(!missing.has_all_content);
        assert_eq!(missing.missing_cars, vec!["missing_gt3"]);
        assert_eq!(missing.missing_count, 2);
    }
}
