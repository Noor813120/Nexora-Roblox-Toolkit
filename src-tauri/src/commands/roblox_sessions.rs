//! IPC commands for persistent Roblox process session history.

use tauri::State;

use crate::commands::database::DbState;
use crate::error::AppError;
use crate::storage::roblox_sessions::{self, SessionPage, SessionQuery};

/// Returns a page of persistent Roblox session history.
#[tauri::command]
pub async fn list_roblox_sessions(
    state: State<'_, DbState>,
    query: SessionQuery,
) -> Result<SessionPage, AppError> {
    let db = state.database().cloned().ok_or(AppError::Unavailable)?;

    tauri::async_runtime::spawn_blocking(move || {
        db.with(|conn| roblox_sessions::list(conn, &query))
    })
    .await
    .map_err(|error| {
        eprintln!("[sessions] list task failed: {error}");
        AppError::Internal
    })?
    .map_err(AppError::from)
}

/// Explicitly clears persistent Roblox session history.
///
/// This does not stop Roblox processes or delete activity logs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClearSessionHistoryResult {
    pub deleted_count: usize,
}

#[tauri::command]
pub async fn clear_roblox_session_history(
    state: State<'_, DbState>,
) -> Result<ClearSessionHistoryResult, AppError> {
    let db = state.database().cloned().ok_or(AppError::Unavailable)?;

    let deleted_count =
        tauri::async_runtime::spawn_blocking(move || db.with(|conn| roblox_sessions::clear(conn)))
            .await
            .map_err(|error| {
                eprintln!("[sessions] clear task failed: {error}");
                AppError::Internal
            })?
            .map_err(AppError::from)?;

    Ok(ClearSessionHistoryResult { deleted_count })
}
