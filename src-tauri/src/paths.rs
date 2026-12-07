use std::path::{Path, PathBuf};

use crate::error::AppError;

pub const APP_DIR_NAME: &str = "Pitlane";

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub backups_dir: PathBuf,
    pub user_db_path: PathBuf,
    pub index_db_path: PathBuf,
    pub thumbs_dir: PathBuf,
    /// Staging for mod archives being unpacked; emptied at startup.
    pub tmp_dir: PathBuf,
    /// Content replaced by mod installs, one timestamped folder per install.
    pub mod_backups_dir: PathBuf,
    /// Snapshots taken before CSP installs/updates for one-click rollback.
    pub csp_backups_dir: PathBuf,
    /// Disposable cache of the last successful lobby server list.
    pub lobby_cache_path: PathBuf,
}

impl AppPaths {
    pub fn from_roots(roaming: &Path, local: &Path) -> Self {
        let data_dir = roaming.join(APP_DIR_NAME);
        let cache_dir = local.join(APP_DIR_NAME);
        Self {
            logs_dir: data_dir.join("logs"),
            backups_dir: data_dir.join("backups"),
            user_db_path: data_dir.join("user.db"),
            index_db_path: cache_dir.join("index.db"),
            thumbs_dir: cache_dir.join("thumbs"),
            tmp_dir: cache_dir.join("tmp"),
            mod_backups_dir: data_dir.join("backups").join("mods"),
            csp_backups_dir: data_dir.join("backups").join("csp"),
            lobby_cache_path: cache_dir.join("lobby_cache.json"),
            data_dir,
            cache_dir,
        }
    }

    pub fn detect() -> Result<Self, AppError> {
        let roaming = dirs::data_dir().ok_or_else(|| AppError::MissingDir("APPDATA".into()))?;
        let local =
            dirs::data_local_dir().ok_or_else(|| AppError::MissingDir("LOCALAPPDATA".into()))?;
        Ok(Self::from_roots(&roaming, &local))
    }

    pub fn ensure_dirs(&self) -> Result<(), AppError> {
        for dir in [
            &self.data_dir,
            &self.cache_dir,
            &self.logs_dir,
            &self.backups_dir,
            &self.thumbs_dir,
            &self.tmp_dir,
            &self.mod_backups_dir,
            &self.csp_backups_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_roots_builds_layout() {
        let p = AppPaths::from_roots(Path::new(r"C:\R"), Path::new(r"C:\L"));
        assert_eq!(p.data_dir, PathBuf::from(r"C:\R\Pitlane"));
        assert_eq!(p.cache_dir, PathBuf::from(r"C:\L\Pitlane"));
        assert_eq!(p.logs_dir, PathBuf::from(r"C:\R\Pitlane\logs"));
        assert_eq!(p.backups_dir, PathBuf::from(r"C:\R\Pitlane\backups"));
        assert_eq!(p.user_db_path, PathBuf::from(r"C:\R\Pitlane\user.db"));
        assert_eq!(p.index_db_path, PathBuf::from(r"C:\L\Pitlane\index.db"));
        assert_eq!(p.thumbs_dir, PathBuf::from(r"C:\L\Pitlane\thumbs"));
        assert_eq!(p.tmp_dir, PathBuf::from(r"C:\L\Pitlane\tmp"));
        assert_eq!(
            p.mod_backups_dir,
            PathBuf::from(r"C:\R\Pitlane\backups\mods")
        );
        assert_eq!(
            p.csp_backups_dir,
            PathBuf::from(r"C:\R\Pitlane\backups\csp")
        );
        assert_eq!(
            p.lobby_cache_path,
            PathBuf::from(r"C:\L\Pitlane\lobby_cache.json")
        );
    }

    #[test]
    fn ensure_dirs_creates_all_and_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let p = AppPaths::from_roots(&tmp.path().join("roaming"), &tmp.path().join("local"));
        p.ensure_dirs().unwrap();
        p.ensure_dirs().unwrap();
        for d in [
            &p.data_dir,
            &p.cache_dir,
            &p.logs_dir,
            &p.backups_dir,
            &p.thumbs_dir,
            &p.tmp_dir,
            &p.mod_backups_dir,
            &p.csp_backups_dir,
        ] {
            assert!(d.is_dir(), "{} missing", d.display());
        }
    }
}
