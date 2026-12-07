pub mod car;
pub mod lenient_json;
pub mod track;

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Kunos,
    Mod,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Kunos => "kunos",
            Origin::Mod => "mod",
        }
    }

    pub fn parse(s: &str) -> Origin {
        if s == "kunos" {
            Origin::Kunos
        } else {
            Origin::Mod
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CarSpecs {
    pub bhp: Option<String>,
    pub torque: Option<String>,
    pub weight: Option<String>,
    pub topspeed: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SkinRecord {
    pub id: String,
    pub name: String,
    pub number: Option<String>,
    pub driver: Option<String>,
    pub preview: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct CarRecord {
    pub id: String,
    pub name: String,
    pub brand: Option<String>,
    pub class: Option<String>,
    pub tags: Vec<String>,
    pub specs: CarSpecs,
    pub year: Option<i32>,
    pub author: Option<String>,
    pub origin: Origin,
    pub has_problem: bool,
    pub dir: PathBuf,
    pub skins: Vec<SkinRecord>,
}

#[derive(Debug, Clone)]
pub struct TrackRecord {
    pub id: String,
    pub layout: String,
    pub name: String,
    pub country: Option<String>,
    pub city: Option<String>,
    pub length: Option<String>,
    pub pitboxes: Option<String>,
    pub tags: Vec<String>,
    pub author: Option<String>,
    pub origin: Origin,
    pub has_problem: bool,
    pub dir: PathBuf,
    pub preview: Option<PathBuf>,
    pub outline: Option<PathBuf>,
}

/// Official base-game Assetto Corsa car & track folder IDs that predate the `ks_` prefix
/// and omit `"author": "Kunos"` in their `ui_*.json` files. Kept sorted for binary search.
const KUNOS_BASE_IDS: &[&str] = &[
    "abarth500",
    "abarth500_s1",
    "alfa_romeo_giulietta_qv",
    "alfa_romeo_giulietta_qv_le",
    "bmw_1m",
    "bmw_1m_s3",
    "bmw_m3_e30",
    "bmw_m3_e30_drift",
    "bmw_m3_e30_dtm",
    "bmw_m3_e30_gra",
    "bmw_m3_e30_s1",
    "bmw_m3_e92",
    "bmw_m3_e92_drift",
    "bmw_m3_e92_s1",
    "bmw_m3_gt2",
    "bmw_z4",
    "bmw_z4_drift",
    "bmw_z4_gt3",
    "bmw_z4_s1",
    "drift",
    "ferrari_312t",
    "ferrari_458",
    "ferrari_458_gt2",
    "ferrari_458_s3",
    "ferrari_599xxevo",
    "ferrari_f40",
    "ferrari_f40_s3",
    "ferrari_laferrari",
    "imola",
    "ktm_xbow_r",
    "lotus_2_eleven",
    "lotus_2_eleven_gt4",
    "lotus_49",
    "lotus_98t",
    "lotus_elise_sc",
    "lotus_elise_sc_s1",
    "lotus_elise_sc_s2",
    "lotus_evora_gtc",
    "lotus_evora_gte",
    "lotus_evora_gte_carbon",
    "lotus_evora_gx",
    "lotus_evora_s",
    "lotus_evora_s_s2",
    "lotus_exige_240",
    "lotus_exige_240_s3",
    "lotus_exige_s",
    "lotus_exige_s_roadster",
    "lotus_exige_scura",
    "lotus_exige_v6_cup",
    "lotus_exos_125",
    "lotus_exos_125_s1",
    "magione",
    "mclaren_mp412c",
    "mclaren_mp412c_gt3",
    "mercedes_sls",
    "mercedes_sls_gt3",
    "monza",
    "mugello",
    "nurburgring",
    "p4-5_2011",
    "pagani_huayra",
    "pagani_zonda_r",
    "ruf_yellowbird",
    "shelby_cobra_427sc",
    "silverstone",
    "silverstone-international",
    "spa",
    "tatuusfa1",
    "trento-bondone",
    "vallelunga",
];

pub fn origin_of(id: &str, author: Option<&str>) -> Origin {
    let lower = id.to_ascii_lowercase();
    let kunos_author = author.is_some_and(|a| a.to_lowercase().contains("kunos"));
    if lower.starts_with("ks_")
        || kunos_author
        || KUNOS_BASE_IDS.binary_search(&lower.as_str()).is_ok()
    {
        Origin::Kunos
    } else {
        Origin::Mod
    }
}

/// Non-empty trimmed string; numbers are converted to text.
pub(crate) fn str_field(v: &Value, key: &str) -> Option<String> {
    match v.get(key)? {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub(crate) fn int_field(v: &Value, key: &str) -> Option<i32> {
    match v.get(key)? {
        Value::Number(n) => n.as_i64().and_then(|n| i32::try_from(n).ok()),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Tags without leading '#', trimmed, de-duplicated (order kept).
pub(crate) fn tags_field(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(Value::Array(items)) = v.get("tags") {
        for item in items {
            if let Value::String(s) = item {
                let tag = s.trim().trim_start_matches('#').trim().to_string();
                if !tag.is_empty() && !out.contains(&tag) {
                    out.push(tag);
                }
            }
        }
    }
    out
}

pub(crate) fn mtime_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn existing(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}

pub(crate) fn folder_name(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kunos_base_ids_are_sorted_and_recognized_without_author() {
        assert!(KUNOS_BASE_IDS.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(origin_of("abarth500", None), Origin::Kunos);
        assert_eq!(origin_of("ferrari_458", None), Origin::Kunos);
        assert_eq!(origin_of("spa", None), Origin::Kunos);
        assert_eq!(origin_of("trento-bondone", None), Origin::Kunos);
        assert_eq!(origin_of("ks_mazda_mx5_cup", None), Origin::Kunos);
        assert_eq!(origin_of("rss_formula_hybrid", None), Origin::Mod);
        assert_eq!(
            origin_of("custom_track", Some("Kunos Simulazioni")),
            Origin::Kunos
        );
    }
}
