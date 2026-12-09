import { createFileRoute, redirect } from "@tanstack/react-router";

import {
  kindSlug,
  parseDiscoverSearch,
} from "@/features/discover/lib/discover-search";
import {
  lastDiscoverKind,
  lastDiscoverSearch,
} from "@/features/discover/lib/last-search";

/**
 * Discover opens on the tab used last this session, with its search. A link
 * that carries a search of its own predates the tabs, so it searches modpacks.
 */
export const Route = createFileRoute("/_app/discover/")({
  validateSearch: parseDiscoverSearch,
  beforeLoad: ({ search }) => {
    const linked = Object.values(search).some((value) => value !== undefined);
    const kind = linked ? "modpack" : lastDiscoverKind();
    throw redirect({
      to: "/discover/$kind",
      params: { kind: kindSlug(kind) },
      search: linked ? search : lastDiscoverSearch(kind),
      replace: true,
    });
  },
});
