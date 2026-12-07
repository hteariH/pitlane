//! Stand-in for acs.exe used in development: reads race.ini, writes race_out.json, exits.
//! Build: cargo build --manifest-path src-tauri/Cargo.toml --example fake_acs --features dev-tools

use pitlane_lib::ac_docs::AcDocs;
use pitlane_lib::ini::IniDoc;

fn main() {
    let docs = AcDocs::detect().expect("cannot resolve the AC documents folder");
    let race =
        IniDoc::parse(&std::fs::read_to_string(docs.race_ini()).expect("cannot read race.ini"));
    let cars: usize = race
        .get("RACE", "CARS")
        .and_then(|c| c.parse().ok())
        .unwrap_or(1)
        .max(1);
    let session_type: u32 = race
        .get("SESSION_0", "TYPE")
        .and_then(|t| t.parse().ok())
        .unwrap_or(1);
    std::thread::sleep(std::time::Duration::from_secs(1));

    let players: Vec<serde_json::Value> = (0..cars)
        .map(|i| serde_json::json!({ "name": if i == 0 { "Player".to_string() } else { format!("AI {i}") }, "car": race.get("RACE", "MODEL"), "skin": "" }))
        .collect();
    let laps: Vec<serde_json::Value> = [120000, 118500, 119250]
        .iter()
        .enumerate()
        .map(|(i, t)| serde_json::json!({ "lap": i, "car": 0, "sectors": [], "time": t, "cuts": 0, "tyre": "SM" }))
        .collect();
    let mut race_result: Vec<usize> = (0..cars).collect();
    if cars > 1 {
        race_result.swap(0, 1);
    }
    let out = serde_json::json!({
        "track": race.get("RACE", "TRACK"),
        "players": players,
        "number_of_sessions": 1,
        "sessions": [{
            "event": 0, "name": race.get("SESSION_0", "NAME"), "type": session_type, "lapsCount": 3,
            "duration": 0, "laps": laps, "lapstotal": vec![3; cars],
            "bestLaps": [{ "car": 0, "time": 118500, "lap": 1 }],
            "raceResult": race_result
        }]
    });
    std::fs::create_dir_all(docs.out_dir()).expect("cannot create the out folder");
    std::fs::write(docs.race_out(), serde_json::to_vec_pretty(&out).unwrap())
        .expect("cannot write race_out.json");
}
