//! First-run environment check: the pieces Assetto Corsa needs around the game folder itself.
//!
//! Everything here is advisory. Pitlane shows the result on the setup screen but never blocks on it:
//! Steam can be installed elsewhere, and the Visual C++ runtime is also bundled by some game installs.

use std::path::Path;

use serde::Serialize;

use crate::ac_detect;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EnvCheck {
    /// Steam's client is installed (its `steam.exe` exists in the Steam folder).
    pub steam: bool,
    /// The 32-bit Visual C++ 2015-2022 runtime that `acs.exe` links against is installed.
    pub vc_redist: bool,
}

/// Registry keys (under `HKEY_LOCAL_MACHINE`) holding the x86 Visual C++ 2015-2022 runtime.
/// 32-bit runtimes register under `WOW6432Node` on 64-bit Windows and directly on 32-bit Windows.
const VC_REDIST_KEYS: [&str; 2] = [
    r"SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\x86",
    r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x86",
];

pub fn steam_installed(steam_dir: &Path) -> bool {
    steam_dir.join("steam.exe").is_file()
}

/// `read_installed` returns the `Installed` DWORD of a runtime key, or `None` when it is absent.
pub fn vc_redist_installed(read_installed: impl Fn(&str) -> Option<u32>) -> bool {
    VC_REDIST_KEYS
        .iter()
        .any(|key| read_installed(key) == Some(1))
}

fn read_installed_flag(key: &str) -> Option<u32> {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(key)
        .and_then(|k| k.get_value::<u32, _>("Installed"))
        .ok()
}

pub fn check() -> EnvCheck {
    let result = EnvCheck {
        steam: steam_installed(&ac_detect::steam_path()),
        vc_redist: vc_redist_installed(read_installed_flag),
    };
    log::info!("environment check: {result:?}");
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_needs_its_client_executable() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!steam_installed(dir.path()));
        assert!(!steam_installed(&dir.path().join("missing")));
        std::fs::create_dir(dir.path().join("steam.exe")).unwrap();
        assert!(
            !steam_installed(dir.path()),
            "a folder named steam.exe is not Steam"
        );
        std::fs::remove_dir(dir.path().join("steam.exe")).unwrap();
        std::fs::write(dir.path().join("steam.exe"), b"MZ").unwrap();
        assert!(steam_installed(dir.path()));
    }

    #[test]
    fn vc_redist_is_found_under_either_registry_view() {
        assert!(vc_redist_installed(
            |k| (k == VC_REDIST_KEYS[0]).then_some(1)
        ));
        assert!(vc_redist_installed(
            |k| (k == VC_REDIST_KEYS[1]).then_some(1)
        ));
    }

    #[test]
    fn vc_redist_requires_the_installed_flag_to_be_one() {
        assert!(!vc_redist_installed(|_| None));
        assert!(!vc_redist_installed(|_| Some(0)));
        // A leftover key with Installed = 0 does not hide a real install in the other view.
        assert!(vc_redist_installed(|k| Some(u32::from(
            k == VC_REDIST_KEYS[1]
        ))));
    }
}
