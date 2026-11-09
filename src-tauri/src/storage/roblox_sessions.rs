//! Persistent history of detected Roblox Player processes.
//!
//! A process is identified by PID + Windows process creation time. PID alone is not
//! sufficient because Windows can reuse process IDs.
//!
//! Session history is independent of activity-log retention and is only deleted
//! through the explicit clear operation.

use std::collections::HashSet;

use rusqlite::{Connection, Row, params, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::errors::{Result, StorageError};

pub const DEFAULT_PAGE: u32 = 50;
pub const MAX_PAGE: u32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum SessionStatus {
    Running,
    Ended,
    Interrupted,
}

impl SessionStatus {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "running" => Ok(Self::Running),
            "ended" => Ok(Self::Ended),
            "interrupted" => Ok(Self::Interrupted),
            other => Err(StorageError::Corrupt(format!(
                "unknown Roblox session status {other:?}"
            ))),
        }
    }
}

/// A process with a successfully queried Windows creation time.
///
/// `process_creation_time` is the original FILETIME value, in 100-nanosecond
/// ticks since 1601 UTC. `process_started_at` is UTC milliseconds since 1970.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionProcess {
    pub process_id: u32,
    pub process_creation_time: i64,
    pub process_started_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RobloxSession {
    pub id: i64,
    pub process_id: u32,
    pub process_creation_time: i64,
    pub process_started_at: i64,
    pub detected_at: i64,
    pub last_seen_at: i64,
    pub ended_at: Option<i64>,
    pub status: SessionStatus,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionQuery {
    /// Page size; default 50, between 1 and 200.
    #[serde(default)]
    pub limit: Option<u32>,
    /// Return entries older than this session ID.
    #[serde(default)]
    pub before_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionPage {
    pub items: Vec<RobloxSession>,
    pub next_before_id: Option<i64>,
}

const COLUMNS: &str = "
    id,
    process_id,
    process_creation_time,
    process_started_at,
    detected_at,
    last_seen_at,
    ended_at,
    status
";

type RawSession = (i64, i64, i64, i64, i64, i64, Option<i64>, String);

fn from_row(row: &Row<'_>) -> rusqlite::Result<RawSession> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
    ))
}

fn build(raw: RawSession) -> Result<RobloxSession> {
    let process_id = u32::try_from(raw.1)
        .map_err(|_| StorageError::Corrupt("invalid stored Roblox process ID".into()))?;

    Ok(RobloxSession {
        id: raw.0,
        process_id,
        process_creation_time: raw.2,
        process_started_at: raw.3,
        detected_at: raw.4,
        last_seen_at: raw.5,
        ended_at: raw.6,
        status: SessionStatus::parse(&raw.7)?,
    })
}

fn validate_processes(
    processes: &[SessionProcess],
    unavailable_process_ids: &[u32],
    now_ms: i64,
) -> Result<()> {
    if now_ms <= 0 {
        return Err(StorageError::Invalid(
            "session timestamp must be positive".into(),
        ));
    }

    let mut identities = HashSet::new();

    for process in processes {
        if process.process_id == 0
            || process.process_creation_time <= 0
            || process.process_started_at <= 0
        {
            return Err(StorageError::Invalid(
                "invalid Roblox process identity".into(),
            ));
        }

        if !identities.insert((process.process_id, process.process_creation_time)) {
            return Err(StorageError::Invalid(
                "duplicate Roblox process identity".into(),
            ));
        }
    }

    let current_pids: HashSet<u32> = processes.iter().map(|p| p.process_id).collect();

    if unavailable_process_ids
        .iter()
        .any(|pid| *pid == 0 || current_pids.contains(pid))
    {
        return Err(StorageError::Invalid(
            "invalid or conflicting untrackable process ID".into(),
        ));
    }

    Ok(())
}

/// Reconciles the first successful process snapshot after application startup.
///
/// Previously running sessions that cannot be matched are marked interrupted.
/// Their actual termination time is unknown, so `ended_at` remains NULL.
pub fn reconcile_startup(
    conn: &mut Connection,
    processes: &[SessionProcess],
    unavailable_process_ids: &[u32],
    now_ms: i64,
) -> Result<()> {
    reconcile(conn, processes, unavailable_process_ids, now_ms, true)
}

/// Reconciles a successful complete process snapshot while Nexora is running.
///
/// Missing processes are marked ended only when their PID is not currently
/// present with an unavailable creation-time query.
pub fn reconcile_running(
    conn: &mut Connection,
    processes: &[SessionProcess],
    unavailable_process_ids: &[u32],
    now_ms: i64,
) -> Result<()> {
    reconcile(conn, processes, unavailable_process_ids, now_ms, false)
}

fn reconcile(
    conn: &mut Connection,
    processes: &[SessionProcess],
    unavailable_process_ids: &[u32],
    now_ms: i64,
    startup: bool,
) -> Result<()> {
    validate_processes(processes, unavailable_process_ids, now_ms)?;

    let unavailable: HashSet<u32> = unavailable_process_ids.iter().copied().collect();

    let tx = conn.transaction()?;

    // Capture the sessions that were running before this snapshot.
    let existing: Vec<(i64, i64, i64)> = {
        let mut stmt = tx.prepare_cached(
            "SELECT id, process_id, process_creation_time
             FROM roblox_sessions
             WHERE status = 'running'",
        )?;

        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<std::result::Result<_, _>>()?
    };

    // Refresh matching sessions or insert newly detected processes.
    // An interrupted session can resume only when its exact process identity returns.
    for process in processes {
        let updated = tx.execute(
            "UPDATE roblox_sessions
             SET last_seen_at = ?1,
                 status = 'running'
             WHERE process_id = ?2
               AND process_creation_time = ?3
               AND status IN ('running', 'interrupted')",
            params![
                now_ms,
                i64::from(process.process_id),
                process.process_creation_time
            ],
        )?;

        if updated == 0 {
            // A previously ended identity must not silently become running again.
            let already_recorded: bool = tx.query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM roblox_sessions
                    WHERE process_id = ?1
                      AND process_creation_time = ?2
                )",
                params![i64::from(process.process_id), process.process_creation_time],
                |row| row.get(0),
            )?;

            if !already_recorded {
                tx.execute(
                    "INSERT INTO roblox_sessions (
                        process_id,
                        process_creation_time,
                        process_started_at,
                        detected_at,
                        last_seen_at,
                        ended_at,
                        status
                    ) VALUES (?1, ?2, ?3, ?4, ?4, NULL, 'running')",
                    params![
                        i64::from(process.process_id),
                        process.process_creation_time,
                        process.process_started_at,
                        now_ms
                    ],
                )?;
            }
        }
    }

    // Resolve sessions that were running before this scan but were not matched.
    for (id, old_pid, old_creation_time) in existing {
        let matched = processes.iter().any(|process| {
            i64::from(process.process_id) == old_pid
                && process.process_creation_time == old_creation_time
        });

        if matched {
            continue;
        }

        let pid = u32::try_from(old_pid)
            .map_err(|_| StorageError::Corrupt("invalid stored process ID".into()))?;

        // A process with this PID exists, but Windows did not provide its
        // creation time. We cannot safely determine whether it is the same process.
        if unavailable.contains(&pid) {
            continue;
        }

        if startup {
            tx.execute(
                "UPDATE roblox_sessions
                 SET status = 'interrupted'
                 WHERE id = ?1 AND status = 'running'",
                [id],
            )?;
        } else {
            tx.execute(
                "UPDATE roblox_sessions
                 SET status = 'ended', ended_at = ?1
                 WHERE id = ?2 AND status = 'running'",
                params![now_ms, id],
            )?;
        }
    }

    tx.commit()?;
    Ok(())
}

/// Returns one page of session history, newest first.
pub fn list(conn: &Connection, query: &SessionQuery) -> Result<SessionPage> {
    let limit = match query.limit {
        None => DEFAULT_PAGE,
        Some(0) => {
            return Err(StorageError::Invalid("limit must be at least 1".into()));
        }
        Some(value) => value.min(MAX_PAGE),
    };

    if query.before_id.is_some_and(|id| id <= 0) {
        return Err(StorageError::Invalid("before_id must be positive".into()));
    }

    let mut sql = format!("SELECT {COLUMNS} FROM roblox_sessions");

    let mut args: Vec<Value> = Vec::new();

    if let Some(before_id) = query.before_id {
        sql.push_str(" WHERE id < ?");
        args.push(before_id.into());
    }

    sql.push_str(" ORDER BY id DESC LIMIT ?");
    args.push((i64::from(limit) + 1).into());

    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), from_row)?;

    let mut items = Vec::with_capacity(limit as usize + 1);

    for row in rows {
        items.push(build(row?)?);
    }

    let has_more = items.len() > limit as usize;
    items.truncate(limit as usize);

    let next_before_id = if has_more {
        items.last().map(|session| session.id)
    } else {
        None
    };

    Ok(SessionPage {
        items,
        next_before_id,
    })
}

/// Explicitly deletes session history. Does not touch activity logs or processes.
pub fn clear(conn: &Connection) -> Result<usize> {
    Ok(conn.execute("DELETE FROM roblox_sessions", [])?)
}

#[cfg(test)]
pub fn count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM roblox_sessions", [], |row| row.get(0))?)
}

#[cfg(test)]
mod tests {

    #[test]
    fn interrupted_session_resumes_when_exact_process_identity_returns() {
        let (_temp, db) = fresh();

        db.with(|conn| {
            let first = process(100, 10_000, 1_000);

            reconcile_startup(conn, &[], &[], 2_000)?;
            reconcile_running(conn, std::slice::from_ref(&first), &[], 3_000)?;

            // Simulate a restart where the process was not observed.
            reconcile_startup(conn, &[], &[], 4_000)?;

            let interrupted = list(conn, &query())?;
            assert_eq!(interrupted.items.len(), 1);
            assert_eq!(interrupted.items[0].status, SessionStatus::Interrupted);

            // The exact same process identity is detected again.
            reconcile_running(conn, std::slice::from_ref(&first), &[], 5_000)?;

            let resumed = list(conn, &query())?;
            assert_eq!(resumed.items.len(), 1);

            let session = &resumed.items[0];
            assert_eq!(session.status, SessionStatus::Running);
            assert_eq!(session.detected_at, 3_000);
            assert_eq!(session.process_started_at, 1_000);
            assert_eq!(session.last_seen_at, 5_000);
            assert_eq!(session.ended_at, None);

            Ok(())
        })
        .unwrap();
    }

    use super::*;
    use crate::storage::test_support::fresh;

    fn process(pid: u32, creation: i64, started: i64) -> SessionProcess {
        SessionProcess {
            process_id: pid,
            process_creation_time: creation,
            process_started_at: started,
        }
    }

    fn query() -> SessionQuery {
        SessionQuery::default()
    }

    #[test]
    fn startup_reconciliation_inserts_and_resumes_sessions() {
        let (_temp, db) = fresh();

        db.with(|conn| {
            let first = process(100, 10_000, 1_000);

            reconcile_startup(conn, std::slice::from_ref(&first), &[], 2_000)?;

            let page = list(conn, &query())?;
            assert_eq!(page.items.len(), 1);
            assert_eq!(page.items[0].status, SessionStatus::Running);
            assert_eq!(page.items[0].detected_at, 2_000);

            reconcile_startup(conn, &[first], &[], 3_000)?;

            let page = list(conn, &query())?;
            assert_eq!(page.items.len(), 1);
            assert_eq!(page.items[0].last_seen_at, 3_000);
            assert_eq!(page.items[0].detected_at, 2_000);

            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn startup_marks_unmatched_sessions_interrupted() {
        let (_temp, db) = fresh();

        db.with(|conn| {
            reconcile_startup(conn, &[process(100, 10_000, 1_000)], &[], 2_000)?;

            reconcile_startup(conn, &[], &[], 5_000)?;

            let page = list(conn, &query())?;
            assert_eq!(page.items[0].status, SessionStatus::Interrupted);
            assert_eq!(page.items[0].ended_at, None);
            assert_eq!(page.items[0].last_seen_at, 2_000);

            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn normal_scan_marks_missing_sessions_ended() {
        let (_temp, db) = fresh();

        db.with(|conn| {
            reconcile_startup(conn, &[process(100, 10_000, 1_000)], &[], 2_000)?;

            reconcile_running(conn, &[], &[], 4_000)?;

            let page = list(conn, &query())?;
            assert_eq!(page.items[0].status, SessionStatus::Ended);
            assert_eq!(page.items[0].ended_at, Some(4_000));

            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn unavailable_creation_time_does_not_end_session() {
        let (_temp, db) = fresh();

        db.with(|conn| {
            reconcile_startup(conn, &[process(100, 10_000, 1_000)], &[], 2_000)?;

            reconcile_running(conn, &[], &[100], 4_000)?;

            let page = list(conn, &query())?;
            assert_eq!(page.items[0].status, SessionStatus::Running);
            assert_eq!(page.items[0].last_seen_at, 2_000);

            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn pid_reuse_creates_a_distinct_session() {
        let (_temp, db) = fresh();

        db.with(|conn| {
            reconcile_startup(conn, &[process(100, 10_000, 1_000)], &[], 2_000)?;

            reconcile_running(conn, &[process(100, 20_000, 3_000)], &[], 4_000)?;

            let page = list(conn, &query())?;
            assert_eq!(page.items.len(), 2);
            assert_eq!(page.items[0].process_creation_time, 20_000);
            assert_eq!(page.items[0].status, SessionStatus::Running);
            assert_eq!(page.items[1].process_creation_time, 10_000);
            assert_eq!(page.items[1].status, SessionStatus::Ended);

            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn invalid_and_duplicate_processes_are_rejected() {
        let (_temp, db) = fresh();

        db.with(|conn| {
            assert!(matches!(
                reconcile_running(conn, &[process(0, 10_000, 1_000)], &[], 2_000),
                Err(StorageError::Invalid(_))
            ));

            assert!(matches!(
                reconcile_running(
                    conn,
                    &[process(100, 10_000, 1_000), process(100, 10_000, 1_000)],
                    &[],
                    2_000
                ),
                Err(StorageError::Invalid(_))
            ));

            assert_eq!(count(conn)?, 0);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn clearing_history_does_not_affect_other_tables() {
        let (_temp, db) = fresh();

        db.with(|conn| {
            reconcile_startup(conn, &[process(100, 10_000, 1_000)], &[], 2_000)?;

            assert_eq!(clear(conn)?, 1);
            assert_eq!(count(conn)?, 0);

            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn list_returns_newest_first_and_paginates() {
        let (_temp, db) = fresh();

        db.with(|conn| {
            for i in 1..=23 {
                reconcile_startup(
                    conn,
                    &[process(i, i64::from(i) * 10_000, 1_000)],
                    &[],
                    i64::from(i) * 2_000,
                )?;
                reconcile_running(conn, &[], &[], i64::from(i) * 2_000 + 1)?;
            }

            let first = list(
                conn,
                &SessionQuery {
                    limit: Some(10),
                    ..query()
                },
            )?;

            assert_eq!(first.items.len(), 10);
            assert!(first.next_before_id.is_some());

            let second = list(
                conn,
                &SessionQuery {
                    limit: Some(10),
                    before_id: first.next_before_id,
                },
            )?;

            assert_eq!(second.items.len(), 10);
            assert!(second.next_before_id.is_some());

            let third = list(
                conn,
                &SessionQuery {
                    limit: Some(10),
                    before_id: second.next_before_id,
                },
            )?;

            assert_eq!(third.items.len(), 3);
            assert_eq!(third.next_before_id, None);

            Ok(())
        })
        .unwrap();
    }
}
