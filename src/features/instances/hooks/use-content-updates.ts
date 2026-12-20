import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo } from "react";
import { toast } from "sonner";

import { installInstanceContent, listContentUpdates } from "@/api/commands";
import {
  CONTENT_UPDATES_STALE_MS,
  contentEntryKey,
  contentUpdatesKey,
  instanceContentKey,
} from "@/features/instances/lib/content-query";
import { formatContentTitle } from "@/features/instances/lib/content-table";
import { friendlyError, messageOf } from "@/lib/errors";
import type { ContentUpdate } from "@/lib/generated/ContentUpdate";
import type { InstanceContentEntry } from "@/lib/generated/InstanceContentEntry";

/**
 * Newer store versions of the content installed into an instance from Discover,
 * checked when the instance's content is shown, and the action that installs them.
 */
export function useContentUpdates(
  folder: string | null,
  /** The entries shown: cached updates for files no longer there are ignored. */
  entries: readonly InstanceContentEntry[],
) {
  const queryClient = useQueryClient();
  const updates = useQuery({
    queryKey: contentUpdatesKey(folder ?? ""),
    queryFn: () => listContentUpdates(folder ?? ""),
    enabled: folder !== null,
    staleTime: CONTENT_UPDATES_STALE_MS,
  });
  const byEntry = useMemo(() => {
    const present = new Set(entries.map(contentEntryKey));
    return new Map(
      (updates.data ?? [])
        .filter((update) => present.has(contentEntryKey(update)))
        .map((update) => [contentEntryKey(update), update]),
    );
  }, [updates.data, entries]);
  const apply = useMutation({
    // One at a time: each replaces files and records them in the same instance.
    mutationFn: async (input: {
      folder: string;
      updates: readonly ContentUpdate[];
    }) => {
      const updated: ContentUpdate[] = [];
      const failures: string[] = [];
      for (const update of input.updates) {
        try {
          await installInstanceContent({
            folder: input.folder,
            source: update.source,
            kind: update.projectKind,
            projectId: update.projectId,
            versionId: update.versionId,
          });
          updated.push(update);
        } catch (error) {
          failures.push(messageOf(error));
        }
      }
      return { updated, failures };
    },
    onSuccess: ({ updated, failures }) => {
      const [first] = updated;
      if (first) {
        toast.success(
          updated.length === 1
            ? `Updated ${formatContentTitle(first.name)}.`
            : `Updated ${updated.length} items.`,
        );
      }
      const [failure] = failures;
      if (failure) {
        toast.error(friendlyError(failure));
      }
    },
    onError: (error) => toast.error(friendlyError(messageOf(error))),
    onSettled: (_, __, input) =>
      Promise.all([
        queryClient.invalidateQueries({
          queryKey: instanceContentKey(input.folder),
        }),
        queryClient.invalidateQueries({
          queryKey: contentUpdatesKey(input.folder),
        }),
      ]),
  });
  return {
    /** Each update by the entry it applies to (see `contentEntryKey`). */
    byEntry,
    count: byEntry.size,
    /** True while updates install, so the other controls wait for them. */
    updating: apply.isPending,
    install: (list: readonly ContentUpdate[]) => {
      if (folder !== null && list.length > 0) {
        apply.mutate({ folder, updates: list });
      }
    },
    /** Asks the stores again, ignoring the cached answer. */
    recheck: () => {
      if (folder !== null) {
        void updates.refetch();
      }
    },
  };
}
