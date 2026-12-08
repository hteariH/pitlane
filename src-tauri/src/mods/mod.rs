//! Mod installation: unpack to staging, detect content, install with backups,
//! disable / enable and uninstall.

pub mod archive;
pub mod detect;
pub mod fsops;
pub mod install;
pub mod manage;
mod rar;
pub mod task;

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ModKind {
    Car,
    Track,
    Skin,
    Weather,
}

impl ModKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ModKind::Car => "car",
            ModKind::Track => "track",
            ModKind::Skin => "skin",
            ModKind::Weather => "weather",
        }
    }
}

/// Why a mod operation failed; the UI picks a localized message by code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ModErrorCode {
    NotWritable,
    Encrypted,
    TooLarge,
    UnsafePath,
    Unsupported,
    NoCar,
    /// Two chosen items would be installed into the same folder.
    DuplicateTarget,
    /// The installed car or track is Kunos content, which is never replaced.
    KunosProtected,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ModFailure {
    pub code: ModErrorCode,
    /// File, folder or item the failure is about, or the underlying error text.
    pub detail: String,
}

impl ModFailure {
    pub fn new(code: ModErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
}

impl std::fmt::Display for ModFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.code, self.detail)
    }
}

impl From<AppError> for ModFailure {
    fn from(e: AppError) -> Self {
        ModFailure::new(ModErrorCode::Other, e.to_string())
    }
}

impl From<std::io::Error> for ModFailure {
    fn from(e: std::io::Error) -> Self {
        ModFailure::new(ModErrorCode::Other, e.to_string())
    }
}

/// A single folder name coming from the UI (content id): no separators, drive or `..`.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':'])
}

/// Days since 1970-01-01 for a Gregorian date (H. Hinnant's `days_from_civil`).
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of [`days_from_civil`]: (year, month, day).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `YYYYMMDD-HHMMSS` in UTC; names a backup folder.
pub fn backup_stamp(t: SystemTime) -> String {
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn civil_dates_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2020, 1, 1), 18_262);
        for days in [-1, 0, 59, 11_016, 11_017, 18_262, 20_000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
        assert_eq!(civil_from_days(11_017), (2000, 3, 1));
    }

    #[test]
    fn plain_names() {
        assert!(is_plain_name("ks_bmw_m3"));
        assert!(is_plain_name("my car (v2)"));
        for bad in ["", ".", "..", "a/b", r"a\b", "C:x"] {
            assert!(!is_plain_name(bad), "{bad}");
        }
    }

    #[test]
    fn backup_stamp_is_utc() {
        let t = UNIX_EPOCH + Duration::from_secs(1_733_500_000);
        assert_eq!(backup_stamp(t), "20241206-154640");
    }

    #[test]
    fn failure_serializes_with_camel_case_code() {
        let json =
            serde_json::to_string(&ModFailure::new(ModErrorCode::NotWritable, "D:\\AC")).unwrap();
        assert_eq!(json, r#"{"code":"notWritable","detail":"D:\\AC"}"#);
        let from_io: ModFailure = std::io::Error::other("boom").into();
        assert_eq!(from_io.code, ModErrorCode::Other);
        assert_eq!(from_io.detail, "boom");
    }
}
