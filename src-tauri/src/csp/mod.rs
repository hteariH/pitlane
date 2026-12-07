//! Custom Shaders Patch (CSP) detection, local-zip install/update with snapshots,
//! one-click rollback, enable/disable, and Online requirement checks.

pub mod catalog;
pub mod detect;
pub mod install;

use serde::{Deserialize, Serialize};

pub const DWRITE_DLL: &str = "dwrite.dll";
pub const DWRITE_DLL_DISABLED_EXT: &str = "dwrite.dll.disabled";
pub const EXTENSION_DIR: &str = "extension";
pub const DISABLED_CSP_SUBDIR: &str = "csp";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CspBackup {
    pub id: String,
    pub created_at: u32,
    pub version: Option<String>,
    pub build: Option<u32>,
    pub had_dwrite: bool,
    pub had_extension: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CspInfo {
    pub installed: bool,
    pub enabled: bool,
    pub version: Option<String>,
    pub build: Option<u32>,
    pub disabled_externally: bool,
    pub backups: Vec<CspBackup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum CspCheck {
    #[default]
    NotRequired,
    Ok,
    Missing,
    Disabled,
    Outdated,
    Unknown,
}

/// Evaluates whether the locally detected CSP satisfies a server's required build number.
pub fn evaluate_requirement(required: Option<u32>, csp: &CspInfo) -> CspCheck {
    let Some(req) = required.filter(|&v| v > 0) else {
        return CspCheck::NotRequired;
    };
    if !csp.installed {
        return CspCheck::Missing;
    }
    if !csp.enabled {
        return CspCheck::Disabled;
    }
    match csp.build {
        Some(build) if build >= req => CspCheck::Ok,
        Some(_) => CspCheck::Outdated,
        None => CspCheck::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_csp_requirement_states() {
        let none = CspInfo::default();
        assert_eq!(evaluate_requirement(None, &none), CspCheck::NotRequired);
        assert_eq!(evaluate_requirement(Some(0), &none), CspCheck::NotRequired);
        assert_eq!(evaluate_requirement(Some(2144), &none), CspCheck::Missing);

        let disabled = CspInfo {
            installed: true,
            enabled: false,
            version: Some("0.2.11".into()),
            build: Some(3462),
            ..CspInfo::default()
        };
        assert_eq!(
            evaluate_requirement(Some(2144), &disabled),
            CspCheck::Disabled
        );

        let outdated = CspInfo {
            installed: true,
            enabled: true,
            version: Some("0.1.79".into()),
            build: Some(2100),
            ..CspInfo::default()
        };
        assert_eq!(
            evaluate_requirement(Some(2144), &outdated),
            CspCheck::Outdated
        );

        let ok = CspInfo {
            installed: true,
            enabled: true,
            version: Some("0.2.11".into()),
            build: Some(3462),
            ..CspInfo::default()
        };
        assert_eq!(evaluate_requirement(Some(2144), &ok), CspCheck::Ok);

        let unknown = CspInfo {
            installed: true,
            enabled: true,
            version: None,
            build: None,
            ..CspInfo::default()
        };
        assert_eq!(
            evaluate_requirement(Some(2144), &unknown),
            CspCheck::Unknown
        );
    }
}
