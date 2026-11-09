import { useCallback, useEffect, useState } from "react";
import { RefreshCw, Trash2 } from "lucide-react";
import { api, type RobloxSession } from "../../api";
import { Button } from "../../components/ui/Button";
import { Card } from "../../components/ui/Card";
import { StatusPill } from "../../components/ui/StatusPill";
import { useAction } from "../../hooks/useAction";
import { formatDateTime, formatDuration } from "../../lib/format";

const PAGE_SIZE = 50;

type State =
  | { status: "loading" }
  | { status: "error" }
  | { status: "ready"; items: RobloxSession[]; next: number | null };

const TONE = { running: "ok", ended: "neutral", interrupted: "warn" } as const;
const LABEL = { running: "Running", ended: "Ended", interrupted: "Interrupted" } as const;

/**
 * Persistent history of detected Roblox Player processes. Rows are recorded by process
 * scans in the backend; this card only reads them. Never shows process creation time
 * (a Windows FILETIME is too large for a JavaScript number to hold exactly).
 */
export function SessionHistoryCard({ refreshKey = 0 }: { refreshKey?: number }) {
  const [state, setState] = useState<State>({ status: "loading" });
  const [loadingMore, setLoadingMore] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState<number | null>(null);
  const clear = useAction(api.clearRobloxSessionHistory);

  const load = useCallback(async (silent = false) => {
    if (!silent) setState({ status: "loading" });
    try {
      const page = await api.listRobloxSessions({ limit: PAGE_SIZE, beforeId: null });
      setState((prev) => {
        if (!silent || prev.status !== "ready") {
          return { status: "ready", items: page.items, next: page.nextBeforeId };
        }
        // Background refresh: replace the newest page but keep older pages already loaded.
        const oldest = page.items.at(-1)?.id ?? Infinity;
        const older = prev.items.filter((i) => i.id < oldest);
        return {
          status: "ready",
          items: [...page.items, ...older],
          next: older.length ? prev.next : page.nextBeforeId,
        };
      });
    } catch {
      // A failed background refresh keeps what is shown; a user-initiated load shows the error.
      if (!silent) setState({ status: "error" });
    }
  }, []);

  // refreshKey changes after each background scan; the first value is the initial load.
  useEffect(() => {
    void load(refreshKey > 0);
  }, [load, refreshKey]);

  const confirmClear = async () => {
    const result = await clear.run();
    if (result !== undefined) {
      setRemoved(result.deletedCount);
      setConfirming(false);
      await load();
    }
  };

  const loadMore = async () => {
    if (state.status !== "ready" || state.next === null) return;
    setLoadingMore(true);
    try {
      const page = await api.listRobloxSessions({ limit: PAGE_SIZE, beforeId: state.next });
      setState({ status: "ready", items: [...state.items, ...page.items], next: page.nextBeforeId });
    } catch {
      setState({ status: "error" });
    } finally {
      setLoadingMore(false);
    }
  };

  return (
    <Card
      title="Session history"
      actions={
        <Button onClick={() => void load()} disabled={state.status === "loading"} aria-label="Refresh session history">
          <RefreshCw
            aria-hidden="true"
            className={`h-4 w-4 ${state.status === "loading" ? "animate-spin" : ""}`}
          />
          Refresh
        </Button>
      }
    >
      {state.status === "loading" && (
        <p role="status" className="py-4 text-sm text-muted">
          Loading session history…
        </p>
      )}

      {state.status === "error" && (
        <div role="alert" className="py-4 text-sm text-danger">
          Could not load session history. Try refreshing.
        </div>
      )}

      {state.status === "ready" && state.items.length === 0 && (
        <div className="py-4">
          <StatusPill tone="neutral">No sessions recorded</StatusPill>
          <p className="mt-2 text-sm text-muted">
            Sessions appear here after Nexora detects a running Roblox Player process.
          </p>
        </div>
      )}

      {state.status === "ready" && state.items.length > 0 && (
        <>
          <ul className="divide-y divide-line">
            {state.items.map((s) => (
              <li key={s.id} className="flex flex-wrap items-start justify-between gap-3 py-3">
                <div className="min-w-0 text-xs text-muted">
                  <p className="text-sm font-medium text-ink">Process ID: {s.processId}</p>
                  <p className="mt-1">Started: {formatDateTime(s.processStartedAt)}</p>
                  <p>Last seen: {formatDateTime(s.lastSeenAt)}</p>
                  {s.status === "ended" && s.endedAt !== null && (
                    <p>
                      Ended: {formatDateTime(s.endedAt)} (observed) · Duration:{" "}
                      {formatDuration(s.endedAt - s.processStartedAt)}
                    </p>
                  )}
                  {s.status === "running" && (
                    <p>Running for at least {formatDuration(s.lastSeenAt - s.processStartedAt)}</p>
                  )}
                  {s.status === "interrupted" && (
                    <p>
                      End time unknown: Nexora was not watching when this process exited. Seen for at
                      least {formatDuration(s.lastSeenAt - s.processStartedAt)}.
                    </p>
                  )}
                </div>
                <StatusPill tone={TONE[s.status]}>{LABEL[s.status]}</StatusPill>
              </li>
            ))}
          </ul>
          {state.next !== null && (
            <div className="mt-3">
              <Button onClick={loadMore} disabled={loadingMore}>
                {loadingMore ? "Loading…" : "Load more"}
              </Button>
            </div>
          )}
        </>
      )}

      {state.status === "ready" && state.items.length > 0 && (
        <div className="mt-3 border-t border-line pt-3">
          {!confirming ? (
            <Button
              onClick={() => {
                setRemoved(null);
                clear.reset();
                setConfirming(true);
              }}
            >
              <Trash2 aria-hidden="true" className="h-4 w-4" />
              Clear history
            </Button>
          ) : (
            <div role="group" aria-label="Confirm clearing session history" className="space-y-2">
              <p className="text-sm text-ink">
                Delete all session history records? This cannot be undone. Activity Logs are kept and
                running Roblox clients are not affected. A client that is still running will be
                recorded again as a new session on the next scan.
              </p>
              <div className="flex flex-wrap gap-2">
                <Button variant="primary" onClick={confirmClear} disabled={clear.pending}>
                  Delete session history
                </Button>
                <Button onClick={() => setConfirming(false)} disabled={clear.pending}>
                  Cancel
                </Button>
              </div>
            </div>
          )}
        </div>
      )}

      {removed !== null && (
        <p role="status" className="mt-2 text-sm text-muted">
          Removed {removed} {removed === 1 ? "session record" : "session records"}.
        </p>
      )}
      {clear.state.status === "error" && (
        <p role="alert" className="mt-2 text-sm text-danger">
          {clear.state.message}
        </p>
      )}

      <p className="mt-4 border-t border-line pt-3 text-xs text-muted">
        History records when Nexora observed a Roblox Player process. It does not identify the account
        or game.
      </p>
    </Card>
  );
}
