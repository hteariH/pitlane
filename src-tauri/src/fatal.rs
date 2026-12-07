use crate::error::AppError;

/// User-facing text for a startup failure. Pure so it can be unit tested.
pub fn startup_failure_message(stage: &str, err: &AppError) -> String {
    format!(
        "Pitlane could not start (while {stage}).\n\n{err}\n\n\
         Your data has not been changed. Details may be in the log files under %APPDATA%\\Pitlane\\logs."
    )
}

/// Logs the failure, tells the user in a native message box, and exits.
/// Never touches user data. Safe to call before the logger exists.
pub fn fatal(stage: &str, err: &AppError) -> ! {
    log::error!("startup failed: {stage}: {err}");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Pitlane")
        .set_description(startup_failure_message(stage, err))
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
    std::process::exit(1)
}

/// Writes panics to the log before the default hook runs so log files record any
/// unexpected panic (including recovered scanner panics or fatal main-thread panics).
pub fn log_panics() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        default_hook(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_contains_stage_and_error_text() {
        let err =
            AppError::Db("user.db schema 99 is newer than supported 1; update Pitlane".into());
        let msg = startup_failure_message("opening user.db", &err);
        assert!(msg.contains("opening user.db"));
        assert!(msg.contains(&err.to_string()));
        assert!(msg.contains("update Pitlane"));
    }

    #[test]
    fn message_paragraphs_are_not_indented() {
        let msg = startup_failure_message("x", &AppError::Io("y".into()));
        assert!(
            !msg.contains("\n "),
            "no line may start with a space: {msg:?}"
        );
    }
}
