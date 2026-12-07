//! Folder moves and probes used by the installer.

use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// Result of a successful copy-or-rename move.
#[derive(Debug)]
pub enum MoveOutcome {
    Moved,
    /// The folder was copied to the target but the source could not be deleted
    /// (cross-volume move, e.g. an antivirus lock). The target is complete.
    SourceNotRemoved(io::Error),
}

/// Moves a folder, falling back to copy + delete when source and target are on
/// different volumes (staging lives in %LOCALAPPDATA%, the game may be on D:).
/// Fails if `dst` already exists. A failed delete after a complete copy is
/// reported as [`MoveOutcome::SourceNotRemoved`] instead of an error.
pub fn move_dir_outcome(
    src: &Path,
    dst: &Path,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
    remove: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<MoveOutcome> {
    if dst.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already exists", dst.display()),
        ));
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match rename(src, dst) {
        Ok(()) => Ok(MoveOutcome::Moved),
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            log::info!("{} is on another volume, copying", src.display());
            if let Err(copy_err) = copy_dir(src, dst) {
                let _ = std::fs::remove_dir_all(dst);
                return Err(copy_err);
            }
            Ok(match remove(src) {
                Ok(()) => MoveOutcome::Moved,
                Err(e) => MoveOutcome::SourceNotRemoved(e),
            })
        }
        Err(e) => Err(e),
    }
}

/// Recursive copy; symbolic links and junctions are skipped. `std::fs::copy`
/// keeps file modification times on Windows.
pub fn copy_dir(src: &Path, dst: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_symlink() {
            continue;
        }
        if ty.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

/// Newest file modification time below `dir`, in Unix milliseconds (0 if none).
pub fn newest_mtime_ms(dir: &Path) -> i64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut newest = 0;
    for entry in entries.flatten() {
        let Ok(ty) = entry.file_type() else { continue };
        let value = if ty.is_symlink() {
            0
        } else if ty.is_dir() {
            newest_mtime_ms(&entry.path())
        } else {
            entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0)
        };
        newest = newest.max(value);
    }
    newest
}

/// True if a file can be created in `dir` (the probe file is removed again).
pub fn probe_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".pitlane-write-test-{}", std::process::id()));
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn clear_readonly_recursive(path: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    let mut perms = meta.permissions();
    if perms.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        let _ = std::fs::set_permissions(path, perms);
    }
    if meta.file_type().is_dir()
        && let Ok(entries) = std::fs::read_dir(path)
    {
        for entry in entries.flatten() {
            clear_readonly_recursive(&entry.path());
        }
    }
}

/// Removes everything inside `dir`; a missing folder is fine.
pub fn clear_dir(dir: &Path) -> io::Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let path = entry?.path();
        clear_readonly_recursive(&path);
        if path.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn tree(root: &Path) {
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("a/one.txt"), b"1").unwrap();
        std::fs::write(root.join("a/b/two.txt"), b"22").unwrap();
    }

    #[test]
    fn move_dir_renames_and_refuses_existing_targets() {
        let tmp = tempfile::tempdir().unwrap();
        tree(tmp.path());
        let outcome = move_dir_outcome(
            &tmp.path().join("a"),
            &tmp.path().join("x/y/a"),
            |a, b| std::fs::rename(a, b),
            |p| std::fs::remove_dir_all(p),
        )
        .unwrap();
        assert!(matches!(outcome, MoveOutcome::Moved));
        assert!(!tmp.path().join("a").exists());
        assert_eq!(
            std::fs::read(tmp.path().join("x/y/a/b/two.txt")).unwrap(),
            b"22"
        );
        std::fs::create_dir_all(tmp.path().join("z")).unwrap();
        let err = move_dir_outcome(
            &tmp.path().join("x/y/a"),
            &tmp.path().join("z"),
            |a, b| std::fs::rename(a, b),
            |p| std::fs::remove_dir_all(p),
        )
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    }

    #[test]
    fn move_dir_copies_across_volumes() {
        let tmp = tempfile::tempdir().unwrap();
        tree(tmp.path());
        let outcome = move_dir_outcome(
            &tmp.path().join("a"),
            &tmp.path().join("moved"),
            |_, _| Err(io::Error::from(io::ErrorKind::CrossesDevices)),
            |p| std::fs::remove_dir_all(p),
        )
        .unwrap();
        assert!(matches!(outcome, MoveOutcome::Moved));
        assert!(!tmp.path().join("a").exists());
        assert_eq!(
            std::fs::read(tmp.path().join("moved/one.txt")).unwrap(),
            b"1"
        );
        assert_eq!(
            std::fs::read(tmp.path().join("moved/b/two.txt")).unwrap(),
            b"22"
        );
    }

    #[test]
    fn move_dir_reports_source_not_removed_after_cross_volume_copy() {
        let tmp = tempfile::tempdir().unwrap();
        tree(tmp.path());
        let outcome = move_dir_outcome(
            &tmp.path().join("a"),
            &tmp.path().join("moved"),
            |_, _| Err(io::Error::from(io::ErrorKind::CrossesDevices)),
            |_| Err(io::Error::from(io::ErrorKind::PermissionDenied)),
        )
        .unwrap();
        assert!(matches!(
            outcome,
            MoveOutcome::SourceNotRemoved(e) if e.kind() == io::ErrorKind::PermissionDenied
        ));
        assert_eq!(
            std::fs::read(tmp.path().join("moved/b/two.txt")).unwrap(),
            b"22"
        );
        assert!(tmp.path().join("a/one.txt").is_file());
    }

    #[test]
    fn move_dir_reports_other_rename_errors_without_copying() {
        let tmp = tempfile::tempdir().unwrap();
        tree(tmp.path());
        let err = move_dir_outcome(
            &tmp.path().join("a"),
            &tmp.path().join("moved"),
            |_, _| Err(io::Error::from(io::ErrorKind::PermissionDenied)),
            |p| std::fs::remove_dir_all(p),
        )
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert!(tmp.path().join("a/one.txt").is_file());
        assert!(!tmp.path().join("moved").exists());
    }

    #[test]
    fn newest_mtime_looks_at_nested_files() {
        let tmp = tempfile::tempdir().unwrap();
        tree(tmp.path());
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        let new = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        for (file, t) in [("a/one.txt", old), ("a/b/two.txt", new)] {
            std::fs::File::options()
                .write(true)
                .open(tmp.path().join(file))
                .unwrap()
                .set_modified(t)
                .unwrap();
        }
        assert_eq!(newest_mtime_ms(&tmp.path().join("a")), 1_700_000_000_000);
        assert_eq!(newest_mtime_ms(&tmp.path().join("missing")), 0);
    }

    #[test]
    fn probe_and_clear() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(probe_writable(tmp.path()));
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
        assert!(!probe_writable(&tmp.path().join("missing")));
        tree(tmp.path());
        let loose = tmp.path().join("loose.txt");
        std::fs::write(&loose, b"x").unwrap();
        for p in [&loose, &tmp.path().join("a/b/two.txt")] {
            let mut perms = std::fs::metadata(p).unwrap().permissions();
            perms.set_readonly(true);
            std::fs::set_permissions(p, perms).unwrap();
        }
        clear_dir(tmp.path()).unwrap();
        assert!(tmp.path().is_dir());
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
        clear_dir(&tmp.path().join("missing")).unwrap();
    }
}
