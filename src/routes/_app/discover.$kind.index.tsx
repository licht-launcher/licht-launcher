import { createFileRoute } from "@tanstack/react-router";
import { SearchXIcon } from "lucide-react";
import { useEffect } from "react";

import { EmptyState } from "@/components/ui/empty-state";
import { PageTransition } from "@/components/ui/page-transition";
import { DiscoverPage } from "@/features/discover/discover-page";
import {
  filterParams,
  kindSlug,
  parseDiscoverSearch,
  parseKindSlug,
  searchFilters,
} from "@/features/discover/lib/discover-search";
import {
  lastDiscoverSearch,
  rememberDiscoverSearch,
} from "@/features/discover/lib/last-search";

export const Route = createFileRoute("/_app/discover/$kind/")({
  validateSearch: parseDiscoverSearch,
  component: DiscoverRoute,
});

function DiscoverRoute() {
  const params = Route.useParams();
  const kind = parseKindSlug(params.kind);
  const search = Route.useSearch();
  const navigate = Route.useNavigate();
  useEffect(() => {
    if (kind !== null) {
      rememberDiscoverSearch(kind, search);
    }
  }, [kind, search]);
  if (kind === null) {
    return (
      <EmptyState
        icon={<SearchXIcon />}
        title="Page not found"
        description="Discover has no list at this address."
      />
    );
  }
  return (
    <PageTransition>
      <DiscoverPage
        kind={kind}
        query={search.q ?? ""}
        filters={searchFilters(kind, search)}
        onKindChange={(next) =>
          void navigate({
            to: "/discover/$kind",
            params: { kind: kindSlug(next) },
            // Each tab comes back to the search it had.
            search: lastDiscoverSearch(next),
          })
        }
        onSearch={(query) =>
          void navigate({
            search: (current) => ({ ...current, q: query || undefined }),
          })
        }
        onFiltersChange={(filters) =>
          void navigate({
            search: (current) => ({
              q: current.q,
              ...filterParams(filters),
            }),
          })
        }
      />
    </PageTransition>
  );
}
