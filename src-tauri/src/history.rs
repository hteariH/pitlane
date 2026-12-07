use rusqlite::{Connection, params};
use serde::Serialize;

use crate::drive::DriveSetup;
use crate::error::AppError;
use crate::race_out::SessionSummary;

pub struct NewSession<'a> {
    pub started_at: u32,
    pub car_name: &'a str,
    pub track_name: &'a str,
    pub setup: &'a DriveSetup,
    pub summary: Option<&'a SessionSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RecentSetup {
    pub setup: DriveSetup,
    pub car_name: String,
    pub track_name: String,
    pub last_used: u32,
    pub best_lap_ms: Option<u32>,
}

pub fn record(conn: &Connection, s: &NewSession) -> Result<u32, AppError> {
    let missing = || AppError::Game("cannot record a session without car, skin and track".into());
    let car_id = s.setup.car_id.as_deref().ok_or_else(missing)?;
    let skin_id = s.setup.skin_id.as_deref().ok_or_else(missing)?;
    let track_id = s.setup.track_id.as_deref().ok_or_else(missing)?;
    let summary = s.summary.map(serde_json::to_string).transpose()?;
    conn.execute(
        "INSERT INTO sessions (started_at, car_id, car_name, skin_id, track_id, layout, track_name, mode, setup,
           best_lap_ms, summary)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            s.started_at,
            car_id,
            s.car_name,
            skin_id,
            track_id,
            s.setup.layout,
            s.track_name,
            s.setup.mode.as_str(),
            serde_json::to_string(s.setup)?,
            s.summary.and_then(|x| x.best_lap_ms),
            summary,
        ],
    )?;
    Ok(conn.last_insert_rowid() as u32)
}

pub fn recent_setups(conn: &Connection, limit: u32) -> Result<Vec<RecentSetup>, AppError> {
    let mut st = conn.prepare(
        "SELECT setup, car_name, track_name, MAX(started_at) AS last_used,
                (SELECT MIN(s2.best_lap_ms) FROM sessions s2 WHERE s2.setup = s.setup) AS best
         FROM sessions s
         GROUP BY setup
         ORDER BY last_used DESC, MAX(id) DESC
         LIMIT ?1",
    )?;
    let rows = st.query_map([limit], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, u32>(3)?,
            r.get::<_, Option<u32>>(4)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (json, car_name, track_name, last_used, best_lap_ms) = row?;
        match serde_json::from_str::<DriveSetup>(&json) {
            Ok(setup) => out.push(RecentSetup {
                setup,
                car_name,
                track_name,
                last_used,
                best_lap_ms,
            }),
            Err(e) => log::warn!("skipping unreadable stored setup: {e}"),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::DriveMode;
    use crate::userdb::open_in_memory;

    fn setup(car: &str, mode: DriveMode) -> DriveSetup {
        DriveSetup {
            car_id: Some(car.into()),
            skin_id: Some("s".into()),
            track_id: Some("spa".into()),
            mode,
            ..DriveSetup::default()
        }
    }

    fn summary(best: Option<u32>) -> SessionSummary {
        SessionSummary {
            best_lap_ms: best,
            laps: vec![],
            position: None,
            cars: 1,
        }
    }

    #[test]
    fn records_and_lists_recent_setups() {
        let conn = open_in_memory().unwrap();
        let a = setup("car_a", DriveMode::Practice);
        let b = setup("car_b", DriveMode::Race);
        let s1 = summary(Some(120_000));
        let s2 = summary(Some(118_000));
        let id = record(
            &conn,
            &NewSession {
                started_at: 100,
                car_name: "Car A",
                track_name: "Spa",
                setup: &a,
                summary: Some(&s1),
            },
        )
        .unwrap();
        assert!(id > 0);
        record(
            &conn,
            &NewSession {
                started_at: 200,
                car_name: "Car B",
                track_name: "Spa",
                setup: &b,
                summary: None,
            },
        )
        .unwrap();
        record(
            &conn,
            &NewSession {
                started_at: 300,
                car_name: "Car A",
                track_name: "Spa",
                setup: &a,
                summary: Some(&s2),
            },
        )
        .unwrap();

        let recent = recent_setups(&conn, 5).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].setup, a);
        assert_eq!(recent[0].car_name, "Car A");
        assert_eq!(recent[0].last_used, 300);
        assert_eq!(recent[0].best_lap_ms, Some(118_000));
        assert_eq!(recent[1].setup, b);
        assert_eq!(recent[1].best_lap_ms, None);
        assert_eq!(recent_setups(&conn, 1).unwrap().len(), 1);
    }

    #[test]
    fn record_requires_car_and_track() {
        let conn = open_in_memory().unwrap();
        let empty = DriveSetup::default();
        let err = record(
            &conn,
            &NewSession {
                started_at: 1,
                car_name: "",
                track_name: "",
                setup: &empty,
                summary: None,
            },
        );
        assert!(matches!(err, Err(AppError::Game(_))));
    }
}
