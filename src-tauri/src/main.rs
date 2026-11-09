// Hides the extra console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Nexora backend.
//!
//! Rust owns every Windows process operation, task and sensitive action; the React frontend only
//! presents state and sends typed commands. See `docs/ARCHITECTURE.md`.

mod automation;
mod commands;
mod error;
mod launcher;
mod monitoring;
mod platform;
mod scripts;
mod security;
mod storage;

use tauri::Manager;

/// Reconciles persisted Roblox sessions against one complete startup process snapshot.
///
/// A failed or unsupported scan must never mark existing sessions as interrupted.
fn reconcile_sessions_on_startup(db: &storage::Database) {
    let snapshot = match launcher::process::detect() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!(
                "[sessions] startup process scan failed; existing sessions were left unchanged: {error}"
            );
            return;
        }
    };

    if snapshot.status != launcher::process::ProcessScanStatus::Available {
        return;
    }

    let mut processes = Vec::new();
    let mut unavailable_process_ids = Vec::new();

    for client in &snapshot.clients {
        match (client.process_creation_time, client.process_started_at) {
            (Some(process_creation_time), Some(process_started_at)) => {
                processes.push(storage::roblox_sessions::SessionProcess {
                    process_id: client.process_id,
                    process_creation_time,
                    process_started_at,
                });
            }
            _ => {
                // Keep existing sessions for this PID from being incorrectly interrupted.
                unavailable_process_ids.push(client.process_id);
            }
        }
    }

    let now = storage::clock::now_ms();

    if let Err(error) = db.with(|conn| {
        storage::roblox_sessions::reconcile_startup(conn, &processes, &unavailable_process_ids, now)
    }) {
        eprintln!("[sessions] startup reconciliation failed: {error}");
    }
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // A database problem must not stop the window from opening: the UI explains it.
            let state = match commands::database::resolve_db_path(app.handle()) {
                Ok(path) => commands::database::init_state(&path, storage::clock::now_ms()),
                Err(message) => {
                    eprintln!("[storage] {message}");
                    commands::database::unavailable_state(message)
                }
            };

            // Reconcile only when the database is available. This completes before the
            // application state is exposed to frontend commands.
            if let Some(db) = state.database() {
                reconcile_sessions_on_startup(db);
            }

            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::system_info,
            commands::database::database_status,
            commands::database::get_setting,
            commands::database::list_settings,
            commands::database::set_setting,
            commands::database::delete_setting,
            commands::database::list_profiles,
            commands::database::create_profile,
            commands::database::update_profile,
            commands::database::delete_profile,
            commands::database::list_automation_profiles,
            commands::database::create_automation_profile,
            commands::database::update_automation_profile,
            commands::database::delete_automation_profile,
            commands::database::list_activity_logs,
            commands::database::create_activity_log,
            commands::database::clear_old_activity_logs,
            commands::database::backup_database,
            commands::database::restore_database,
            commands::roblox::detect_roblox,
            commands::roblox::get_install_selection,
            commands::roblox::set_preferred_install,
            commands::launcher::get_running_roblox_clients,
            commands::roblox_launch::launch_roblox_place,
            commands::roblox_sessions::list_roblox_sessions,
            commands::roblox_sessions::clear_roblox_session_history,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Nexora");

    app.run(|handle, event| {
        // Flush the write-ahead log so the database file on disk is complete when the app closes.
        if let tauri::RunEvent::Exit = event
            && let Some(state) = handle.try_state::<commands::database::DbState>()
        {
            commands::database::checkpoint_on_exit(&state);
        }
    });
}
