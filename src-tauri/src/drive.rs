use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::userdb::{kv_get, kv_set};

pub const TIME_MIN: u32 = 8 * 60;
pub const TIME_MAX: u32 = 18 * 60;
pub const TEMP_MAX: u32 = 36;
pub const MAX_OPPONENTS: u32 = 31;
pub const DURATION_MAX: u32 = 720;
const SETUP_KEY: &str = "drive.setup";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum DriveMode {
    Practice,
    Hotlap,
    Race,
    TrackDay,
    Drift,
}

impl DriveMode {
    pub fn as_str(self) -> &'static str {
        match self {
            DriveMode::Practice => "practice",
            DriveMode::Hotlap => "hotlap",
            DriveMode::Race => "race",
            DriveMode::TrackDay => "trackDay",
            DriveMode::Drift => "drift",
        }
    }

    pub fn has_opponents(self) -> bool {
        matches!(self, DriveMode::Race | DriveMode::TrackDay)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum GripPreset {
    Dusty,
    Old,
    Slow,
    Green,
    Fast,
    Optimum,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum AssistLevel {
    Off,
    Factory,
    On,
}

impl AssistLevel {
    pub fn ini_value(self) -> u8 {
        match self {
            AssistLevel::Off => 0,
            AssistLevel::Factory => 1,
            AssistLevel::On => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum AssistPreset {
    Pro,
    Default,
    Easy,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Assists {
    pub ideal_line: bool,
    pub auto_blip: bool,
    pub stability_control: u32,
    pub auto_brake: bool,
    pub auto_shifter: bool,
    pub abs: AssistLevel,
    pub traction_control: AssistLevel,
    pub auto_clutch: bool,
    pub visual_damage: bool,
    pub damage: u32,
    pub fuel_rate: u32,
    pub tyre_wear: u32,
    pub tyre_blankets: bool,
    pub slipstream: u32,
}

impl Assists {
    pub fn preset(preset: AssistPreset) -> Assists {
        let default = Assists {
            ideal_line: false,
            auto_blip: true,
            stability_control: 0,
            auto_brake: false,
            auto_shifter: false,
            abs: AssistLevel::Factory,
            traction_control: AssistLevel::Factory,
            auto_clutch: true,
            visual_damage: true,
            damage: 50,
            fuel_rate: 100,
            tyre_wear: 100,
            tyre_blankets: true,
            slipstream: 100,
        };
        match preset {
            AssistPreset::Default | AssistPreset::Custom => default,
            AssistPreset::Pro => Assists {
                auto_blip: false,
                auto_clutch: false,
                damage: 100,
                ..default
            },
            AssistPreset::Easy => Assists {
                ideal_line: true,
                stability_control: 50,
                auto_shifter: true,
                abs: AssistLevel::On,
                traction_control: AssistLevel::On,
                damage: 0,
                fuel_rate: 0,
                tyre_wear: 0,
                ..default
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Conditions {
    pub time_minutes: u32,
    pub ambient_temp: u32,
    pub weather: String,
    pub grip: GripPreset,
}

impl Default for Conditions {
    fn default() -> Self {
        Self {
            time_minutes: 14 * 60,
            ambient_temp: 26,
            weather: "3_clear".into(),
            grip: GripPreset::Optimum,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RaceOptions {
    pub laps: u32,
    pub opponents: u32,
    pub ai_level: u32,
    pub grid_position: u32,
}

impl Default for RaceOptions {
    fn default() -> Self {
        Self {
            laps: 5,
            opponents: 7,
            ai_level: 90,
            grid_position: 8,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DriveSetup {
    pub car_id: Option<String>,
    pub skin_id: Option<String>,
    pub track_id: Option<String>,
    pub layout: String,
    pub mode: DriveMode,
    pub duration_minutes: u32,
    pub conditions: Conditions,
    pub race: RaceOptions,
    pub assist_preset: AssistPreset,
    pub assists: Assists,
}

impl Default for DriveSetup {
    fn default() -> Self {
        Self {
            car_id: None,
            skin_id: None,
            track_id: None,
            layout: String::new(),
            mode: DriveMode::Practice,
            duration_minutes: 60,
            conditions: Conditions::default(),
            race: RaceOptions::default(),
            assist_preset: AssistPreset::Default,
            assists: Assists::preset(AssistPreset::Default),
        }
    }
}

impl DriveSetup {
    pub fn normalized(mut self) -> DriveSetup {
        let c = &mut self.conditions;
        c.time_minutes = c.time_minutes.clamp(TIME_MIN, TIME_MAX);
        c.ambient_temp = c.ambient_temp.min(TEMP_MAX);
        self.duration_minutes = self.duration_minutes.clamp(1, DURATION_MAX);
        let r = &mut self.race;
        r.laps = r.laps.clamp(1, 999);
        r.opponents = r.opponents.min(MAX_OPPONENTS);
        r.ai_level = r.ai_level.clamp(70, 100);
        r.grid_position = r.grid_position.clamp(1, r.opponents + 1);
        let a = &mut self.assists;
        a.stability_control = a.stability_control.min(100);
        a.damage = a.damage.min(100);
        a.fuel_rate = a.fuel_rate.min(500);
        a.tyre_wear = a.tyre_wear.min(500);
        a.slipstream = a.slipstream.min(500);
        self
    }

    pub fn effective_assists(&self) -> Assists {
        match self.assist_preset {
            AssistPreset::Custom => self.assists.clone(),
            preset => Assists::preset(preset),
        }
    }
}

pub fn load(conn: &Connection) -> Result<DriveSetup, AppError> {
    let Some(json) = kv_get(conn, SETUP_KEY)? else {
        return Ok(DriveSetup::default());
    };
    match serde_json::from_str::<DriveSetup>(&json) {
        Ok(setup) => Ok(setup.normalized()),
        Err(e) => {
            log::warn!("stored drive setup is unreadable, using defaults: {e}");
            Ok(DriveSetup::default())
        }
    }
}

pub fn save(conn: &Connection, setup: &DriveSetup) -> Result<(), AppError> {
    kv_set(conn, SETUP_KEY, &serde_json::to_string(setup)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::userdb::open_in_memory;

    #[test]
    fn defaults() {
        let s = DriveSetup::default();
        assert_eq!(s.car_id, None);
        assert_eq!(s.mode, DriveMode::Practice);
        assert_eq!(s.duration_minutes, 60);
        assert_eq!(
            s.conditions,
            Conditions {
                time_minutes: 840,
                ambient_temp: 26,
                weather: "3_clear".into(),
                grip: GripPreset::Optimum
            }
        );
        assert_eq!(
            s.race,
            RaceOptions {
                laps: 5,
                opponents: 7,
                ai_level: 90,
                grid_position: 8
            }
        );
        assert_eq!(s.assist_preset, AssistPreset::Default);
        assert_eq!(s.assists, Assists::preset(AssistPreset::Default));
    }

    #[test]
    fn presets_differ_and_custom_uses_stored_values() {
        let pro = Assists::preset(AssistPreset::Pro);
        let easy = Assists::preset(AssistPreset::Easy);
        assert!(!pro.auto_clutch && !pro.ideal_line && pro.damage == 100);
        assert_eq!(pro.abs, AssistLevel::Factory);
        assert!(easy.ideal_line && easy.auto_shifter && easy.damage == 0 && easy.fuel_rate == 0);
        assert_eq!(easy.traction_control, AssistLevel::On);
        assert_eq!(
            Assists::preset(AssistPreset::Custom),
            Assists::preset(AssistPreset::Default)
        );

        let mut s = DriveSetup::default();
        s.assists.damage = 13;
        assert_eq!(s.effective_assists().damage, 50);
        s.assist_preset = AssistPreset::Custom;
        assert_eq!(s.effective_assists().damage, 13);
    }

    #[test]
    fn normalized_clamps_ranges() {
        let mut s = DriveSetup::default();
        s.conditions.time_minutes = 5;
        s.conditions.ambient_temp = 99;
        s.duration_minutes = 0;
        s.race = RaceOptions {
            laps: 0,
            opponents: 99,
            ai_level: 10,
            grid_position: 0,
        };
        s.assists.fuel_rate = 9999;
        s.assists.stability_control = 101;
        let n = s.normalized();
        assert_eq!(n.conditions.time_minutes, TIME_MIN);
        assert_eq!(n.conditions.ambient_temp, TEMP_MAX);
        assert_eq!(n.duration_minutes, 1);
        assert_eq!(
            n.race,
            RaceOptions {
                laps: 1,
                opponents: MAX_OPPONENTS,
                ai_level: 70,
                grid_position: 1
            }
        );
        assert_eq!(n.assists.fuel_rate, 500);
        assert_eq!(n.assists.stability_control, 100);

        let mut s = DriveSetup::default();
        s.race.opponents = 2;
        s.race.grid_position = 9;
        assert_eq!(s.normalized().race.grid_position, 3);
    }

    #[test]
    fn serialized_names_are_stable() {
        let json = serde_json::to_value(DriveSetup {
            mode: DriveMode::TrackDay,
            ..DriveSetup::default()
        })
        .unwrap();
        assert_eq!(json["mode"], "trackDay");
        assert_eq!(json["carId"], serde_json::Value::Null);
        assert_eq!(json["conditions"]["timeMinutes"], 840);
        assert_eq!(json["race"]["gridPosition"], 8);
        assert_eq!(json["assistPreset"], "default");
        assert_eq!(json["assists"]["tractionControl"], "factory");
        assert_eq!(json["conditions"]["grip"], "optimum");
    }

    #[test]
    fn load_save_round_trip_and_fallbacks() {
        let conn = open_in_memory().unwrap();
        assert_eq!(load(&conn).unwrap(), DriveSetup::default());
        let s = DriveSetup {
            car_id: Some("ks_mazda_mx5_cup".into()),
            track_id: Some("spa".into()),
            mode: DriveMode::Race,
            ..DriveSetup::default()
        };
        save(&conn, &s).unwrap();
        assert_eq!(load(&conn).unwrap(), s);
        kv_set(&conn, "drive.setup", "{broken").unwrap();
        assert_eq!(load(&conn).unwrap(), DriveSetup::default());
    }
}
