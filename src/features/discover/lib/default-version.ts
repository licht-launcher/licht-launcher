import type { ProjectVersionItem } from "@/lib/generated/ProjectVersionItem";

/**
 * The version the page installs: the newest one, including betas and alphas.
 * `versions` is newest first.
 */
export function defaultVersionId(
  versions: readonly ProjectVersionItem[],
): string | null {
  return versions[0]?.id ?? null;
}
