use std::path::Path;

use serde::Serialize;

use crate::ini::IniDoc;
use crate::mods::is_plain_name;

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WeatherInfo {
    pub id: String,
    pub name: String,
    pub temperature_coeff: f64,
}

fn read_weather(dir: &Path) -> Option<WeatherInfo> {
    let bytes = std::fs::read(dir.join("weather.ini")).ok()?;
    let ini = IniDoc::parse(&String::from_utf8_lossy(&bytes));
    let id = dir.file_name()?.to_string_lossy().into_owned();
    let name = ini
        .get("LAUNCHER", "NAME")
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map_or_else(|| id.clone(), str::to_string);
    let temperature_coeff = ini
        .get("LAUNCHER", "TEMPERATURE_COEFF")
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(1.0);
    Some(WeatherInfo {
        id,
        name,
        temperature_coeff,
    })
}

pub fn list_weathers(ac_root: &Path) -> Vec<WeatherInfo> {
    let Ok(entries) = std::fs::read_dir(ac_root.join("content").join("weather")) else {
        return Vec::new();
    };
    let mut list: Vec<WeatherInfo> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter_map(|p| read_weather(&p))
        .collect();
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

pub fn find(ac_root: &Path, id: &str) -> Option<WeatherInfo> {
    // `id` comes from the UI / saved presets; never let it escape `content/weather`.
    if !is_plain_name(id) {
        return None;
    }
    read_weather(&ac_root.join("content").join("weather").join(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::FakeAc;

    #[test]
    fn lists_sample_weathers_sorted() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(tmp.path()).unwrap();
        let list = list_weathers(&ac.root);
        assert_eq!(
            list,
            vec![
                WeatherInfo {
                    id: "3_clear".into(),
                    name: "Clear".into(),
                    temperature_coeff: 1.0
                },
                WeatherInfo {
                    id: "7_heavy_clouds".into(),
                    name: "Heavy Clouds".into(),
                    temperature_coeff: 0.6
                },
            ]
        );
        assert_eq!(
            find(&ac.root, "7_heavy_clouds").unwrap().name,
            "Heavy Clouds"
        );
        assert!(find(&ac.root, "nope").is_none());
    }

    #[test]
    fn find_rejects_ids_that_escape_the_weather_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(tmp.path()).unwrap();
        // `content/weather/../weather/3_clear` would resolve to a real weather folder.
        for bad in [
            "",
            ".",
            "..",
            "../weather/3_clear",
            "..\\weather\\3_clear",
            "C:3_clear",
        ] {
            assert!(find(&ac.root, bad).is_none(), "{bad}");
        }
        assert!(find(&ac.root, "3_clear").is_some());
    }

    #[test]
    fn falls_back_for_missing_values_and_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::create(tmp.path()).unwrap();
        assert!(list_weathers(&ac.root).is_empty());
        ac.weather("odd", "", "not a number").unwrap();
        std::fs::create_dir_all(ac.root.join("content/weather/no_ini")).unwrap();
        assert_eq!(
            list_weathers(&ac.root),
            vec![WeatherInfo {
                id: "odd".into(),
                name: "odd".into(),
                temperature_coeff: 1.0
            }]
        );
    }
}
