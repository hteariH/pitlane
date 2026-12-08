//! A minimal wrapper over the UnRAR library API for bounded, streaming RAR reading.
//!
//! `unrar-ng` can only extract an entry straight to disk (letting UnRAR pick the
//! path and create links) or buffer the whole entry in memory. Pitlane needs to see
//! each header's exact name and link type before anything is written, and to stream
//! the data into a file it opened itself while stopping at the size budget, so this
//! talks to the library directly. Data is read in UnRAR's test mode: UnRAR itself
//! never creates files, folders or links.

use std::ffi::c_int;
use std::path::Path;
use std::ptr::NonNull;

use unrar_ng::error::{Code, UnrarError, When};
use unrar_ng_sys as native;
use widestring::{WideCStr, WideCString, WideChar};

/// RAR5 file system redirection types (`FSREDIR_*` in UnRAR).
const REDIR_NONE: u32 = 0;
const REDIR_FILE_COPY: u32 = 5;

/// UnRAR names are at most 2048 characters; room for that plus the terminator.
const NAME_CAPACITY: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    List,
    Read,
}

/// How an entry relates to other paths (RAR5 redirection record).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Redirect {
    None,
    /// A copy of an earlier entry, stored once in the archive ("-oi" switch).
    /// `Err` holds the lossy target when it is not valid Unicode.
    FileCopy(Result<String, String>),
    /// A symlink, junction, hard link or an unknown redirection type.
    Link,
}

#[derive(Debug, Clone)]
pub struct Header {
    /// The entry name exactly as UnRAR decoded it; `Err` holds a lossy form when the
    /// name is not valid Unicode (it could not be written back unchanged).
    pub name: Result<String, String>,
    pub unpacked_size: u64,
    pub flags: u32,
    pub file_time: u32,
    pub redirect: Redirect,
}

impl Header {
    pub fn is_split(&self) -> bool {
        self.flags & (native::RHDF_SPLITBEFORE | native::RHDF_SPLITAFTER) != 0
    }

    pub fn is_encrypted(&self) -> bool {
        self.flags & native::RHDF_ENCRYPTED != 0
    }

    pub fn is_directory(&self) -> bool {
        self.flags & native::RHDF_DIRECTORY != 0
    }
}

/// A NUL-terminated wide buffer as a `String`; `Err` (with a lossy form) when it has
/// no terminator or holds invalid UTF-16 / UTF-32 (such as a lone surrogate). UnRAR
/// itself cuts a stored name at its first invalid UTF-8 byte; that shorter name is
/// what callers validate and write, so it can never differ from the path on disk.
pub fn decode_wide(buf: &[WideChar]) -> Result<String, String> {
    let s = WideCStr::from_slice_truncate(buf).map_err(|_| String::from("?"))?;
    s.to_string().map_err(|_| s.to_string_lossy())
}

pub struct Archive {
    handle: NonNull<native::Handle>,
}

impl Drop for Archive {
    fn drop(&mut self) {
        // SAFETY: the handle came from RAROpenArchiveEx and is closed exactly once.
        unsafe { native::RARCloseArchive(self.handle.as_ptr()) };
    }
}

fn check(code: c_int, when: When) -> Result<(), UnrarError> {
    match Code::from(code) {
        Code::Success => Ok(()),
        other => Err(UnrarError::from(other, when)),
    }
}

/// Collects the data UnRAR unpacks while testing an entry.
struct Sink<'a> {
    write: &'a mut dyn FnMut(&[u8]) -> bool,
    stopped: bool,
}

extern "C" fn callback(
    msg: native::UINT,
    user_data: native::LPARAM,
    p1: native::LPARAM,
    p2: native::LPARAM,
) -> c_int {
    match msg {
        native::UCM_PROCESSDATA if user_data != 0 => {
            // SAFETY: `user_data` is the `Sink` registered by `Archive::read`, alive for
            // the whole RARProcessFileW call; p1/p2 are UnRAR's buffer and its length.
            let sink = unsafe { &mut *(user_data as *mut Sink) };
            if p1 == 0 || p2 <= 0 {
                return 0;
            }
            let data = unsafe { std::slice::from_raw_parts(p1 as *const u8, p2 as usize) };
            if (sink.write)(data) {
                0
            } else {
                sink.stopped = true;
                -1
            }
        }
        // No volumes or passwords: multi-part and encrypted archives are refused.
        native::UCM_CHANGEVOLUME
        | native::UCM_CHANGEVOLUMEW
        | native::UCM_NEEDPASSWORD
        | native::UCM_NEEDPASSWORDW => -1,
        _ => 0,
    }
}

impl Archive {
    pub fn open(path: &Path, mode: Mode) -> Result<Self, UnrarError> {
        let name = WideCString::from_os_str(path)
            .map_err(|_| UnrarError::from(Code::EOpen, When::Open))?;
        let mut data = native::OpenArchiveDataEx {
            archive_name: std::ptr::null(),
            archive_name_w: name.as_ptr().cast(),
            open_mode: match mode {
                Mode::List => native::RAR_OM_LIST,
                Mode::Read => native::RAR_OM_EXTRACT,
            },
            open_result: 0,
            comment_buffer: std::ptr::null_mut(),
            comment_buffer_size: 0,
            comment_size: 0,
            comment_state: 0,
            flags: 0,
            callback: Some(callback),
            user_data: 0,
            op_flags: 0,
            comment_buffer_w: std::ptr::null_mut(),
            mark_of_the_web: std::ptr::null_mut(),
            reserved: [0; 23],
        };
        // SAFETY: `data` and the name it points to outlive the call.
        let handle = unsafe { native::RAROpenArchiveEx((&raw mut data).cast_const()) };
        let archive = NonNull::new(handle.cast_mut()).map(|handle| Archive { handle });
        check(data.open_result as c_int, When::Open)?;
        archive.ok_or_else(|| UnrarError::from(Code::Unknown, When::Open))
    }

    /// The next entry's header, `None` at the end of the archive. Must be followed by
    /// [`Archive::skip`] or [`Archive::read`] before the next call.
    pub fn next(&mut self) -> Result<Option<Header>, UnrarError> {
        let mut name = vec![0 as WideChar; NAME_CAPACITY];
        let mut target = vec![0 as WideChar; NAME_CAPACITY];
        let mut header = native::HeaderDataEx {
            redir_name: target.as_mut_ptr().cast(),
            redir_name_size: NAME_CAPACITY as u32,
            file_name_ex: name.as_mut_ptr().cast(),
            file_name_ex_size: NAME_CAPACITY as u32,
            ..Default::default()
        };
        // SAFETY: the header and both buffers (with their sizes) outlive the call.
        let code = unsafe {
            native::RARReadHeaderEx(self.handle.as_ptr(), (&raw mut header).cast_const())
        };
        if code == native::ERAR_END_ARCHIVE {
            return Ok(None);
        }
        check(code, When::Read)?;
        // Packed struct: copy the fields out before use.
        let (flags, low, high) = (header.flags, header.unp_size, header.unp_size_high);
        let (file_time, redir_type) = (header.file_time, header.redir_type);
        let redirect = match redir_type {
            REDIR_NONE => Redirect::None,
            REDIR_FILE_COPY => Redirect::FileCopy(decode_wide(&target)),
            _ => Redirect::Link,
        };
        Ok(Some(Header {
            name: decode_wide(&name),
            unpacked_size: (u64::from(high) << 32) | u64::from(low),
            flags,
            file_time,
            redirect,
        }))
    }

    pub fn skip(&mut self) -> Result<(), UnrarError> {
        self.process(native::RAR_SKIP, None).map(|_| ())
    }

    /// Unpacks the current entry and hands its data to `write` chunk by chunk. When
    /// `write` returns `false` UnRAR stops at once and this returns `Ok(false)`.
    pub fn read(&mut self, write: &mut dyn FnMut(&[u8]) -> bool) -> Result<bool, UnrarError> {
        let mut sink = Sink {
            write,
            stopped: false,
        };
        let result = self.process(native::RAR_TEST, Some(&mut sink));
        if sink.stopped {
            return Ok(false);
        }
        result.map(|()| true)
    }

    fn process(&mut self, operation: c_int, sink: Option<&mut Sink>) -> Result<(), UnrarError> {
        let handle = self.handle.as_ptr();
        let user_data = sink.map_or(0, |s| s as *mut Sink as native::LPARAM);
        // SAFETY: the sink outlives the RARProcessFileW call and is unregistered
        // right after it, before it goes out of scope.
        let code = unsafe {
            native::RARSetCallback(handle, Some(callback), user_data);
            let code =
                native::RARProcessFileW(handle, operation, std::ptr::null(), std::ptr::null());
            native::RARSetCallback(handle, Some(callback), 0);
            code
        };
        check(code, When::Process)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::mods;

    #[test]
    fn reads_headers_and_data_in_chunks() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.rar");
        std::fs::write(
            &path,
            mods::rar5_custom(&[
                ("dir/a.txt", b"hello", 0x20, None),
                ("b.txt", b"", 0x20, Some((5, "dir/a.txt"))),
                ("c", b"", 0x20, Some((2, "C:\\Windows"))),
            ]),
        )
        .unwrap();
        let mut archive = Archive::open(&path, Mode::Read).unwrap();
        let a = archive.next().unwrap().unwrap();
        assert_eq!(a.name.as_deref().unwrap().replace('\\', "/"), "dir/a.txt");
        assert_eq!(a.unpacked_size, 5);
        assert_eq!(a.redirect, Redirect::None);
        let mut data = Vec::new();
        assert!(
            archive
                .read(&mut |chunk| {
                    data.extend_from_slice(chunk);
                    true
                })
                .unwrap()
        );
        assert_eq!(data, b"hello");
        let b = archive.next().unwrap().unwrap();
        match b.redirect {
            Redirect::FileCopy(Ok(target)) => assert_eq!(target.replace('\\', "/"), "dir/a.txt"),
            other => panic!("{other:?}"),
        }
        archive.skip().unwrap();
        assert_eq!(archive.next().unwrap().unwrap().redirect, Redirect::Link);
        archive.skip().unwrap();
        assert!(archive.next().unwrap().is_none());
    }

    #[test]
    fn a_refusing_writer_stops_unpacking() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("big.rar");
        std::fs::write(&path, mods::rar5_stored(&[("big.bin", &[7u8; 300_000])])).unwrap();
        let mut archive = Archive::open(&path, Mode::Read).unwrap();
        archive.next().unwrap().unwrap();
        let mut calls = 0;
        assert!(
            !archive
                .read(&mut |_| {
                    calls += 1;
                    false
                })
                .unwrap()
        );
        assert_eq!(calls, 1);
    }

    #[test]
    fn missing_archives_fail_to_open() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(Archive::open(&tmp.path().join("none.rar"), Mode::List).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn wide_names_must_be_terminated_valid_utf16() {
        let ok: Vec<u16> = "a/b.txt\0".encode_utf16().collect();
        assert_eq!(decode_wide(&ok).unwrap(), "a/b.txt");
        let lone_surrogate = [u16::from(b'a'), 0xD800, 0];
        assert_eq!(decode_wide(&lone_surrogate).unwrap_err(), "a\u{FFFD}");
        assert!(decode_wide(&[u16::from(b'a'), u16::from(b'b')]).is_err());
    }
}
