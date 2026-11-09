//! Game Launcher commands.

use tauri::{State, async_runtime};

use crate::commands::database::DbState;
use crate::error::AppError;
use crate::launcher::process::{self, ProcessScanStatus, RunningRobloxClients};
use crate::storage::{self, roblox_sessions::SessionProcess};

/// Takes one read-only snapshot of running Roblox Player processes and reconciles
/// persistent session history when the snapshot is complete.
///
/// This command does not open, modify, terminate, or launch any Roblox process.
#[tauri::command]
pub async fn get_running_roblox_clients(
    state: State<'_, DbState>,
) -> Result<RunningRobloxClients, AppError> {
    let db = state.database().cloned();

    let snapshot = async_runtime::spawn_blocking(process::detect)
        .await
        .map_err(|error| {
            eprintln!("[launcher] process detection task failed: {error}");
            AppError::Internal
        })?
        .map_err(|error| {
            eprintln!("[launcher] process detection failed: {error}");
            AppError::Internal
        })?;

    // Never change session history based on an incomplete or unsupported scan.
    if snapshot.status != ProcessScanStatus::Available {
        return Ok(snapshot);
    }

    // Process detection remains useful even when the database is unavailable.
    let Some(db) = db else {
        return Ok(snapshot);
    };

    let mut processes = Vec::new();
    let mut unavailable_process_ids = Vec::new();

    for client in &snapshot.clients {
        match (client.process_creation_time, client.process_started_at) {
            (Some(process_creation_time), Some(process_started_at)) => {
                processes.push(SessionProcess {
                    process_id: client.process_id,
                    process_creation_time,
                    process_started_at,
                });
            }
            _ => unavailable_process_ids.push(client.process_id),
        }
    }

    let now = storage::clock::now_ms();

    let result = async_runtime::spawn_blocking(move || {
        db.with(|conn| {
            storage::roblox_sessions::reconcile_running(
                conn,
                &processes,
                &unavailable_process_ids,
                now,
            )
        })
    })
    .await;

    match result {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            eprintln!("[sessions] live reconciliation failed: {error}");
        }
        Err(error) => {
            eprintln!("[sessions] live reconciliation task failed: {error}");
        }
    }

    Ok(snapshot)
}
