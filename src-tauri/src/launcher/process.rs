// Read-only discovery of running Roblox Player processes.
//
// A matching process is evidence that RobloxPlayerBeta.exe exists in the process
// snapshot. It does not prove that the process is responsive, logged in, or in a game.
//
// Process creation time is queried with PROCESS_QUERY_LIMITED_INFORMATION.
// If that query fails, the process remains visible but cannot be session-tracked.

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ProcessScanStatus {
    #[allow(dead_code)]
    Available,
    #[allow(dead_code)]
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RunningRobloxClient {
    pub process_id: u32,
    pub executable_name: String,

    /// Original Windows FILETIME: 100-nanosecond ticks since 1601 UTC.
    /// None means Windows did not allow the creation-time query.
    pub process_creation_time: Option<i64>,

    /// Process creation time as UTC milliseconds since 1970.
    /// None means Windows did not allow the creation-time query.
    pub process_started_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RunningRobloxClients {
    pub status: ProcessScanStatus,
    pub clients: Vec<RunningRobloxClient>,
}

#[cfg(any(windows, test))]
const ROBLOX_PLAYER_EXE: &str = "RobloxPlayerBeta.exe";

#[cfg(any(windows, test))]
fn is_roblox_player_executable(name: &str) -> bool {
    name.eq_ignore_ascii_case(ROBLOX_PLAYER_EXE)
}

#[cfg(any(windows, test))]
fn filetime_to_unix_ms(filetime_ticks: u64) -> Option<i64> {
    const WINDOWS_TO_UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    const TICKS_PER_MILLISECOND: u64 = 10_000;

    let unix_ticks = filetime_ticks.checked_sub(WINDOWS_TO_UNIX_EPOCH_TICKS)?;
    i64::try_from(unix_ticks / TICKS_PER_MILLISECOND).ok()
}

#[cfg(any(windows, test))]
fn collect_matching_clients(
    entries: impl IntoIterator<Item = (u32, String)>,
) -> Vec<RunningRobloxClient> {
    let mut clients: Vec<_> = entries
        .into_iter()
        .filter_map(|(process_id, executable_name)| {
            is_roblox_player_executable(&executable_name).then_some(RunningRobloxClient {
                process_id,
                executable_name,
                process_creation_time: None,
                process_started_at: None,
            })
        })
        .collect();

    clients.sort_by_key(|client| client.process_id);
    clients
}

#[cfg(windows)]
fn query_process_creation_time(process_id: u32) -> Option<(i64, i64)> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    struct ProcessHandle(HANDLE);

    impl Drop for ProcessHandle {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    let handle =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?;

    let handle = ProcessHandle(handle);

    let mut creation_time = FILETIME::default();
    let mut exit_time = FILETIME::default();
    let mut kernel_time = FILETIME::default();
    let mut user_time = FILETIME::default();

    unsafe {
        GetProcessTimes(
            handle.0,
            &mut creation_time,
            &mut exit_time,
            &mut kernel_time,
            &mut user_time,
        )
    }
    .ok()?;

    let ticks =
        (u64::from(creation_time.dwHighDateTime) << 32) | u64::from(creation_time.dwLowDateTime);

    let raw_creation_time = i64::try_from(ticks).ok()?;
    let started_at = filetime_to_unix_ms(ticks)?;

    Some((raw_creation_time, started_at))
}

/// Takes one read-only snapshot of the running process list.
#[cfg(windows)]
pub fn detect() -> Result<RunningRobloxClients, String> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    struct SnapshotHandle(HANDLE);

    impl Drop for SnapshotHandle {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .map_err(|error| format!("Could not create process snapshot: {error}"))?;

    let snapshot = SnapshotHandle(snapshot);

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    unsafe { Process32FirstW(snapshot.0, &mut entry) }
        .map_err(|error| format!("Could not read the first process entry: {error}"))?;

    let mut entries = Vec::new();

    loop {
        let name_length = entry
            .szExeFile
            .iter()
            .position(|character| *character == 0)
            .unwrap_or(entry.szExeFile.len());

        let executable_name = String::from_utf16_lossy(&entry.szExeFile[..name_length]);

        entries.push((entry.th32ProcessID, executable_name));

        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        match unsafe { Process32NextW(snapshot.0, &mut entry) } {
            Ok(()) => {}
            Err(error) if error.code().0 == 0x8007_0012_u32 as i32 => {
                break;
            }
            Err(error) => {
                return Err(format!("Could not continue process enumeration: {error}"));
            }
        }
    }

    let mut clients = collect_matching_clients(entries);

    // Query creation time only for matching Roblox Player processes.
    // A per-process access failure does not invalidate the entire snapshot.
    for client in &mut clients {
        if let Some((creation_time, started_at)) = query_process_creation_time(client.process_id) {
            client.process_creation_time = Some(creation_time);
            client.process_started_at = Some(started_at);
        }
    }

    Ok(RunningRobloxClients {
        status: ProcessScanStatus::Available,
        clients,
    })
}

/// Process discovery is currently implemented only on Windows.
#[cfg(not(windows))]
pub fn detect() -> Result<RunningRobloxClients, String> {
    Ok(RunningRobloxClients {
        status: ProcessScanStatus::Unsupported,
        clients: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_exact_player_executable_case_insensitively() {
        assert!(is_roblox_player_executable("RobloxPlayerBeta.exe"));
        assert!(is_roblox_player_executable("robloxplayerbeta.exe"));
        assert!(is_roblox_player_executable("ROBLOXPLAYERBETA.EXE"));

        assert!(!is_roblox_player_executable("RobloxStudioBeta.exe"));
        assert!(!is_roblox_player_executable("RobloxPlayerLauncher.exe"));
        assert!(!is_roblox_player_executable("Other.exe"));
        assert!(!is_roblox_player_executable("RobloxPlayerBeta.exe.old"));
    }

    #[test]
    fn collects_only_matching_processes() {
        let clients = collect_matching_clients([
            (100, "explorer.exe".into()),
            (200, "RobloxPlayerBeta.exe".into()),
            (300, "RobloxStudioBeta.exe".into()),
            (400, "robloxplayerbeta.EXE".into()),
        ]);

        assert_eq!(
            clients,
            vec![
                RunningRobloxClient {
                    process_id: 200,
                    executable_name: "RobloxPlayerBeta.exe".into(),
                    process_creation_time: None,
                    process_started_at: None,
                },
                RunningRobloxClient {
                    process_id: 400,
                    executable_name: "robloxplayerbeta.EXE".into(),
                    process_creation_time: None,
                    process_started_at: None,
                },
            ]
        );
    }

    #[test]
    fn sorts_matching_processes_by_pid() {
        let clients = collect_matching_clients([
            (900, "RobloxPlayerBeta.exe".into()),
            (100, "RobloxPlayerBeta.exe".into()),
            (500, "RobloxPlayerBeta.exe".into()),
        ]);

        assert_eq!(
            clients
                .iter()
                .map(|client| client.process_id)
                .collect::<Vec<_>>(),
            vec![100, 500, 900]
        );
    }

    #[test]
    fn returns_an_empty_list_when_no_player_process_matches() {
        let clients = collect_matching_clients([
            (100, "explorer.exe".into()),
            (200, "RobloxStudioBeta.exe".into()),
        ]);

        assert!(clients.is_empty());
    }

    #[test]
    fn converts_windows_filetime_to_unix_milliseconds() {
        const WINDOWS_TO_UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;

        assert_eq!(filetime_to_unix_ms(WINDOWS_TO_UNIX_EPOCH_TICKS), Some(0));

        assert_eq!(
            filetime_to_unix_ms(WINDOWS_TO_UNIX_EPOCH_TICKS + 10_000),
            Some(1)
        );

        assert_eq!(filetime_to_unix_ms(0), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn reports_unsupported_off_windows() {
        let result = detect().expect("unsupported detection is a valid response");

        assert_eq!(result.status, ProcessScanStatus::Unsupported);
        assert!(result.clients.is_empty());
    }
}
