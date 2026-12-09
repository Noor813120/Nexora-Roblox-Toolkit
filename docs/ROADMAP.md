# Roadmap

A phase is marked done only when its code builds and its tests pass. Untested features are never
marked complete.

| Phase | Scope | Status |
|---|---|---|
| 1. Foundation | Repo audit, Tauri 2 + React + TypeScript project, Rust module layout, docs, Git, build | Done on Linux; Windows build unverified |
| 2. User interface | Sidebar, navigation, dashboard, reusable components, design system, frontend tests | Done on Linux; Windows build unverified |
| 3. Database | SQLite, schema, migrations, settings, profiles, activity logs, backup and restore | Done on Linux; Windows unverified |
| 4. Launcher | Process discovery, Roblox launching, session tracking, launch queue | In progress: installation detection, preferred installation, running-process detection, Place ID launch and persistent session history are implemented and manually checked on Windows. Recent servers / Rejoin and the launch queue are not built; Phase 4 is not complete |
| 5. Automation | Auto-join, recovery state machine, retry management, cancellation, session monitoring | Not started |
| 6. Script Hub | Import, organise and edit script files (including Luau for Roblox Studio), permissions. Nothing is ever executed by Nexora | Not started |
| 7. Performance | RAM and CPU monitoring, adaptive polling, Resource Guard, benchmarks | Not started |
| 8. Security | Script security, credential protection, IPC validation, security tests | Not started |
| 9. Release | Windows installer, build automation, GitHub Actions, release verification | Not started |

## Phase 2: what exists

- Eight-section sidebar, hash navigation, lazy-loaded pages, error boundary per page.
- Dashboard: application status, Roblox-client tile, CPU, memory, automation status, recent
  activity, quick navigation. Real data: build info, logical core count, and (Windows only) a
  physical-memory snapshot. Everything else is labelled as not available yet.
- Seven other pages with honest empty states and a "Planned for Phase N" label; Settings shows the
  real build information.
- Rust: `system_info` command; `platform::logical_cores` and `platform::memory_status`.
- Tests: 16 Rust, 47 frontend.

## Phase 3: what exists

- SQLite (rusqlite, bundled) in the OS local-data folder: WAL, foreign keys enforced, versioned
  migrations with checksums and a safety copy before upgrades, startup integrity check, damaged files
  moved to a quarantine folder instead of deleted.
- Tables: settings, profiles, automation profiles (configuration only), activity logs (bounded to
  10,000 rows plus a retention setting), migration history.
- 20 typed IPC commands; none accepts SQL or a file path.
- Backup (consistent single file, validated, no silent overwrite) and restore (validated, safety
  copy, atomic load, automatic rollback), both through native dialogs opened from Rust.
- UI: real activity on the Dashboard, a real Activity Logs page (filter, paging, clean-up), real
  persisted preferences and a Database card in Settings, a banner for database problems.
- Tests: 125 Rust (86 in storage), 115 frontend. Not built on purpose: any profile UI, launcher,
  automation, credential storage.
- Full details: [DATABASE.md](DATABASE.md).

## Phase 4: what exists so far

- Milestone 1: read-only Roblox installation detection with a Game Launcher card (installs found, what was checked, "Check again"). Microsoft Store installs are reported as not checked. The detection result is not saved or logged.
- Milestone 2: a saved preferred installation (the link handler's, the newest in the version folders, or automatic), compared with fresh detection and shown with its state. Changes are saved explicitly and logged; there is no schema change. Details: [ARCHITECTURE.md](ARCHITECTURE.md#preferred-installation-phase-4-milestone-2).
- Tests: 251 Rust passed, 1 ignored; 189 frontend passed in three consecutive local full-suite runs. GitHub Actions run #4 for commit `9daaf64` initially failed on the Settings preference test, but its rerun passed on both Windows and Ubuntu (189/189 frontend tests on each platform). The cause of the original failure remains undetermined.
- Milestone 2 manual Windows checks (November 8, 2026): application launch, Roblox detection, installation source/path reporting, preferred source selection, persistence after restart, and activity logging passed.
- Screen-reader announcements: not tested.
- Running-process detection: a read-only Windows process snapshot that matches the exact name `RobloxPlayerBeta.exe`. The page sees the name and process ID only; no path and no account. It never opens, changes or ends a process for this purpose.
- Launch by Place ID: validates a positive decimal Place ID and asks Windows to open `roblox://placeId=<id>`. "Accepted" means Windows took the request; it does not prove Roblox entered the game. The link is handled by whatever Windows has registered, so it is **not guaranteed to use the preferred installation** chosen in Nexora.
- Session history (schema version 2): each detected Roblox Player process is recorded as a session identified by process ID **and** its original creation time, so a reused process ID is a new session. Statuses: Running, Ended (end observed by Nexora) and Interrupted (Nexora was not watching when it exited; the end time is unknown and is never invented). Scans run when the Launcher page opens and every 5 seconds while it stays open; closing the page stops scanning and ends nothing. On startup, sessions whose exact process is still running resume; the others become Interrupted. History has no automatic limit; "Clear history" (with confirmation) deletes session records only, never Activity Logs, and never touches Roblox. Details: [ARCHITECTURE.md](ARCHITECTURE.md#process-detection-launch-and-session-history-phase-4).
- Session history tests (local, not yet run on GitHub Actions): 281 Rust passed, 1 ignored; 212 frontend passed; Windows strict Clippy clean.
- Session history manual Windows checks (November 9, 2026) passed: empty state; a started Roblox client appears as Running within about 5 seconds; "last seen" advances without duplicate rows; closing Roblox gives Ended with an observed end time; a second client becomes its own session; leaving and returning to the page keeps the session; restarting Nexora while Roblox stays open resumes the same session; restarting Nexora after Roblox exited gives Interrupted with no end time; Clear history removed only session records, Activity Logs and the running client were unaffected, and the running client was recorded again as a new session.
- Process detection and Place ID launch were also manually tested on Windows (detected a running client; launched and joined an experience by Place ID).
- Not built: recent servers / Rejoin (needs a reliable Place ID and Job ID; a process ID cannot identify the account or game) and the launch queue.
- Remaining Phase 4 scope, in order: (1) a minimal Accounts page (labels only: no passwords, cookies or sign-in; real sign-in and secret storage stay in Phase 8), needed so the launch queue and duplicate protection (account + game) have an account to refer to; (2) recent servers / Rejoin; (3) the launch queue. Exact acceptance criteria for each are agreed before it is built. Phase 5 does not start until Phase 4 is complete and accepted. Until then the Accounts page is labelled "Planned for Phase 4" (it was previously mislabelled Phase 3; Phase 3 built the profile storage only).
## Project decisions (from the project owner)

- Several Roblox clients are supported. Duplicate protection flags duplicate **account + game**
  combinations (Phase 4); it does not prohibit multiple instances.
- AFK management is idle detection and notifications. It does not send key presses or other input
  to keep a client from being idle-kicked.
- Script Hub: Luau means editing and validating scripts for Roblox Studio. It does not run code
  inside a Roblox client.
- Licence: MIT proposed, pending the project owner's confirmation.
- Optimization is balanced across RAM, CPU and reliability.

## Open items

- Run `npm install`, `npm run tauri dev`, `npm run test` and `cargo test` on Windows 10/11 and
  record the results. Until then no Windows claim is made.
- Confirm the licence, then add a `LICENSE` file.
- Replace the placeholder icon.
- Decided in Phase 3 (and to be confirmed by the owner if they disagree): the data folder is
  `%LOCALAPPDATA%\RoALT-Advanced`, and the database file is **not** encrypted as a whole; secrets will
  be protected per field in Phase 8.
- Phase 3 Windows checks: location, backup and restore dialogs, and WAL behaviour next to antivirus.
- Screen-reader testing of the Game Launcher card live regions remains outstanding.
- Session history: process-ID reuse and a failed creation-time lookup are covered by automated tests only, not manual Windows checks. GitHub Actions has not yet run on the session-history commits.
- The Settings asynchronous-save test has an intermittent CI failure history. The isolated test, complete Settings test file, and three consecutive local frontend runs passed. GitHub Actions run #4 initially failed, but rerunning the same commit passed on Windows and Ubuntu. The original failure cause remains unknown.
