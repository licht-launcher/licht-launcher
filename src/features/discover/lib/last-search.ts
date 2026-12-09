import type { DiscoverSearch } from "@/features/discover/lib/discover-search";
import type { ProjectKind } from "@/lib/generated/ProjectKind";

let lastKind: ProjectKind = "modpack";
let searches: Partial<Record<ProjectKind, DiscoverSearch>> = {};

/** The Discover tab used last this session, so going back opens it again. */
export function lastDiscoverKind(): ProjectKind {
  return lastKind;
}

/** A tab's search this session, so going back to it restores it. */
export function lastDiscoverSearch(kind: ProjectKind): DiscoverSearch {
  return searches[kind] ?? {};
}

export function rememberDiscoverSearch(
  kind: ProjectKind,
  search: DiscoverSearch,
) {
  lastKind = kind;
  searches = { ...searches, [kind]: search };
}

/** Starts the session over with no search; tests share one module instance. */
export function forgetDiscoverSearch() {
  lastKind = "modpack";
  searches = {};
}
