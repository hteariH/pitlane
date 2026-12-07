use serde::Serialize;

#[derive(Debug, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "kind", content = "message")]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(String),
    #[error("database error: {0}")]
    Db(String),
    #[error("data format error: {0}")]
    Format(String),
    #[error("cannot resolve directory: {0}")]
    MissingDir(String),
    #[error("internal state is corrupted")]
    Poisoned,
    #[error("internal error: {0}")]
    Internal(String),
    #[error("{0}")]
    Game(String),
    #[error("{0}")]
    Mod(String),
    #[error("{0}")]
    Online(String),
    #[error("{0}")]
    Csp(String),
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::Io(e.to_string())
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::Db(e.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Format(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_kind_and_message() {
        let json = serde_json::to_string(&AppError::Db("locked".into())).unwrap();
        assert_eq!(json, r#"{"kind":"Db","message":"locked"}"#);
    }

    #[test]
    fn mod_errors_display_as_the_bare_message() {
        let e = AppError::Mod("another mod operation is running".into());
        assert_eq!(e.to_string(), "another mod operation is running");
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"Mod","message":"another mod operation is running"}"#
        );
    }

    #[test]
    fn unit_variant_serializes_kind_only() {
        let json = serde_json::to_string(&AppError::Poisoned).unwrap();
        assert_eq!(json, r#"{"kind":"Poisoned"}"#);
    }
}
