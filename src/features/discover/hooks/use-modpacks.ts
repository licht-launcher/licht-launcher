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
import type { ProjectDetails } from "@/lib/generated/ProjectDetails";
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

function projectKey(
  source: ModpackSource,
  kind: ProjectKind,
  projectId: string,
) {
  return ["modpacks", "details", source, kind, projectId] as const;
}

function versionsKey(
  source: ModpackSource,
  kind: ProjectKind,
  projectId: string,
) {
  return ["modpacks", "versions", source, kind, projectId] as const;
}

export function useProject(
  source: ModpackSource,
  kind: ProjectKind,
  projectId: string,
  enabled = true,
) {
  return useQuery({
    queryKey: projectKey(source, kind, projectId),
    queryFn: async ({ client }) => {
      const { versions, ...project } = await getProject(
        source,
        kind,
        projectId,
      );
      // The versions tab uses the canonical id even when the route used a slug.
      if (versions !== undefined) {
        const queryKey = versionsKey(source, kind, project.id);
        // An older standalone request must not overwrite the included builds.
        await client.cancelQueries({ queryKey, exact: true });
        client.setQueryData(queryKey, versions);
      }
      return project;
    },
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
    queryKey: versionsKey(source, kind, projectId),
    queryFn: async (context) => {
      const { client } = context;
      const details = client.getQueryCache().find<ProjectDetails>({
        queryKey: projectKey(source, kind, projectId),
      });
      // A refresh may supply the builds itself or change the title used for labels.
      if (
        details?.state.fetchStatus === "fetching" &&
        (details.state.data || source === "curseforge")
      ) {
        const { signal } = context;
        try {
          await details.promise;
        } catch {
          // Versions can still load independently when the store page fails.
          signal.throwIfAborted();
          return listModpackVersions(source, kind, projectId);
        }
        signal.throwIfAborted();
      }
      const title =
        source === "curseforge" &&
        details?.state.status === "success" &&
        !details.isStaleByTime(SEARCH_STALE_TIME_MS)
          ? details.state.data?.name
          : undefined;
      return listModpackVersions(source, kind, projectId, title);
    },
    enabled,
    ...PACK_QUERY_OPTIONS,
  });
}
