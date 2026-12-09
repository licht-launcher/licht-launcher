import { useQuery } from "@tanstack/react-query";
import { ChevronDownIcon } from "lucide-react";
import { type ReactNode, useId } from "react";
import { Button } from "@/components/ui/button";
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible";
import { Combobox } from "@/components/ui/combobox";
import { ScrollArea } from "@/components/ui/scroll-area";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { LOADER_TONES } from "@/features/discover/components/loader-badge/loader-badge.styles";
import {
  categorySearchable,
  parseModpackSource,
  toggleCategory,
  toggleLoader,
  withSource,
} from "@/features/discover/lib/discover-search";
import {
  type CategoryOption,
  categoryOptions,
  isResolution,
  kindHasLoaders,
  LOADER_OPTIONS,
} from "@/features/discover/lib/filter-options";
import { versionsQueryOptions } from "@/features/instances/lib/versions-query";
import { createVersionChoices } from "@/features/instances/model/create-versions";
import { PlatformIcon } from "@/features/new-instance/assets/platform-icons";
import type { ModpackSource } from "@/lib/generated/ModpackSource";
import type { ProjectSearchFilters } from "@/lib/generated/ProjectSearchFilters";
import { SOURCE_LABELS } from "@/lib/modpack-sources";
import { cn } from "@/lib/utils";

import { discoverFiltersStyles } from "./discover-filters.styles";

/** Select value for "no narrowing"; Radix Select does not allow an empty value. */
const ANY = "any";

/** Discover's left sidebar: filters that narrow the search. */
export function DiscoverFilters({
  filters,
  sources,
  onChange,
}: {
  filters: ProjectSearchFilters;
  /** Sources this build can search; the Source group needs at least two. */
  sources: readonly ModpackSource[];
  onChange: (filters: ProjectSearchFilters) => void;
}) {
  const versions = useQuery(versionsQueryOptions);
  const versionChoices = [
    { value: "", label: "Any version" },
    ...createVersionChoices(versions.data ?? [], false).map((version) => ({
      value: version.id,
      label: version.id,
    })),
  ];
  function update(patch: Partial<ProjectSearchFilters>) {
    onChange({ ...filters, ...patch });
  }
  const categories = categoryOptions(filters.kind);
  const resolutions = categories.filter((option) => isResolution(option.value));

  return (
    <aside aria-label="Filters" className={discoverFiltersStyles.root}>
      <ScrollArea className={discoverFiltersStyles.scrollArea}>
        <div className={discoverFiltersStyles.content}>
          {sources.length > 1 && (
            <FilterGroup title="Source">
              {(labelId) => (
                <Select
                  value={filters.source ?? ANY}
                  onValueChange={(value) =>
                    onChange(withSource(filters, parseModpackSource(value)))
                  }
                >
                  <SelectTrigger
                    size="sm"
                    aria-labelledby={labelId}
                    className={discoverFiltersStyles.trigger}
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value={ANY}>Any source</SelectItem>
                    {sources.map((source) => (
                      <SelectItem key={source} value={source}>
                        {SOURCE_LABELS[source]}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              )}
            </FilterGroup>
          )}
          <FilterGroup title="Game version">
            {() => (
              <Combobox
                aria-label="Game version"
                size="sm"
                options={versionChoices}
                value={filters.gameVersion ?? ""}
                disabled={versions.isPending || versions.isError}
                placeholder={
                  versions.isPending
                    ? "Loading versions…"
                    : versions.isError
                      ? "Versions unavailable"
                      : "Any version"
                }
                emptyText="No versions match."
                onValueChange={(value) =>
                  update({ gameVersion: value === "" ? null : value })
                }
              />
            )}
          </FilterGroup>
          {kindHasLoaders(filters.kind) && (
            <FilterGroup title="Loader">
              {(labelId) => (
                <ul
                  aria-labelledby={labelId}
                  className={discoverFiltersStyles.loaders}
                >
                  {LOADER_OPTIONS.map((option) => {
                    const pressed = filters.loaders.includes(option.value);
                    return (
                      <li key={option.value}>
                        <Button
                          type="button"
                          variant="ghost"
                          size="sm"
                          aria-pressed={pressed}
                          className={cn(
                            discoverFiltersStyles.loader,
                            pressed && LOADER_TONES[option.value],
                          )}
                          onClick={() =>
                            update({
                              loaders: toggleLoader(
                                filters.loaders,
                                option.value,
                              ),
                            })
                          }
                        >
                          <PlatformIcon
                            platform={option.value}
                            className={discoverFiltersStyles.loaderIcon}
                          />
                          {option.label}
                        </Button>
                      </li>
                    );
                  })}
                </ul>
              )}
            </FilterGroup>
          )}
          <FilterGroup title="Category">
            {(labelId) => (
              <CategoryList
                labelId={labelId}
                options={categories.filter(
                  (option) => !isResolution(option.value),
                )}
                filters={filters}
                onChange={onChange}
              />
            )}
          </FilterGroup>
          {resolutions.length > 0 && (
            <FilterGroup title="Resolution">
              {(labelId) => (
                <CategoryList
                  labelId={labelId}
                  options={resolutions}
                  filters={filters}
                  onChange={onChange}
                />
              )}
            </FilterGroup>
          )}
        </div>
      </ScrollArea>
    </aside>
  );
}

/** Toggle buttons for `options`; ones the chosen source lacks are disabled. */
function CategoryList({
  labelId,
  options,
  filters,
  onChange,
}: {
  labelId: string;
  options: readonly CategoryOption[];
  filters: ProjectSearchFilters;
  onChange: (filters: ProjectSearchFilters) => void;
}) {
  return (
    <ul aria-labelledby={labelId} className={discoverFiltersStyles.categories}>
      {options.map((option) => {
        const pressed = filters.categories.includes(option.value);
        const searchable = categorySearchable(
          filters.kind,
          option.value,
          filters.source,
        );
        return (
          <li key={option.value}>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              aria-pressed={pressed}
              disabled={!searchable}
              title={
                searchable
                  ? undefined
                  : `${SOURCE_LABELS.curseforge} has no ${option.label} category`
              }
              className={discoverFiltersStyles.category}
              onClick={() =>
                onChange({
                  ...filters,
                  categories: toggleCategory(
                    filters.kind,
                    filters.categories,
                    option.value,
                  ),
                })
              }
            >
              <option.icon aria-hidden />
              {option.label}
            </Button>
          </li>
        );
      })}
    </ul>
  );
}

function FilterGroup({
  title,
  children,
}: {
  title: string;
  children: (labelId: string) => ReactNode;
}) {
  const labelId = useId();
  return (
    <Collapsible defaultOpen asChild>
      <section
        aria-labelledby={labelId}
        className={discoverFiltersStyles.group}
      >
        <h2 id={labelId}>
          <CollapsibleTrigger className={discoverFiltersStyles.heading}>
            <ChevronDownIcon
              aria-hidden
              className={discoverFiltersStyles.chevron}
            />
            {title}
          </CollapsibleTrigger>
        </h2>
        <CollapsibleContent className={discoverFiltersStyles.groupContent}>
          {children(labelId)}
        </CollapsibleContent>
      </section>
    </Collapsible>
  );
}
