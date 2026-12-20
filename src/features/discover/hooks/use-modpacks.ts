import {
  type InfiniteData,
  useInfiniteQuery,
  useQuery,
} from "@tanstack/react-query";

import {
  getProject,
  listModpackSources,
  listModpackVersions,
  searchProjects,
} from "@/api/commands";
import { mergeSearchPages } from "@/features/discover/lib/merge-pages";
import type { ModpackSource } from "@/lib/generated/ModpackSource";
import type { ProjectKind } from "@/lib/generated/ProjectKind";
import type { ProjectSearchFilters } from "@/lib/generated/ProjectSearchFilters";
import type { ProjectSearchPage } from "@/lib/generated/ProjectSearchPage";

/** Loaded results stay fresh long enough to come back from a pack's page. */
const SEARCH_STALE_TIME_MS = 5 * 60_000;

/** Sources this build can search; fixed for the life of the app. */
export function useModpackSources() {
  return useQuery({
    queryKey: ["modpacks", "sources"],
    queryFn: listModpackSources,
    staleTime: Number.POSITIVE_INFINITY,
  });
}

function selectSearchResults({ pages }: InfiniteData<ProjectSearchPage>) {
  return {
    items: mergeSearchPages(pages),
    unavailableSources: [
      ...new Set(pages.flatMap((page) => page.unavailableSources)),
    ],
  };
}

/**
 * The merged store search as one growing list. Pages load on demand through
 * `fetchNextPage`; `data.items` is the de-duplicated list of every loaded page
 * and `data.unavailableSources` the sources that failed on any of them.
 */
export function useModpackSearch(
  query: string,
  filters: ProjectSearchFilters,
  enabled: boolean,
) {
  return useInfiniteQuery({
    queryKey: ["modpacks", "search", query, filters],
    enabled,
    queryFn: ({ pageParam }) => searchProjects(query, pageParam, filters),
    initialPageParam: 1,
    // Count from the page we asked for, so a reply cannot loop the list. A page
    // missing a failed source counts fewer pages, so the largest count wins.
    getNextPageParam: (_last, pages, lastPageParam) =>
      lastPageParam < Math.max(...pages.map((page) => page.pageCount))
        ? lastPageParam + 1
        : undefined,
    select: selectSearchResults,
    staleTime: SEARCH_STALE_TIME_MS,
    // A refetch reloads every loaded page in turn, two APIs each; a new
    // search or a remount after `staleTime` is enough to refresh results.
    refetchOnWindowFocus: false,
  });
}

/**
 * A pack page's data changes rarely, and its version list can take up to 20
 * CurseForge requests, so it stays fresh and is not reloaded on window focus.
 */
const PACK_QUERY_OPTIONS = {
  staleTime: SEARCH_STALE_TIME_MS,
  refetchOnWindowFocus: false,
} as const;

export function useProject(
  source: ModpackSource,
  kind: ProjectKind,
  projectId: string,
  enabled = true,
) {
  return useQuery({
    queryKey: ["modpacks", "details", source, kind, projectId],
    queryFn: () => getProject(source, kind, projectId),
    enabled,
    ...PACK_QUERY_OPTIONS,
  });
}

export function useModpackVersions(
  source: ModpackSource,
  kind: ProjectKind,
  projectId: string,
  enabled = true,
) {
  return useQuery({
    queryKey: ["modpacks", "versions", source, kind, projectId],
    queryFn: () => listModpackVersions(source, kind, projectId),
    enabled,
    ...PACK_QUERY_OPTIONS,
  });
}
