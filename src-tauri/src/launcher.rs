use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use rusqlite::Connection;

use crate::ac_docs::AcDocs;
use crate::drive::{Assists, DriveMode, DriveSetup, MAX_OPPONENTS};
use crate::error::AppError;
use crate::ini::IniDoc;
use crate::online::protocol::{JoinServerRequest, is_valid_host};
use crate::online::steam::OnlineIdentity;
use crate::race_ini::{
    OnlineRaceIniInput, Opponent, PLAYER_NAME, RaceIniInput, assists_ini, online_race_ini, race_ini,
};
use crate::race_out::SessionSummary;
use crate::{library, race_out, weather};

const APP_ID: &str = "244210";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct Prepared {
    pub ac_root: PathBuf,
    pub docs: AcDocs,
    pub setup: DriveSetup,
    pub race_ini: IniDoc,
    pub assists_ini: IniDoc,
    pub car_name: String,
    pub track_name: String,
    pub record_history: bool,
    /// Name the local driver joined an online server with; used to find their
    /// slot in `race_out.json`. `None` offline (the player is always car 0).
    pub local_driver: Option<String>,
}

pub fn opponent_limit(pitboxes: Option<&str>) -> u32 {
    pitboxes
        .map(|p| {
            p.trim()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .and_then(|digits| digits.parse::<u32>().ok())
        .filter(|n| *n > 0)
        .map_or(MAX_OPPONENTS, |n| (n - 1).min(MAX_OPPONENTS))
}

pub fn pick_opponents(
    car_id: &str,
    skins: &[String],
    player_skin: &str,
    count: u32,
) -> Vec<Opponent> {
    let others: Vec<&String> = skins.iter().filter(|s| s.as_str() != player_skin).collect();
    let pool: Vec<&String> = if others.is_empty() {
        skins.iter().collect()
    } else {
        others
    };
    (0..count as usize)
        .map(|i| Opponent {
            model: car_id.to_string(),
            skin: if pool.is_empty() {
                player_skin.to_string()
            } else {
                pool[i % pool.len()].clone()
            },
            name: format!("AI {}", i + 1),
        })
        .collect()
}

fn game_error(msg: impl Into<String>) -> AppError {
    AppError::Game(msg.into())
}

pub fn prepare(
    ac_root: &Path,
    docs: AcDocs,
    idx: &Connection,
    setup: &DriveSetup,
) -> Result<Prepared, AppError> {
    let mut setup = setup.clone().normalized();
    let car_id = setup
        .car_id
        .clone()
        .ok_or_else(|| game_error("no car selected"))?;
    let track_id = setup
        .track_id
        .clone()
        .ok_or_else(|| game_error("no track selected"))?;
    let no_favourites = HashSet::new();
    let car = library::car_details(idx, &no_favourites, &car_id)?
        .ok_or_else(|| game_error(format!("car {car_id} is not in the library")))?;
    let track = library::track_details(idx, &no_favourites, &track_id, &setup.layout)?.ok_or_else(
        || {
            game_error(format!(
                "track {} is not in the library",
                library::track_key(&track_id, &setup.layout)
            ))
        },
    )?;

    let skins: Vec<String> = car.skins.iter().map(|s| s.id.clone()).collect();
    let skin_id = match &setup.skin_id {
        Some(s) if skins.contains(s) => s.clone(),
        _ => skins
            .first()
            .cloned()
            .ok_or_else(|| game_error(format!("car {car_id} has no skins")))?,
    };
    setup.skin_id = Some(skin_id.clone());

    setup.race.opponents = setup
        .race
        .opponents
        .min(opponent_limit(track.pitboxes.as_deref()));
    setup.race.grid_position = setup.race.grid_position.clamp(1, setup.race.opponents + 1);

    let weather = match weather::find(ac_root, &setup.conditions.weather) {
        Some(w) => Some(w),
        None => {
            let first = weather::list_weathers(ac_root).into_iter().next();
            if let Some(w) = &first {
                log::warn!(
                    "weather {} not found, using {}",
                    setup.conditions.weather,
                    w.id
                );
                setup.conditions.weather = w.id.clone();
            }
            first
        }
    };
    let weather_coeff = weather.map_or(1.0, |w| w.temperature_coeff);

    let opponents = if setup.mode.has_opponents() {
        pick_opponents(&car_id, &skins, &skin_id, setup.race.opponents)
    } else {
        Vec::new()
    };
    let race_ini = race_ini(&RaceIniInput {
        setup: &setup,
        car_id: &car_id,
        skin_id: &skin_id,
        track_id: &track_id,
        opponents: &opponents,
        weather_coeff,
    });
    let assists_ini = assists_ini(&setup.effective_assists());
    Ok(Prepared {
        ac_root: ac_root.to_path_buf(),
        docs,
        race_ini,
        assists_ini,
        car_name: car.summary.name,
        track_name: track.summary.name,
        setup,
        record_history: true,
        local_driver: None,
    })
}

pub fn prepare_online(
    ac_root: &Path,
    docs: AcDocs,
    idx: &Connection,
    req: &JoinServerRequest,
    identity: Option<&OnlineIdentity>,
    assists: &Assists,
) -> Result<Prepared, AppError> {
    let host = req.ip.trim();
    if !is_valid_host(host) || req.udp_port == 0 || req.http_port == 0 {
        return Err(game_error("server address or port is invalid"));
    }
    let no_favourites = HashSet::new();
    let car = library::car_details(idx, &no_favourites, &req.car_id)?
        .ok_or_else(|| game_error(format!("car {} is not in the library", req.car_id)))?;
    let track = library::track_details(idx, &no_favourites, &req.track_id, &req.layout)?
        .ok_or_else(|| {
            game_error(format!(
                "track {} is not in the library",
                library::track_key(&req.track_id, &req.layout)
            ))
        })?;
    let skins: Vec<String> = car.skins.iter().map(|s| s.id.clone()).collect();
    let requested_skin = req.skin_id.trim();
    let skin_id = skins
        .iter()
        .find(|s| !requested_skin.is_empty() && s.eq_ignore_ascii_case(requested_skin))
        .or_else(|| skins.first())
        .cloned()
        .ok_or_else(|| game_error(format!("car {} has no skins", req.car_id)))?;
    let driver_name = identity
        .map(|i| i.name.as_str())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or(PLAYER_NAME);
    let guid = identity.map(|i| i.guid.as_str()).unwrap_or("");
    let race_ini = online_race_ini(&OnlineRaceIniInput {
        ip: host,
        udp_port: req.udp_port,
        http_port: req.http_port,
        server_name: req.server_name.trim(),
        track_id: &req.track_id,
        layout: &req.layout,
        car_id: &req.car_id,
        skin_id: &skin_id,
        driver_name,
        team: "",
        guid,
        password: &req.password,
    });
    Ok(Prepared {
        ac_root: ac_root.to_path_buf(),
        docs,
        setup: DriveSetup {
            car_id: Some(req.car_id.clone()),
            skin_id: Some(skin_id),
            track_id: Some(req.track_id.clone()),
            layout: req.layout.clone(),
            ..DriveSetup::default()
        },
        race_ini,
        assists_ini: assists_ini(assists),
        car_name: car.summary.name,
        track_name: track.summary.name,
        record_history: false,
        local_driver: Some(driver_name.to_string()),
    })
}

pub fn write_files(p: &Prepared, backups_dir: &Path) -> Result<(), AppError> {
    std::fs::create_dir_all(p.docs.cfg_dir())?;
    std::fs::create_dir_all(backups_dir)?;
    for (path, name) in [
        (p.docs.race_ini(), "race.ini"),
        (p.docs.assists_ini(), "assists.ini"),
    ] {
        let backup = backups_dir.join(format!("{name}.original"));
        // `<name>.none` records that no original existed, so a file we wrote
        // ourselves is never mistaken for the user's original later.
        let none_marker = backups_dir.join(format!("{name}.none"));
        if backup.exists() || none_marker.exists() {
            continue;
        }
        if path.is_file() {
            std::fs::copy(&path, &backup)?;
        } else {
            std::fs::write(&none_marker, b"")?;
        }
    }
    std::fs::write(p.docs.race_ini(), p.race_ini.to_ini_string())?;
    std::fs::write(p.docs.assists_ini(), p.assists_ini.to_ini_string())?;
    let app_id = p.ac_root.join("steam_appid.txt");
    if !app_id.exists() {
        std::fs::write(&app_id, APP_ID)?;
    }
    Ok(())
}

pub fn acs_exe(ac_root: &Path) -> PathBuf {
    let pro = ac_root.join("acs_pro.exe");
    if pro.is_file() {
        pro
    } else {
        ac_root.join("acs.exe")
    }
}

pub fn read_result(
    docs: &AcDocs,
    started: SystemTime,
    mode: DriveMode,
    local_driver: Option<&str>,
) -> Result<Option<SessionSummary>, AppError> {
    let path = docs.race_out();
    let Ok(meta) = std::fs::metadata(&path) else {
        return Ok(None);
    };
    // Windows NTFS file mtimes use the ~15.6 ms coarse system clock while
    // `SystemTime::now()` uses the precise clock, so a file written right after
    // `started` can carry a slightly earlier mtime.
    let threshold = started
        .checked_sub(Duration::from_millis(50))
        .unwrap_or(started);
    if !meta.modified().is_ok_and(|modified| modified >= threshold) {
        return Ok(None);
    }
    let out = race_out::parse(&std::fs::read(&path)?)?;
    // Online, the player's slot is assigned by the server: never fall back to
    // slot 0, which belongs to another driver.
    let car = match local_driver {
        None => 0,
        Some(name) => match race_out::local_car(&out, name) {
            Some(car) => car,
            None => {
                log::info!(
                    "race_out.json: local driver not found (or ambiguous) among {} entries; no summary",
                    out.players.len()
                );
                return Ok(None);
            }
        },
    };
    Ok(race_out::summarize(&out, mode, car))
}

pub fn log_tail(docs: &AcDocs, lines: usize) -> Vec<String> {
    let Ok(bytes) = std::fs::read(docs.log_txt()) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..]
        .iter()
        .map(|l| l.to_string())
        .collect()
}

fn steam_running() -> bool {
    Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq steam.exe", "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_ascii_lowercase()
                .contains("steam.exe")
        })
        .unwrap_or(false)
}

/// True when `tasklist` output lists a running Assetto Corsa process.
fn tasklist_has_acs(output: &str) -> bool {
    let lower = output.to_ascii_lowercase();
    lower.contains("\"acs.exe\"") || lower.contains("\"acs_pro.exe\"")
}

pub fn acs_running() -> bool {
    ["acs.exe", "acs_pro.exe"].iter().any(|name| {
        Command::new("tasklist")
            .args(["/FI", &format!("IMAGENAME eq {name}"), "/FO", "CSV", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| tasklist_has_acs(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or(false)
    })
}

fn steam_check_skipped() -> bool {
    cfg!(feature = "dev-tools") && std::env::var_os("PITLANE_SKIP_STEAM").is_some()
}

pub fn ensure_steam(timeout: Duration) -> Result<(), AppError> {
    if steam_check_skipped() || steam_running() {
        return Ok(());
    }
    let exe = crate::ac_detect::steam_path().join("steam.exe");
    log::info!("starting Steam: {}", exe.display());
    Command::new(&exe)
        .arg("-silent")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| game_error(format!("cannot start Steam ({}): {e}", exe.display())))?;
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(500));
        if steam_running() {
            std::thread::sleep(Duration::from_secs(2));
            return Ok(());
        }
    }
    Err(game_error("Steam did not start in time"))
}

pub fn run_game(exe: &Path, ac_root: &Path, on_started: &dyn Fn()) -> Result<bool, AppError> {
    log::info!("starting {}", exe.display());
    let mut child = Command::new(exe)
        .current_dir(ac_root)
        .spawn()
        .map_err(|e| game_error(format!("cannot start {}: {e}", exe.display())))?;
    on_started();
    let status = child.wait()?;
    log::info!("game exited: {status}");
    Ok(status.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::RaceOptions;
    use crate::fake_ac::FakeAc;
    use crate::{indexdb, scanner};

    #[test]
    fn tasklist_output_matching() {
        assert!(tasklist_has_acs(
            "\"acs.exe\",\"1234\",\"Console\",\"1\",\"500,000 K\"\r\n"
        ));
        assert!(tasklist_has_acs(
            "\"AcS_Pro.exe\",\"1\",\"Console\",\"1\",\"5 K\""
        ));
        assert!(!tasklist_has_acs(
            "INFO: No tasks are running which match the specified criteria."
        ));
        assert!(!tasklist_has_acs(
            "\"acsm.exe\",\"1\",\"Console\",\"1\",\"5 K\""
        ));
    }

    struct Env {
        _tmp: tempfile::TempDir,
        ac: FakeAc,
        idx: Connection,
        docs: AcDocs,
        backups: PathBuf,
    }

    fn env() -> Env {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        ac.track(
            "tiny",
            &[("", r#"{"name":"Tiny Oval","pitboxes":"4 pits"}"#)],
        )
        .unwrap();
        let thumbs = tmp.path().join("thumbs");
        std::fs::create_dir_all(&thumbs).unwrap();
        let mut idx = indexdb::open(&tmp.path().join("index.db")).unwrap();
        scanner::scan(&ac.root, &mut idx, &thumbs, &|_, _| {}).unwrap();
        let docs = AcDocs::from_root(tmp.path().join("docs"));
        let backups = tmp.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        Env {
            _tmp: tmp,
            ac,
            idx,
            docs,
            backups,
        }
    }

    fn porsche_on_nords() -> DriveSetup {
        DriveSetup {
            car_id: Some("ks_porsche_911_gt3_r".into()),
            track_id: Some("ks_nordschleife".into()),
            layout: "endurance".into(),
            ..DriveSetup::default()
        }
    }

    #[test]
    fn opponent_limits_and_picking() {
        assert_eq!(opponent_limit(Some("40")), MAX_OPPONENTS);
        assert_eq!(opponent_limit(Some("4 pits")), 3);
        assert_eq!(opponent_limit(Some("1")), 0);
        assert_eq!(opponent_limit(Some("lots")), MAX_OPPONENTS);
        assert_eq!(opponent_limit(None), MAX_OPPONENTS);

        let skins = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let picked = pick_opponents("car", &skins, "b", 3);
        let picked_skins: Vec<_> = picked.iter().map(|o| o.skin.as_str()).collect();
        assert_eq!(picked_skins, vec!["a", "c", "a"]);
        assert_eq!(picked[2].name, "AI 3");
        assert_eq!(picked[0].model, "car");
        let only = pick_opponents("car", &["x".to_string()], "x", 2);
        assert!(only.iter().all(|o| o.skin == "x"));
    }

    #[test]
    fn prepare_resolves_skin_names_and_files() {
        let e = env();
        let p = prepare(&e.ac.root, e.docs.clone(), &e.idx, &porsche_on_nords()).unwrap();
        assert_eq!(p.setup.skin_id.as_deref(), Some("01_white"));
        assert_eq!(p.car_name, "Porsche 911 GT3 R 2016");
        assert_eq!(p.track_name, "Nordschleife - Endurance");
        assert_eq!(
            p.race_ini.get("RACE", "MODEL"),
            Some("ks_porsche_911_gt3_r")
        );
        assert_eq!(p.race_ini.get("RACE", "CONFIG_TRACK"), Some("endurance"));
        assert_eq!(p.race_ini.get("CAR_0", "SKIN"), Some("01_white"));
        assert_eq!(p.assists_ini.get("ASSISTS", "AUTO_CLUTCH"), Some("1"));
    }

    #[test]
    fn prepare_rejects_invalid_setups() {
        let e = env();
        let check = |setup: DriveSetup| match prepare(&e.ac.root, e.docs.clone(), &e.idx, &setup) {
            Err(AppError::Game(msg)) => msg,
            other => panic!("expected a game error, got {other:?}"),
        };
        assert!(
            check(DriveSetup {
                car_id: None,
                ..porsche_on_nords()
            })
            .contains("car")
        );
        assert!(
            check(DriveSetup {
                track_id: None,
                ..porsche_on_nords()
            })
            .contains("track")
        );
        assert!(
            check(DriveSetup {
                car_id: Some("nope".into()),
                ..porsche_on_nords()
            })
            .contains("nope")
        );
        assert!(
            check(DriveSetup {
                layout: "gp".into(),
                ..porsche_on_nords()
            })
            .contains("ks_nordschleife/gp")
        );
        assert!(
            check(DriveSetup {
                car_id: Some("broken_mod".into()),
                ..porsche_on_nords()
            })
            .contains("skins")
        );
    }

    #[test]
    fn prepare_clamps_opponents_to_pitboxes_and_falls_back_on_weather() {
        let e = env();
        let mut setup = DriveSetup {
            track_id: Some("tiny".into()),
            layout: String::new(),
            mode: DriveMode::Race,
            race: RaceOptions {
                opponents: 10,
                grid_position: 9,
                ..RaceOptions::default()
            },
            ..porsche_on_nords()
        };
        setup.conditions.weather = "missing_weather".into();
        let p = prepare(&e.ac.root, e.docs.clone(), &e.idx, &setup).unwrap();
        assert_eq!(p.setup.race.opponents, 3);
        assert_eq!(p.setup.race.grid_position, 4);
        assert_eq!(p.race_ini.get("RACE", "CARS"), Some("4"));
        assert_eq!(p.race_ini.get("CAR_1", "SKIN"), Some("07_yellow"));
        assert_eq!(p.setup.conditions.weather, "3_clear");
        assert_eq!(p.race_ini.get("WEATHER", "NAME"), Some("3_clear"));
    }

    #[test]
    fn write_files_backs_up_originals_once_and_writes_app_id() {
        let e = env();
        std::fs::create_dir_all(e.docs.cfg_dir()).unwrap();
        std::fs::write(e.docs.race_ini(), "original race").unwrap();
        let p = prepare(&e.ac.root, e.docs.clone(), &e.idx, &porsche_on_nords()).unwrap();
        write_files(&p, &e.backups).unwrap();
        write_files(&p, &e.backups).unwrap();
        assert_eq!(
            std::fs::read_to_string(e.backups.join("race.ini.original")).unwrap(),
            "original race"
        );
        assert!(!e.backups.join("assists.ini.original").exists());
        assert_eq!(
            std::fs::read_to_string(e.docs.race_ini()).unwrap(),
            p.race_ini.to_ini_string()
        );
        assert_eq!(
            std::fs::read_to_string(e.docs.assists_ini()).unwrap(),
            p.assists_ini.to_ini_string()
        );
        assert_eq!(
            std::fs::read_to_string(e.ac.root.join("steam_appid.txt")).unwrap(),
            "244210"
        );

        std::fs::write(e.ac.root.join("steam_appid.txt"), "custom").unwrap();
        write_files(&p, &e.backups).unwrap();
        assert_eq!(
            std::fs::read_to_string(e.ac.root.join("steam_appid.txt")).unwrap(),
            "custom"
        );
    }

    #[test]
    fn acs_exe_prefers_pro() {
        let e = env();
        assert_eq!(acs_exe(&e.ac.root), e.ac.root.join("acs.exe"));
        std::fs::write(e.ac.root.join("acs_pro.exe"), b"").unwrap();
        assert_eq!(acs_exe(&e.ac.root), e.ac.root.join("acs_pro.exe"));
    }

    #[test]
    fn read_result_ignores_missing_and_stale_files() {
        let e = env();
        assert_eq!(
            read_result(&e.docs, SystemTime::now(), DriveMode::Practice, None).unwrap(),
            None
        );
        std::fs::create_dir_all(e.docs.out_dir()).unwrap();
        let before = SystemTime::now() - Duration::from_secs(5);
        std::fs::write(
            e.docs.race_out(),
            r#"{"players":[{"name":"P"}],"sessions":[{"type":1,"laps":[{"lap":0,"car":0,"time":99000}]}]}"#,
        )
        .unwrap();
        let fresh = read_result(&e.docs, before, DriveMode::Practice, None)
            .unwrap()
            .unwrap();
        assert_eq!(fresh.best_lap_ms, Some(99000));
        let later = SystemTime::now() + Duration::from_secs(3600);
        assert_eq!(
            read_result(&e.docs, later, DriveMode::Practice, None).unwrap(),
            None
        );
    }

    #[test]
    fn read_result_online_uses_the_local_drivers_slot() {
        let e = env();
        std::fs::create_dir_all(e.docs.out_dir()).unwrap();
        let before = SystemTime::now() - Duration::from_secs(5);
        std::fs::write(
            e.docs.race_out(),
            r#"{"players":[{"name":"Other"},{"name":"Me"}],"sessions":[{"type":3,"laps":[
                {"lap":0,"car":0,"time":70000},{"lap":0,"car":1,"time":90000}
            ],"raceResult":[0,1]}]}"#,
        )
        .unwrap();
        let mine = read_result(&e.docs, before, DriveMode::Race, Some("Me"))
            .unwrap()
            .unwrap();
        assert_eq!(mine.best_lap_ms, Some(90000));
        assert_eq!(mine.position, Some(2));
        // An unknown driver must not be handed slot 0's laps.
        assert_eq!(
            read_result(&e.docs, before, DriveMode::Race, Some("Nobody")).unwrap(),
            None
        );
    }

    #[test]
    fn log_tail_returns_last_lines() {
        let e = env();
        assert!(log_tail(&e.docs, 3).is_empty());
        std::fs::create_dir_all(e.docs.log_txt().parent().unwrap()).unwrap();
        std::fs::write(e.docs.log_txt(), "one\r\ntwo\r\nthree\r\nfour\r\n").unwrap();
        assert_eq!(log_tail(&e.docs, 2), vec!["three", "four"]);
    }

    #[test]
    fn prepare_online_writes_remote_section_and_skips_history() {
        let e = env();
        let req = JoinServerRequest {
            ip: "127.0.0.1".into(),
            http_port: 8081,
            udp_port: 9600,
            server_name: "Spa Cup".into(),
            track_id: "spa".into(),
            layout: String::new(),
            car_id: "ks_mazda_mx5_cup".into(),
            skin_id: "01_red".into(),
            password: "pw".into(),
        };
        let identity = OnlineIdentity {
            guid: "76561198000000001".into(),
            name: "Alice".into(),
        };
        let p = prepare_online(
            &e.ac.root,
            e.docs,
            &e.idx,
            &req,
            Some(&identity),
            &Assists::preset(crate::drive::AssistPreset::Default),
        )
        .unwrap();
        assert!(!p.record_history);
        assert!(p.local_driver.is_some());
        assert_eq!(p.race_ini.get("REMOTE", "ACTIVE"), Some("1"));
        assert_eq!(p.race_ini.get("REMOTE", "SERVER_IP"), Some("127.0.0.1"));
        assert_eq!(p.race_ini.get("REMOTE", "GUID"), Some("76561198000000001"));
        assert_eq!(p.race_ini.get("REMOTE", "NAME"), Some("Alice"));
        assert_eq!(p.race_ini.get("REMOTE", "PASSWORD"), Some("pw"));
        assert_eq!(p.race_ini.get("RACE", "MODEL"), Some("ks_mazda_mx5_cup"));
    }
}
