use serde::{Deserialize, Deserializer, Serialize};

use crate::content::lenient_json;
use crate::drive::DriveMode;
use crate::error::AppError;

/// AC writes an explicit `null` for lists that do not apply to a session
/// (`raceResult` in practice, `laps` in aborted sessions). `#[serde(default)]`
/// only covers *missing* keys, so map `null` to the default value too.
fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RaceOut {
    #[serde(deserialize_with = "null_default")]
    pub track: String,
    #[serde(deserialize_with = "null_default")]
    pub players: Vec<Player>,
    #[serde(deserialize_with = "null_default")]
    pub number_of_sessions: u32,
    #[serde(deserialize_with = "null_default")]
    pub sessions: Vec<Session>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Player {
    #[serde(deserialize_with = "null_default")]
    pub name: String,
    #[serde(deserialize_with = "null_default")]
    pub car: String,
    #[serde(deserialize_with = "null_default")]
    pub skin: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Session {
    #[serde(deserialize_with = "null_default")]
    pub name: String,
    #[serde(rename = "type", deserialize_with = "null_default")]
    pub kind: u32,
    #[serde(rename = "lapsCount", deserialize_with = "null_default")]
    pub laps_count: u32,
    #[serde(deserialize_with = "null_default")]
    pub laps: Vec<Lap>,
    #[serde(deserialize_with = "null_default")]
    pub lapstotal: Vec<u32>,
    #[serde(rename = "bestLaps", deserialize_with = "null_default")]
    pub best_laps: Vec<BestLap>,
    #[serde(rename = "raceResult", deserialize_with = "null_default")]
    pub race_result: Vec<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Lap {
    #[serde(deserialize_with = "null_default")]
    pub lap: u32,
    #[serde(deserialize_with = "null_default")]
    pub car: u32,
    #[serde(deserialize_with = "null_default")]
    pub time: i64,
    #[serde(deserialize_with = "null_default")]
    pub cuts: u32,
    #[serde(deserialize_with = "null_default")]
    pub sectors: Vec<i64>,
    #[serde(deserialize_with = "null_default")]
    pub tyre: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct BestLap {
    #[serde(deserialize_with = "null_default")]
    pub lap: u32,
    #[serde(deserialize_with = "null_default")]
    pub car: u32,
    #[serde(deserialize_with = "null_default")]
    pub time: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LapTime {
    pub lap: u32,
    pub time_ms: u32,
    pub cuts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub best_lap_ms: Option<u32>,
    pub laps: Vec<LapTime>,
    pub position: Option<u32>,
    pub cars: u32,
}

/// Parses `race_out.json`. AC writes it in the system ANSI code page on
/// Windows (not UTF-8), so non-ASCII driver names must not make it unreadable:
/// decoding goes through the same lenient reader used for mod JSON.
pub fn parse(bytes: &[u8]) -> Result<RaceOut, AppError> {
    let value = lenient_json::parse(bytes)
        .ok_or_else(|| AppError::Format("race_out.json: not valid JSON".to_string()))?;
    serde_json::from_value(value).map_err(|e| AppError::Format(format!("race_out.json: {e}")))
}

/// Finds the entry-list slot of the local driver by name. Online servers
/// assign slots, so the local player is rarely car 0.
///
/// An exact match wins over a case-insensitive one. The name is also compared
/// in the form it takes when AC wrote it in an ANSI code page (e.g. CP1251 on
/// a Ukrainian locale) and [`parse`] read it back as Windows-1252. If the best
/// match is ambiguous, `None` is returned rather than another driver's slot.
pub fn local_car(out: &RaceOut, driver_name: &str) -> Option<u32> {
    let wanted = driver_name.trim();
    if wanted.is_empty() {
        return None;
    }
    let variants = name_variants(wanted);
    let pick = |matches: &dyn Fn(&str, &str) -> bool| -> Option<Option<usize>> {
        let mut found = out
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| variants.iter().any(|v| matches(p.name.trim(), v)))
            .map(|(i, _)| i);
        let first = found.next()?;
        Some(if found.next().is_some() {
            None
        } else {
            Some(first)
        })
    };
    let exact = pick(&|a, b| a == b);
    let slot = match exact {
        Some(slot) => slot,
        None => pick(&|a, b| a.eq_ignore_ascii_case(b)).flatten(),
    };
    slot.and_then(|i| u32::try_from(i).ok())
}

/// `name` plus the mojibake it becomes when written in a legacy ANSI code page
/// and decoded as Windows-1252 (the fallback in `lenient_json`).
fn name_variants(name: &str) -> Vec<String> {
    let mut out = vec![name.to_string()];
    for enc in [encoding_rs::WINDOWS_1251, encoding_rs::WINDOWS_1250] {
        let (bytes, _, unmappable) = enc.encode(name);
        if unmappable {
            continue;
        }
        let decoded = encoding_rs::WINDOWS_1252.decode(&bytes).0.into_owned();
        if !out.contains(&decoded) {
            out.push(decoded);
        }
    }
    out
}

fn positive_ms(time: i64) -> Option<u32> {
    u32::try_from(time).ok().filter(|t| *t > 0)
}

/// Summarises the last session for the entry-list slot `car` (0 offline).
pub fn summarize(out: &RaceOut, mode: DriveMode, car: u32) -> Option<SessionSummary> {
    let session = out.sessions.last()?;
    let laps: Vec<LapTime> = session
        .laps
        .iter()
        .filter(|l| l.car == car)
        .filter_map(|l| {
            Some(LapTime {
                lap: l.lap + 1,
                time_ms: positive_ms(l.time)?,
                cuts: l.cuts,
            })
        })
        .collect();
    let best_lap_ms = session
        .best_laps
        .iter()
        .filter(|b| b.car == car)
        .filter_map(|b| positive_ms(b.time))
        .min()
        .or_else(|| laps.iter().filter(|l| l.cuts == 0).map(|l| l.time_ms).min());
    let position = if mode == DriveMode::Race {
        session
            .race_result
            .iter()
            .position(|&c| c == car)
            .map(|p| p as u32 + 1)
    } else {
        None
    };
    Some(SessionSummary {
        best_lap_ms,
        laps,
        position,
        cars: out.players.len().max(1) as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RACE: &str = r#"{
      "track": "spa",
      "players": [{"name":"Player","car":"ks_mazda_mx5_cup","skin":"00_red"},{"name":"AI 1","car":"ks_mazda_mx5_cup","skin":"01"},{"name":"AI 2","car":"ks_mazda_mx5_cup","skin":"02"}],
      "number_of_sessions": 1,
      "sessions": [{
        "event": 0, "name": "Quick Race", "type": 3, "lapsCount": 2, "duration": 0,
        "laps": [
          {"lap":0,"car":0,"sectors":[40000,40000,40500],"time":120500,"cuts":0,"tyre":"SM"},
          {"lap":0,"car":1,"sectors":[1,1,1],"time":119000,"cuts":0,"tyre":"SM"},
          {"lap":1,"car":0,"sectors":[39000,39000,40123],"time":118123,"cuts":1,"tyre":"SM"}
        ],
        "lapstotal": [2,2,1],
        "bestLaps": [{"car":0,"time":120500,"lap":0},{"car":1,"time":119000,"lap":0}],
        "raceResult": [1,0,2]
      }]
    }"#;

    #[test]
    fn summarizes_a_race() {
        let out = parse(RACE.as_bytes()).unwrap();
        assert_eq!(out.track, "spa");
        let s = summarize(&out, DriveMode::Race, 0).unwrap();
        assert_eq!(s.cars, 3);
        assert_eq!(s.position, Some(2));
        assert_eq!(s.best_lap_ms, Some(120500));
        assert_eq!(
            s.laps,
            vec![
                LapTime {
                    lap: 1,
                    time_ms: 120500,
                    cuts: 0
                },
                LapTime {
                    lap: 2,
                    time_ms: 118123,
                    cuts: 1
                }
            ]
        );
    }

    #[test]
    fn practice_without_best_laps_uses_fastest_clean_lap() {
        let json = br#"{"players":[{"name":"P"}],"sessions":[{"type":1,"laps":[
            {"lap":0,"car":0,"time":-1},{"lap":1,"car":0,"time":101000,"cuts":2},{"lap":2,"car":0,"time":102000}
        ]}]}"#;
        let s = summarize(&parse(json).unwrap(), DriveMode::Practice, 0).unwrap();
        assert_eq!(s.laps.len(), 2);
        assert_eq!(s.best_lap_ms, Some(102000));
        assert_eq!(s.position, None);
    }

    #[test]
    fn bom_garbage_and_empty() {
        let mut with_bom = b"\xEF\xBB\xBF".to_vec();
        with_bom.extend_from_slice(RACE.as_bytes());
        assert!(parse(&with_bom).is_ok());
        assert!(matches!(parse(b"not json"), Err(AppError::Format(_))));
        assert!(matches!(parse(b""), Err(AppError::Format(_))));
        assert!(summarize(&parse(b"{}").unwrap(), DriveMode::Race, 0).is_none());
    }

    #[test]
    fn explicit_nulls_are_treated_as_missing() {
        let json = br#"{"track":null,"players":[{"name":null,"car":null}],"sessions":[
            {"type":1,"laps":null,"lapstotal":null,"bestLaps":null,"raceResult":null},
            {"type":1,"name":null,"laps":[{"lap":0,"car":0,"time":90000,"cuts":null,"sectors":null,"tyre":null}],
             "bestLaps":null,"raceResult":null}
        ]}"#;
        let out = parse(json).unwrap();
        let s = summarize(&out, DriveMode::Practice, 0).unwrap();
        assert_eq!(s.best_lap_ms, Some(90000));
        assert_eq!(s.laps.len(), 1);
        assert_eq!(s.position, None);
        let aborted = br#"{"sessions":[{"type":3,"laps":null,"raceResult":null}]}"#;
        let s = summarize(&parse(aborted).unwrap(), DriveMode::Race, 0).unwrap();
        assert!(s.laps.is_empty());
        assert_eq!(s.best_lap_ms, None);
        assert_eq!(s.position, None);
    }

    #[test]
    fn ansi_encoded_names_do_not_break_parsing() {
        // "Citroën" / "Müller" in Windows-1252: invalid UTF-8 bytes.
        let mut json = br#"{"players":[{"name":"M"#.to_vec();
        json.push(0xFC);
        json.extend_from_slice(
            br#"ller","car":"citro"},{"name":"Other"}],"sessions":[{"type":1,"laps":[{"lap":0,"car":0,"time":80000}]}]}"#,
        );
        let out = parse(&json).unwrap();
        assert_eq!(out.players[0].name, "M\u{fc}ller");
        assert_eq!(
            summarize(&out, DriveMode::Practice, 0).unwrap().best_lap_ms,
            Some(80000)
        );
    }

    #[test]
    fn online_summary_uses_the_local_drivers_slot_not_slot_zero() {
        let json =
            br#"{"players":[{"name":"Alice"},{"name":" Bob "},{"name":"Carol"}],"sessions":[{
            "type":3,
            "laps":[
              {"lap":0,"car":0,"time":70000,"cuts":0},
              {"lap":0,"car":1,"time":75000,"cuts":0},
              {"lap":1,"car":1,"time":74000,"cuts":1}
            ],
            "bestLaps":[{"car":0,"time":70000,"lap":0},{"car":1,"time":74000,"lap":1}],
            "raceResult":[0,2,1]
        }]}"#;
        let out = parse(json).unwrap();
        assert_eq!(local_car(&out, "bob"), Some(1));
        assert_eq!(local_car(&out, "Nobody"), None);
        assert_eq!(local_car(&out, "  "), None);
        assert_eq!(local_car(&out, "Carol"), Some(2));
        let s = summarize(&out, DriveMode::Race, 1).unwrap();
        assert_eq!(s.best_lap_ms, Some(74000));
        assert_eq!(s.laps.len(), 2);
        assert_eq!(s.position, Some(3));
        assert_eq!(s.cars, 3);
    }

    #[test]
    fn local_car_prefers_exact_match_and_refuses_ambiguity() {
        let out = parse(br#"{"players":[{"name":"bob"},{"name":"Bob"},{"name":"Eve"},{"name":"eve"},{"name":"EVE"}]}"#)
            .unwrap();
        assert_eq!(local_car(&out, "Bob"), Some(1));
        assert_eq!(local_car(&out, "bob"), Some(0));
        // No exact match and several case-insensitive ones: do not guess.
        assert_eq!(local_car(&out, "BOB"), None);
        let dup = parse(br#"{"players":[{"name":"Sam"},{"name":"Sam"}]}"#).unwrap();
        assert_eq!(local_car(&dup, "Sam"), None);
    }

    #[test]
    fn local_car_matches_cp1251_names_read_back_as_1252() {
        let (name_bytes, _, _) = encoding_rs::WINDOWS_1251.encode("Олексій");
        let mut json = br#"{"players":[{"name":"Other"},{"name":""#.to_vec();
        json.extend_from_slice(&name_bytes);
        json.extend_from_slice(
            br#""}],"sessions":[{"type":1,"laps":[{"lap":0,"car":1,"time":81000}]}]}"#,
        );
        let out = parse(&json).unwrap();
        assert_eq!(local_car(&out, "Олексій"), Some(1));
        assert_eq!(
            summarize(&out, DriveMode::Practice, 1).unwrap().best_lap_ms,
            Some(81000)
        );
    }
}
