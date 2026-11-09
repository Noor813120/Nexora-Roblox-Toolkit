
-- Schema version 2. Persistent history of detected Roblox Player processes.
-- All *_at timestamps are UTC milliseconds since 1970.
-- process_creation_time is the original Windows FILETIME value (100-nanosecond ticks
-- since 1601 UTC), retained for precise process identity and PID-reuse protection.

CREATE TABLE roblox_sessions (
    id                    INTEGER PRIMARY KEY,
    process_id            INTEGER NOT NULL
                          CHECK (process_id BETWEEN 1 AND 4294967295),
    process_creation_time INTEGER NOT NULL
                          CHECK (process_creation_time > 0),
    process_started_at    INTEGER NOT NULL,
    detected_at           INTEGER NOT NULL,
    last_seen_at          INTEGER NOT NULL,
    ended_at              INTEGER,
    status                TEXT NOT NULL
                          CHECK (status IN ('running', 'ended', 'interrupted')),
    CHECK (
        (status = 'running' AND ended_at IS NULL)
        OR (status = 'ended' AND ended_at IS NOT NULL)
        OR (status = 'interrupted' AND ended_at IS NULL)
    )
);

-- A PID can be reused, but the same process creation identity must not be duplicated.
CREATE UNIQUE INDEX idx_roblox_sessions_process_identity
    ON roblox_sessions (process_id, process_creation_time);

-- Efficient newest-first session history.
CREATE INDEX idx_roblox_sessions_detected_at
    ON roblox_sessions (detected_at DESC, id DESC);

-- Efficient lookup of active sessions during reconciliation.
CREATE INDEX idx_roblox_sessions_status
    ON roblox_sessions (status);
