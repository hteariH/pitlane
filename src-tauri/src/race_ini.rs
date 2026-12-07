use crate::drive::{Assists, DriveMode, DriveSetup, GripPreset};
use crate::ini::IniDoc;

pub const PLAYER_NAME: &str = "Player";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opponent {
    pub model: String,
    pub skin: String,
    pub name: String,
}

pub struct RaceIniInput<'a> {
    pub setup: &'a DriveSetup,
    pub car_id: &'a str,
    pub skin_id: &'a str,
    pub track_id: &'a str,
    pub opponents: &'a [Opponent],
    pub weather_coeff: f64,
}

/// 13:00 is 0°, every hour is 16° (08:00 = -80°, 18:00 = +80°).
pub fn sun_angle(time_minutes: u32) -> f64 {
    16.0 * (f64::from(time_minutes) * 60.0 - 46800.0) / 3600.0
}

pub fn road_temperature(time_minutes: u32, ambient: f64, weather_coeff: f64) -> f64 {
    let t = (f64::from(time_minutes) / 60.0 - 7.0) * 0.04167;
    let coeff = if weather_coeff == 0.0 {
        1.0
    } else {
        weather_coeff
    };
    let road = ambient
        * (1.0
            + 5.33332
                * coeff
                * (1.0 - t)
                * ((-6.0 * t).exp() * (6.0 * t).sin() + 0.25)
                * (0.9 * t).sin());
    road.clamp(0.0, 60.0)
}

/// SESSION_START, RANDOMNESS, LAP_GAIN, SESSION_TRANSFER.
pub fn grip_values(preset: GripPreset) -> [u32; 4] {
    match preset {
        GripPreset::Dusty => [86, 1, 30, 50],
        GripPreset::Old => [89, 3, 50, 80],
        GripPreset::Slow => [96, 1, 300, 80],
        GripPreset::Green => [95, 2, 132, 90],
        GripPreset::Fast => [98, 2, 700, 80],
        GripPreset::Optimum => [100, 0, 1, 100],
    }
}

fn flag(v: bool) -> u8 {
    u8::from(v)
}

/// Percent → multiplier text: 100 → "1", 150 → "1.5", 0 → "0".
fn ratio(percent: u32) -> String {
    format!("{}", f64::from(percent) / 100.0)
}

fn write_car(
    ini: &mut IniDoc,
    section: &str,
    model: &str,
    skin: &str,
    name: &str,
    ai_level: Option<u32>,
) {
    if ai_level.is_none() {
        ini.set(section, "SETUP", "");
        ini.set(section, "SKIN", skin);
        ini.set(section, "MODEL", model);
    } else {
        ini.set(section, "MODEL", model);
        ini.set(section, "SKIN", skin);
        ini.set(section, "SETUP", "");
    }
    ini.set(section, "MODEL_CONFIG", "");
    if let Some(level) = ai_level {
        ini.set(section, "AI_LEVEL", level);
        ini.set(section, "AI_AGGRESSION", 0);
    }
    ini.set(section, "BALLAST", 0);
    ini.set(section, "RESTRICTOR", 0);
    ini.set(section, "DRIVER_NAME", name);
    ini.set(section, "NATIONALITY", "");
    ini.set(section, "NATION_CODE", "");
}

fn write_session(ini: &mut IniDoc, s: &DriveSetup) {
    let (name, ty, duration, spawn) = match s.mode {
        DriveMode::Practice => ("Practice", 1, s.duration_minutes, "PIT"),
        DriveMode::Hotlap => ("Hotlap", 4, s.duration_minutes, "HOTLAP_START"),
        DriveMode::Drift => ("Drift Session", 6, s.duration_minutes, "PIT"),
        DriveMode::Race => ("Quick Race", 3, 0, "START"),
        DriveMode::TrackDay => ("Track Day", 1, 720, "PIT"),
    };
    ini.set("SESSION_0", "NAME", name);
    ini.set("SESSION_0", "TYPE", ty);
    ini.set("SESSION_0", "DURATION_MINUTES", duration);
    ini.set("SESSION_0", "SPAWN_SET", spawn);
    if s.mode == DriveMode::Race {
        ini.set("SESSION_0", "LAPS", s.race.laps);
        ini.set("SESSION_0", "STARTING_POSITION", s.race.grid_position);
    }
}

pub fn race_ini(input: &RaceIniInput) -> IniDoc {
    let s = input.setup;
    let opponents: &[Opponent] = if s.mode.has_opponents() {
        input.opponents
    } else {
        &[]
    };
    let mut ini = IniDoc::new();
    ini.set("HEADER", "VERSION", 2);

    ini.set("RACE", "TRACK", input.track_id);
    ini.set("RACE", "CONFIG_TRACK", &s.layout);
    ini.set("RACE", "MODEL", input.car_id);
    ini.set("RACE", "MODEL_CONFIG", "");
    ini.set("RACE", "SKIN", input.skin_id);
    ini.set("RACE", "CARS", opponents.len() + 1);
    ini.set("RACE", "AI_LEVEL", s.race.ai_level);
    ini.set("RACE", "FIXED_SETUP", 0);
    ini.set("RACE", "PENALTIES", 1);
    ini.set("RACE", "JUMP_START_PENALTY", 0);
    ini.set("RACE", "DRIFT_MODE", 0);
    if s.mode == DriveMode::Race {
        ini.set("RACE", "RACE_LAPS", s.race.laps);
    }

    write_car(&mut ini, "CAR_0", "-", input.skin_id, PLAYER_NAME, None);
    for (i, o) in opponents.iter().enumerate() {
        write_car(
            &mut ini,
            &format!("CAR_{}", i + 1),
            &o.model,
            &o.skin,
            &o.name,
            Some(s.race.ai_level),
        );
    }

    write_session(&mut ini, s);

    ini.set(
        "LIGHTING",
        "SUN_ANGLE",
        format!("{:.2}", sun_angle(s.conditions.time_minutes)),
    );
    ini.set("LIGHTING", "TIME_MULT", "1.0");
    ini.set("LIGHTING", "CLOUD_SPEED", "0.200");
    ini.set("WEATHER", "NAME", &s.conditions.weather);
    let ambient = f64::from(s.conditions.ambient_temp);
    ini.set("TEMPERATURE", "AMBIENT", s.conditions.ambient_temp);
    ini.set(
        "TEMPERATURE",
        "ROAD",
        format!(
            "{:.0}",
            road_temperature(s.conditions.time_minutes, ambient, input.weather_coeff)
        ),
    );
    let [start, randomness, lap_gain, transfer] = grip_values(s.conditions.grip);
    ini.set("DYNAMIC_TRACK", "SESSION_START", start);
    ini.set("DYNAMIC_TRACK", "RANDOMNESS", randomness);
    ini.set("DYNAMIC_TRACK", "LAP_GAIN", lap_gain);
    ini.set("DYNAMIC_TRACK", "SESSION_TRANSFER", transfer);
    ini.set("WIND", "SPEED_KMH_MIN", 0);
    ini.set("WIND", "SPEED_KMH_MAX", 0);
    ini.set("WIND", "DIRECTION_DEG", 0);

    let ghost = s.mode == DriveMode::Hotlap;
    ini.set("GHOST_CAR", "RECORDING", flag(ghost));
    ini.set("GHOST_CAR", "PLAYING", flag(ghost));
    ini.set("GHOST_CAR", "SECONDS_ADVANTAGE", 0);
    ini.set("GHOST_CAR", "LOAD", flag(ghost));
    ini.set("GHOST_CAR", "FILE", "");
    ini.set("GHOST_CAR", "ENABLED", 0);

    let (max_laps, starting_laps) = if matches!(
        s.mode,
        DriveMode::Practice | DriveMode::Race | DriveMode::TrackDay
    ) {
        (30, 0)
    } else {
        (1, 1)
    };
    ini.set("GROOVE", "VIRTUAL_LAPS", 10);
    ini.set("GROOVE", "MAX_LAPS", max_laps);
    ini.set("GROOVE", "STARTING_LAPS", starting_laps);

    ini.set("LAP_INVALIDATOR", "ALLOWED_TYRES_OUT", -1);
    ini.set("OPTIONS", "USE_MPH", 0);
    ini.set("REPLAY", "FILENAME", "");
    ini.set("REPLAY", "ACTIVE", 0);
    ini.set("REMOTE", "ACTIVE", 0);
    ini.set("RESTART", "ACTIVE", 0);
    ini.set("BENCHMARK", "ACTIVE", 0);
    ini
}

pub struct OnlineRaceIniInput<'a> {
    pub ip: &'a str,
    pub udp_port: u16,
    pub http_port: u16,
    pub server_name: &'a str,
    pub track_id: &'a str,
    pub layout: &'a str,
    pub car_id: &'a str,
    pub skin_id: &'a str,
    pub driver_name: &'a str,
    pub team: &'a str,
    pub guid: &'a str,
    pub password: &'a str,
}

/// Builds `race.ini` for joining a multiplayer server (`[REMOTE] ACTIVE=1`).
pub fn online_race_ini(input: &OnlineRaceIniInput) -> IniDoc {
    let mut ini = IniDoc::new();
    ini.set("HEADER", "VERSION", 2);

    ini.set("RACE", "TRACK", input.track_id);
    ini.set("RACE", "CONFIG_TRACK", input.layout);
    ini.set("RACE", "MODEL", input.car_id);
    ini.set("RACE", "MODEL_CONFIG", "");
    ini.set("RACE", "SKIN", input.skin_id);
    ini.set("RACE", "CARS", 1);
    ini.set("RACE", "FIXED_SETUP", 0);
    ini.set("RACE", "PENALTIES", 1);
    ini.set("RACE", "DRIFT_MODE", 0);

    write_car(
        &mut ini,
        "CAR_0",
        "-",
        input.skin_id,
        input.driver_name,
        None,
    );

    ini.set("REMOTE", "ACTIVE", 1);
    ini.set("REMOTE", "SERVER_IP", input.ip);
    ini.set("REMOTE", "SERVER_PORT", input.udp_port);
    ini.set("REMOTE", "SERVER_HTTP_PORT", input.http_port);
    ini.set("REMOTE", "SERVER_NAME", input.server_name);
    ini.set("REMOTE", "REQUESTED_CAR", input.car_id);
    ini.set("REMOTE", "NAME", input.driver_name);
    ini.set("REMOTE", "TEAM", input.team);
    ini.set("REMOTE", "GUID", input.guid);
    ini.set("REMOTE", "PASSWORD", input.password);

    ini.set("REPLAY", "FILENAME", "");
    ini.set("REPLAY", "ACTIVE", 0);
    ini.set("RESTART", "ACTIVE", 0);
    ini.set("BENCHMARK", "ACTIVE", 0);
    ini
}

pub fn assists_ini(a: &Assists) -> IniDoc {
    let mut ini = IniDoc::new();
    let s = "ASSISTS";
    ini.set(s, "IDEAL_LINE", flag(a.ideal_line));
    ini.set(s, "AUTO_BLIP", flag(a.auto_blip));
    ini.set(s, "STABILITY_CONTROL", a.stability_control);
    ini.set(s, "AUTO_BRAKE", flag(a.auto_brake));
    ini.set(s, "AUTO_SHIFTER", flag(a.auto_shifter));
    ini.set(s, "ABS", a.abs.ini_value());
    ini.set(s, "TRACTION_CONTROL", a.traction_control.ini_value());
    ini.set(s, "AUTO_CLUTCH", flag(a.auto_clutch));
    ini.set(s, "VISUALDAMAGE", flag(a.visual_damage));
    ini.set(s, "DAMAGE", a.damage);
    ini.set(s, "FUEL_RATE", ratio(a.fuel_rate));
    ini.set(s, "TYRE_WEAR", ratio(a.tyre_wear));
    ini.set(s, "TYRE_BLANKETS", flag(a.tyre_blankets));
    ini.set(s, "SLIPSTREAM", ratio(a.slipstream));
    ini
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::{AssistPreset, RaceOptions};

    fn input<'a>(setup: &'a DriveSetup, opponents: &'a [Opponent]) -> RaceIniInput<'a> {
        RaceIniInput {
            setup,
            car_id: "ks_mazda_mx5_cup",
            skin_id: "00_red",
            track_id: "spa",
            opponents,
            weather_coeff: 1.0,
        }
    }

    #[test]
    fn sun_angle_and_road_temperature() {
        assert_eq!(sun_angle(13 * 60), 0.0);
        assert_eq!(sun_angle(8 * 60), -80.0);
        assert_eq!(sun_angle(18 * 60), 80.0);
        assert_eq!(sun_angle(14 * 60), 16.0);
        assert_eq!(road_temperature(14 * 60, 26.0, 1.0).round(), 37.0);
        assert!(road_temperature(14 * 60, 26.0, 0.6) < road_temperature(14 * 60, 26.0, 1.0));
        assert_eq!(road_temperature(14 * 60, 0.0, 1.0), 0.0);
        assert!(road_temperature(14 * 60, 36.0, 3.0) <= 60.0);
    }

    #[test]
    fn grip_presets() {
        assert_eq!(grip_values(GripPreset::Dusty), [86, 1, 30, 50]);
        assert_eq!(grip_values(GripPreset::Green), [95, 2, 132, 90]);
        assert_eq!(grip_values(GripPreset::Optimum), [100, 0, 1, 100]);
    }

    #[test]
    fn practice_race_ini_golden() {
        let setup = DriveSetup::default().normalized();
        let text = race_ini(&input(&setup, &[]))
            .to_ini_string()
            .replace("\r\n", "\n");
        assert_eq!(
            text,
            r"[HEADER]
VERSION=2

[RACE]
TRACK=spa
CONFIG_TRACK=
MODEL=ks_mazda_mx5_cup
MODEL_CONFIG=
SKIN=00_red
CARS=1
AI_LEVEL=90
FIXED_SETUP=0
PENALTIES=1
JUMP_START_PENALTY=0
DRIFT_MODE=0

[CAR_0]
SETUP=
SKIN=00_red
MODEL=-
MODEL_CONFIG=
BALLAST=0
RESTRICTOR=0
DRIVER_NAME=Player
NATIONALITY=
NATION_CODE=

[SESSION_0]
NAME=Practice
TYPE=1
DURATION_MINUTES=60
SPAWN_SET=PIT

[LIGHTING]
SUN_ANGLE=16.00
TIME_MULT=1.0
CLOUD_SPEED=0.200

[WEATHER]
NAME=3_clear

[TEMPERATURE]
AMBIENT=26
ROAD=37

[DYNAMIC_TRACK]
SESSION_START=100
RANDOMNESS=0
LAP_GAIN=1
SESSION_TRANSFER=100

[WIND]
SPEED_KMH_MIN=0
SPEED_KMH_MAX=0
DIRECTION_DEG=0

[GHOST_CAR]
RECORDING=0
PLAYING=0
SECONDS_ADVANTAGE=0
LOAD=0
FILE=
ENABLED=0

[GROOVE]
VIRTUAL_LAPS=10
MAX_LAPS=30
STARTING_LAPS=0

[LAP_INVALIDATOR]
ALLOWED_TYRES_OUT=-1

[OPTIONS]
USE_MPH=0

[REPLAY]
FILENAME=
ACTIVE=0

[REMOTE]
ACTIVE=0

[RESTART]
ACTIVE=0

[BENCHMARK]
ACTIVE=0

"
        );
    }

    #[test]
    fn race_with_opponents() {
        let setup = DriveSetup {
            mode: DriveMode::Race,
            layout: "gp".into(),
            race: RaceOptions {
                laps: 12,
                opponents: 2,
                ai_level: 95,
                grid_position: 3,
            },
            ..DriveSetup::default()
        }
        .normalized();
        let opponents = vec![
            Opponent {
                model: "ks_mazda_mx5_cup".into(),
                skin: "01_blue".into(),
                name: "AI 1".into(),
            },
            Opponent {
                model: "ks_mazda_mx5_cup".into(),
                skin: "02_green".into(),
                name: "AI 2".into(),
            },
        ];
        let ini = race_ini(&input(&setup, &opponents));
        assert_eq!(ini.get("RACE", "CONFIG_TRACK"), Some("gp"));
        assert_eq!(ini.get("RACE", "CARS"), Some("3"));
        assert_eq!(ini.get("RACE", "AI_LEVEL"), Some("95"));
        assert_eq!(ini.get("RACE", "RACE_LAPS"), Some("12"));
        assert_eq!(ini.get("SESSION_0", "NAME"), Some("Quick Race"));
        assert_eq!(ini.get("SESSION_0", "TYPE"), Some("3"));
        assert_eq!(ini.get("SESSION_0", "LAPS"), Some("12"));
        assert_eq!(ini.get("SESSION_0", "STARTING_POSITION"), Some("3"));
        assert_eq!(ini.get("SESSION_0", "SPAWN_SET"), Some("START"));
        assert_eq!(ini.get("SESSION_0", "DURATION_MINUTES"), Some("0"));
        assert_eq!(ini.get("CAR_2", "SKIN"), Some("02_green"));
        assert_eq!(ini.get("CAR_2", "DRIVER_NAME"), Some("AI 2"));
        assert_eq!(ini.get("CAR_2", "AI_LEVEL"), Some("95"));
        assert_eq!(ini.get("CAR_1", "MODEL"), Some("ks_mazda_mx5_cup"));
    }

    #[test]
    fn modes_without_opponents_ignore_them() {
        let opponents = vec![Opponent {
            model: "x".into(),
            skin: "y".into(),
            name: "AI 1".into(),
        }];
        for (mode, name, ty, spawn) in [
            (DriveMode::Hotlap, "Hotlap", "4", "HOTLAP_START"),
            (DriveMode::Drift, "Drift Session", "6", "PIT"),
            (DriveMode::Practice, "Practice", "1", "PIT"),
        ] {
            let setup = DriveSetup {
                mode,
                duration_minutes: 30,
                ..DriveSetup::default()
            }
            .normalized();
            let ini = race_ini(&input(&setup, &opponents));
            assert_eq!(ini.get("RACE", "CARS"), Some("1"), "{mode:?}");
            assert!(ini.get("CAR_1", "MODEL").is_none(), "{mode:?}");
            assert_eq!(ini.get("SESSION_0", "NAME"), Some(name));
            assert_eq!(ini.get("SESSION_0", "TYPE"), Some(ty));
            assert_eq!(ini.get("SESSION_0", "SPAWN_SET"), Some(spawn));
            assert_eq!(ini.get("SESSION_0", "DURATION_MINUTES"), Some("30"));
        }
        let hotlap = race_ini(&input(
            &DriveSetup {
                mode: DriveMode::Hotlap,
                ..DriveSetup::default()
            },
            &[],
        ));
        assert_eq!(hotlap.get("GHOST_CAR", "PLAYING"), Some("1"));
        assert_eq!(hotlap.get("GROOVE", "MAX_LAPS"), Some("1"));
    }

    #[test]
    fn track_day_has_opponents_and_fixed_duration() {
        let setup = DriveSetup {
            mode: DriveMode::TrackDay,
            race: RaceOptions {
                opponents: 1,
                ..RaceOptions::default()
            },
            ..DriveSetup::default()
        }
        .normalized();
        let opponents = vec![Opponent {
            model: "m".into(),
            skin: "s".into(),
            name: "AI 1".into(),
        }];
        let ini = race_ini(&input(&setup, &opponents));
        assert_eq!(ini.get("SESSION_0", "NAME"), Some("Track Day"));
        assert_eq!(ini.get("SESSION_0", "DURATION_MINUTES"), Some("720"));
        assert_eq!(ini.get("RACE", "CARS"), Some("2"));
        assert!(ini.get("RACE", "RACE_LAPS").is_none());
        assert!(ini.get("SESSION_0", "STARTING_POSITION").is_none());
    }

    #[test]
    fn conditions_are_written() {
        let mut setup = DriveSetup::default();
        setup.conditions.time_minutes = 9 * 60 + 30;
        setup.conditions.ambient_temp = 18;
        setup.conditions.weather = "7_heavy_clouds".into();
        setup.conditions.grip = GripPreset::Fast;
        let ini = race_ini(&RaceIniInput {
            weather_coeff: 0.6,
            ..input(&setup.normalized(), &[])
        });
        assert_eq!(ini.get("LIGHTING", "SUN_ANGLE"), Some("-56.00"));
        assert_eq!(ini.get("WEATHER", "NAME"), Some("7_heavy_clouds"));
        assert_eq!(ini.get("TEMPERATURE", "AMBIENT"), Some("18"));
        assert_eq!(ini.get("DYNAMIC_TRACK", "LAP_GAIN"), Some("700"));
    }

    #[test]
    fn assists_ini_values() {
        let easy = assists_ini(&Assists::preset(AssistPreset::Easy));
        assert_eq!(easy.get("ASSISTS", "ABS"), Some("2"));
        assert_eq!(easy.get("ASSISTS", "IDEAL_LINE"), Some("1"));
        assert_eq!(easy.get("ASSISTS", "FUEL_RATE"), Some("0"));
        assert_eq!(easy.get("ASSISTS", "STABILITY_CONTROL"), Some("50"));
        let mut custom = Assists::preset(AssistPreset::Pro);
        custom.tyre_wear = 150;
        let ini = assists_ini(&custom);
        assert_eq!(ini.get("ASSISTS", "TYRE_WEAR"), Some("1.5"));
        assert_eq!(ini.get("ASSISTS", "SLIPSTREAM"), Some("1"));
        assert_eq!(ini.get("ASSISTS", "DAMAGE"), Some("100"));
        assert_eq!(ini.get("ASSISTS", "TRACTION_CONTROL"), Some("1"));
        assert_eq!(ini.get("ASSISTS", "AUTO_CLUTCH"), Some("0"));
        assert_eq!(ini.section_names(), vec!["ASSISTS"],);
    }

    #[test]
    fn online_race_ini_sets_remote_section() {
        let ini = online_race_ini(&OnlineRaceIniInput {
            ip: "127.0.0.1",
            udp_port: 9600,
            http_port: 8081,
            server_name: "Spa Track Day",
            track_id: "ks_nordschleife",
            layout: "endurance",
            car_id: "ks_mazda_mx5_cup",
            skin_id: "01_red",
            driver_name: "Alice",
            team: "",
            guid: "76561198000000001",
            password: "secret",
        });
        assert_eq!(ini.get("REMOTE", "ACTIVE"), Some("1"));
        assert_eq!(ini.get("REMOTE", "SERVER_IP"), Some("127.0.0.1"));
        assert_eq!(ini.get("REMOTE", "SERVER_PORT"), Some("9600"));
        assert_eq!(ini.get("REMOTE", "SERVER_HTTP_PORT"), Some("8081"));
        assert_eq!(ini.get("REMOTE", "REQUESTED_CAR"), Some("ks_mazda_mx5_cup"));
        assert_eq!(ini.get("REMOTE", "GUID"), Some("76561198000000001"));
        assert_eq!(ini.get("REMOTE", "PASSWORD"), Some("secret"));
        assert_eq!(ini.get("RACE", "TRACK"), Some("ks_nordschleife"));
        assert_eq!(ini.get("RACE", "CONFIG_TRACK"), Some("endurance"));
        assert_eq!(ini.get("CAR_0", "SKIN"), Some("01_red"));
        assert_eq!(ini.get("CAR_0", "DRIVER_NAME"), Some("Alice"));

        // Control characters in remote metadata cannot inject INI keys or sections.
        let hostile = online_race_ini(&OnlineRaceIniInput {
            ip: "127.0.0.1",
            udp_port: 9600,
            http_port: 8081,
            server_name: "Fun\r\nSERVER_IP=evil.host\r\n[REPLAY]\r\nACTIVE=1",
            track_id: "spa",
            layout: "",
            car_id: "ks_mazda_mx5_cup",
            skin_id: "01_red",
            driver_name: "Alice\nBob",
            team: "",
            guid: "76561198000000001",
            password: "pw\r\nEXTRA=1",
        });
        let parsed = IniDoc::parse(&hostile.to_ini_string());
        assert_eq!(parsed.get("REMOTE", "SERVER_IP"), Some("127.0.0.1"));
        assert_eq!(parsed.get("REPLAY", "ACTIVE"), Some("0"));
        assert_eq!(parsed.get("REMOTE", "EXTRA"), None);
    }
}
