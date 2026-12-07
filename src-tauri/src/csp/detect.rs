//! Detects installed CSP version/build from `<AC root>/extension/config/data_manifest.ini`
//! and enumerates rollback snapshots from `%APPDATA%\Pitlane\backups\csp`.

use std::path::{Path, PathBuf};

use crate::ini::IniDoc;
use crate::mods::is_plain_name;
use crate::mods::manage::DISABLED_DIR;

use super::{
    CspBackup, CspInfo, DISABLED_CSP_SUBDIR, DWRITE_DLL, DWRITE_DLL_DISABLED_EXT, EXTENSION_DIR,
};

pub const BACKUP_META_FILE: &str = "meta.json";

pub fn pitlane_disabled_dll(ac_root: &Path) -> PathBuf {
    ac_root
        .join(DISABLED_DIR)
        .join(DISABLED_CSP_SUBDIR)
        .join(DWRITE_DLL)
}

/// Parses `(version, build)` from CSP's `extension/config/data_manifest.ini`.
pub fn read_manifest_version(extension_dir: &Path) -> (Option<String>, Option<u32>) {
    let manifest = extension_dir.join("config").join("data_manifest.ini");
    let Ok(bytes) = std::fs::read(&manifest) else {
        return (None, None);
    };
    let text = String::from_utf8_lossy(&bytes);
    parse_manifest_version(&text)
}

pub fn parse_manifest_version(ini_text: &str) -> (Option<String>, Option<u32>) {
    let doc = IniDoc::parse(ini_text);
    let version = doc
        .get("VERSION", "SHADERS_PATCH")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let build = doc
        .get("VERSION", "SHADERS_PATCH_BUILD")
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|&v| v > 0);
    (version, build)
}

/// True if `path` is a symlink or (on Windows) an NTFS reparse point / junction.
pub fn is_reparse_or_symlink(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

/// Lists saved CSP snapshots newest-first.
pub fn list_backups(backups_dir: &Path) -> Vec<CspBackup> {
    let Ok(entries) = std::fs::read_dir(backups_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Some(dir_name) = entry.file_name().to_str().map(ToString::to_string) else {
            continue;
        };
        if !is_plain_name(&dir_name) {
            continue;
        }
        let path = entry.path();
        if is_reparse_or_symlink(&path) || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let meta_path = path.join(BACKUP_META_FILE);
        if is_reparse_or_symlink(&meta_path) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&meta_path) else {
            continue;
        };
        if let Ok(mut backup) = serde_json::from_slice::<CspBackup>(&bytes) {
            backup.id = dir_name;
            out.push(backup);
        }
    }
    out.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    out
}

/// Inspects the AC installation without enumerating rollback backups (fast path for Online checks).
pub fn detect_installed(ac_root: &Path) -> CspInfo {
    let dwrite = ac_root.join(DWRITE_DLL);
    let disabled_pitlane = pitlane_disabled_dll(ac_root);
    let disabled_ext = ac_root.join(DWRITE_DLL_DISABLED_EXT);
    let extension = ac_root.join(EXTENSION_DIR);

    let has_active_dll = dwrite.is_file();
    let has_pitlane_disabled = disabled_pitlane.is_file();
    let has_ext_disabled = disabled_ext.is_file();
    let has_extension = extension.is_dir();

    let installed = has_active_dll || has_pitlane_disabled || has_ext_disabled || has_extension;
    let enabled = has_active_dll && has_extension;
    let disabled_externally = !has_active_dll && !has_pitlane_disabled && has_ext_disabled;

    let (version, build) = if has_extension {
        read_manifest_version(&extension)
    } else {
        (None, None)
    };

    CspInfo {
        installed,
        enabled,
        version,
        build,
        disabled_externally,
        backups: Vec::new(),
    }
}

/// Inspects the AC installation and backup folder to report CSP state.
pub fn detect(ac_root: &Path, backups_dir: &Path) -> CspInfo {
    let mut info = detect_installed(ac_root);
    info.backups = list_backups(backups_dir);
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_data_manifest_version_and_build() {
        let ini = "\u{feff}[VERSION]\r\nSHADERS_PATCH = 0.2.11-preview1\r\nSHADERS_PATCH_BUILD = 3462\r\n[FEATURES]\r\nRAIN = 1\r\n";
        assert_eq!(
            parse_manifest_version(ini),
            (Some("0.2.11-preview1".into()), Some(3462))
        );
        assert_eq!(parse_manifest_version("[OTHER]\nA=1\n"), (None, None));
    }

    #[test]
    fn detects_stock_enabled_and_disabled_csp() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = tmp.path().join("ac");
        let backups = tmp.path().join("backups");
        std::fs::create_dir_all(&ac).unwrap();

        let stock = detect(&ac, &backups);
        assert!(!stock.installed);
        assert!(!stock.enabled);

        std::fs::write(ac.join(DWRITE_DLL), b"dll").unwrap();
        std::fs::create_dir_all(ac.join("extension/config")).unwrap();
        std::fs::write(
            ac.join("extension/config/data_manifest.ini"),
            "[VERSION]\nSHADERS_PATCH=0.2.11\nSHADERS_PATCH_BUILD=3462\n",
        )
        .unwrap();

        let active = detect(&ac, &backups);
        assert!(active.installed);
        assert!(active.enabled);
        assert_eq!(active.version.as_deref(), Some("0.2.11"));
        assert_eq!(active.build, Some(3462));

        // External disable (`dwrite.dll.disabled`)
        std::fs::rename(ac.join(DWRITE_DLL), ac.join(DWRITE_DLL_DISABLED_EXT)).unwrap();
        let ext = detect(&ac, &backups);
        assert!(ext.installed);
        assert!(!ext.enabled);
        assert!(ext.disabled_externally);
    }
}
