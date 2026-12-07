use serde::{Deserialize, Serialize};

use crate::drive::DriveMode;
use crate::error::AppError;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RaceOut {
    pub track: String,
    pub players: Vec<Player>,
    pub number_of_sessions: u32,
    pub sessions: Vec<Session>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Player {
    pub name: String,
    pub car: String,
    pub skin: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Session {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: u32,
    #[serde(rename = "lapsCount")]
    pub laps_count: u32,
    pub laps: Vec<Lap>,
    pub lapstotal: Vec<u32>,
    #[serde(rename = "bestLaps")]
    pub best_laps: Vec<BestLap>,
    #[serde(rename = "raceResult")]
    pub race_result: Vec<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Lap {
    pub lap: u32,
    pub car: u32,
    pub time: i64,
    pub cuts: u32,
    pub sectors: Vec<i64>,
    pub tyre: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct BestLap {
    pub lap: u32,
    pub car: u32,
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

pub fn parse(bytes: &[u8]) -> Result<RaceOut, AppError> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    serde_json::from_slice(bytes).map_err(|e| AppError::Format(format!("race_out.json: {e}")))
}

fn positive_ms(time: i64) -> Option<u32> {
    u32::try_from(time).ok().filter(|t| *t > 0)
}

pub fn summarize(out: &RaceOut, mode: DriveMode) -> Option<SessionSummary> {
    let session = out.sessions.last()?;
    let laps: Vec<LapTime> = session
        .laps
        .iter()
        .filter(|l| l.car == 0)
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
        .filter(|b| b.car == 0)
        .filter_map(|b| positive_ms(b.time))
        .min()
        .or_else(|| laps.iter().filter(|l| l.cuts == 0).map(|l| l.time_ms).min());
    let position = if mode == DriveMode::Race {
        session
            .race_result
            .iter()
            .position(|&car| car == 0)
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
        let s = summarize(&out, DriveMode::Race).unwrap();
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
        let s = summarize(&parse(json).unwrap(), DriveMode::Practice).unwrap();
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
        assert!(summarize(&parse(b"{}").unwrap(), DriveMode::Race).is_none());
    }
}
