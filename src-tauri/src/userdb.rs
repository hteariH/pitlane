use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use crate::error::AppError;

pub const SCHEMA_VERSION: i32 = 5;

/// Append-only. Index i upgrades the schema from version i to i + 1.
const MIGRATIONS: &[&str] = &[
    "CREATE TABLE kv (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL);",
    "CREATE TABLE favourites (kind TEXT NOT NULL, id TEXT NOT NULL, PRIMARY KEY (kind, id));",
    "CREATE TABLE sessions (
       id INTEGER PRIMARY KEY AUTOINCREMENT,
       started_at INTEGER NOT NULL,
       car_id TEXT NOT NULL, car_name TEXT NOT NULL, skin_id TEXT NOT NULL,
       track_id TEXT NOT NULL, layout TEXT NOT NULL, track_name TEXT NOT NULL,
       mode TEXT NOT NULL, setup TEXT NOT NULL,
       best_lap_ms INTEGER, summary TEXT
     );",
    "CREATE TABLE user_tags (
       kind TEXT NOT NULL, content_id TEXT NOT NULL, tag TEXT NOT NULL,
       PRIMARY KEY (kind, content_id, tag)
     );",
    "CREATE TABLE online_servers (
       id TEXT PRIMARY KEY NOT NULL,
       ip TEXT NOT NULL,
       http_port INTEGER NOT NULL,
       favourite INTEGER NOT NULL DEFAULT 0,
       manual INTEGER NOT NULL DEFAULT 0,
       last_name TEXT NOT NULL DEFAULT ''
     );",
];

pub fn open(path: &Path) -> Result<Connection, AppError> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    migrate(&conn)?;
    Ok(conn)
}

#[cfg(test)]
pub fn open_in_memory() -> Result<Connection, AppError> {
    let conn = Connection::open_in_memory()?;
    migrate(&conn)?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> Result<(), AppError> {
    let current: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(AppError::Db(format!(
            "user.db schema {current} is newer than supported {SCHEMA_VERSION}; update Pitlane"
        )));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (index + 1) as i32)?;
        tx.commit()?;
    }
    Ok(())
}

pub fn kv_get(conn: &Connection, key: &str) -> Result<Option<String>, AppError> {
    Ok(conn
        .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
        .optional()?)
}

pub fn kv_set(conn: &Connection, key: &str, value: &str) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO kv (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(conn: &Connection) -> i32 {
        conn.pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn schema_version_matches_migrations() {
        assert_eq!(SCHEMA_VERSION as usize, MIGRATIONS.len());
    }

    #[test]
    fn fresh_db_is_migrated() {
        let conn = open_in_memory().unwrap();
        assert_eq!(version(&conn), SCHEMA_VERSION);
    }

    #[test]
    fn kv_roundtrip_and_overwrite() {
        let conn = open_in_memory().unwrap();
        assert_eq!(kv_get(&conn, "a").unwrap(), None);
        kv_set(&conn, "a", "1").unwrap();
        kv_set(&conn, "a", "2").unwrap();
        assert_eq!(kv_get(&conn, "a").unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn data_survives_reopen() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("user.db");
        kv_set(&open(&path).unwrap(), "k", "v").unwrap();
        assert_eq!(
            kv_get(&open(&path).unwrap(), "k").unwrap().as_deref(),
            Some("v")
        );
    }

    #[test]
    fn newer_schema_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("user.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
                .unwrap();
        }
        let err = open(&path).unwrap_err();
        assert!(matches!(err, AppError::Db(m) if m.contains("newer")));
    }

    #[test]
    fn has_sessions_table() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO sessions (started_at, car_id, car_name, skin_id, track_id, layout, track_name, mode, setup)
             VALUES (1, 'c', 'C', 's', 't', '', 'T', 'race', '{}')",
            [],
        )
        .unwrap();
    }

    #[test]
    fn version_4_has_user_tags_table() {
        let conn = open_in_memory().unwrap();
        assert_eq!(version(&conn), SCHEMA_VERSION);
        conn.execute(
            "INSERT INTO user_tags (kind, content_id, tag) VALUES ('car', 'a', 'drift')",
            [],
        )
        .unwrap();
        let duplicate = conn.execute(
            "INSERT INTO user_tags (kind, content_id, tag) VALUES ('car', 'a', 'drift')",
            [],
        );
        assert!(duplicate.is_err());
    }

    #[test]
    fn version_5_has_online_servers_table() {
        let conn = open_in_memory().unwrap();
        assert_eq!(version(&conn), 5);
        conn.execute(
            "INSERT INTO online_servers (id, ip, http_port, favourite, manual, last_name)
             VALUES ('1.2.3.4:8081', '1.2.3.4', 8081, 1, 1, 'Track Day')",
            [],
        )
        .unwrap();
    }

    #[test]
    fn upgrades_version_1_database() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("user.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute("INSERT INTO kv (key, value) VALUES ('settings', '{}')", [])
                .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(version(&conn), SCHEMA_VERSION);
        assert_eq!(kv_get(&conn, "settings").unwrap().as_deref(), Some("{}"));
        conn.execute("INSERT INTO favourites (kind, id) VALUES ('car', 'x')", [])
            .unwrap();
    }
}
