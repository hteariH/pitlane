use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::userdb::{kv_get, kv_set};

const SETTINGS_KEY: &str = "settings";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Uk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// `None` = follow the OS language.
    pub language: Option<Language>,
    pub theme: Theme,
    /// Assetto Corsa root folder (contains acs.exe). `None` = not configured.
    pub ac_root: Option<String>,
    /// Whether the user has finished first-run setup (welcome, language, theme, game folder).
    /// A folder auto-detected at startup does not count: the user still has to confirm it.
    pub onboarding_completed: bool,
    /// Optional custom lobby URL (Kunos-compatible host or direct JSON server list).
    pub lobby_url: Option<String>,
}

const CORRUPT_KEY: &str = "settings.corrupt";

pub fn load(conn: &Connection) -> Result<Settings, AppError> {
    let Some(json) = kv_get(conn, SETTINGS_KEY)? else {
        return Ok(Settings::default());
    };
    let value: serde_json::Value = match serde_json::from_str(&json) {
        Ok(v) => v,
        Err(e) => {
            log::warn!("stored settings are unreadable, keeping a copy and using defaults: {e}");
            kv_set(conn, CORRUPT_KEY, &json)?;
            return Ok(Settings::default());
        }
    };
    let mut settings = Settings::default();
    if let Some(obj) = value.as_object() {
        read_field(obj, "language", &mut settings.language);
        read_field(obj, "theme", &mut settings.theme);
        read_field(obj, "acRoot", &mut settings.ac_root);
        read_field(obj, "lobbyUrl", &mut settings.lobby_url);
        // Settings saved before this flag existed (or with an unreadable value): whoever
        // already picked a game folder has been through setup.
        settings.onboarding_completed = match obj.get("onboardingCompleted") {
            Some(serde_json::Value::Bool(done)) => *done,
            Some(other) => {
                log::warn!("ignoring invalid setting onboardingCompleted: {other}");
                settings.ac_root.is_some()
            }
            None => settings.ac_root.is_some(),
        };
        settings.lobby_url = settings
            .lobby_url
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    } else {
        log::warn!("stored settings are not a JSON object, using defaults");
    }
    Ok(settings)
}

fn read_field<T: serde::de::DeserializeOwned>(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    slot: &mut T,
) {
    if let Some(raw) = obj.get(key) {
        match serde_json::from_value(raw.clone()) {
            Ok(v) => *slot = v,
            Err(e) => log::warn!("ignoring invalid setting {key}: {e}"),
        }
    }
}

pub fn save(conn: &Connection, settings: &Settings) -> Result<(), AppError> {
    let mut normalized = settings.clone();
    normalized.lobby_url = normalized
        .lobby_url
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    kv_set(conn, SETTINGS_KEY, &serde_json::to_string(&normalized)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::userdb::open_in_memory;

    #[test]
    fn defaults_when_nothing_saved() {
        let conn = open_in_memory().unwrap();
        let s = load(&conn).unwrap();
        assert_eq!(
            s,
            Settings {
                language: None,
                theme: Theme::Dark,
                ac_root: None,
                onboarding_completed: false,
                lobby_url: None,
            }
        );
    }

    #[test]
    fn save_then_load_roundtrip() {
        let conn = open_in_memory().unwrap();
        let s = Settings {
            language: Some(Language::Uk),
            theme: Theme::Light,
            ac_root: None,
            onboarding_completed: true,
            lobby_url: Some("http://127.0.0.1:8090/servers.json".into()),
        };
        save(&conn, &s).unwrap();
        assert_eq!(load(&conn).unwrap(), s);
    }

    #[test]
    fn serialized_form_is_stable() {
        let s = Settings {
            language: Some(Language::Uk),
            theme: Theme::Light,
            ac_root: Some(r"D:\Games\assettocorsa".into()),
            onboarding_completed: false,
            lobby_url: None,
        };
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            r#"{"language":"uk","theme":"light","acRoot":"D:\\Games\\assettocorsa","onboardingCompleted":false,"lobbyUrl":null}"#
        );
    }

    #[test]
    fn corrupted_value_falls_back_to_defaults() {
        let conn = open_in_memory().unwrap();
        kv_set(&conn, "settings", "{not json").unwrap();
        assert_eq!(load(&conn).unwrap(), Settings::default());
    }

    #[test]
    fn missing_and_unknown_fields_are_tolerated() {
        let conn = open_in_memory().unwrap();
        kv_set(&conn, "settings", r#"{"theme":"light","futureField":42}"#).unwrap();
        assert_eq!(
            load(&conn).unwrap(),
            Settings {
                language: None,
                theme: Theme::Light,
                ac_root: None,
                onboarding_completed: false,
                lobby_url: None,
            }
        );
    }

    #[test]
    fn invalid_field_does_not_reset_valid_ones() {
        let conn = open_in_memory().unwrap();
        kv_set(
            &conn,
            "settings",
            r#"{"language":"uk","theme":"neon","acRoot":"D:\\AC"}"#,
        )
        .unwrap();
        assert_eq!(
            load(&conn).unwrap(),
            Settings {
                language: Some(Language::Uk),
                theme: Theme::Dark,
                ac_root: Some(r"D:\AC".into()),
                onboarding_completed: true,
                lobby_url: None,
            }
        );
    }

    #[test]
    fn unparseable_blob_is_preserved_before_defaults() {
        let conn = open_in_memory().unwrap();
        kv_set(&conn, "settings", "{not json").unwrap();
        assert_eq!(load(&conn).unwrap(), Settings::default());
        assert_eq!(
            kv_get(&conn, "settings.corrupt").unwrap().as_deref(),
            Some("{not json")
        );
    }

    #[test]
    fn non_object_json_falls_back_to_defaults() {
        let conn = open_in_memory().unwrap();
        kv_set(&conn, "settings", "[1,2,3]").unwrap();
        assert_eq!(load(&conn).unwrap(), Settings::default());
    }

    #[test]
    fn legacy_settings_with_a_game_folder_count_as_onboarded() {
        let conn = open_in_memory().unwrap();
        kv_set(&conn, "settings", r#"{"theme":"light","acRoot":"D:\\AC"}"#).unwrap();
        assert!(load(&conn).unwrap().onboarding_completed);
    }

    #[test]
    fn legacy_settings_without_a_game_folder_still_need_onboarding() {
        let conn = open_in_memory().unwrap();
        kv_set(&conn, "settings", r#"{"theme":"light","acRoot":null}"#).unwrap();
        assert!(!load(&conn).unwrap().onboarding_completed);
    }

    #[test]
    fn explicit_flag_wins_over_the_legacy_rule() {
        let conn = open_in_memory().unwrap();
        kv_set(
            &conn,
            "settings",
            r#"{"acRoot":"D:\\AC","onboardingCompleted":false}"#,
        )
        .unwrap();
        assert!(!load(&conn).unwrap().onboarding_completed);
    }

    #[test]
    fn invalid_flag_falls_back_to_the_legacy_rule() {
        let conn = open_in_memory().unwrap();
        kv_set(
            &conn,
            "settings",
            r#"{"acRoot":"D:\\AC","onboardingCompleted":null}"#,
        )
        .unwrap();
        assert!(load(&conn).unwrap().onboarding_completed);
        kv_set(&conn, "settings", r#"{"onboardingCompleted":"yes"}"#).unwrap();
        assert!(!load(&conn).unwrap().onboarding_completed);
    }
}
