import {
  type QueryClient,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { listDownloadJobs } from "@/api/commands";
import {
  ACTIVE_DOWNLOAD_QUERY_KEY,
  DOWNLOAD_JOBS_QUERY_KEY,
  isDownloadFinished,
  replaceDownloadSnapshot,
} from "@/features/downloads/hooks/use-download-jobs";
import { instanceContentKey } from "@/features/instances/lib/content-query";
import { VERSIONS_QUERY_KEY } from "@/features/instances/lib/versions-query";
import { friendlyError, messageOf } from "@/lib/errors";
import type { DownloadJobSnapshot } from "@/lib/generated/DownloadJobSnapshot";

// Only recent terminal IDs are needed to ignore duplicate notifications.
const RECENT_FINISH_LIMIT = 64;

function rememberActive(
  client: QueryClient,
  jobs: DownloadJobSnapshot[],
  fromStoredOrder = false,
) {
  const running =
    jobs.find(
      (job) => job.status === "running" && job.instanceFolder !== null,
    ) ?? jobs.find((job) => job.status === "running");
  const selected =
    running ??
    (fromStoredOrder ? jobs.find((job) => job.status === "paused") : undefined);
  const previous = client.getQueryData<string | null>(
    ACTIVE_DOWNLOAD_QUERY_KEY,
  );
  if (selected && previous !== selected.id)
    client.setQueryData(ACTIVE_DOWNLOAD_QUERY_KEY, selected.id);
  else if (
    !selected &&
    previous != null &&
    !jobs.some((job) => job.id === previous)
  )
    client.setQueryData(ACTIVE_DOWNLOAD_QUERY_KEY, null);
}

export function useDownloadJobsSync() {
  const queryClient = useQueryClient();
  const [ready, setReady] = useState(false);
  const [live, setLive] = useState(true);
  // Replay events only over the database read they raced with.
  const duringRead = useRef<Map<string, DownloadJobSnapshot> | null>(null);

  useEffect(() => {
    let stopped = false;
    const finished = new Map<string, DownloadJobSnapshot["status"]>();
    const subscriptions: Array<() => void> = [];
    async function subscribe() {
      const updated = await listen<DownloadJobSnapshot>(
        "download-job-updated",
        ({ payload }) => {
          if (stopped) return;
          const previous = queryClient
            .getQueryData<DownloadJobSnapshot[]>(DOWNLOAD_JOBS_QUERY_KEY)
            ?.find((job) => job.id === payload.id);
          const previousStatus = previous?.status ?? finished.get(payload.id);
          duringRead.current?.set(payload.id, payload);
          finished.delete(payload.id);
          if (isDownloadFinished(payload)) {
            finished.set(payload.id, payload.status);
            if (finished.size > RECENT_FINISH_LIMIT) {
              const oldest = finished.keys().next();
              if (!oldest.done) finished.delete(oldest.value);
            }
          }
          queryClient.setQueryData<DownloadJobSnapshot[]>(
            DOWNLOAD_JOBS_QUERY_KEY,
            (current) => replaceDownloadSnapshot(current, payload),
          );
          rememberActive(
            queryClient,
            queryClient.getQueryData<DownloadJobSnapshot[]>(
              DOWNLOAD_JOBS_QUERY_KEY,
            ) ?? [],
          );
          if (payload.status === "queued" && previous?.status !== "queued") {
            void queryClient.invalidateQueries({
              queryKey: DOWNLOAD_JOBS_QUERY_KEY,
            });
          }
          if (
            payload.instanceFolder !== null &&
            (isDownloadFinished(payload) || payload.status === "failed") &&
            payload.status !== previousStatus
          ) {
            void queryClient.invalidateQueries({
              queryKey: instanceContentKey(payload.instanceFolder),
            });
          }
          if (
            isDownloadFinished(payload) ||
            payload.status === "failed" ||
            payload.versionId !== previous?.versionId ||
            (payload.phase === "downloading" && previous?.phase === "preparing")
          ) {
            void queryClient.invalidateQueries({ queryKey: ["instances"] });
            void queryClient.invalidateQueries({
              queryKey: VERSIONS_QUERY_KEY,
            });
          }
          if (
            payload.javaMajor !== undefined &&
            payload.status === "completed"
          ) {
            void queryClient.invalidateQueries({ queryKey: ["settings"] });
            void queryClient.invalidateQueries({ queryKey: ["runtime-java"] });
          }
        },
      );
      if (stopped) {
        updated();
        return;
      }
      subscriptions.push(updated);
      const invalidated = await listen("download-jobs-invalidated", () => {
        if (stopped) return;
        finished.clear();
        // Invalidation alone can reuse a pending initial read from before the gap.
        const queue = { queryKey: DOWNLOAD_JOBS_QUERY_KEY };
        if (queryClient.getQueryData(DOWNLOAD_JOBS_QUERY_KEY) === undefined) {
          void queryClient.resetQueries(queue);
        } else {
          // Keep the current rows visible until the replacement read finishes.
          void queryClient.invalidateQueries(queue);
        }
        // Missing events may include any instance or a Java installation.
        for (const queryKey of [
          ["instances"],
          VERSIONS_QUERY_KEY,
          ["instance-content"],
          ["instance-content-updates"],
          ["settings"],
          ["runtime-java"],
        ]) {
          // A pre-gap read can otherwise mark stale data fresh, even for an
          // inactive folder. Only queries with observers need a new read now.
          void queryClient
            .cancelQueries({ queryKey })
            .then(() => queryClient.invalidateQueries({ queryKey }));
        }
      });
      if (stopped) {
        invalidated();
        return;
      }
      subscriptions.push(invalidated);
      setReady(true);
    }
    void subscribe().catch((error: unknown) => {
      if (stopped) return;
      for (const unsubscribe of subscriptions) unsubscribe();
      subscriptions.length = 0;
      finished.clear();
      setLive(false);
      setReady(true);
      toast.error(friendlyError(messageOf(error)), { id: "download-events" });
    });
    return () => {
      stopped = true;
      for (const unsubscribe of subscriptions) unsubscribe();
    };
  }, [queryClient]);

  return useQuery({
    queryKey: DOWNLOAD_JOBS_QUERY_KEY,
    // The provider forwards the whole result, including to consumers mounted later.
    notifyOnChangeProps: "all",
    enabled: ready,
    retry: false,
    staleTime: 1000,
    refetchInterval: live ? false : 1000,
    queryFn: async ({ signal }) => {
      const updates = new Map<string, DownloadJobSnapshot>();
      duringRead.current = updates;
      try {
        const stored = await listDownloadJobs();
        signal.throwIfAborted();
        let result = stored.filter((job) => !isDownloadFinished(job));
        for (const snapshot of updates.values()) {
          result = replaceDownloadSnapshot(result, snapshot);
        }
        rememberActive(queryClient, result, true);
        return result;
      } finally {
        if (duringRead.current === updates) duringRead.current = null;
      }
    },
  });
}
