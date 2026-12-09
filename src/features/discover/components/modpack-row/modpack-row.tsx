import { Link } from "@tanstack/react-router";
import { CalendarClockIcon, DownloadIcon, PackageIcon } from "lucide-react";
import { CategoryBadge } from "@/features/discover/components/category-badge";
import { kindSlug } from "@/features/discover/lib/discover-search";
import {
  formatDownloads,
  formatUpdatedAt,
} from "@/features/discover/lib/format";
import type { ProjectKind } from "@/lib/generated/ProjectKind";
import type { ProjectListItem } from "@/lib/generated/ProjectListItem";
import { formatTimeAgo } from "@/lib/time-ago";

import { modpackRowStyles } from "./modpack-row.styles";

/** Categories shown per row; the pack's page lists them all. */
const MAX_ROW_CATEGORIES = 3;

/**
 * One search result; the whole row links to the project's store page.
 * `now` is shared by every row so relative times agree.
 */
export function ModpackRow({
  kind,
  modpack,
  now,
}: {
  kind: ProjectKind;
  modpack: ProjectListItem;
  now: number;
}) {
  const updated = formatTimeAgo(modpack.updatedAt, now);
  const categories = modpack.categories.slice(0, MAX_ROW_CATEGORIES);

  return (
    <Link
      to="/discover/$kind/$source/$projectId"
      params={{
        kind: kindSlug(kind),
        source: modpack.source,
        projectId: modpack.id,
      }}
      className={modpackRowStyles.link}
    >
      {modpack.iconUrl ? (
        <img
          src={modpack.iconUrl}
          alt=""
          loading="lazy"
          className={modpackRowStyles.icon}
        />
      ) : (
        <span aria-hidden className={modpackRowStyles.iconFallback}>
          <PackageIcon />
        </span>
      )}
      <span className={modpackRowStyles.text}>
        <span className={modpackRowStyles.title}>
          <span className={modpackRowStyles.name}>{modpack.name}</span>
          {modpack.author && (
            <span className={modpackRowStyles.author}>by {modpack.author}</span>
          )}
        </span>
        <span className={modpackRowStyles.description}>
          {modpack.description}
        </span>
        <span className={modpackRowStyles.footer}>
          {categories.length > 0 && (
            <span className={modpackRowStyles.tags}>
              {categories.map((category) => (
                <CategoryBadge key={category} category={category} />
              ))}
            </span>
          )}
          <span className={modpackRowStyles.meta}>
            <span className={modpackRowStyles.stat}>
              <DownloadIcon aria-hidden />
              {formatDownloads(modpack.downloads)} Downloads
            </span>
            {updated && (
              <span className={modpackRowStyles.stat}>
                <CalendarClockIcon aria-hidden />
                <time
                  dateTime={modpack.updatedAt ?? undefined}
                  title={formatUpdatedAt(modpack.updatedAt) ?? undefined}
                >
                  Updated {updated}
                </time>
              </span>
            )}
          </span>
        </span>
      </span>
    </Link>
  );
}
