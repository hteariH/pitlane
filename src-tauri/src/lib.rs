mod ac_detect;
pub mod ac_docs;
mod commands;
mod content;
mod csp;
mod csp_commands;
mod drive;
mod drive_commands;
mod env_check;
mod error;
mod fatal;
mod favourites;
mod game_task;
mod history;
mod indexdb;
pub mod ini;
mod launcher;
mod library;
mod library_commands;
mod mod_commands;
mod mods;
mod online;
mod online_commands;
mod paths;
mod race_ini;
mod race_out;
mod scan_task;
mod scanner;
mod settings;
mod state;
mod thumbs;
mod updater;
mod user_tags;
mod userdata;
mod userdb;
mod watcher;
mod weather;

#[cfg(any(test, feature = "dev-tools"))]
pub mod fake_ac;

#[cfg(feature = "dev-tools")]
pub mod dev;

use tauri::Manager;
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

pub fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .error_handling(tauri_specta::ErrorHandlingMode::Result)
        .commands(tauri_specta::collect_commands![
            commands::get_settings,
            commands::set_settings,
            commands::detect_ac_root,
            commands::check_ac_root,
            commands::check_environment,
            commands::get_app_info,
            commands::open_app_dir,
            commands::export_user_data,
            commands::import_user_data,
            commands::check_for_updates,
            library_commands::list_cars,
            library_commands::get_car,
            library_commands::list_tracks,
            library_commands::get_track,
            library_commands::library_facets,
            library_commands::set_favourite,
            library_commands::start_scan,
            library_commands::get_scan_status,
            library_commands::get_user_tags,
            library_commands::set_user_tag,
            drive_commands::get_drive_setup,
            drive_commands::set_drive_setup,
            drive_commands::list_weathers,
            drive_commands::recent_setups,
            drive_commands::launch_game,
            drive_commands::get_game_status,
            drive_commands::clear_game_status,
            mod_commands::analyze_mods,
            mod_commands::get_mod_status,
            mod_commands::install_mods,
            mod_commands::discard_mods,
            mod_commands::list_disabled,
            mod_commands::set_content_enabled,
            mod_commands::delete_content,
            csp_commands::get_csp_info,
            csp_commands::list_csp_releases,
            csp_commands::get_csp_job_status,
            csp_commands::download_and_install_csp,
            csp_commands::cancel_csp_download,
            csp_commands::clear_csp_job_status,
            csp_commands::install_csp,
            csp_commands::set_csp_enabled,
            csp_commands::rollback_csp,
            online_commands::get_online_identity,
            online_commands::get_online_status,
            online_commands::refresh_servers,
            online_commands::list_servers,
            online_commands::get_server_details,
            online_commands::add_server,
            online_commands::remove_manual_server,
            online_commands::set_server_favourite,
            online_commands::join_server,
        ])
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    fatal::log_panics();
    let paths =
        paths::AppPaths::detect().unwrap_or_else(|e| fatal::fatal("resolving app directories", &e));
    paths
        .ensure_dirs()
        .unwrap_or_else(|e| fatal::fatal("creating app directories", &e));
    let builder = specta_builder();
    let thumbs_dir = paths.thumbs_dir.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([
                    Target::new(TargetKind::Stdout),
                    Target::new(TargetKind::Folder {
                        path: paths.logs_dir.clone(),
                        file_name: Some("pitlane".into()),
                    }),
                ])
                .max_file_size(5_000_000)
                .rotation_strategy(RotationStrategy::KeepSome(10))
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("thumb", move |_ctx, request, responder| {
            let dir = thumbs_dir.clone();
            let key = request.uri().path().trim_start_matches('/').to_string();
            std::thread::spawn(move || {
                let response = match thumbs::read_thumb(&dir, &key) {
                    Some(bytes) => tauri::http::Response::builder()
                        .header(
                            tauri::http::header::CONTENT_TYPE,
                            thumbs::content_type(&key),
                        )
                        .header(
                            tauri::http::header::CACHE_CONTROL,
                            "max-age=31536000, immutable",
                        )
                        .body(bytes),
                    None => tauri::http::Response::builder()
                        .status(404)
                        .body(Vec::new()),
                };
                responder.respond(response.expect("static response parts are valid"));
            });
        })
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            let db = userdb::open(&paths.user_db_path)
                .unwrap_or_else(|e| fatal::fatal("opening user.db", &e));
            let index_db = indexdb::open(&paths.index_db_path)
                .unwrap_or_else(|e| fatal::fatal("opening index.db", &e));
            let mut current =
                settings::load(&db).unwrap_or_else(|e| fatal::fatal("reading settings", &e));
            if current.ac_root.is_none()
                && let Some(found) = ac_detect::detect()
            {
                current.ac_root = Some(found.display().to_string());
                if let Err(e) = settings::save(&db, &current) {
                    log::error!("cannot save detected game folder: {e}");
                }
            }
            // Leftovers of mod jobs interrupted by a crash or a forced exit.
            if let Err(e) = mods::fsops::clear_dir(&paths.tmp_dir) {
                log::warn!("cannot empty {}: {e}", paths.tmp_dir.display());
            }
            let state = state::AppState::new(db, index_db, paths.clone());
            let root = ac_detect::scannable_root(current.ac_root.clone());
            state.start_scan(root.clone());
            state.watch_content(root);
            app.manage(state);
            log::info!(
                "Pitlane {} started, data dir {}",
                app.package_info().version,
                paths.data_dir.display()
            );
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    /// Regenerates `src/bindings.ts`. CI fails if the committed file differs.
    #[test]
    fn export_bindings() {
        super::specta_builder()
            .export(
                specta_typescript::Typescript::default().header("// @ts-nocheck\n"),
                "../src/bindings.ts",
            )
            .expect("failed to export TypeScript bindings");
    }
}
