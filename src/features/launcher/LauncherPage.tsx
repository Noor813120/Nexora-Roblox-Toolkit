
import { useCallback, useEffect, useState } from "react";
import { RefreshCw, Rocket } from "lucide-react";
import {
  api,
  type RobloxLaunchResult,
  type RunningRobloxClients,
} from "../../api";
import { PageLayout } from "../../components/layout/PageLayout";
import { Button } from "../../components/ui/Button";
import { Card } from "../../components/ui/Card";
import { EmptyState } from "../../components/ui/EmptyState";
import { StatusPill } from "../../components/ui/StatusPill";
import { RobloxStatusCard } from "./RobloxStatusCard";
import { SessionHistoryCard } from "./SessionHistoryCard";

const POLL_MS = 5000;

type ClientState =
  | { status: "loading" }
  | { status: "ready"; data: RunningRobloxClients }
  | { status: "error" };

type LaunchState =
  | { status: "idle" }
  | { status: "loading" }
  | { status: "result"; data: RobloxLaunchResult }
  | { status: "error" };

function isValidPlaceId(value: string): boolean {
  return (
    /^[0-9]{1,20}$/.test(value) &&
    /[1-9]/.test(value)
  );
}

function getLaunchStatusLabel(status: RobloxLaunchResult["status"]): string {
  switch (status) {
    case "accepted":
      return "Request accepted";
    case "notDetected":
      return "Roblox not detected";
    case "inconclusive":
      return "Installation uncertain";
    case "unsupported":
      return "Unsupported platform";
    case "failed":
      return "Launch request failed";
  }
}

function getLaunchStatusTone(
  status: RobloxLaunchResult["status"],
): "ok" | "warn" | "danger" | "neutral" {
  switch (status) {
    case "accepted":
      return "ok";
    case "notDetected":
    case "inconclusive":
    case "unsupported":
      return "warn";
    case "failed":
      return "danger";
  }
}

export function LauncherPage() {
  const [clientState, setClientState] = useState<ClientState>({
    status: "loading",
  });

  const [placeId, setPlaceId] = useState("");
  const [launchState, setLaunchState] = useState<LaunchState>({
    status: "idle",
  });
  const [validationError, setValidationError] = useState<string | null>(null);

  // Bumped after each successful scan; the scan also reconciles stored sessions in the backend.
  const [historyTick, setHistoryTick] = useState(0);

  const refreshClients = useCallback(async (silent = false) => {
    if (!silent) setClientState({ status: "loading" });

    try {
      const data = await api.getRunningRobloxClients();
      setClientState({ status: "ready", data });
      setHistoryTick((tick) => tick + 1);
    } catch {
      setClientState({ status: "error" });
    }
  }, []);

  // Scan once on open, then every POLL_MS while this page is mounted. Each scan starts only after
  // the previous one finished, so scans never overlap. Unmounting stops polling; it never ends a
  // session (the backend only ends sessions it observes ending).
  useEffect(() => {
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const loop = async (silent: boolean) => {
      await refreshClients(silent);
      if (!cancelled) timer = setTimeout(() => void loop(true), POLL_MS);
    };
    void loop(false);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [refreshClients]);

  const handleLaunch = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();

    if (!isValidPlaceId(placeId)) {
      setValidationError(
        "Enter a positive Place ID containing only decimal digits.",
      );
      setLaunchState({ status: "idle" });
      return;
    }

    setValidationError(null);
    setLaunchState({ status: "loading" });

    try {
      const result = await api.launchRobloxPlace(placeId);
      setLaunchState({ status: "result", data: result });
    } catch {
      setLaunchState({ status: "error" });
    }
  };

  const clients =
    clientState.status === "ready" ? clientState.data.clients : [];

  return (
    <PageLayout
      title="Game Launcher"
      description="Launch Roblox experiences by Place ID and monitor running Roblox clients."
    >
      <div className="space-y-4">
        <RobloxStatusCard />

        <Card title="Launch by Place ID">
          <form onSubmit={handleLaunch} className="space-y-3">
            <div>
              <label
                htmlFor="roblox-place-id"
                className="mb-2 block text-sm font-medium text-ink"
              >
                Roblox Place ID
              </label>

              <input
                id="roblox-place-id"
                name="placeId"
                type="text"
                inputMode="numeric"
                autoComplete="off"
                spellCheck={false}
                maxLength={20}
                placeholder="Example: 123456789"
                value={placeId}
                onChange={(event) => {
                  setPlaceId(event.target.value);
                  setValidationError(null);
                  setLaunchState({ status: "idle" });
                }}
                aria-invalid={validationError !== null}
                aria-describedby="place-id-help place-id-error"
                className="w-full rounded-md border border-line bg-surface px-3 py-2 text-sm text-ink outline-none focus:border-accent"
                disabled={launchState.status === "loading"}
              />

              <p
                id="place-id-help"
                className="mt-2 text-xs text-muted"
              >
                Enter the numeric Place ID of the Roblox experience you want
                to open.
              </p>

              {validationError && (
                <p
                  id="place-id-error"
                  role="alert"
                  className="mt-2 text-sm text-danger"
                >
                  {validationError}
                </p>
              )}
            </div>

            <Button
              type="submit"
              variant="primary"
              disabled={
                launchState.status === "loading" ||
                placeId.length === 0
              }
            >
              <Rocket
                aria-hidden="true"
                className="h-4 w-4"
              />
              {launchState.status === "loading"
                ? "Sending launch request..."
                : "Launch Roblox"}
            </Button>
          </form>

          {launchState.status === "error" && (
            <div role="alert" className="mt-4 text-sm text-danger">
              The launch command could not be completed. Try again.
            </div>
          )}

          {launchState.status === "result" && (
            <div
              role="status"
              className="mt-4 rounded-md border border-line p-3"
            >
              <div className="flex flex-wrap items-center gap-2">
                <StatusPill
                  tone={getLaunchStatusTone(launchState.data.status)}
                >
                  {getLaunchStatusLabel(launchState.data.status)}
                </StatusPill>

                <span className="text-xs text-muted">
                  Place ID: {launchState.data.placeId}
                </span>
              </div>

              <p className="mt-2 text-sm text-ink">
                {launchState.data.message}
              </p>

              {launchState.data.status === "accepted" && (
                <p className="mt-2 text-xs text-muted">
                  Keep Nexora open if you want to continue monitoring Roblox
                  processes. Game entry is not verified by this request.
                </p>
              )}
            </div>
          )}
        </Card>

        <Card
          title="Running Roblox clients"
          actions={
            <Button
              onClick={() => void refreshClients()}
              disabled={clientState.status === "loading"}
              aria-label="Refresh running clients"
            >
              <RefreshCw
                aria-hidden="true"
                className={`h-4 w-4 ${
                  clientState.status === "loading" ? "animate-spin" : ""
                }`}
              />
              Refresh
            </Button>
          }
        >
          {clientState.status === "loading" && (
            <p role="status" className="py-4 text-sm text-muted">
              Checking for running Roblox clients…
            </p>
          )}

          {clientState.status === "error" && (
            <div role="alert" className="py-4 text-sm text-danger">
              Could not check running Roblox clients. Try refreshing.
            </div>
          )}

          {clientState.status === "ready" &&
            clientState.data.status === "unsupported" && (
              <div className="py-4">
                <StatusPill tone="warn">Unsupported platform</StatusPill>
                <p className="mt-2 text-sm text-muted">
                  Running Roblox process detection is currently available only
                  on Windows.
                </p>
              </div>
            )}

          {clientState.status === "ready" &&
            clientState.data.status === "available" &&
            clients.length === 0 && (
              <div className="py-4">
                <StatusPill tone="neutral">No matching processes</StatusPill>
                <p className="mt-2 text-sm text-muted">
                  No Roblox Player processes were found in the latest process
                  snapshot.
                </p>
              </div>
            )}

          {clientState.status === "ready" &&
            clientState.data.status === "available" &&
            clients.length > 0 && (
              <div className="space-y-3">
                <div className="flex flex-wrap items-center gap-2">
                  <StatusPill tone="ok">
                    {clients.length}{" "}
                    {clients.length === 1 ? "client" : "clients"} detected
                  </StatusPill>
                  <span className="text-xs text-muted">
                    Latest process snapshot
                  </span>
                </div>

                <ul className="divide-y divide-line">
                  {clients.map((client) => (
                    <li
                      key={client.processId}
                      className="flex flex-wrap items-center justify-between gap-3 py-3"
                    >
                      <div className="min-w-0">
                        <p className="break-all text-sm font-medium text-ink">
                          {client.executableName}
                        </p>
                        <p className="mt-1 text-xs text-muted">
                          Process ID: {client.processId}
                        </p>
                      </div>
                      <StatusPill tone="ok">Detected</StatusPill>
                    </li>
                  ))}
                </ul>
              </div>
            )}

          <p className="mt-4 border-t border-line pt-3 text-xs text-muted">
            Detection only confirms that a matching process was present in the
            snapshot. It does not verify account identity, login state, game
            activity, or process health.
          </p>
        </Card>

        <SessionHistoryCard refreshKey={historyTick} />

        <Card>
          <EmptyState
            icon={Rocket}
            title="Game targets and launch queue"
            description="Saved game targets and queued launches are not implemented yet."
            phase="Planned for Phase 4"
          />
        </Card>
      </div>
    </PageLayout>
  );
}
