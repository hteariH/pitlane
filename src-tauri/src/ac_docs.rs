use std::path::PathBuf;

use crate::error::AppError;

/// `Documents\Assetto Corsa`: the game's per-user configuration and output folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcDocs {
    pub root: PathBuf,
}

impl AcDocs {
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn detect() -> Result<Self, AppError> {
        #[cfg(feature = "dev-tools")]
        if let Some(dir) = std::env::var_os("PITLANE_AC_DOCS") {
            return Ok(Self::from_root(dir));
        }
        dirs::document_dir()
            .map(|d| Self::from_root(d.join("Assetto Corsa")))
            .ok_or_else(|| AppError::MissingDir("Documents".into()))
    }

    pub fn cfg_dir(&self) -> PathBuf {
        self.root.join("cfg")
    }

    pub fn race_ini(&self) -> PathBuf {
        self.cfg_dir().join("race.ini")
    }

    pub fn assists_ini(&self) -> PathBuf {
        self.cfg_dir().join("assists.ini")
    }

    pub fn out_dir(&self) -> PathBuf {
        self.root.join("out")
    }

    pub fn race_out(&self) -> PathBuf {
        self.out_dir().join("race_out.json")
    }

    pub fn log_txt(&self) -> PathBuf {
        self.root.join("logs").join("log.txt")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_under_root() {
        let d = AcDocs::from_root(r"C:\Docs\Assetto Corsa");
        assert_eq!(d.cfg_dir(), PathBuf::from(r"C:\Docs\Assetto Corsa\cfg"));
        assert_eq!(
            d.race_ini(),
            PathBuf::from(r"C:\Docs\Assetto Corsa\cfg\race.ini")
        );
        assert_eq!(
            d.assists_ini(),
            PathBuf::from(r"C:\Docs\Assetto Corsa\cfg\assists.ini")
        );
        assert_eq!(d.out_dir(), PathBuf::from(r"C:\Docs\Assetto Corsa\out"));
        assert_eq!(
            d.race_out(),
            PathBuf::from(r"C:\Docs\Assetto Corsa\out\race_out.json")
        );
        assert_eq!(
            d.log_txt(),
            PathBuf::from(r"C:\Docs\Assetto Corsa\logs\log.txt")
        );
    }

    #[test]
    fn detect_ends_with_assetto_corsa() {
        if std::env::var_os("PITLANE_AC_DOCS").is_some() {
            return;
        }
        let d = AcDocs::detect().unwrap();
        assert!(d.root.ends_with("Assetto Corsa"), "{:?}", d.root);
    }
}
