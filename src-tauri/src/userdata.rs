//! Versioned JSON export and transactional import for `%APPDATA%\Pitlane\user.db`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::online::protocol::{is_valid_host, server_id};

pub const FORMAT_VERSION: u32 = 1;
const MAX_IMPORT_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ROW_COUNT: usize = 50_000;
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserDataSnapshot {
    format_version: u32,
    app_version: String,
    exported_at: u32,
    #[serde(default)]
    kv: BTreeMap<String, String>,
    #[serde(default)]
    favourites: Vec<FavouriteRow>,
    #[serde(default)]
    user_tags: Vec<UserTagRow>,
    #[serde(default)]
    online_servers: Vec<OnlineServerRow>,
    #[serde(default)]
    sessions: Vec<SessionRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FavouriteRow {
    kind: String,
    id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserTagRow {
    kind: String,
    content_id: String,
    tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OnlineServerRow {
    ip: String,
    http_port: u16,
    favourite: bool,
    manual: bool,
    last_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionRow {
    started_at: i64,
    car_id: String,
    car_name: String,
    skin_id: String,
    track_id: String,
    layout: String,
    track_name: String,
    mode: String,
    setup: String,
    best_lap_ms: Option<i64>,
    summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UserDataSummary {
    pub favourites: u32,
    pub user_tags: u32,
    pub online_servers: u32,
    pub sessions: u32,
}

fn unix_seconds() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

fn read_snapshot(conn: &Connection) -> Result<UserDataSnapshot, AppError> {
    let mut kv = BTreeMap::new();
    {
        let mut st = conn.prepare("SELECT key, value FROM kv ORDER BY key")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (k, v) = row?;
            kv.insert(k, v);
        }
    }

    let favourites = {
        let mut st = conn.prepare("SELECT kind, id FROM favourites ORDER BY kind, id")?;
        let rows = st.query_map([], |r| {
            Ok(FavouriteRow {
                kind: r.get(0)?,
                id: r.get(1)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    let user_tags = {
        let mut st = conn.prepare(
            "SELECT kind, content_id, tag FROM user_tags ORDER BY kind, content_id, tag",
        )?;
        let rows = st.query_map([], |r| {
            Ok(UserTagRow {
                kind: r.get(0)?,
                content_id: r.get(1)?,
                tag: r.get(2)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    let online_servers = {
        let mut st = conn.prepare(
            "SELECT ip, http_port, favourite, manual, last_name FROM online_servers ORDER BY id",
        )?;
        let rows = st.query_map([], |r| {
            let port: i64 = r.get(1)?;
            Ok(OnlineServerRow {
                ip: r.get(0)?,
                http_port: u16::try_from(port).unwrap_or(0),
                favourite: r.get::<_, i64>(2)? != 0,
                manual: r.get::<_, i64>(3)? != 0,
                last_name: r.get(4)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    let sessions = {
        let mut st = conn.prepare(
            "SELECT started_at, car_id, car_name, skin_id, track_id, layout, track_name, mode, setup, best_lap_ms, summary
             FROM sessions ORDER BY id ASC",
        )?;
        let rows = st.query_map([], |r| {
            Ok(SessionRow {
                started_at: r.get(0)?,
                car_id: r.get(1)?,
                car_name: r.get(2)?,
                skin_id: r.get(3)?,
                track_id: r.get(4)?,
                layout: r.get(5)?,
                track_name: r.get(6)?,
                mode: r.get(7)?,
                setup: r.get(8)?,
                best_lap_ms: r.get(9)?,
                summary: r.get(10)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    Ok(UserDataSnapshot {
        format_version: FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        exported_at: unix_seconds(),
        kv,
        favourites,
        user_tags,
        online_servers,
        sessions,
    })
}

fn validate_snapshot(snap: &UserDataSnapshot) -> Result<(), AppError> {
    if snap.format_version != FORMAT_VERSION {
        return Err(AppError::Format(format!(
            "unsupported backup format version {} (expected {FORMAT_VERSION})",
            snap.format_version
        )));
    }
    if snap.kv.len() > MAX_ROW_COUNT
        || snap.favourites.len() > MAX_ROW_COUNT
        || snap.user_tags.len() > MAX_ROW_COUNT
        || snap.online_servers.len() > MAX_ROW_COUNT
        || snap.sessions.len() > MAX_ROW_COUNT
    {
        return Err(AppError::Format("backup contains too many records".into()));
    }
    for (k, v) in &snap.kv {
        if k.trim().is_empty() || k.len() > 128 {
            return Err(AppError::Format("invalid key in backup kv table".into()));
        }
        if (k == "settings" || k == "drive.setup")
            && !serde_json::from_str::<serde_json::Value>(v).is_ok_and(|val| val.is_object())
        {
            return Err(AppError::Format(format!(
                "corrupted JSON object for '{k}' in backup"
            )));
        }
    }
    for fav in &snap.favourites {
        if !matches!(fav.kind.as_str(), "car" | "track")
            || fav.id.trim().is_empty()
            || fav.id.len() > 512
        {
            return Err(AppError::Format("invalid favourite entry in backup".into()));
        }
    }
    for tag in &snap.user_tags {
        if !matches!(tag.kind.as_str(), "car" | "track")
            || tag.content_id.trim().is_empty()
            || tag.content_id.len() > 512
            || tag.tag.trim().is_empty()
            || tag.tag.trim().chars().count() > crate::user_tags::MAX_TAG_LEN
        {
            return Err(AppError::Format("invalid user tag entry in backup".into()));
        }
    }
    for srv in &snap.online_servers {
        let host = srv.ip.trim();
        if !is_valid_host(host) || srv.http_port == 0 {
            return Err(AppError::Format(format!(
                "invalid server entry in backup: {}:{}",
                srv.ip, srv.http_port
            )));
        }
    }
    for ses in &snap.sessions {
        if ses.car_id.trim().is_empty()
            || ses.track_id.trim().is_empty()
            || ses.mode.trim().is_empty()
        {
            return Err(AppError::Format("invalid session entry in backup".into()));
        }
        if !serde_json::from_str::<serde_json::Value>(&ses.setup).is_ok_and(|v| v.is_object()) {
            return Err(AppError::Format(
                "corrupted session setup JSON in backup".into(),
            ));
        }
        if let Some(summary) = &ses.summary
            && !serde_json::from_str::<serde_json::Value>(summary).is_ok_and(|v| v.is_object())
        {
            return Err(AppError::Format(
                "corrupted session summary JSON in backup".into(),
            ));
        }
    }
    Ok(())
}

/// Serializes `user.db` to pretty JSON while holding the DB lock briefly (no disk I/O).
pub fn export_to_json(conn: &Connection) -> Result<(String, UserDataSummary), AppError> {
    let snap = read_snapshot(conn)?;
    let summary = UserDataSummary {
        favourites: snap.favourites.len() as u32,
        user_tags: snap.user_tags.len() as u32,
        online_servers: snap.online_servers.len() as u32,
        sessions: snap.sessions.len() as u32,
    };
    let json = serde_json::to_string_pretty(&snap)?;
    Ok((json, summary))
}

/// Writes an exported JSON payload atomically to `path` via a unique sibling temp file.
pub fn write_json_atomic(path: &Path, json: &str) -> Result<(), AppError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = OsString::from(path.as_os_str());
    tmp_name.push(format!(".{}.{seq}.pitlane-tmp", std::process::id()));
    let tmp = Path::new(&tmp_name);

    if let Err(e) = std::fs::write(tmp, json.as_bytes()) {
        let _ = std::fs::remove_file(tmp);
        return Err(e.into());
    }
    if let Err(e) = std::fs::rename(tmp, path) {
        let _ = std::fs::remove_file(tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Reads, enforces the 16 MiB cap, parses, and validates a backup file without holding any DB lock.
pub fn read_and_validate_file(path: &Path) -> Result<UserDataSnapshot, AppError> {
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    let mut limited = file.take(MAX_IMPORT_BYTES + 1);
    limited.read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        return Err(AppError::Format(
            "backup file is too large (limit is 16 MiB)".into(),
        ));
    }
    let json = String::from_utf8(bytes)
        .map_err(|e| AppError::Format(format!("backup file is not valid UTF-8: {e}")))?;
    parse_and_validate_json(&json)
}

pub fn parse_and_validate_json(json: &str) -> Result<UserDataSnapshot, AppError> {
    let snap: UserDataSnapshot = serde_json::from_str(json)
        .map_err(|e| AppError::Format(format!("not a valid Pitlane backup file: {e}")))?;
    validate_snapshot(&snap)?;
    Ok(snap)
}

/// Applies a previously validated snapshot inside a single SQLite transaction.
pub fn apply_snapshot(
    conn: &mut Connection,
    snap: &UserDataSnapshot,
) -> Result<UserDataSummary, AppError> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "DELETE FROM kv;
         DELETE FROM favourites;
         DELETE FROM user_tags;
         DELETE FROM online_servers;
         DELETE FROM sessions;",
    )?;

    for (k, v) in &snap.kv {
        tx.execute("INSERT INTO kv (key, value) VALUES (?1, ?2)", params![k, v])?;
    }
    for fav in &snap.favourites {
        tx.execute(
            "INSERT OR IGNORE INTO favourites (kind, id) VALUES (?1, ?2)",
            params![fav.kind, fav.id],
        )?;
    }
    for tag in &snap.user_tags {
        tx.execute(
            "INSERT OR IGNORE INTO user_tags (kind, content_id, tag) VALUES (?1, ?2, ?3)",
            params![tag.kind, tag.content_id, tag.tag.trim()],
        )?;
    }
    for srv in &snap.online_servers {
        let host = srv.ip.trim();
        let id = server_id(host, srv.http_port);
        tx.execute(
            "INSERT OR REPLACE INTO online_servers (id, ip, http_port, favourite, manual, last_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                host,
                i64::from(srv.http_port),
                i64::from(srv.favourite),
                i64::from(srv.manual),
                srv.last_name
            ],
        )?;
    }
    for ses in &snap.sessions {
        tx.execute(
            "INSERT INTO sessions (started_at, car_id, car_name, skin_id, track_id, layout, track_name, mode, setup, best_lap_ms, summary)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                ses.started_at,
                ses.car_id,
                ses.car_name,
                ses.skin_id,
                ses.track_id,
                ses.layout,
                ses.track_name,
                ses.mode,
                ses.setup,
                ses.best_lap_ms,
                ses.summary
            ],
        )?;
    }

    let count = |table: &str| -> Result<u32, AppError> {
        let n: i64 = tx.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?;
        Ok(u32::try_from(n).unwrap_or(0))
    };
    let summary = UserDataSummary {
        favourites: count("favourites")?,
        user_tags: count("user_tags")?,
        online_servers: count("online_servers")?,
        sessions: count("sessions")?,
    };
    tx.commit()?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::favourites::{self, ContentKind};
    use crate::online::store as online_store;
    use crate::settings::{self, Language, Settings, Theme};
    use crate::user_tags;
    use crate::userdb;

    #[test]
    fn exports_and_imports_all_user_tables_round_trip() {
        let src = userdb::open_in_memory().unwrap();
        settings::save(
            &src,
            &Settings {
                language: Some(Language::Uk),
                theme: Theme::Light,
                ac_root: Some(r"D:\AC".into()),
                onboarding_completed: true,
                lobby_url: Some("http://127.0.0.1:18080".into()),
            },
        )
        .unwrap();
        favourites::set(&src, ContentKind::Car, "ks_mazda_mx5_cup", true).unwrap();
        user_tags::set(&src, ContentKind::Track, "spa", "endurance", true).unwrap();
        online_store::upsert_manual(&src, "10.0.0.1", 8081, "Spa Cup").unwrap();
        online_store::set_favourite(&src, "10.0.0.1", 8081, "Spa Cup", true).unwrap();
        src.execute(
            "INSERT INTO sessions (started_at, car_id, car_name, skin_id, track_id, layout, track_name, mode, setup, best_lap_ms, summary)
             VALUES (1700000000, 'ks_mazda_mx5_cup', 'MX-5', '00_red', 'spa', '', 'Spa', 'practice', '{\"mode\":\"practice\"}', 145000, '{\"laps\":3}')",
            [],
        )
        .unwrap();

        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("pitlane-backup.json");
        let (json, exp) = export_to_json(&src).unwrap();
        write_json_atomic(&file, &json).unwrap();
        // Second overwrite to the same path succeeds cleanly too.
        write_json_atomic(&file, &json).unwrap();
        assert_eq!(
            exp,
            UserDataSummary {
                favourites: 1,
                user_tags: 1,
                online_servers: 1,
                sessions: 1,
            }
        );

        let snap = read_and_validate_file(&file).unwrap();
        let mut dst = userdb::open_in_memory().unwrap();
        let imp = apply_snapshot(&mut dst, &snap).unwrap();
        assert_eq!(imp, exp);

        let loaded = settings::load(&dst).unwrap();
        assert_eq!(loaded.language, Some(Language::Uk));
        assert_eq!(loaded.theme, Theme::Light);
        assert_eq!(loaded.ac_root.as_deref(), Some(r"D:\AC"));
        assert_eq!(loaded.lobby_url.as_deref(), Some("http://127.0.0.1:18080"));
        assert!(
            favourites::list(&dst, ContentKind::Car)
                .unwrap()
                .contains("ks_mazda_mx5_cup")
        );
        assert_eq!(
            user_tags::for_item(&dst, ContentKind::Track, "spa").unwrap(),
            vec!["endurance"]
        );
        let servers = online_store::list_saved(&dst).unwrap();
        assert!(
            servers
                .get("10.0.0.1:8081")
                .is_some_and(|s| s.favourite && s.manual)
        );
    }

    #[test]
    fn rejects_invalid_backup_without_touching_existing_data() {
        let conn = userdb::open_in_memory().unwrap();
        favourites::set(&conn, ContentKind::Car, "keep_me", true).unwrap();

        assert!(parse_and_validate_json("not json").is_err());
        assert!(
            parse_and_validate_json(r#"{"formatVersion":99,"appVersion":"9.0.0","exportedAt":1}"#)
                .is_err()
        );
        assert!(
            parse_and_validate_json(
                r#"{"formatVersion":1,"appVersion":"0.1.0","exportedAt":1,"kv":{"drive.setup":"[]"}}"#
            )
            .is_err()
        );
        assert!(
            parse_and_validate_json(
                r#"{"formatVersion":1,"appVersion":"0.1.0","exportedAt":1,"favourites":[{"kind":"evil","id":"x"}]}"#
            )
            .is_err()
        );
        assert!(
            parse_and_validate_json(
                r#"{"formatVersion":1,"appVersion":"0.1.0","exportedAt":1,"onlineServers":[{"ip":"bad host","httpPort":8081,"favourite":true,"manual":true,"lastName":"x"}]}"#
            )
            .is_err()
        );

        assert!(
            favourites::list(&conn, ContentKind::Car)
                .unwrap()
                .contains("keep_me")
        );
    }
}
