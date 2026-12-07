//! User tags on cars and tracks (user.db table `user_tags`). Tracks are keyed by `id/layout`.

use std::collections::HashSet;

use rusqlite::Connection;

use crate::error::AppError;
use crate::favourites::ContentKind;

pub const MAX_TAG_LEN: usize = 40;

/// Trimmed tag, at most [`MAX_TAG_LEN`] characters; None if empty.
pub fn clean_tag(tag: &str) -> Option<String> {
    let tag: String = tag.trim().chars().take(MAX_TAG_LEN).collect();
    let tag = tag.trim_end().to_string();
    (!tag.is_empty()).then_some(tag)
}

pub fn set(
    conn: &Connection,
    kind: ContentKind,
    id: &str,
    tag: &str,
    on: bool,
) -> Result<(), AppError> {
    let Some(tag) = clean_tag(tag) else {
        return Err(AppError::Format("a tag cannot be empty".into()));
    };
    if on {
        conn.execute(
            "INSERT OR IGNORE INTO user_tags (kind, content_id, tag) VALUES (?1, ?2, ?3)",
            [kind.as_str(), id, &tag],
        )?;
    } else {
        conn.execute(
            "DELETE FROM user_tags WHERE kind = ?1 AND content_id = ?2 AND tag = ?3",
            [kind.as_str(), id, &tag],
        )?;
    }
    Ok(())
}

fn strings(conn: &Connection, sql: &str, args: &[&str]) -> Result<Vec<String>, AppError> {
    let mut st = conn.prepare(sql)?;
    let rows = st.query_map(rusqlite::params_from_iter(args), |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Tags of one item, sorted case-insensitively.
pub fn for_item(conn: &Connection, kind: ContentKind, id: &str) -> Result<Vec<String>, AppError> {
    strings(
        conn,
        "SELECT tag FROM user_tags WHERE kind = ?1 AND content_id = ?2 ORDER BY tag COLLATE NOCASE",
        &[kind.as_str(), id],
    )
}

/// Every tag used for this kind (toolbar facet).
pub fn all(conn: &Connection, kind: ContentKind) -> Result<Vec<String>, AppError> {
    strings(
        conn,
        "SELECT DISTINCT tag FROM user_tags WHERE kind = ?1 ORDER BY tag COLLATE NOCASE",
        &[kind.as_str()],
    )
}

/// Content ids (track keys for tracks) carrying `tag`.
pub fn ids_with(
    conn: &Connection,
    kind: ContentKind,
    tag: &str,
) -> Result<HashSet<String>, AppError> {
    Ok(strings(
        conn,
        "SELECT content_id FROM user_tags WHERE kind = ?1 AND tag = ?2",
        &[kind.as_str(), tag],
    )?
    .into_iter()
    .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::userdb::open_in_memory;

    #[test]
    fn add_list_filter_and_remove() {
        let conn = open_in_memory().unwrap();
        set(&conn, ContentKind::Car, "a", "  Drift ", true).unwrap();
        set(&conn, ContentKind::Car, "a", "Drift", true).unwrap();
        set(&conn, ContentKind::Car, "a", "best", true).unwrap();
        set(&conn, ContentKind::Car, "b", "Drift", true).unwrap();
        set(&conn, ContentKind::Track, "spa", "Drift", true).unwrap();
        assert_eq!(
            for_item(&conn, ContentKind::Car, "a").unwrap(),
            vec!["best", "Drift"]
        );
        assert_eq!(all(&conn, ContentKind::Car).unwrap(), vec!["best", "Drift"]);
        assert_eq!(
            ids_with(&conn, ContentKind::Car, "Drift").unwrap(),
            HashSet::from(["a".to_string(), "b".to_string()])
        );
        set(&conn, ContentKind::Car, "a", "Drift", false).unwrap();
        assert_eq!(
            for_item(&conn, ContentKind::Car, "a").unwrap(),
            vec!["best"]
        );
        assert_eq!(all(&conn, ContentKind::Track).unwrap(), vec!["Drift"]);
    }

    #[test]
    fn tags_are_trimmed_and_limited() {
        assert_eq!(clean_tag("  x  ").as_deref(), Some("x"));
        assert_eq!(clean_tag("   "), None);
        assert_eq!(clean_tag(&"y".repeat(60)).unwrap().len(), MAX_TAG_LEN);
        let conn = open_in_memory().unwrap();
        assert!(matches!(
            set(&conn, ContentKind::Car, "a", " ", true),
            Err(AppError::Format(_))
        ));
    }
}
