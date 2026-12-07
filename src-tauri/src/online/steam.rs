//! Reads the active Steam user (Steam64 GUID + persona name) from Steam's
//! `config/loginusers.vdf` without requiring the Steamworks SDK.

use std::path::Path;

use serde::Serialize;

use crate::ac_detect;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct OnlineIdentity {
    pub guid: String,
    pub name: String,
}

#[derive(Debug, Default)]
struct RawUser {
    guid: String,
    persona_name: Option<String>,
    most_recent: bool,
    timestamp: u64,
}

/// Parses Steam's `loginusers.vdf` and returns the most recently logged-in user.
pub fn parse_loginusers(vdf: &str) -> Option<OnlineIdentity> {
    let mut users: Vec<RawUser> = Vec::new();
    let mut depth: usize = 0;
    let mut pending_guid: Option<String> = None;
    let mut current: Option<RawUser> = None;

    for raw_line in vdf.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let tokens = quoted_tokens(line);
        let opens = line.ends_with('{');
        let closes = line == "}";

        if depth == 1 && tokens.len() == 1 {
            let candidate = &tokens[0];
            if is_steam64(candidate) {
                pending_guid = Some(candidate.clone());
            } else {
                pending_guid = None;
            }
        } else if depth == 2
            && tokens.len() >= 2
            && let Some(user) = current.as_mut()
        {
            match tokens[0].to_ascii_lowercase().as_str() {
                "personaname" => {
                    let trimmed = tokens[1].trim();
                    if !trimmed.is_empty() {
                        user.persona_name = Some(trimmed.to_string());
                    }
                }
                "mostrecent" => {
                    user.most_recent = tokens[1].trim() == "1";
                }
                "timestamp" => {
                    user.timestamp = tokens[1].trim().parse().unwrap_or(0);
                }
                _ => {}
            }
        }

        if opens {
            depth += 1;
            if depth == 2
                && let Some(guid) = pending_guid.take()
            {
                current = Some(RawUser {
                    guid,
                    ..RawUser::default()
                });
            }
        } else if closes {
            if depth == 2
                && let Some(user) = current.take()
            {
                users.push(user);
            }
            depth = depth.saturating_sub(1);
        }
    }

    let best = users
        .into_iter()
        .max_by_key(|u| (u.most_recent, u.timestamp))?;
    Some(OnlineIdentity {
        guid: best.guid,
        name: best.persona_name.unwrap_or_else(|| "Player".to_string()),
    })
}

fn is_steam64(s: &str) -> bool {
    s.len() == 17 && s.bytes().all(|b| b.is_ascii_digit())
}

/// Extracts quoted VDF tokens from one line, handling `\"` and `\\` escapes.
fn quoted_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut buf = String::new();
        while let Some(ch) = chars.next() {
            if ch == '\\'
                && let Some(next) = chars.next()
            {
                buf.push(next);
            } else if ch == '"' {
                break;
            } else {
                buf.push(ch);
            }
        }
        out.push(buf);
    }
    out
}

pub fn detect_from_steam_dir(steam_dir: &Path) -> Option<OnlineIdentity> {
    let path = steam_dir.join("config").join("loginusers.vdf");
    let raw = std::fs::read_to_string(path).ok()?;
    parse_loginusers(&raw)
}

/// Detects the current Steam identity from the installed Steam directory.
pub fn detect() -> Option<OnlineIdentity> {
    detect_from_steam_dir(&ac_detect::steam_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_VDF: &str = r#"
"users"
{
	"76561198000000001"
	{
		"AccountName"		"older_acc"
		"PersonaName"		"Old Driver"
		"RememberPassword"	"1"
		"MostRecent"		"0"
		"Timestamp"		"1700000100"
	}
	"76561198000000002"
	{
		"AccountName"		"active_acc"
		"PersonaName"		"Fast \"Racer\""
		"RememberPassword"	"1"
		"MostRecent"		"1"
		"Timestamp"		"1700000050"
	}
}
"#;

    #[test]
    fn picks_most_recent_user_and_unescapes_name() {
        let id = parse_loginusers(SAMPLE_VDF).unwrap();
        assert_eq!(id.guid, "76561198000000002");
        assert_eq!(id.name, r#"Fast "Racer""#);
    }

    #[test]
    fn falls_back_to_highest_timestamp_when_no_most_recent() {
        let vdf = r#"
"users"
{
    "76561198000000001" {
        "PersonaName" "First"
        "Timestamp" "100"
    }
    "76561198000000009" {
        "PersonaName" "Second"
        "Timestamp" "500"
    }
}
"#;
        let id = parse_loginusers(vdf).unwrap();
        assert_eq!(id.guid, "76561198000000009");
        assert_eq!(id.name, "Second");
    }

    #[test]
    fn ignores_non_steam64_keys_and_handles_missing_name() {
        let vdf = r#"
"users"
{
    "not_a_guid"
    {
        "PersonaName" "Ignored"
    }
    "76561198123456789"
    {
        "MostRecent" "1"
    }
}
"#;
        let id = parse_loginusers(vdf).unwrap();
        assert_eq!(id.guid, "76561198123456789");
        assert_eq!(id.name, "Player");
        assert_eq!(parse_loginusers("garbage"), None);
    }

    #[test]
    fn detects_from_steam_folder_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("config")).unwrap();
        std::fs::write(tmp.path().join("config/loginusers.vdf"), SAMPLE_VDF).unwrap();
        let id = detect_from_steam_dir(tmp.path()).unwrap();
        assert_eq!(id.guid, "76561198000000002");
    }
}
