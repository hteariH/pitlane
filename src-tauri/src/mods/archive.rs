//! Unpacking zip / 7z / rar archives (and copying dropped folders) into a staging folder.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{ModErrorCode, ModFailure, days_from_civil, rar};

/// Zip-bomb guards: an unpacked source may not exceed these.
pub const MAX_UNPACKED_BYTES: u64 = 20 * 1024 * 1024 * 1024;
pub const MAX_FILES: u32 = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_bytes: u64,
    pub max_files: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_bytes: MAX_UNPACKED_BYTES,
            max_files: MAX_FILES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Folder,
    Zip,
    SevenZip,
    Rar,
}

pub fn source_kind(path: &Path) -> Result<SourceKind, ModFailure> {
    if path.is_dir() {
        return Ok(SourceKind::Folder);
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "zip" => Ok(SourceKind::Zip),
        "7z" => Ok(SourceKind::SevenZip),
        "rar" => Ok(SourceKind::Rar),
        _ => Err(ModFailure::new(
            ModErrorCode::Unsupported,
            path.display().to_string(),
        )),
    }
}

/// Windows device names (CON, NUL, COM1 ...), also with an extension (`con.txt`).
fn is_reserved_name(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
        })
}

/// An entry name from an archive as a relative path. Rejects `..`, absolute paths and
/// drive prefixes (any `:`); an empty result means the archive root itself.
pub fn safe_relative(name: &str) -> Result<PathBuf, ModFailure> {
    let normalized = name.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(ModFailure::new(ModErrorCode::UnsafePath, name));
    }
    let mut out = PathBuf::new();
    for part in normalized.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(ModFailure::new(ModErrorCode::UnsafePath, name)),
            p => {
                if p.ends_with('.') || p.ends_with(' ') || is_reserved_name(p) {
                    return Err(ModFailure::new(ModErrorCode::UnsafePath, name));
                }
                out.push(p)
            }
        }
    }
    Ok(out)
}

/// MS-DOS date and time (zip, rar), read as UTC. `None` when no date is stored.
pub fn dos_time(date: u16, time: u16) -> Option<SystemTime> {
    let year = 1980 + i64::from(date >> 9);
    let month = u32::from((date >> 5) & 0x0F);
    let day = u32::from(date & 0x1F);
    if !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let secs = days_from_civil(year, month, day) * 86_400
        + i64::from(time >> 11) * 3600
        + i64::from((time >> 5) & 0x3F) * 60
        + i64::from(time & 0x1F) * 2;
    Some(UNIX_EPOCH + Duration::from_secs(secs as u64))
}

struct Entry {
    path: PathBuf,
    size: u64,
    dir: bool,
}

fn too_large(detail: impl Into<String>) -> ModFailure {
    ModFailure::new(ModErrorCode::TooLarge, detail)
}

fn check_limits(entries: &[Entry], limits: Limits) -> Result<u32, ModFailure> {
    // An entry that names the archive root has nothing to write and is not counted.
    let files = entries
        .iter()
        .filter(|e| !e.dir && !e.path.as_os_str().is_empty())
        .count();
    if files > limits.max_files as usize {
        return Err(too_large(format!("{files} files")));
    }
    let bytes = entries
        .iter()
        .fold(0u64, |sum, e| sum.saturating_add(e.size));
    if bytes > limits.max_bytes {
        return Err(too_large(format!("{bytes} bytes")));
    }
    Ok(files as u32)
}

/// Unpacked files must stay deletable: staging cleanup fails on read-only files on Windows.
fn clear_readonly(path: &Path) -> io::Result<()> {
    let mut perms = std::fs::metadata(path)?.permissions();
    if perms.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(path, perms)?;
    }
    Ok(())
}

/// Writes one file below `root`; never writes more than the remaining `budget`.
fn write_file(
    root: &Path,
    rel: &Path,
    reader: &mut dyn Read,
    budget: &mut u64,
    modified: Option<SystemTime>,
) -> Result<(), ModFailure> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = File::create(&path)?;
    let copied = io::copy(&mut reader.take(*budget + 1), &mut file)?;
    if copied > *budget {
        return Err(too_large(rel.display().to_string()));
    }
    *budget -= copied;
    if let Some(t) = modified {
        file.set_modified(t)?;
    }
    drop(file);
    clear_readonly(&path)?;
    Ok(())
}

/// Unpacks an archive into `dest`, or copies a folder's contents into `dest`.
/// Every name and the totals are checked before anything is written.
pub fn unpack(
    source: &Path,
    dest: &Path,
    limits: Limits,
    progress: &dyn Fn(u32, u32),
) -> Result<(), ModFailure> {
    let kind = source_kind(source)?;
    std::fs::create_dir_all(dest)?;
    match kind {
        SourceKind::Folder => copy_folder(source, dest, limits, progress),
        SourceKind::Zip => unpack_zip(source, dest, limits, progress),
        SourceKind::SevenZip => unpack_7z(source, dest, limits, progress),
        SourceKind::Rar => unpack_rar(source, dest, limits, progress),
    }
}

fn broken(source: &Path, e: impl std::fmt::Display) -> ModFailure {
    ModFailure::new(ModErrorCode::Other, format!("{}: {e}", source.display()))
}

fn encrypted(source: &Path) -> ModFailure {
    ModFailure::new(ModErrorCode::Encrypted, source.display().to_string())
}

fn unpack_zip(
    source: &Path,
    dest: &Path,
    limits: Limits,
    progress: &dyn Fn(u32, u32),
) -> Result<(), ModFailure> {
    let mut zip = zip::ZipArchive::new(File::open(source)?).map_err(|e| broken(source, e))?;
    let mut entries = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i).map_err(|e| broken(source, e))?;
        if file.encrypted() {
            return Err(encrypted(source));
        }
        let name = match file.name() {
            Ok(name) => name.into_owned(),
            Err(_) => String::from_utf8_lossy(file.name_raw()).into_owned(),
        };
        entries.push(Entry {
            path: safe_relative(&name)?,
            size: file.size(),
            dir: file.is_dir(),
        });
    }
    let total = check_limits(&entries, limits)?;
    let mut budget = limits.max_bytes;
    let mut done = 0;
    progress(0, total);
    for (i, entry) in entries.iter().enumerate() {
        if entry.path.as_os_str().is_empty() {
            continue;
        }
        if entry.dir {
            std::fs::create_dir_all(dest.join(&entry.path))?;
            continue;
        }
        let mut file = zip.by_index(i).map_err(|e| broken(source, e))?;
        let modified = file
            .last_modified()
            .and_then(|t| dos_time(t.datepart(), t.timepart()));
        write_file(dest, &entry.path, &mut file, &mut budget, modified)?;
        done += 1;
        progress(done, total);
    }
    Ok(())
}

/// Windows FILE_TIME (100 ns ticks since 1601) as a `SystemTime`; `None` before 1970 or
/// beyond what `SystemTime` holds (a crafted archive must not panic the app).
fn filetime_to_system(ticks: u64) -> Option<SystemTime> {
    const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    let since_unix = ticks.checked_sub(UNIX_EPOCH_TICKS)?;
    let duration = Duration::new(
        since_unix / 10_000_000,
        (since_unix % 10_000_000) as u32 * 100,
    );
    UNIX_EPOCH.checked_add(duration)
}

fn sevenz_failure(source: &Path, e: sevenz_rust2::Error) -> ModFailure {
    match e {
        sevenz_rust2::Error::PasswordRequired | sevenz_rust2::Error::MaybeBadPassword(_) => {
            encrypted(source)
        }
        other => broken(source, other),
    }
}

fn unpack_7z(
    source: &Path,
    dest: &Path,
    limits: Limits,
    progress: &dyn Fn(u32, u32),
) -> Result<(), ModFailure> {
    let mut reader = sevenz_rust2::ArchiveReader::open(source, sevenz_rust2::Password::empty())
        .map_err(|e| sevenz_failure(source, e))?;
    let mut entries = Vec::new();
    for file in &reader.archive().files {
        if file.is_anti_item() {
            continue;
        }
        entries.push(Entry {
            path: safe_relative(file.name())?,
            size: file.size(),
            dir: file.is_directory(),
        });
    }
    let total = check_limits(&entries, limits)?;
    let mut budget = limits.max_bytes;
    let mut done = 0;
    let mut failure: Option<ModFailure> = None;
    progress(0, total);
    let result = reader.for_each_entries(|entry, data| {
        if entry.is_anti_item() {
            return Ok(true);
        }
        let step = safe_relative(entry.name()).and_then(|rel| {
            if rel.as_os_str().is_empty() {
                Ok(())
            } else if entry.is_directory() {
                Ok(std::fs::create_dir_all(dest.join(&rel))?)
            } else {
                let modified = entry
                    .has_last_modified_date
                    .then(|| filetime_to_system(u64::from(entry.last_modified_date())))
                    .flatten();
                write_file(dest, &rel, data, &mut budget, modified)?;
                done += 1;
                progress(done, total);
                Ok(())
            }
        });
        match step {
            Ok(()) => Ok(true),
            Err(f) => {
                failure = Some(f);
                Err(sevenz_rust2::Error::Other("unpacking stopped".into()))
            }
        }
    });
    if let Some(f) = failure {
        return Err(f);
    }
    result.map_err(|e| sevenz_failure(source, e))
}

fn rar_failure(source: &Path, e: unrar_ng::error::UnrarError) -> ModFailure {
    match e.code {
        unrar_ng::error::Code::MissingPassword | unrar_ng::error::Code::BadPassword => {
            encrypted(source)
        }
        _ => broken(source, e),
    }
}

/// Validates a RAR header before anything is written: its name must be valid Unicode
/// and safe, and it may not be a symlink, junction or hard link (they could point
/// outside the staging folder). A file copy ("-oi") yields its validated source path.
fn rar_entry(source: &Path, header: &rar::Header) -> Result<(Entry, Option<PathBuf>), ModFailure> {
    if header.is_encrypted() {
        return Err(encrypted(source));
    }
    if header.is_split() {
        return Err(ModFailure::new(
            ModErrorCode::Unsupported,
            format!("{} (multi-part RAR)", source.display()),
        ));
    }
    let unsafe_path = |name: &str| ModFailure::new(ModErrorCode::UnsafePath, name);
    let name = header.name.as_deref().map_err(|lossy| unsafe_path(lossy))?;
    let path = safe_relative(name)?;
    let copy_of = match &header.redirect {
        rar::Redirect::None => None,
        rar::Redirect::Link => return Err(unsafe_path(name)),
        rar::Redirect::FileCopy(target) => {
            let target = target.as_deref().map_err(|_| unsafe_path(name))?;
            let target = safe_relative(target).map_err(|_| unsafe_path(name))?;
            if target.as_os_str().is_empty() || header.is_directory() {
                return Err(unsafe_path(name));
            }
            Some(target)
        }
    };
    let entry = Entry {
        path,
        size: header.unpacked_size,
        dir: header.is_directory(),
    };
    Ok((entry, copy_of))
}

/// Whether two validated relative paths name the same file (case-insensitively on
/// Windows, where `a.txt` and `A.txt` are one file).
fn same_rel_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Streams the current RAR entry into `root/rel`; never writes more than the
/// remaining `budget`, even when the header understates the entry's size.
fn write_rar_file(
    archive: &mut rar::Archive,
    source: &Path,
    root: &Path,
    rel: &Path,
    budget: &mut u64,
    modified: Option<SystemTime>,
) -> Result<(), ModFailure> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = File::create(&path)?;
    let limit = *budget;
    let mut copied = 0u64;
    let mut write_error = None;
    let finished = archive
        .read(&mut |chunk| {
            let len = chunk.len() as u64;
            if len > limit - copied {
                return false;
            }
            match file.write_all(chunk) {
                Ok(()) => {
                    copied += len;
                    true
                }
                Err(e) => {
                    write_error = Some(e);
                    false
                }
            }
        })
        .map_err(|e| rar_failure(source, e))?;
    if let Some(e) = write_error {
        return Err(e.into());
    }
    if !finished {
        return Err(too_large(rel.display().to_string()));
    }
    *budget -= copied;
    if let Some(t) = modified {
        file.set_modified(t)?;
    }
    drop(file);
    clear_readonly(&path)?;
    Ok(())
}

/// Unlike UnRAR's own extraction, entries are streamed into files Pitlane creates at
/// the validated path: UnRAR never creates files, folders or links itself.
fn unpack_rar(
    source: &Path,
    dest: &Path,
    limits: Limits,
    progress: &dyn Fn(u32, u32),
) -> Result<(), ModFailure> {
    let failure = |e| rar_failure(source, e);
    let mut listing = rar::Archive::open(source, rar::Mode::List).map_err(failure)?;
    let mut entries = Vec::new();
    while let Some(header) = listing.next().map_err(failure)? {
        entries.push(rar_entry(source, &header)?.0);
        listing.skip().map_err(failure)?;
    }
    drop(listing);
    let total = check_limits(&entries, limits)?;
    let mut budget = limits.max_bytes;
    let mut done = 0;
    progress(0, total);
    let mut archive = rar::Archive::open(source, rar::Mode::Read).map_err(failure)?;
    while let Some(header) = archive.next().map_err(failure)? {
        let (entry, copy_of) = rar_entry(source, &header)?;
        if entry.path.as_os_str().is_empty() || entry.dir {
            if !entry.path.as_os_str().is_empty() {
                std::fs::create_dir_all(dest.join(&entry.path))?;
            }
            archive.skip().map_err(failure)?;
            continue;
        }
        // The archive is opened twice; never write more files than the listing allowed,
        // even if it changed in between.
        if done >= total {
            return Err(too_large(format!("{} files", done + 1)));
        }
        let file_time = header.file_time;
        let modified = dos_time((file_time >> 16) as u16, file_time as u16);
        match copy_of {
            Some(target) => {
                archive.skip().map_err(failure)?;
                // Only a file unpacked earlier from this archive may be copied.
                let from = dest.join(&target);
                if !std::fs::symlink_metadata(&from).is_ok_and(|m| m.is_file()) {
                    return Err(ModFailure::new(
                        ModErrorCode::UnsafePath,
                        entry.path.display().to_string(),
                    ));
                }
                // A copy onto itself is already in place; creating it would truncate it.
                if !same_rel_path(&target, &entry.path) {
                    let mut reader = File::open(&from)?;
                    write_file(dest, &entry.path, &mut reader, &mut budget, modified)?;
                }
            }
            None => write_rar_file(
                &mut archive,
                source,
                dest,
                &entry.path,
                &mut budget,
                modified,
            )?,
        }
        done += 1;
        progress(done, total);
    }
    Ok(())
}

fn collect_folder(dir: &Path, rel: &Path, out: &mut Vec<Entry>) -> io::Result<()> {
    let mut children: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    children.sort_by_key(|e| e.file_name());
    for entry in children {
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            continue;
        }
        let path = rel.join(entry.file_name());
        if ty.is_dir() {
            out.push(Entry {
                path: path.clone(),
                size: 0,
                dir: true,
            });
            collect_folder(&entry.path(), &path, out)?;
        } else {
            out.push(Entry {
                path,
                size: entry.metadata()?.len(),
                dir: false,
            });
        }
    }
    Ok(())
}

/// Copies a dropped folder; the user's original stays untouched.
fn copy_folder(
    source: &Path,
    dest: &Path,
    limits: Limits,
    progress: &dyn Fn(u32, u32),
) -> Result<(), ModFailure> {
    let mut entries = Vec::new();
    collect_folder(source, Path::new(""), &mut entries)?;
    let total = check_limits(&entries, limits)?;
    let mut done = 0;
    progress(0, total);
    for entry in &entries {
        let to = dest.join(&entry.path);
        if entry.dir {
            std::fs::create_dir_all(&to)?;
        } else {
            std::fs::copy(source.join(&entry.path), &to)?;
            clear_readonly(&to)?;
            done += 1;
            progress(done, total);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::mods;
    use std::cell::RefCell;

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    fn mtime_secs(path: &Path) -> u64 {
        std::fs::metadata(path)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    const JAN_2020: u64 = 1_577_836_800;

    #[test]
    fn safe_relative_accepts_nested_names_and_rejects_escapes() {
        assert_eq!(
            safe_relative("pack/cars/x/ui_car.json").unwrap(),
            PathBuf::from(r"pack\cars\x\ui_car.json")
        );
        assert_eq!(safe_relative(r"a\.\b\").unwrap(), PathBuf::from(r"a\b"));
        assert_eq!(safe_relative("./").unwrap(), PathBuf::new());
        for bad in [
            "../evil.txt",
            r"a\..\..\evil",
            "/etc/passwd",
            r"\\server\share\x",
            "C:/Windows/x",
            "C:evil",
            "file.txt:stream",
        ] {
            let err = safe_relative(bad).unwrap_err();
            assert_eq!(err.code, ModErrorCode::UnsafePath, "{bad}");
            assert_eq!(err.detail, bad);
        }
    }

    #[test]
    fn source_kinds() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(source_kind(tmp.path()).unwrap(), SourceKind::Folder);
        assert_eq!(source_kind(Path::new("x.ZIP")).unwrap(), SourceKind::Zip);
        assert_eq!(
            source_kind(Path::new("x.7z")).unwrap(),
            SourceKind::SevenZip
        );
        assert_eq!(source_kind(Path::new("x.rar")).unwrap(), SourceKind::Rar);
        assert_eq!(
            source_kind(Path::new("x.tar.gz")).unwrap_err().code,
            ModErrorCode::Unsupported
        );
    }

    #[test]
    fn dos_time_decodes_and_rejects_empty_dates() {
        let date = ((2020 - 1980) << 9) | (1 << 5) | 1;
        let time = (12 << 11) | (30 << 5) | (10 / 2);
        let t = dos_time(date, time).unwrap();
        assert_eq!(
            t.duration_since(UNIX_EPOCH).unwrap().as_secs(),
            JAN_2020 + 12 * 3600 + 30 * 60 + 10
        );
        assert_eq!(dos_time(0, 0), None);
    }

    fn sample_source(root: &Path) -> PathBuf {
        let src = root.join("src");
        mods::car(&src, "my_car", "My Car", Some("1.2")).unwrap();
        src
    }

    #[test]
    fn unpacks_zip_with_dates_and_progress() {
        let tmp = tempfile::tempdir().unwrap();
        let src = sample_source(tmp.path());
        let zip = tmp.path().join("my_car.zip");
        mods::zip_dir(&src, &zip).unwrap();
        let out = tmp.path().join("out");
        let calls = RefCell::new(Vec::new());
        unpack(&zip, &out, Limits::default(), &|d, t| {
            calls.borrow_mut().push((d, t))
        })
        .unwrap();
        assert!(read(&out.join("my_car/ui/ui_car.json")).contains("My Car"));
        assert!(out.join("my_car/skins/default/preview.jpg").is_file());
        assert_eq!(mtime_secs(&out.join("my_car/data.acd")), JAN_2020);
        let calls = calls.into_inner();
        assert_eq!(calls.first(), Some(&(0, 4)));
        assert_eq!(calls.last(), Some(&(4, 4)));
    }

    #[test]
    fn unpacks_7z() {
        let tmp = tempfile::tempdir().unwrap();
        let src = sample_source(tmp.path());
        let archive = tmp.path().join("my_car.7z");
        mods::sevenz_dir(&src, &archive).unwrap();
        let out = tmp.path().join("out");
        unpack(&archive, &out, Limits::default(), &|_, _| {}).unwrap();
        assert!(read(&out.join("my_car/ui/ui_car.json")).contains("My Car"));
        assert!(out.join("my_car/skins/default").is_dir());
    }

    #[test]
    fn unpacks_rar() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("my_car.rar");
        std::fs::write(
            &archive,
            mods::rar5_stored(&[
                ("my_car/ui/ui_car.json", br#"{"name":"Rar Car"}"#),
                ("my_car/data.acd", b"acd"),
            ]),
        )
        .unwrap();
        let out = tmp.path().join("out");
        let calls = RefCell::new(Vec::new());
        unpack(&archive, &out, Limits::default(), &|d, t| {
            calls.borrow_mut().push((d, t))
        })
        .unwrap();
        assert_eq!(
            read(&out.join("my_car/ui/ui_car.json")),
            r#"{"name":"Rar Car"}"#
        );
        assert_eq!(read(&out.join("my_car/data.acd")), "acd");
        assert_eq!(calls.into_inner().last(), Some(&(2, 2)));
    }

    #[test]
    fn copies_folders_keeping_dates() {
        let tmp = tempfile::tempdir().unwrap();
        let src = sample_source(tmp.path());
        let acd = src.join("my_car/data.acd");
        File::options()
            .write(true)
            .open(&acd)
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(JAN_2020))
            .unwrap();
        let out = tmp.path().join("out");
        unpack(&src.join("my_car"), &out, Limits::default(), &|_, _| {}).unwrap();
        assert!(out.join("ui/ui_car.json").is_file());
        assert_eq!(mtime_secs(&out.join("data.acd")), JAN_2020);
        assert!(acd.is_file(), "the source folder is left in place");
    }

    #[test]
    fn unpacked_files_are_not_read_only() {
        let tmp = tempfile::tempdir().unwrap();
        let src = sample_source(tmp.path());
        let locked = src.join("my_car/data.acd");
        let mut perms = std::fs::metadata(&locked).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&locked, perms).unwrap();
        let out = tmp.path().join("out");
        unpack(&src.join("my_car"), &out, Limits::default(), &|_, _| {}).unwrap();
        assert!(
            !std::fs::metadata(out.join("data.acd"))
                .unwrap()
                .permissions()
                .readonly()
        );
        std::fs::remove_dir_all(&out).unwrap();
        // let the tempdir clean up the read-only source
        let mut perms = std::fs::metadata(&locked).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(&locked, perms).unwrap();
    }

    #[test]
    fn rar_entries_with_read_only_attribute_are_extracted_writable() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("ro.rar");
        std::fs::write(
            &archive,
            mods::rar5_custom(&[("locked.txt", b"x", 0x21, None)]),
        )
        .unwrap();
        let out = tmp.path().join("out");
        unpack(&archive, &out, Limits::default(), &|_, _| {}).unwrap();
        let meta = std::fs::metadata(out.join("locked.txt")).unwrap();
        assert!(!meta.permissions().readonly());
        std::fs::remove_dir_all(&out).unwrap();
    }

    #[test]
    fn rar_hard_link_entries_are_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("link.rar");
        std::fs::write(
            &archive,
            mods::rar5_custom(&[
                ("a.txt", b"data", 0x20, None),
                ("b.txt", b"", 0x20, Some((4, "a.txt"))),
            ]),
        )
        .unwrap();
        let out = tmp.path().join("out");
        let err = unpack(&archive, &out, Limits::default(), &|_, _| {}).unwrap_err();
        assert_eq!(err.code, ModErrorCode::UnsafePath, "{}", err.detail);
    }

    #[test]
    fn rar_link_targets_stay_inside_the_destination() {
        // A hard link to a name outside `dest` must not touch the neighbour file.
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("outside.txt");
        std::fs::write(&outside, "keep").unwrap();
        let archive = tmp.path().join("escape.rar");
        std::fs::write(
            &archive,
            mods::rar5_custom(&[("b.txt", b"", 0x21, Some((4, "../outside.txt")))]),
        )
        .unwrap();
        let out = tmp.path().join("out");
        let err = unpack(&archive, &out, Limits::default(), &|_, _| {}).unwrap_err();
        assert_eq!(err.code, ModErrorCode::UnsafePath, "{}", err.detail);
        assert_eq!(read(&outside), "keep");
        assert!(
            !std::fs::metadata(&outside)
                .unwrap()
                .permissions()
                .readonly()
        );
    }

    #[test]
    fn rar_links_are_rejected_before_anything_is_written() {
        for kind in [1, 2, 3, 4] {
            let tmp = tempfile::tempdir().unwrap();
            let archive = tmp.path().join("link.rar");
            std::fs::write(
                &archive,
                mods::rar5_custom(&[
                    ("a.txt", b"data", 0x20, None),
                    ("link", b"", 0x20, Some((kind, "a.txt"))),
                ]),
            )
            .unwrap();
            let out = tmp.path().join("out");
            let err = unpack(&archive, &out, Limits::default(), &|_, _| {}).unwrap_err();
            assert_eq!(err.code, ModErrorCode::UnsafePath, "type {kind}");
            assert_eq!(err.detail, "link", "type {kind}");
            assert!(!out.join("a.txt").exists(), "type {kind}");
            assert!(!out.join("link").exists(), "type {kind}");
        }
    }

    #[test]
    fn rar_names_that_are_not_valid_unicode_are_rejected() {
        // UTF-8-encoded surrogate: UnRAR decodes it to a lone UTF-16 surrogate, a name
        // that cannot be written back unchanged.
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("names.rar");
        std::fs::write(
            &archive,
            mods::rar5_raw(&[
                (b"ok.txt", b"ok", 0x20, None),
                (b"bad\xed\xa0\x80.txt", b"x", 0x20, None),
            ]),
        )
        .unwrap();
        let out = tmp.path().join("out");
        let err = unpack(&archive, &out, Limits::default(), &|_, _| {}).unwrap_err();
        assert_eq!(err.code, ModErrorCode::UnsafePath, "{}", err.detail);
        assert_eq!(err.detail, "bad\u{FFFD}.txt");
        assert!(!out.join("ok.txt").exists());
    }

    #[test]
    fn rar_names_with_invalid_utf8_stay_inside_the_destination() {
        // UnRAR cuts a name at its first invalid UTF-8 byte; the shortened name is what
        // gets validated and written, so it still lands inside the destination.
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("names.rar");
        std::fs::write(
            &archive,
            mods::rar5_raw(&[(b"dir/bad\xff../../x", b"x", 0x20, None)]),
        )
        .unwrap();
        let out = tmp.path().join("out");
        unpack(&archive, &out, Limits::default(), &|_, _| {}).unwrap();
        assert_eq!(read(&out.join("dir/bad")), "x");
        assert!(!tmp.path().join("x").exists());
    }

    #[test]
    fn rar_file_copies_duplicate_an_earlier_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("copy.rar");
        std::fs::write(
            &archive,
            mods::rar5_custom(&[
                ("skins/a/livery.png", b"png", 0x20, None),
                (
                    "skins/b/livery.png",
                    b"",
                    0x20,
                    Some((5, "skins/a/livery.png")),
                ),
            ]),
        )
        .unwrap();
        let out = tmp.path().join("out");
        let calls = RefCell::new(Vec::new());
        unpack(&archive, &out, Limits::default(), &|d, t| {
            calls.borrow_mut().push((d, t))
        })
        .unwrap();
        assert_eq!(read(&out.join("skins/b/livery.png")), "png");
        assert_eq!(read(&out.join("skins/a/livery.png")), "png");
        assert_eq!(calls.into_inner().last(), Some(&(2, 2)));
    }

    #[test]
    fn rar_file_copies_must_point_at_an_unpacked_file_inside() {
        for target in ["../outside.txt", "missing.txt", "dir"] {
            let tmp = tempfile::tempdir().unwrap();
            std::fs::write(tmp.path().join("outside.txt"), "keep").unwrap();
            let archive = tmp.path().join("copy.rar");
            std::fs::write(
                &archive,
                mods::rar5_custom(&[
                    ("dir/a.txt", b"a", 0x20, None),
                    ("b.txt", b"", 0x20, Some((5, target))),
                ]),
            )
            .unwrap();
            let out = tmp.path().join("out");
            let err = unpack(&archive, &out, Limits::default(), &|_, _| {}).unwrap_err();
            assert_eq!(err.code, ModErrorCode::UnsafePath, "{target:?}");
            assert_eq!(err.detail, "b.txt", "{target:?}");
            assert!(!out.join("b.txt").exists(), "{target:?}");
        }
    }

    #[test]
    fn rar_file_copies_onto_themselves_keep_the_data() {
        let names: &[&str] = if cfg!(windows) {
            &["a.txt", "A.txt"]
        } else {
            &["a.txt"]
        };
        for &copy_name in names {
            let tmp = tempfile::tempdir().unwrap();
            let archive = tmp.path().join("self.rar");
            std::fs::write(
                &archive,
                mods::rar5_custom(&[
                    ("a.txt", b"data", 0x20, None),
                    (copy_name, b"", 0x20, Some((5, "a.txt"))),
                ]),
            )
            .unwrap();
            let out = tmp.path().join("out");
            unpack(&archive, &out, Limits::default(), &|_, _| {}).unwrap();
            assert_eq!(read(&out.join("a.txt")), "data", "{copy_name}");
        }
    }

    #[test]
    fn rar_file_count_is_rechecked_when_the_archive_changes_between_passes() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("swap.rar");
        std::fs::write(&archive, mods::rar5_stored(&[("a.bin", b"a")])).unwrap();
        let out = tmp.path().join("out");
        let one = Limits {
            max_bytes: 10_000,
            max_files: 1,
        };
        // The listing pass sees one file; the archive grows before it is read again.
        let err = unpack(&archive, &out, one, &|done, _| {
            if done == 0 {
                std::fs::write(
                    &archive,
                    mods::rar5_stored(&[("a.bin", b"a"), ("b.bin", b"b"), ("c.bin", b"c")]),
                )
                .unwrap();
            }
        })
        .unwrap_err();
        assert_eq!(err.code, ModErrorCode::TooLarge, "{}", err.detail);
        assert!(!out.join("b.bin").exists());
        assert!(!out.join("c.bin").exists());
    }

    #[test]
    fn rar_streaming_stops_at_the_byte_budget() {
        // The budget holds even if a header understates the size: nothing past the
        // remaining budget reaches the disk.
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("big.rar");
        std::fs::write(&archive, mods::rar5_stored(&[("big.bin", &[1u8; 200_000])])).unwrap();
        let out = tmp.path().join("out");
        let mut reader = rar::Archive::open(&archive, rar::Mode::Read).unwrap();
        reader.next().unwrap().unwrap();
        let mut budget = 1000;
        let err = write_rar_file(
            &mut reader,
            &archive,
            &out,
            Path::new("big.bin"),
            &mut budget,
            None,
        )
        .unwrap_err();
        assert_eq!(err.code, ModErrorCode::TooLarge);
        assert_eq!(err.detail, "big.bin");
        assert!(std::fs::metadata(out.join("big.bin")).unwrap().len() <= 1000);
        assert_eq!(budget, 1000);

        let mut reader = rar::Archive::open(&archive, rar::Mode::Read).unwrap();
        reader.next().unwrap().unwrap();
        let mut budget = 200_000;
        write_rar_file(
            &mut reader,
            &archive,
            &out,
            Path::new("big.bin"),
            &mut budget,
            None,
        )
        .unwrap();
        assert_eq!(budget, 0);
        assert_eq!(
            std::fs::metadata(out.join("big.bin")).unwrap().len(),
            200_000
        );
    }

    #[test]
    fn rar_size_limit_is_checked_before_writing() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("big.rar");
        std::fs::write(
            &archive,
            mods::rar5_stored(&[("a.bin", &[0u8; 600]), ("b.bin", &[0u8; 600])]),
        )
        .unwrap();
        let out = tmp.path().join("out");
        let small = Limits {
            max_bytes: 1000,
            max_files: 10,
        };
        let err = unpack(&archive, &out, small, &|_, _| {}).unwrap_err();
        assert_eq!(err.code, ModErrorCode::TooLarge);
        assert!(!out.join("a.bin").exists());
    }

    #[test]
    fn filetime_conversion_never_panics() {
        assert_eq!(
            filetime_to_system(116_444_736_000_000_000 + 10_000_000),
            Some(UNIX_EPOCH + Duration::from_secs(1))
        );
        assert_eq!(filetime_to_system(0), None);
        assert_eq!(filetime_to_system(u64::MAX), None);
        assert_eq!(filetime_to_system(1 << 63), None);
    }

    #[test]
    fn safe_relative_rejects_device_names_and_trailing_dots() {
        for bad in [
            "CON",
            "nul",
            "a/Prn.txt",
            "aux.tar.gz",
            "COM1",
            "lpt9.log",
            "x/com5/y",
            "dir.",
            "name ",
            "a/b./c",
        ] {
            let err = safe_relative(bad).unwrap_err();
            assert_eq!(err.code, ModErrorCode::UnsafePath, "{bad}");
        }
        for ok in ["com0", "COM10", "console", "a/lpt", "nul_x", ".hidden"] {
            assert!(safe_relative(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn root_entries_do_not_break_progress() {
        let tmp = tempfile::tempdir().unwrap();
        let zip = tmp.path().join("root.zip");
        mods::zip_entries(&zip, &[("./", b""), ("a.txt", b"a")]).unwrap();
        let out = tmp.path().join("out");
        let calls = RefCell::new(Vec::new());
        unpack(&zip, &out, Limits::default(), &|d, t| {
            calls.borrow_mut().push((d, t))
        })
        .unwrap();
        assert_eq!(calls.into_inner().last(), Some(&(1, 1)));
    }

    #[test]
    fn rejects_unsafe_names_before_writing_anything() {
        let tmp = tempfile::tempdir().unwrap();
        let zip = tmp.path().join("evil.zip");
        mods::zip_entries(&zip, &[("ok.txt", b"fine"), ("../evil.txt", b"evil")]).unwrap();
        let out = tmp.path().join("staging/out");
        let err = unpack(&zip, &out, Limits::default(), &|_, _| {}).unwrap_err();
        assert_eq!(err.code, ModErrorCode::UnsafePath);
        assert!(!out.join("ok.txt").exists());
        assert!(!tmp.path().join("staging/evil.txt").exists());

        let rar = tmp.path().join("evil.rar");
        std::fs::write(&rar, mods::rar5_stored(&[("../evil.txt", b"e")])).unwrap();
        let err = unpack(&rar, &out, Limits::default(), &|_, _| {}).unwrap_err();
        assert_eq!(err.code, ModErrorCode::UnsafePath);
    }

    #[test]
    fn enforces_size_and_file_count_limits() {
        let tmp = tempfile::tempdir().unwrap();
        let zip = tmp.path().join("big.zip");
        mods::zip_entries(&zip, &[("a.bin", &[0u8; 600]), ("b.bin", &[0u8; 600])]).unwrap();
        let out = tmp.path().join("out");
        let small = Limits {
            max_bytes: 1000,
            max_files: 10,
        };
        assert_eq!(
            unpack(&zip, &out, small, &|_, _| {}).unwrap_err().code,
            ModErrorCode::TooLarge
        );
        let few = Limits {
            max_bytes: 10_000,
            max_files: 1,
        };
        assert_eq!(
            unpack(&zip, &out, few, &|_, _| {}).unwrap_err().code,
            ModErrorCode::TooLarge
        );
        assert!(!out.join("a.bin").exists());
    }

    #[test]
    fn broken_archives_and_unsupported_files_fail_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        for name in ["bad.zip", "bad.7z", "bad.rar"] {
            let path = tmp.path().join(name);
            std::fs::write(&path, b"not an archive").unwrap();
            let err = unpack(&path, &out, Limits::default(), &|_, _| {}).unwrap_err();
            assert_eq!(err.code, ModErrorCode::Other, "{name}");
            assert!(err.detail.contains(name), "{name}: {}", err.detail);
        }
        let txt = tmp.path().join("readme.txt");
        std::fs::write(&txt, b"hi").unwrap();
        assert_eq!(
            unpack(&txt, &out, Limits::default(), &|_, _| {})
                .unwrap_err()
                .code,
            ModErrorCode::Unsupported
        );
    }
}
