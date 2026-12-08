import type { ProjectListItem } from "@/lib/generated/ProjectListItem";
import type { ProjectSearchPage } from "@/lib/generated/ProjectSearchPage";

/** Stable identity of a result across sources (ids only repeat across sources). */
export function modpackKey(modpack: ProjectListItem): string {
  return `${modpack.source}:${modpack.id}`;
}

/**
 * Loaded pages as one list. A pack can show up on two pages when the source's
 * ranking shifts between requests; only its first appearance is kept.
 */
export function mergeSearchPages(
  pages: readonly ProjectSearchPage[],
): ProjectListItem[] {
  const seen = new Set<string>();
  const items: ProjectListItem[] = [];
  for (const page of pages) {
    for (const item of page.items) {
      const key = modpackKey(item);
      if (!seen.has(key)) {
        seen.add(key);
        items.push(item);
      }
    }
  }
  return items;
}
