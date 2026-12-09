import { createFileRoute, redirect } from "@tanstack/react-router";

import { kindSlug } from "@/features/discover/lib/discover-search";
import {
  lastDiscoverKind,
  lastDiscoverSearch,
} from "@/features/discover/lib/last-search";

/** Discover opens on the tab used last this session, with its search. */
export const Route = createFileRoute("/_app/discover/")({
  beforeLoad: () => {
    const kind = lastDiscoverKind();
    throw redirect({
      to: "/discover/$kind",
      params: { kind: kindSlug(kind) },
      search: lastDiscoverSearch(kind),
      replace: true,
    });
  },
});
