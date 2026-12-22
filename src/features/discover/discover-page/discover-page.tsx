import {
  CircleAlertIcon,
  CompassIcon,
  SearchIcon,
  SearchXIcon,
  TriangleAlertIcon,
} from "lucide-react";
import { useCallback } from "react";
import { EmptyState } from "@/components/ui/empty-state";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { ActiveFilters } from "@/features/discover/components/active-filters";
import { DiscoverFilters } from "@/features/discover/components/discover-filters";
import { DiscoverSort } from "@/features/discover/components/discover-sort";
import { ModpackList } from "@/features/discover/components/modpack-list";
import {
  useModpackSearch,
  useModpackSources,
} from "@/features/discover/hooks/use-modpacks";
import { useSearchDraft } from "@/features/discover/hooks/use-search-draft";
import {
  KIND_BY_VALUE,
  KIND_OPTIONS,
} from "@/features/discover/lib/filter-options";
import { friendlyError, messageOf } from "@/lib/errors";
import type { ModpackSource } from "@/lib/generated/ModpackSource";
import type { ProjectKind } from "@/lib/generated/ProjectKind";
import type { ProjectSearchFilters } from "@/lib/generated/ProjectSearchFilters";
import { SOURCE_LABELS } from "@/lib/modpack-sources";

import { discoverPageStyles } from "./discover-page.styles";

const MODRINTH_ONLY: readonly ModpackSource[] = ["modrinth"];

function unavailableNotice(
  sources: readonly ModpackSource[],
  hasResults: boolean,
): string {
  const names = sources.map((source) => SOURCE_LABELS[source]).join(" and ");
  return `${names} results couldn't load right now. ${hasResults ? "Showing the rest." : "Try again later."}`;
}

function SearchInput({
  noun,
  query,
  onSearch,
}: {
  noun: string;
  query: string;
  onSearch: (query: string) => void;
}) {
  const { draft, change } = useSearchDraft(query, onSearch);
  return (
    <Input
      type="search"
      size="sm"
      aria-label={`Search ${noun}`}
      placeholder={`Search ${noun}`}
      startIcon={<SearchIcon />}
      value={draft}
      onChange={(event) => change(event.target.value)}
    />
  );
}

/**
 * Store listing of Modrinth and CurseForge projects that loads as you scroll,
 * with one tab per kind of project.
 */
export function DiscoverPage({
  kind,
  query,
  filters,
  onKindChange,
  onSearch,
  onFiltersChange,
}: {
  kind: ProjectKind;
  query: string;
  filters: ProjectSearchFilters;
  onKindChange: (kind: ProjectKind) => void;
  onSearch: (query: string) => void;
  onFiltersChange: (filters: ProjectSearchFilters) => void;
}) {
  const kindOption = KIND_BY_VALUE.get(kind);
  const noun = kindOption?.noun ?? "projects";
  const offered = useModpackSources();
  // The sources call is local; if it ever fails, Modrinth alone still works.
  const sources = offered.data ?? (offered.isError ? MODRINTH_ONLY : null);
  // A link may ask for a source this build cannot search; it is ignored.
  const effectiveFilters =
    filters.source !== null && !sources?.includes(filters.source)
      ? { ...filters, source: null }
      : filters;
  const search = useModpackSearch(query, effectiveFilters, sources !== null);
  const unavailable = search.data?.unavailableSources ?? [];
  const listKey = JSON.stringify([query, effectiveFilters]);
  const { fetchNextPage } = search;
  // Calls while a page is loading are ignored instead of restarting it.
  const loadMore = useCallback(
    () => void fetchNextPage({ cancelRefetch: false }),
    [fetchNextPage],
  );
  return (
    <div className={discoverPageStyles.root}>
      <header className={discoverPageStyles.header}>
        <h1 className={discoverPageStyles.title}>
          <CompassIcon aria-hidden className={discoverPageStyles.titleIcon} />
          Discover
        </h1>
        <div className={discoverPageStyles.controls}>
          <DiscoverSort
            value={filters.sort}
            onChange={(sort) => onFiltersChange({ ...filters, sort })}
          />
          <div className={discoverPageStyles.search}>
            <SearchInput
              key={kind}
              noun={noun}
              query={query}
              onSearch={onSearch}
            />
          </div>
        </div>
      </header>
      <Tabs
        value={kind}
        onValueChange={(value) => {
          const next = KIND_OPTIONS.find((option) => option.value === value);
          if (next) onKindChange(next.value);
        }}
        className={discoverPageStyles.tabs}
      >
        <TabsList
          variant="sliding"
          aria-label="Project kind"
          className={discoverPageStyles.tabsList}
        >
          {KIND_OPTIONS.map((option) => (
            <TabsTrigger
              key={option.value}
              value={option.value}
              className={discoverPageStyles.tabsTrigger}
            >
              <option.icon aria-hidden />
              {option.label}
            </TabsTrigger>
          ))}
        </TabsList>
        <TabsContent value={kind} className={discoverPageStyles.body}>
          <DiscoverFilters
            filters={effectiveFilters}
            sources={sources ?? MODRINTH_ONLY}
            onChange={onFiltersChange}
          />
          <section
            aria-label={kindOption?.label ?? "Results"}
            aria-busy={search.isFetching}
            className={discoverPageStyles.results}
          >
            <ActiveFilters
              filters={effectiveFilters}
              onChange={onFiltersChange}
            />
            {search.isPending ? (
              <div className={discoverPageStyles.loading}>
                <Spinner />
              </div>
            ) : search.isError && !search.isFetchNextPageError ? (
              <EmptyState
                icon={<TriangleAlertIcon />}
                title={`Could not load ${noun}`}
                description={friendlyError(messageOf(search.error))}
              />
            ) : search.data.items.length === 0 && unavailable.length > 0 ? (
              <EmptyState
                icon={<TriangleAlertIcon />}
                title="Search incomplete"
                description={unavailableNotice(unavailable, false)}
              />
            ) : search.data.items.length === 0 ? (
              <EmptyState
                icon={<SearchXIcon />}
                title={`No ${noun} found`}
                description="Try a different search or fewer filters."
              />
            ) : (
              <>
                {unavailable.length > 0 && (
                  <p role="status" className={discoverPageStyles.notice}>
                    <CircleAlertIcon aria-hidden />
                    {unavailableNotice(unavailable, true)}
                  </p>
                )}
                <ModpackList
                  kind={kind}
                  // A new search starts at the top of a fresh list.
                  key={listKey}
                  positionKey={listKey}
                  items={search.data.items}
                  hasMore={search.hasNextPage}
                  loadingMore={search.isFetchingNextPage}
                  loadMoreFailed={search.isFetchNextPageError}
                  onLoadMore={loadMore}
                />
              </>
            )}
          </section>
        </TabsContent>
      </Tabs>
    </div>
  );
}
