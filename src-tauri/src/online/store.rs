//! Persistence for favourite and manually-added servers (`user.db` `online_servers`)
//! and the disposable lobby cache (`%LOCALAPPDATA%\Pitlane\lobby_cache.json`).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::error::AppError;

use super::protocol::{LobbyServerRaw, server_id};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedServer {
    pub id: String,
    pub ip: String,
    pub http_port: u16,
    pub favourite: bool,
    pub manual: bool,
    pub last_name: String,
}

pub fn list_saved(conn: &Connection) -> Result<HashMap<String, SavedServer>, AppError> {
    let mut st = conn.prepare(
        "SELECT id, ip, http_port, favourite, manual, last_name FROM online_servers ORDER BY id",
    )?;
    let rows = st.query_map([], |r| {
        Ok(SavedServer {
            id: r.get(0)?,
            ip: r.get(1)?,
            http_port: r.get::<_, u32>(2)? as u16,
            favourite: r.get::<_, i64>(3)? != 0,
            manual: r.get::<_, i64>(4)? != 0,
            last_name: r.get(5)?,
        })
    })?;
    let mut out = HashMap::new();
    for row in rows {
        let s = row?;
        out.insert(s.id.clone(), s);
    }
    Ok(out)
}

pub fn favourite_ids(conn: &Connection) -> Result<HashSet<String>, AppError> {
    let mut st = conn.prepare("SELECT id FROM online_servers WHERE favourite != 0")?;
    let rows = st.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn upsert_manual(
    conn: &Connection,
    ip: &str,
    http_port: u16,
    name: &str,
) -> Result<String, AppError> {
    let id = server_id(ip, http_port);
    conn.execute(
        "INSERT INTO online_servers (id, ip, http_port, favourite, manual, last_name)
         VALUES (?1, ?2, ?3, 0, 1, ?4)
         ON CONFLICT(id) DO UPDATE SET manual = 1, last_name = excluded.last_name",
        params![id, ip, u32::from(http_port), name],
    )?;
    Ok(id)
}

pub fn remove_manual(conn: &Connection, id: &str) -> Result<(), AppError> {
    conn.execute(
        "UPDATE online_servers SET manual = 0 WHERE id = ?1",
        params![id],
    )?;
    conn.execute(
        "DELETE FROM online_servers WHERE id = ?1 AND manual = 0 AND favourite = 0",
        params![id],
    )?;
    Ok(())
}

pub fn set_favourite(
    conn: &Connection,
    ip: &str,
    http_port: u16,
    name: &str,
    on: bool,
) -> Result<(), AppError> {
    let id = server_id(ip, http_port);
    if on {
        conn.execute(
            "INSERT INTO online_servers (id, ip, http_port, favourite, manual, last_name)
             VALUES (?1, ?2, ?3, 1, 0, ?4)
             ON CONFLICT(id) DO UPDATE SET favourite = 1, last_name = CASE
                 WHEN excluded.last_name != '' THEN excluded.last_name ELSE last_name END",
            params![id, ip, u32::from(http_port), name],
        )?;
    } else {
        conn.execute(
            "UPDATE online_servers SET favourite = 0 WHERE id = ?1",
            params![id],
        )?;
        conn.execute(
            "DELETE FROM online_servers WHERE id = ?1 AND manual = 0 AND favourite = 0",
            params![id],
        )?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LobbyCache {
    pub fetched_at: u32,
    pub servers: Vec<LobbyServerRaw>,
}

pub fn load_cache(path: &Path) -> Option<LobbyCache> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_cache(path: &Path, cache: &LobbyCache) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(cache)?)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::userdb::open_in_memory;

    #[test]
    fn manual_and_favourite_lifecycle() {
        let conn = open_in_memory().unwrap();
        let id = upsert_manual(&conn, "1.2.3.4", 8081, "My Server").unwrap();
        assert_eq!(id, "1.2.3.4:8081");
        set_favourite(&conn, "1.2.3.4", 8081, "My Server", true).unwrap();
        set_favourite(&conn, "5.6.7.8", 8082, "Other", true).unwrap();

        let saved = list_saved(&conn).unwrap();
        assert_eq!(saved.len(), 2);
        assert!(saved["1.2.3.4:8081"].manual && saved["1.2.3.4:8081"].favourite);
        assert!(!saved["5.6.7.8:8082"].manual && saved["5.6.7.8:8082"].favourite);

        // Removing manual keeps row while still favourite.
        remove_manual(&conn, &id).unwrap();
        assert!(!list_saved(&conn).unwrap()["1.2.3.4:8081"].manual);
        // Unfavouriting cleans up the row once neither manual nor favourite.
        set_favourite(&conn, "1.2.3.4", 8081, "", false).unwrap();
        assert!(!list_saved(&conn).unwrap().contains_key(&id));
        assert_eq!(
            favourite_ids(&conn).unwrap(),
            HashSet::from(["5.6.7.8:8082".to_string()])
        );
    }

    #[test]
    fn lobby_cache_roundtrip_and_corrupt_tolerance() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("lobby_cache.json");
        assert!(load_cache(&path).is_none());
        let cache = LobbyCache {
            fetched_at: 1_700_000_000,
            servers: vec![LobbyServerRaw {
                ip: "1.2.3.4".into(),
                cport: 8081,
                port: 9600,
                name: Some("Test".into()),
                ..LobbyServerRaw::default()
            }],
        };
        save_cache(&path, &cache).unwrap();
        let loaded = load_cache(&path).unwrap();
        assert_eq!(loaded.fetched_at, 1_700_000_000);
        assert_eq!(loaded.servers.len(), 1);

        std::fs::write(&path, b"{corrupt").unwrap();
        assert!(load_cache(&path).is_none());
    }
}
