import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { RobloxSession } from "../../api";
import { mockTauri } from "../../test/mockTauri";
import { SessionHistoryCard } from "./SessionHistoryCard";

const T0 = 1_762_000_000_000;
const session = (id: number, o: Partial<RobloxSession> = {}): RobloxSession => ({
  id,
  processId: 1000 + id,
  processCreationTime: 1,
  processStartedAt: T0,
  detectedAt: T0,
  lastSeenAt: T0 + 90_000,
  endedAt: null,
  status: "running",
  ...o,
});

describe("SessionHistoryCard", () => {
  it("shows the empty state", async () => {
    mockTauri({ list_roblox_sessions: () => ({ items: [], nextBeforeId: null }) });
    render(<SessionHistoryCard />);
    expect(await screen.findByText("No sessions recorded")).toBeInTheDocument();
  });

  it("labels interrupted sessions as having an unknown end time", async () => {
    mockTauri({
      list_roblox_sessions: () => ({
        items: [
          session(3, { status: "interrupted" }),
          session(2, { status: "ended", endedAt: T0 + 120_000 }),
          session(1),
        ],
        nextBeforeId: null,
      }),
    });
    render(<SessionHistoryCard />);
    expect(await screen.findByText(/End time unknown/)).toBeInTheDocument();
    expect(screen.getByText("Interrupted")).toBeInTheDocument();
    expect(screen.getByText(/Duration:\s*2m 0s/)).toBeInTheDocument();
    expect(screen.getByText(/Running for at least 1m 30s/)).toBeInTheDocument();
  });

  it("loads the next page using the cursor", async () => {
    const calls: unknown[] = [];
    mockTauri({
      list_roblox_sessions: (args) => {
        calls.push(args);
        const before = (args as { query: { beforeId: number | null } }).query.beforeId;
        return before === null
          ? { items: [session(2)], nextBeforeId: 2 }
          : { items: [session(1)], nextBeforeId: null };
      },
    });
    render(<SessionHistoryCard />);
    fireEvent.click(await screen.findByRole("button", { name: "Load more" }));
    expect(await screen.findByText("Process ID: 1001")).toBeInTheDocument();
    expect(screen.getByText("Process ID: 1002")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Load more" })).toBeNull();
    expect(calls[1]).toEqual({ query: { limit: 50, beforeId: 2 } });
  });

  it("shows an error when loading fails", async () => {
    mockTauri({
      list_roblox_sessions: () => {
        throw { code: "unavailable", message: "x" };
      },
    });
    render(<SessionHistoryCard />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not load session history");
  });
});
