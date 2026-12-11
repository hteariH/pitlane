//! Safe CSP install/update from a local zip archive, snapshotting, one-click rollback,
//! and enable/disable.
//!
//! Guarantees:
//! - Unpacks into `%LOCALAPPDATA%\Pitlane\tmp\csp-<n>\` first using `mods::archive::unpack`
//!   (path traversal, reserved device names, size/file-count caps).
//! - Installs strictly `dwrite.dll` and `extension/` into `<AC root>` (never modifies
//!   Kunos `content/`, `system/`, or `Documents\Assetto Corsa\cfg\extension`).
//! - Snapshots the previous CSP (or stock state) into `%APPDATA%\Pitlane\backups\csp\<id>\`
//!   before replacing anything; swaps via same-volume temp siblings with automatic rollback
//!   on failure.
//! - Installing over an existing `extension/` is an overlay: files the new CSP ships replace
//!   their old versions, while everything else already in `extension/` (Pure/Sol weather,
//!   Lua apps, custom track/car configs) is preserved.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::AppError;
use crate::mods::archive::{Limits, unpack};
use crate::mods::fsops::{MoveOutcome, clear_dir, copy_dir, move_dir_outcome, probe_writable};
use crate::mods::{backup_stamp, is_plain_name};

use super::detect::{
    BACKUP_META_FILE, detect, is_reparse_or_symlink, pitlane_disabled_dll, read_manifest_version,
};
use super::{CspBackup, CspInfo, DWRITE_DLL, DWRITE_DLL_DISABLED_EXT, EXTENSION_DIR};

static STAGING_SEQ: AtomicU64 = AtomicU64::new(1);

fn csp_error(msg: impl Into<String>) -> AppError {
    AppError::Csp(msg.into())
}

fn unix_seconds() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

fn stamp_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[allow(clippy::permissions_set_readonly_false)]
fn clear_readonly_file(path: &Path) {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
}

fn remove_file_force(path: &Path) -> io::Result<()> {
    clear_readonly_file(path);
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn remove_dir_force(path: &Path) -> io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    clear_dir(path)?;
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Locates the directory inside an unpacked archive containing both `dwrite.dll` and `extension/`.
/// Handles root layout, single top wrapper folder, and JSGME `mods/Shaders Light Patch/`.
pub fn find_csp_root(dir: &Path, depth: u8) -> Option<PathBuf> {
    if dir.join(DWRITE_DLL).is_file() && dir.join(EXTENSION_DIR).is_dir() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    let mut children: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    children.sort();
    for child in children {
        if let Some(found) = find_csp_root(&child, depth - 1) {
            return Some(found);
        }
    }
    None
}

fn unique_backup_dir(backups_dir: &Path) -> Result<(String, PathBuf), AppError> {
    std::fs::create_dir_all(backups_dir)?;
    let base = backup_stamp(SystemTime::now());
    for i in 0_u32..1000 {
        let id = if i == 0 {
            base.clone()
        } else {
            format!("{base}-{i}")
        };
        let path = backups_dir.join(&id);
        if !path.exists() {
            return Ok((id, path));
        }
    }
    Err(csp_error("cannot allocate a CSP backup folder"))
}

fn write_not_writable(ac_root: &Path) -> AppError {
    csp_error(format!(
        "Pitlane cannot write to the game folder ({}). Move the Steam library out of Program Files or grant write access, then try again.",
        ac_root.display()
    ))
}

fn move_file_or_copy(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            if let Err(copy_err) = std::fs::copy(src, dst) {
                let _ = remove_file_force(dst);
                return Err(copy_err);
            }
            let _ = remove_file_force(src);
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Copies every file from `old` into `new` that `new` does not already contain, recursing into
/// directories present on both sides. Files shipped by the new CSP win over same-named old
/// ones; everything else (Pure/Sol weather scripts, Lua apps, custom track/car configs, ...) is
/// carried over so a CSP install behaves like an overlay instead of wiping `extension/`.
/// Symbolic links and junctions are skipped. `old` is only read, so it stays usable for rollback.
fn merge_missing(old: &Path, new: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(old).map_err(|e| with_path(e, old))? {
        let entry = entry.map_err(|e| with_path(e, old))?;
        let ty = entry.file_type().map_err(|e| with_path(e, &entry.path()))?;
        if ty.is_symlink() {
            continue;
        }
        let to = new.join(entry.file_name());
        if ty.is_dir() {
            match std::fs::symlink_metadata(&to) {
                Ok(m) if m.is_dir() => merge_missing(&entry.path(), &to)?,
                Ok(_) => {} // the new CSP ships a file here; keep it
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    copy_dir(&entry.path(), &to).map_err(|e| with_path(e, &entry.path()))?
                }
                Err(e) => return Err(with_path(e, &to)),
            }
        } else {
            match std::fs::symlink_metadata(&to) {
                Ok(_) => {} // the new CSP ships this path; keep the new version
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    std::fs::copy(entry.path(), &to).map_err(|e| with_path(e, &entry.path()))?;
                }
                Err(e) => return Err(with_path(e, &to)),
            }
        }
    }
    Ok(())
}

/// Adds the offending path to an I/O error so a locked add-on file can be found from the message.
fn with_path(e: io::Error, path: &Path) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

fn move_dir_checked(src: &Path, dst: &Path) -> io::Result<()> {
    match move_dir_outcome(src, dst, |a, b| std::fs::rename(a, b), remove_dir_force)? {
        MoveOutcome::Moved => Ok(()),
        MoveOutcome::SourceNotRemoved(e) => {
            log::warn!(
                "moved {} to {} by copy, leftover source could not be removed: {e}",
                src.display(),
                dst.display()
            );
            Ok(())
        }
    }
}

/// Captures a snapshot of the current CSP state (including stock "no CSP") into `backups_dir`.
fn snapshot_current(ac_root: &Path, backups_dir: &Path) -> Result<(CspBackup, PathBuf), AppError> {
    let (id, dir) = unique_backup_dir(backups_dir)?;
    std::fs::create_dir_all(&dir)?;

    let active_dll = ac_root.join(DWRITE_DLL);
    let pitlane_dll = pitlane_disabled_dll(ac_root);
    let ext_dll = ac_root.join(DWRITE_DLL_DISABLED_EXT);
    let extension = ac_root.join(EXTENSION_DIR);

    let dll_source = if active_dll.is_file() {
        Some(active_dll)
    } else if pitlane_dll.is_file() {
        Some(pitlane_dll)
    } else if ext_dll.is_file() {
        Some(ext_dll)
    } else {
        None
    };

    let (version, build) = if extension.is_dir() {
        read_manifest_version(&extension)
    } else {
        (None, None)
    };

    let mut had_dwrite = false;
    let mut had_extension = false;

    let result: io::Result<()> = (|| {
        if let Some(src) = dll_source {
            let dst = dir.join(DWRITE_DLL);
            std::fs::copy(&src, &dst)?;
            clear_readonly_file(&dst);
            had_dwrite = true;
        }
        if extension.is_dir() {
            copy_dir(&extension, &dir.join(EXTENSION_DIR))?;
            had_extension = true;
        }
        Ok(())
    })();

    if let Err(e) = result {
        let _ = remove_dir_force(&dir);
        return Err(csp_error(format!(
            "could not snapshot current CSP before updating: {e}"
        )));
    }

    let meta = CspBackup {
        id,
        created_at: unix_seconds(),
        version,
        build,
        had_dwrite,
        had_extension,
    };
    let meta_bytes = serde_json::to_vec_pretty(&meta)?;
    if let Err(e) = std::fs::write(dir.join(BACKUP_META_FILE), meta_bytes) {
        let _ = remove_dir_force(&dir);
        return Err(csp_error(format!("could not write snapshot metadata: {e}")));
    }
    Ok((meta, dir))
}

struct SwappedOld {
    dll: Option<PathBuf>,
    pitlane_dll: Option<PathBuf>,
    ext_dll: Option<PathBuf>,
    extension: Option<PathBuf>,
}

impl SwappedOld {
    /// Moves any existing CSP files in `<AC root>` to same-volume temporary siblings.
    fn park(ac_root: &Path) -> io::Result<Self> {
        let stamp = stamp_ms();
        let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut parked = Self {
            dll: None,
            pitlane_dll: None,
            ext_dll: None,
            extension: None,
        };
        let active_dll = ac_root.join(DWRITE_DLL);
        if active_dll.is_file() {
            let tmp = ac_root.join(format!("{DWRITE_DLL}.pitlane-old-{stamp}-{seq}"));
            std::fs::rename(&active_dll, &tmp)?;
            parked.dll = Some(tmp);
        }
        let pitlane_dll = pitlane_disabled_dll(ac_root);
        if pitlane_dll.is_file() {
            let tmp = ac_root.join(format!("{DWRITE_DLL}.pitlane-disabled-old-{stamp}-{seq}"));
            if let Err(e) = std::fs::rename(&pitlane_dll, &tmp) {
                let _ = parked.restore(ac_root);
                return Err(e);
            }
            parked.pitlane_dll = Some(tmp);
        }
        let ext_dll = ac_root.join(DWRITE_DLL_DISABLED_EXT);
        if ext_dll.is_file() {
            let tmp = ac_root.join(format!(
                "{DWRITE_DLL_DISABLED_EXT}.pitlane-old-{stamp}-{seq}"
            ));
            if let Err(e) = std::fs::rename(&ext_dll, &tmp) {
                let _ = parked.restore(ac_root);
                return Err(e);
            }
            parked.ext_dll = Some(tmp);
        }
        let extension = ac_root.join(EXTENSION_DIR);
        if extension.is_dir() {
            let tmp = ac_root.join(format!("{EXTENSION_DIR}.pitlane-old-{stamp}-{seq}"));
            if let Err(e) = std::fs::rename(&extension, &tmp) {
                let _ = parked.restore(ac_root);
                return Err(e);
            }
            parked.extension = Some(tmp);
        }
        Ok(parked)
    }

    /// Removes any partially placed new CSP files and restores every parked item.
    fn restore(&mut self, ac_root: &Path) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();

        let ext_target = ac_root.join(EXTENSION_DIR);
        if ext_target.exists()
            && let Err(e) = remove_dir_force(&ext_target)
        {
            errors.push(format!("could not remove partial extension folder: {e}"));
        }
        let dll_target = ac_root.join(DWRITE_DLL);
        if dll_target.exists()
            && let Err(e) = remove_file_force(&dll_target)
        {
            errors.push(format!("could not remove partial {DWRITE_DLL}: {e}"));
        }

        if let Some(tmp) = self.extension.take()
            && let Err(e) = std::fs::rename(&tmp, &ext_target)
        {
            errors.push(format!(
                "could not restore {} from {}: {e}",
                EXTENSION_DIR,
                tmp.display()
            ));
        }
        if let Some(tmp) = self.dll.take()
            && let Err(e) = std::fs::rename(&tmp, &dll_target)
        {
            errors.push(format!(
                "could not restore {} from {}: {e}",
                DWRITE_DLL,
                tmp.display()
            ));
        }
        if let Some(tmp) = self.pitlane_dll.take() {
            let target = pitlane_disabled_dll(ac_root);
            if let Some(parent) = target.parent()
                && let Err(e) = std::fs::create_dir_all(parent)
            {
                errors.push(format!("could not restore disabled CSP folder: {e}"));
            }
            if let Err(e) = std::fs::rename(&tmp, &target) {
                errors.push(format!(
                    "could not restore disabled {} from {}: {e}",
                    DWRITE_DLL,
                    tmp.display()
                ));
            }
        }
        if let Some(tmp) = self.ext_dll.take() {
            let target = ac_root.join(DWRITE_DLL_DISABLED_EXT);
            if let Err(e) = std::fs::rename(&tmp, &target) {
                errors.push(format!(
                    "could not restore {} from {}: {e}",
                    DWRITE_DLL_DISABLED_EXT,
                    tmp.display()
                ));
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            for msg in &errors {
                log::error!("CSP rollback recovery error: {msg}");
            }
            Err(errors)
        }
    }

    fn cleanup(&mut self) {
        for file in [
            self.dll.take(),
            self.pitlane_dll.take(),
            self.ext_dll.take(),
        ]
        .into_iter()
        .flatten()
        {
            if let Err(e) = remove_file_force(&file) {
                log::warn!("cannot remove old CSP file {}: {e}", file.display());
            }
        }
        if let Some(dir) = self.extension.take()
            && let Err(e) = remove_dir_force(&dir)
        {
            log::warn!("cannot remove old CSP folder {}: {e}", dir.display());
        }
    }
}

/// Installs or updates CSP from a local `.zip` archive, taking a rollback snapshot first.
pub fn install_from_zip(
    ac_root: &Path,
    archive_path: &Path,
    tmp_dir: &Path,
    backups_dir: &Path,
) -> Result<CspInfo, AppError> {
    if !archive_path.is_file() {
        return Err(csp_error(format!(
            "CSP archive was not found: {}",
            archive_path.display()
        )));
    }
    let ext = archive_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if ext.as_deref() != Some("zip") {
        return Err(csp_error("choose a Custom Shaders Patch .zip archive"));
    }
    if !probe_writable(ac_root) {
        return Err(write_not_writable(ac_root));
    }

    let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
    let staging = tmp_dir.join(format!("csp-{}-{seq}", stamp_ms()));
    let unpack_res = unpack(archive_path, &staging, Limits::default(), &|_, _| {});
    if let Err(e) = unpack_res {
        let _ = remove_dir_force(&staging);
        return Err(csp_error(format!(
            "could not unpack CSP archive: {}",
            e.detail
        )));
    }

    let install_res = (|| -> Result<CspInfo, AppError> {
        let csp_root = find_csp_root(&staging, 3).ok_or_else(|| {
            csp_error(
                "this zip does not look like Custom Shaders Patch (missing dwrite.dll or extension folder)",
            )
        })?;

        // Snapshot current CSP (or stock state) before touching `<AC root>`.
        let (_snapshot, snapshot_dir) = snapshot_current(ac_root, backups_dir)?;

        let mut parked = match SwappedOld::park(ac_root) {
            Ok(p) => p,
            Err(e) => {
                let _ = remove_dir_force(&snapshot_dir);
                return Err(if e.kind() == io::ErrorKind::PermissionDenied {
                    write_not_writable(ac_root)
                } else {
                    csp_error(format!(
                        "could not prepare game folder for CSP install: {e}"
                    ))
                });
            }
        };

        let moved = (|| -> io::Result<()> {
            move_file_or_copy(&csp_root.join(DWRITE_DLL), &ac_root.join(DWRITE_DLL))?;
            move_dir_checked(&csp_root.join(EXTENSION_DIR), &ac_root.join(EXTENSION_DIR))?;
            // Overlay semantics: keep add-ons (Pure/Sol, Lua apps, custom configs) that the
            // previous `extension/` held. The parked copy is only read, so a failure here
            // still rolls back cleanly.
            if let Some(old_ext) = parked.extension.as_deref() {
                merge_missing(old_ext, &ac_root.join(EXTENSION_DIR))?;
            }
            Ok(())
        })();

        if let Err(e) = moved {
            return match parked.restore(ac_root) {
                Ok(()) => {
                    let _ = remove_dir_force(&snapshot_dir);
                    Err(csp_error(format!(
                        "CSP install failed and the previous state was restored: {e}"
                    )))
                }
                Err(restore_errs) => Err(csp_error(format!(
                    "CSP install failed ({e}); automatic recovery also reported errors: {}",
                    restore_errs.join("; ")
                ))),
            };
        }
        parked.cleanup();
        Ok(detect(ac_root, backups_dir))
    })();

    let _ = remove_dir_force(&staging);
    install_res
}

/// Enables or disables CSP by moving `dwrite.dll` to/from `<AC root>/_pitlane_disabled/csp/`.
pub fn set_enabled(ac_root: &Path, backups_dir: &Path, enabled: bool) -> Result<CspInfo, AppError> {
    if !probe_writable(ac_root) {
        return Err(write_not_writable(ac_root));
    }
    let active_dll = ac_root.join(DWRITE_DLL);
    let pitlane_dll = pitlane_disabled_dll(ac_root);
    let ext_dll = ac_root.join(DWRITE_DLL_DISABLED_EXT);
    let has_extension = ac_root.join(EXTENSION_DIR).is_dir();

    if enabled {
        if !has_extension {
            if active_dll.is_file() || pitlane_dll.is_file() || ext_dll.is_file() {
                return Err(csp_error(
                    "Custom Shaders Patch installation is incomplete (missing extension folder); reinstall from a zip",
                ));
            }
            return Err(csp_error("Custom Shaders Patch is not installed"));
        }
        if active_dll.is_file() {
            return Ok(detect(ac_root, backups_dir));
        }
        let source = if pitlane_dll.is_file() {
            pitlane_dll
        } else if ext_dll.is_file() {
            ext_dll
        } else {
            return Err(csp_error(
                "Custom Shaders Patch installation is incomplete (missing dwrite.dll); reinstall from a zip",
            ));
        };
        std::fs::rename(&source, &active_dll)
            .map_err(|e| csp_error(format!("could not enable CSP: {e}")))?;
    } else {
        if !active_dll.is_file() {
            if pitlane_dll.is_file() || ext_dll.is_file() || has_extension {
                return Ok(detect(ac_root, backups_dir));
            }
            return Err(csp_error("Custom Shaders Patch is not installed"));
        }
        if let Some(parent) = pitlane_dll.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| csp_error(format!("could not disable CSP: {e}")))?;
        }
        if pitlane_dll.exists() {
            remove_file_force(&pitlane_dll)
                .map_err(|e| csp_error(format!("could not disable CSP: {e}")))?;
        }
        std::fs::rename(&active_dll, &pitlane_dll)
            .map_err(|e| csp_error(format!("could not disable CSP: {e}")))?;
    }
    Ok(detect(ac_root, backups_dir))
}

/// Restores a previously captured CSP snapshot (including a stock "no CSP" snapshot).
/// Copies from the backup so the snapshot stays intact and reusable.
pub fn rollback(ac_root: &Path, backups_dir: &Path, backup_id: &str) -> Result<CspInfo, AppError> {
    if !is_plain_name(backup_id) {
        return Err(csp_error(format!("invalid backup id: {backup_id}")));
    }
    let backup_dir = backups_dir.join(backup_id);
    if is_reparse_or_symlink(&backup_dir) {
        return Err(csp_error(format!("CSP snapshot {backup_id} is not valid")));
    }
    let meta_path = backup_dir.join(BACKUP_META_FILE);
    if is_reparse_or_symlink(&meta_path) {
        return Err(csp_error(format!("CSP snapshot {backup_id} is not valid")));
    }
    let meta_bytes = std::fs::read(&meta_path)
        .map_err(|_| csp_error(format!("CSP snapshot {backup_id} was not found")))?;
    let meta: CspBackup = serde_json::from_slice(&meta_bytes)
        .map_err(|e| csp_error(format!("CSP snapshot {backup_id} is corrupted: {e}")))?;

    let backup_dll = backup_dir.join(DWRITE_DLL);
    let backup_ext = backup_dir.join(EXTENSION_DIR);
    if meta.had_dwrite && (is_reparse_or_symlink(&backup_dll) || !backup_dll.is_file()) {
        return Err(csp_error(format!(
            "CSP snapshot {backup_id} is missing dwrite.dll"
        )));
    }
    if meta.had_extension && (is_reparse_or_symlink(&backup_ext) || !backup_ext.is_dir()) {
        return Err(csp_error(format!(
            "CSP snapshot {backup_id} is missing extension folder"
        )));
    }
    if !probe_writable(ac_root) {
        return Err(write_not_writable(ac_root));
    }

    let mut parked = SwappedOld::park(ac_root).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            write_not_writable(ac_root)
        } else {
            csp_error(format!("could not prepare game folder for rollback: {e}"))
        }
    })?;

    let restored = (|| -> io::Result<()> {
        if meta.had_dwrite {
            let dst = ac_root.join(DWRITE_DLL);
            std::fs::copy(&backup_dll, &dst)?;
            clear_readonly_file(&dst);
        }
        if meta.had_extension {
            copy_dir(&backup_ext, &ac_root.join(EXTENSION_DIR))?;
        }
        Ok(())
    })();

    if let Err(e) = restored {
        return match parked.restore(ac_root) {
            Ok(()) => Err(csp_error(format!(
                "rollback failed and the previous state was restored: {e}"
            ))),
            Err(restore_errs) => Err(csp_error(format!(
                "rollback failed ({e}); automatic recovery also reported errors: {}",
                restore_errs.join("; ")
            ))),
        };
    }
    parked.cleanup();
    Ok(detect(ac_root, backups_dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::{FakeAc, mods};

    fn make_csp_zip(path: &Path, prefix: &str, version: &str, build: u32) {
        let dll_entry = format!("{prefix}dwrite.dll");
        let manifest_entry = format!("{prefix}extension/config/data_manifest.ini");
        let manifest = format!("[VERSION]\nSHADERS_PATCH={version}\nSHADERS_PATCH_BUILD={build}\n");
        let payload = format!("fake-dwrite-{version}");
        mods::zip_entries(
            path,
            &[
                (&dll_entry, payload.as_bytes()),
                (&manifest_entry, manifest.as_bytes()),
            ],
        )
        .unwrap();
    }

    #[test]
    fn install_upgrade_disable_enable_and_rollback_end_to_end() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::create(&tmp.path().join("ac")).unwrap();
        let staging = tmp.path().join("tmp");
        let backups = tmp.path().join("backups/csp");

        let zip_v1 = tmp.path().join("csp-0.2.11.zip");
        let zip_v2 = tmp.path().join("csp-0.3.1.zip");
        make_csp_zip(&zip_v1, "", "0.2.11", 3462);
        // Second zip uses JSGME layout `mods/Shaders Light Patch/`
        make_csp_zip(&zip_v2, "mods/Shaders Light Patch/", "0.3.1", 4100);

        // Fresh install records stock snapshot
        let info1 = install_from_zip(&ac.root, &zip_v1, &staging, &backups).unwrap();
        assert!(info1.installed && info1.enabled);
        assert_eq!(info1.version.as_deref(), Some("0.2.11"));
        assert_eq!(info1.build, Some(3462));
        assert_eq!(info1.backups.len(), 1);
        assert!(!info1.backups[0].had_dwrite && !info1.backups[0].had_extension);
        let stock_id = info1.backups[0].id.clone();

        // Mark dwrite.dll read-only to verify disable/enable/upgrade cleanup handles read-only DLLs
        let mut perms = std::fs::metadata(ac.root.join(DWRITE_DLL))
            .unwrap()
            .permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(ac.root.join(DWRITE_DLL), perms).unwrap();

        // Disable and re-enable
        let off = set_enabled(&ac.root, &backups, false).unwrap();
        assert!(off.installed && !off.enabled);
        assert!(pitlane_disabled_dll(&ac.root).is_file());
        let on = set_enabled(&ac.root, &backups, true).unwrap();
        assert!(on.installed && on.enabled);

        // Upgrade to 0.3.1 snapshots 0.2.11 and cleans up read-only parked DLLs
        let info2 = install_from_zip(&ac.root, &zip_v2, &staging, &backups).unwrap();
        assert_eq!(info2.version.as_deref(), Some("0.3.1"));
        assert_eq!(info2.build, Some(4100));
        assert_eq!(info2.backups.len(), 2);
        let leftovers: Vec<_> = std::fs::read_dir(&ac.root)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".pitlane-old-"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "unexpected leftover files: {leftovers:?}"
        );
        let v1_backup = info2
            .backups
            .iter()
            .find(|b| b.version.as_deref() == Some("0.2.11"))
            .unwrap()
            .id
            .clone();

        // Rollback to 0.2.11
        let rolled = rollback(&ac.root, &backups, &v1_backup).unwrap();
        assert!(rolled.installed && rolled.enabled);
        assert_eq!(rolled.version.as_deref(), Some("0.2.11"));
        assert_eq!(rolled.build, Some(3462));

        // Rollback to stock (removes CSP completely)
        let back_to_stock = rollback(&ac.root, &backups, &stock_id).unwrap();
        assert!(!back_to_stock.installed);
        assert!(!back_to_stock.enabled);
        assert!(!ac.root.join(DWRITE_DLL).exists());
        assert!(!ac.root.join(EXTENSION_DIR).exists());
    }

    #[test]
    fn update_preserves_user_addons_and_replaces_csp_files() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::create(&tmp.path().join("ac")).unwrap();
        let staging = tmp.path().join("tmp");
        let backups = tmp.path().join("backups/csp");

        let zip_v1 = tmp.path().join("csp-0.2.11.zip");
        let zip_v2 = tmp.path().join("csp-0.3.1.zip");
        make_csp_zip(&zip_v1, "", "0.2.11", 3462);
        make_csp_zip(&zip_v2, "", "0.3.1", 4100);
        install_from_zip(&ac.root, &zip_v1, &staging, &backups).unwrap();

        // User add-ons living inside `extension/`.
        let ext = ac.root.join(EXTENSION_DIR);
        let addons = [
            ("weather/sol/sol.lua", b"sol".as_slice()),
            ("lua/my_app/app.lua", b"lua-app"),
            ("config/tracks/loaded/monza.ini", b"track-cfg"),
            ("config/cars/loaded/car.ini", b"car-cfg"),
        ];
        for (rel, bytes) in addons {
            let p = ext.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, bytes).unwrap();
        }

        let info = install_from_zip(&ac.root, &zip_v2, &staging, &backups).unwrap();
        assert_eq!(info.version.as_deref(), Some("0.3.1"));
        assert_eq!(info.build, Some(4100));
        for (rel, bytes) in addons {
            assert_eq!(std::fs::read(ext.join(rel)).unwrap(), bytes, "{rel}");
        }
        // The new CSP's own file won over the old copy.
        let manifest = std::fs::read_to_string(ext.join("config/data_manifest.ini")).unwrap();
        assert!(manifest.contains("0.3.1"), "{manifest}");
        // No parked leftovers.
        let leftovers: Vec<_> = std::fs::read_dir(&ac.root)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".pitlane-old-"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        // The pre-update snapshot still holds the add-ons for rollback.
        let snap = info
            .backups
            .iter()
            .find(|b| b.version.as_deref() == Some("0.2.11"))
            .unwrap();
        let rolled = rollback(&ac.root, &backups, &snap.id).unwrap();
        assert_eq!(rolled.version.as_deref(), Some("0.2.11"));
        assert_eq!(
            std::fs::read(ext.join("weather/sol/sol.lua")).unwrap(),
            b"sol"
        );
    }

    #[test]
    fn merge_missing_keeps_new_files_and_adds_only_absent_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("old");
        let new = tmp.path().join("new");
        for (root, rel, bytes) in [
            (&old, "a/shared.txt", "old-shared"),
            (&old, "a/only_old.txt", "only-old"),
            (&old, "b/deep/only_old.txt", "deep"),
            (&old, "clash", "old-file-where-new-has-dir"),
            (&old, "clash2/inner.txt", "old-dir-where-new-has-file"),
            (&new, "clash2", "new-file"),
            (&new, "a/shared.txt", "new-shared"),
            (&new, "a/only_new.txt", "only-new"),
            (&new, "clash/inner.txt", "new-dir"),
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, bytes).unwrap();
        }
        merge_missing(&old, &new).unwrap();
        let read = |rel: &str| std::fs::read_to_string(new.join(rel)).unwrap();
        assert_eq!(read("a/shared.txt"), "new-shared");
        assert_eq!(read("a/only_new.txt"), "only-new");
        assert_eq!(read("a/only_old.txt"), "only-old");
        assert_eq!(read("b/deep/only_old.txt"), "deep");
        assert_eq!(read("clash/inner.txt"), "new-dir");
        assert_eq!(read("clash2"), "new-file");
        // The old tree is untouched.
        assert_eq!(
            std::fs::read_to_string(old.join("a/shared.txt")).unwrap(),
            "old-shared"
        );
    }

    #[test]
    fn restore_cleans_partial_new_files_from_stock_and_disabled_states() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::create(&tmp.path().join("ac")).unwrap();

        // 1. Stock state -> partial new dwrite.dll + extension/ placed -> restore removes both.
        let mut parked = SwappedOld::park(&ac.root).unwrap();
        std::fs::write(ac.root.join(DWRITE_DLL), b"new-dll").unwrap();
        std::fs::create_dir_all(ac.root.join(EXTENSION_DIR)).unwrap();
        std::fs::write(ac.root.join(EXTENSION_DIR).join("partial.txt"), b"x").unwrap();
        parked.restore(&ac.root).unwrap();
        assert!(!ac.root.join(DWRITE_DLL).exists());
        assert!(!ac.root.join(EXTENSION_DIR).exists());

        // 2. Disabled state -> partial active dwrite.dll placed -> restore removes active DLL and brings back disabled DLL + old extension.
        let disabled_dll = pitlane_disabled_dll(&ac.root);
        std::fs::create_dir_all(disabled_dll.parent().unwrap()).unwrap();
        std::fs::write(&disabled_dll, b"old-disabled-dll").unwrap();
        std::fs::create_dir_all(ac.root.join(EXTENSION_DIR)).unwrap();
        std::fs::write(ac.root.join(EXTENSION_DIR).join("old.txt"), b"old").unwrap();

        let mut parked2 = SwappedOld::park(&ac.root).unwrap();
        std::fs::write(ac.root.join(DWRITE_DLL), b"partial-new-dll").unwrap();
        parked2.restore(&ac.root).unwrap();
        assert!(!ac.root.join(DWRITE_DLL).exists());
        assert_eq!(std::fs::read(&disabled_dll).unwrap(), b"old-disabled-dll");
        assert_eq!(
            std::fs::read(ac.root.join(EXTENSION_DIR).join("old.txt")).unwrap(),
            b"old"
        );
    }

    #[test]
    fn rejects_non_csp_archive_and_unsafe_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::create(&tmp.path().join("ac")).unwrap();
        let staging = tmp.path().join("tmp");
        let backups = tmp.path().join("backups/csp");

        let random_zip = tmp.path().join("not-csp.zip");
        mods::zip_entries(&random_zip, &[("readme.txt", b"hello")]).unwrap();
        let err = install_from_zip(&ac.root, &random_zip, &staging, &backups).unwrap_err();
        assert!(err.to_string().contains("missing dwrite.dll"), "{err}");

        let evil_zip = tmp.path().join("evil.zip");
        mods::zip_entries(&evil_zip, &[("../evil.dll", b"x")]).unwrap();
        let err = install_from_zip(&ac.root, &evil_zip, &staging, &backups).unwrap_err();
        assert!(err.to_string().contains("unpack"), "{err}");
    }
}
