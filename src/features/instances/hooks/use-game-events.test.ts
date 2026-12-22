import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { effectiveLogLevels } from "@/features/instances/lib/log-line-parts";
import type { GameLogEvent } from "@/lib/generated/GameLogEvent";
import { useGameEvents } from "./use-game-events";

const listeners = vi.hoisted(
  () => new Map<string, (event: { payload: GameLogEvent }) => void>(),
);
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (
    name: string,
    handler: (event: { payload: GameLogEvent }) => void,
  ) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  },
}));

function log(
  folder: string,
  line: string,
  stream: GameLogEvent["stream"] = "stdout",
) {
  const send = listeners.get("game-log");
  if (!send) throw new Error("Missing game log listener");
  send({ payload: { folder, stream, line } });
}

describe("game console history", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    listeners.clear();
    vi.useRealTimers();
  });

  it("signals startup immediately and publishes a batch without waiting for silence", () => {
    const started = vi.fn();
    const { result } = renderHook(() => useGameEvents(started));
    act(() => log("a", "first"));
    expect(started).toHaveBeenCalledWith("a");
    act(() => {
      vi.advanceTimersByTime(99);
      log("a", "second", "stderr");
    });
    expect(result.current.logsByFolder).toEqual({});
    act(() => vi.advanceTimersByTime(1));
    expect(result.current.logsByFolder.a).toEqual([
      { id: 0, line: "first", stream: "stdout", level: "info" },
      { id: 1, line: "second", stream: "stderr", level: "error" },
    ]);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("keeps the newest 5000 lines per instance across bursts and later batches", () => {
    const { result } = renderHook(() => useGameEvents());
    act(() => {
      log("b", "other instance");
      for (let i = 0; i < 10003; i++) log("a", String(i));
      vi.advanceTimersByTime(100);
    });
    const burst = result.current.logsByFolder.a;
    expect(burst?.map(({ line }) => line)).toEqual(
      Array.from({ length: 5000 }, (_, i) => String(i + 5003)),
    );
    act(() => {
      log("a", "10003");
      vi.advanceTimersByTime(100);
    });
    const latest = result.current.logsByFolder.a;
    expect(latest).toHaveLength(5000);
    expect(latest?.[0]?.line).toBe("5004");
    expect(latest?.at(-1)?.line).toBe("10003");
    expect(burst?.[0]?.line).toBe("5003");
    expect(result.current.logsByFolder.b?.[0]?.line).toBe("other instance");
  });

  it("keeps the severity of a stack when its header leaves the same batch", () => {
    const { result } = renderHook(() => useGameEvents());
    act(() => {
      log("a", "[main/ERROR]: failed");
      log("a", "    at demo.Main.run(Main.java:1)");
      log("a", "Caused by: failure");
      for (let i = 0; i < 4998; i++) log("a", "[main/INFO]: ready");
      vi.advanceTimersByTime(100);
    });
    const lines = result.current.logsByFolder.a;
    expect(lines).toHaveLength(5000);
    expect(effectiveLogLevels(lines.slice(0, 3))).toEqual([
      "error",
      "error",
      "info",
    ]);
  });

  it("preserves per-instance levels across batches and resets them on clear", () => {
    const { result } = renderHook(() => useGameEvents());
    act(() => {
      log("a", "[main/WARN]: retrying");
      log("b", "failure", "stderr");
      vi.advanceTimersByTime(100);
    });
    act(() => {
      for (let i = 0; i < 5000; i++)
        log("a", "    at demo.Main.run(Main.java:1)");
      vi.advanceTimersByTime(100);
    });
    expect(
      effectiveLogLevels(result.current.logsByFolder.a.slice(0, 1)),
    ).toEqual(["warn"]);
    act(() => {
      result.current.clearFolderLog("a");
      log("a", "Caused by: new session");
      log("b", "Caused by: original failure");
      vi.advanceTimersByTime(100);
    });
    expect(effectiveLogLevels(result.current.logsByFolder.a)).toEqual(["info"]);
    expect(effectiveLogLevels(result.current.logsByFolder.b.slice(-1))).toEqual(
      ["error"],
    );
  });

  it("clears both visible and pending lines for just the selected instance", () => {
    const { result } = renderHook(() => useGameEvents());
    act(() => {
      log("a", "visible");
      vi.advanceTimersByTime(100);
    });
    act(() => {
      log("a", "pending");
      log("b", "keep");
      result.current.clearFolderLog("a");
      log("a", "new session");
    });
    expect(result.current.logsByFolder.a).toEqual([]);
    act(() => vi.advanceTimersByTime(100));
    expect(result.current.logsByFolder.a?.map(({ line }) => line)).toEqual([
      "new session",
    ]);
    expect(result.current.logsByFolder.b?.[0]?.line).toBe("keep");
  });

  it("keeps separate histories for folder names that match object properties", () => {
    const { result } = renderHook(() => useGameEvents());
    act(() => {
      log("constructor", "first");
      log("toString", "second");
      vi.advanceTimersByTime(100);
    });
    expect(result.current.logsByFolder).toEqual({
      constructor: [{ id: 0, stream: "stdout", line: "first", level: "info" }],
      toString: [{ id: 1, stream: "stdout", line: "second", level: "info" }],
    });
  });

  it("cancels pending work on unmount", () => {
    const { unmount } = renderHook(() => useGameEvents());
    act(() => log("a", "pending"));
    expect(vi.getTimerCount()).toBe(1);
    unmount();
    expect(vi.getTimerCount()).toBe(0);
  });
});
