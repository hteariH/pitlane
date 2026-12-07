use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum AcRootCheck {
    Ok,
    NotFound,
    MissingAcs,
    MissingContent,
}

const AC_FOLDER: &str = "assettocorsa";
const DEFAULT_STEAM: &str = r"C:\Program Files (x86)\Steam";

pub fn check_root(path: &Path) -> AcRootCheck {
    if !path.is_dir() {
        AcRootCheck::NotFound
    } else if !path.join("acs.exe").is_file() {
        AcRootCheck::MissingAcs
    } else if !path.join("content").join("cars").is_dir() {
        AcRootCheck::MissingContent
    } else {
        AcRootCheck::Ok
    }
}

/// The saved game folder, if it is a valid install that can be scanned.
pub fn scannable_root(ac_root: Option<String>) -> Option<String> {
    ac_root.filter(|r| check_root(Path::new(r)) == AcRootCheck::Ok)
}

/// Steam stores some paths with forward slashes; use Windows separators throughout.
pub fn windows_path(raw: &str) -> PathBuf {
    PathBuf::from(raw.replace('/', r"\"))
}

/// Drops libraries that differ only in letter case (Windows paths are case-insensitive).
pub fn unique_libraries(libraries: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    libraries
        .into_iter()
        .filter(|lib| seen.insert(lib.to_string_lossy().to_lowercase()))
        .collect()
}

/// Extracts every `"path" "<value>"` pair from Steam's libraryfolders.vdf.
pub fn parse_library_paths(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| {
            let tokens: Vec<&str> = line
                .split('"')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .collect();
            match tokens.as_slice() {
                ["path", value] => Some(windows_path(&value.replace(r"\\", r"\"))),
                _ => None,
            }
        })
        .collect()
}

pub fn find_in_libraries(libraries: &[PathBuf]) -> Option<PathBuf> {
    libraries
        .iter()
        .map(|lib| lib.join("steamapps").join("common").join(AC_FOLDER))
        .find(|candidate| check_root(candidate) == AcRootCheck::Ok)
}

pub fn steam_path() -> PathBuf {
    let from_registry = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .and_then(|key| key.get_value::<String, _>("SteamPath"))
        .ok();
    windows_path(from_registry.as_deref().unwrap_or(DEFAULT_STEAM))
}

pub fn detect() -> Option<PathBuf> {
    let steam = steam_path();
    let mut libraries = vec![steam.clone()];
    if let Ok(vdf) = std::fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")) {
        libraries.extend(parse_library_paths(&vdf));
    }
    let found = find_in_libraries(&unique_libraries(libraries));
    log::info!("Assetto Corsa auto-detection: {found:?}");
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::FakeAc;

    const VDF: &str = r##""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"228980"		"0"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"apps"
		{
			"244210"		"0"
		}
	}
}"##;

    #[test]
    fn parses_library_paths_and_unescapes_backslashes() {
        // Compare as strings: Path equality collapses repeated separators on Windows,
        // which would hide a missing unescape.
        let paths: Vec<String> = parse_library_paths(VDF)
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            paths,
            vec![r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]
        );
    }

    fn strings(paths: &[PathBuf]) -> Vec<String> {
        paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn windows_path_turns_forward_slashes_into_backslashes() {
        assert_eq!(
            windows_path("c:/program files (x86)/steam")
                .to_string_lossy()
                .into_owned(),
            r"c:\program files (x86)\steam"
        );
        assert_eq!(
            windows_path(r"D:\SteamLibrary")
                .to_string_lossy()
                .into_owned(),
            r"D:\SteamLibrary"
        );
    }

    #[test]
    fn parsed_library_paths_use_backslashes() {
        let vdf = r#""path"		"E:/Games/Steam""#;
        assert_eq!(strings(&parse_library_paths(vdf)), vec![r"E:\Games\Steam"]);
    }

    #[test]
    fn library_list_drops_case_insensitive_duplicates() {
        let libs = unique_libraries(vec![
            windows_path("c:/program files (x86)/steam"),
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"D:\SteamLibrary"),
        ]);
        assert_eq!(
            strings(&libs),
            vec![r"c:\program files (x86)\steam", r"D:\SteamLibrary"]
        );
    }

    #[test]
    fn scannable_root_requires_a_valid_install() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::create(&tmp.path().join("ac")).unwrap();
        let good = ac.root.display().to_string();
        assert_eq!(scannable_root(Some(good.clone())), Some(good));
        assert_eq!(scannable_root(Some(tmp.path().display().to_string())), None);
        assert_eq!(scannable_root(None), None);
    }

    #[test]
    fn parse_ignores_garbage() {
        assert!(parse_library_paths("not a vdf at all").is_empty());
    }

    #[test]
    fn check_root_reports_each_problem() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(check_root(&tmp.path().join("nope")), AcRootCheck::NotFound);
        assert_eq!(check_root(tmp.path()), AcRootCheck::MissingAcs);
        std::fs::write(tmp.path().join("acs.exe"), b"").unwrap();
        assert_eq!(check_root(tmp.path()), AcRootCheck::MissingContent);
        let ac = FakeAc::create(&tmp.path().join("ac")).unwrap();
        assert_eq!(check_root(&ac.root), AcRootCheck::Ok);
    }

    #[test]
    fn finds_ac_in_second_library() {
        let tmp = tempfile::tempdir().unwrap();
        let lib1 = tmp.path().join("lib1");
        let lib2 = tmp.path().join("lib2");
        std::fs::create_dir_all(lib1.join("steamapps/common")).unwrap();
        let ac = FakeAc::create(&lib2.join("steamapps/common/assettocorsa")).unwrap();
        assert_eq!(find_in_libraries(&[lib1.clone(), lib2]), Some(ac.root));
        assert_eq!(find_in_libraries(&[lib1]), None);
    }
}
