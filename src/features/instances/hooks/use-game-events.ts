import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";

import type { LogLevel } from "@/features/instances/lib/log-level";
import { effectiveLogLevel } from "@/features/instances/lib/log-line-parts";
import type { ConsoleLine } from "@/features/instances/model/console-line";
import type { DownloadProgress } from "@/lib/generated/DownloadProgress";
import type { GameLogEvent } from "@/lib/generated/GameLogEvent";
import type { InstallProgress } from "@/lib/generated/InstallProgress";

const LOG_LIMIT = 5_000;
const LOG_BATCH_MS = 100;

type LogBatch = { lines: ConsoleLine[]; next: number };

function appendBatch(previous: ConsoleLine[], { lines, next }: LogBatch) {
  if (lines.length === LOG_LIMIT) {
    // The next write would replace the oldest line in the ring.
    return lines.slice(next).concat(lines.slice(0, next));
  }
  return previous.slice(lines.length - LOG_LIMIT).concat(lines);
}

function toDownloadProgress(progress: InstallProgress): DownloadProgress {
  return {
    finished: progress.finished,
    failed: progress.failed,
    total: progress.total,
    bytesDone: progress.bytesDone,
    bytesTotal: progress.bytesTotal,
  };
}

export function useGameEvents(onGameLog?: (folder: string) => void) {
  const [progressByVersion, setProgressByVersion] = useState<
    Record<string, DownloadProgress>
  >({});
  const [logsByFolder, setLogsByFolder] = useState<
    Record<string, ConsoleLine[]>
  >({});
  const [speedByVersion, setSpeedByVersion] = useState<Record<string, number>>(
    {},
  );
  const previousProgress = useRef<
    Record<string, { bytes: number; timestamp: number }>
  >({});
  const nextLine = useRef(0);
  const pendingLogs = useRef(new Map<string, LogBatch>());
  const lastLevel = useRef(new Map<string, LogLevel>());
  const onGameLogRef = useRef(onGameLog);
  onGameLogRef.current = onGameLog;

  useEffect(() => {
    let stop = false;
    let logTimer: number | undefined;
    function flushLogs() {
      logTimer = undefined;
      const batches = pendingLogs.current;
      pendingLogs.current = new Map();
      if (batches.size === 0) return;
      setLogsByFolder((current) => {
        const updated = new Map(Object.entries(current));
        for (const [folder, batch] of batches) {
          updated.set(folder, appendBatch(updated.get(folder) ?? [], batch));
        }
        return Object.fromEntries(updated);
      });
    }

    let unlistenProgress: (() => void) | undefined;
    let unlistenLog: (() => void) | undefined;
    void listen<InstallProgress>("install-progress", (event) => {
      const { versionId } = event.payload;
      const now = Date.now();
      const previous = previousProgress.current[versionId];
      if (previous !== undefined) {
        const elapsed = now - previous.timestamp;
        if (elapsed > 0) {
          setSpeedByVersion((current) => ({
            ...current,
            [versionId]: Math.max(
              0,
              Math.round(
                ((event.payload.bytesDone - previous.bytes) * 1000) / elapsed,
              ),
            ),
          }));
        }
      }
      previousProgress.current[versionId] = {
        bytes: event.payload.bytesDone,
        timestamp: now,
      };
      setProgressByVersion((current) => ({
        ...current,
        [versionId]: toDownloadProgress(event.payload),
      }));
    }).then((unlisten) => {
      if (stop) {
        unlisten();
      } else {
        unlistenProgress = unlisten;
      }
    });
    void listen<GameLogEvent>("game-log", (event) => {
      if (stop) return;
      const id = nextLine.current;
      nextLine.current += 1;
      const { folder, stream, line } = event.payload;
      onGameLogRef.current?.(folder);
      let batch = pendingLogs.current.get(folder);
      if (!batch) {
        batch = { lines: [], next: 0 };
        pendingLogs.current.set(folder, batch);
      }
      // Bound pending lines even when the launcher is minimized and timers slow down.
      const entry: ConsoleLine = { id, stream, line };
      entry.level = effectiveLogLevel(entry, lastLevel.current.get(folder));
      lastLevel.current.set(folder, entry.level);
      batch.lines[batch.next] = entry;
      batch.next = (batch.next + 1) % LOG_LIMIT;
      if (logTimer === undefined) {
        logTimer = window.setTimeout(flushLogs, LOG_BATCH_MS);
      }
    }).then((unlisten) => {
      if (stop) {
        unlisten();
      } else {
        unlistenLog = unlisten;
      }
    });
    return () => {
      stop = true;
      window.clearTimeout(logTimer);
      pendingLogs.current.clear();
      lastLevel.current.clear();
      unlistenProgress?.();
      unlistenLog?.();
    };
  }, []);

  function clearFolderLog(folder: string) {
    pendingLogs.current.delete(folder);
    lastLevel.current.delete(folder);
    setLogsByFolder((current) => ({ ...current, [folder]: [] }));
  }

  function clearVersionProgress(versionId: string) {
    setProgressByVersion((current) => {
      if (!(versionId in current)) {
        return current;
      }
      const next = { ...current };
      delete next[versionId];
      return next;
    });
    setSpeedByVersion((current) => {
      if (!(versionId in current)) {
        return current;
      }
      const next = { ...current };
      delete next[versionId];
      return next;
    });
    delete previousProgress.current[versionId];
  }

  function progressForVersion(versionId: string | null | undefined) {
    if (versionId === null || versionId === undefined) {
      return null;
    }
    return progressByVersion[versionId] ?? null;
  }

  return {
    progressForVersion,
    speedForVersion: (versionId: string | null | undefined) =>
      versionId === null || versionId === undefined
        ? 0
        : (speedByVersion[versionId] ?? 0),
    clearVersionProgress,
    logsByFolder,
    clearFolderLog,
  };
}
