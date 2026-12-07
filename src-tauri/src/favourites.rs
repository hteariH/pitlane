use std::collections::HashSet;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ContentKind {
    Car,
    Track,
}

impl ContentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ContentKind::Car => "car",
            ContentKind::Track => "track",
        }
    }
}

pub fn list(conn: &Connection, kind: ContentKind) -> Result<HashSet<String>, AppError> {
    let mut st = conn.prepare("SELECT id FROM favourites WHERE kind = ?1")?;
    let rows = st.query_map([kind.as_str()], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn set(conn: &Connection, kind: ContentKind, id: &str, on: bool) -> Result<(), AppError> {
    if on {
        conn.execute(
            "INSERT OR IGNORE INTO favourites (kind, id) VALUES (?1, ?2)",
            [kind.as_str(), id],
        )?;
    } else {
        conn.execute(
            "DELETE FROM favourites WHERE kind = ?1 AND id = ?2",
            [kind.as_str(), id],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::userdb::open_in_memory;

    #[test]
    fn set_list_and_unset() {
        let conn = open_in_memory().unwrap();
        set(&conn, ContentKind::Car, "a", true).unwrap();
        set(&conn, ContentKind::Car, "a", true).unwrap();
        set(&conn, ContentKind::Track, "spa", true).unwrap();
        assert_eq!(
            list(&conn, ContentKind::Car).unwrap(),
            HashSet::from(["a".to_string()])
        );
        set(&conn, ContentKind::Car, "a", false).unwrap();
        assert!(list(&conn, ContentKind::Car).unwrap().is_empty());
        assert_eq!(list(&conn, ContentKind::Track).unwrap().len(), 1);
    }
}
