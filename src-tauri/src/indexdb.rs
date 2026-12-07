use std::path::Path;

use rusqlite::Connection;

use crate::error::AppError;

pub const INDEX_SCHEMA_VERSION: i32 = 4;

const SCHEMA: &str = "
DROP TABLE IF EXISTS cars;
DROP TABLE IF EXISTS skins;
DROP TABLE IF EXISTS tracks;
DROP TABLE IF EXISTS meta;
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE cars (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, brand TEXT, class TEXT, tags TEXT NOT NULL,
  bhp TEXT, torque TEXT, weight TEXT, topspeed TEXT, year INTEGER, author TEXT,
  origin TEXT NOT NULL, has_problem INTEGER NOT NULL, thumb TEXT, dir TEXT NOT NULL,
  signature INTEGER NOT NULL
);
CREATE TABLE skins (
  car_id TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, number TEXT, driver TEXT,
  thumb TEXT, position INTEGER NOT NULL, PRIMARY KEY (car_id, id)
);
CREATE TABLE tracks (
  id TEXT NOT NULL, layout TEXT NOT NULL, name TEXT NOT NULL, country TEXT, city TEXT,
  length TEXT, pitboxes TEXT, tags TEXT NOT NULL, author TEXT, origin TEXT NOT NULL,
  has_problem INTEGER NOT NULL, thumb TEXT, outline TEXT, dir TEXT NOT NULL, signature INTEGER NOT NULL,
  PRIMARY KEY (id, layout)
);
";

fn try_open(path: &Path) -> Result<Connection, AppError> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    let version: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version != INDEX_SCHEMA_VERSION {
        log::info!("index.db schema {version} != {INDEX_SCHEMA_VERSION}, rebuilding");
        conn.execute_batch(SCHEMA)?;
        conn.pragma_update(None, "user_version", INDEX_SCHEMA_VERSION)?;
    }
    Ok(conn)
}

/// Opens the disposable content index, recreating it when it is unusable.
pub fn open(path: &Path) -> Result<Connection, AppError> {
    match try_open(path) {
        Ok(conn) => Ok(conn),
        Err(e) => {
            log::warn!("index.db is unusable ({e}), recreating {}", path.display());
            for suffix in ["", "-wal", "-shm"] {
                let p = std::path::PathBuf::from(format!("{}{suffix}", path.display()));
                if p.exists() {
                    std::fs::remove_file(&p)?;
                }
            }
            try_open(path)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables(conn: &Connection) -> Vec<String> {
        let mut st = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .unwrap();
        st.query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn creates_schema() {
        let tmp = tempfile::tempdir().unwrap();
        let conn = open(&tmp.path().join("index.db")).unwrap();
        assert_eq!(tables(&conn), vec!["cars", "meta", "skins", "tracks"]);
        let v: i32 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, INDEX_SCHEMA_VERSION);
    }

    #[test]
    fn schema_mismatch_resets_tables() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("index.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE cars (old TEXT); INSERT INTO cars VALUES ('x'); PRAGMA user_version = 99;").unwrap();
        }
        let conn = open(&path).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM cars", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
        assert_eq!(tables(&conn), vec!["cars", "meta", "skins", "tracks"]);
    }

    #[test]
    fn garbage_file_is_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("index.db");
        std::fs::write(&path, b"this is not sqlite at all, not even close").unwrap();
        let conn = open(&path).unwrap();
        assert_eq!(tables(&conn), vec!["cars", "meta", "skins", "tracks"]);
    }
}
