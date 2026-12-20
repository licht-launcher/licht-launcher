import type { InstallerState } from "@installer/lib/generated/InstallerState";

/** What installing does to this user's launcher, named for the button. */
export function installAction(
  state: InstallerState,
): "Install" | "Update" | "Reinstall" | "Downgrade" {
  if (state.installed === null) {
    return "Install";
  }
  const order = compareVersions(state.version, state.installed.version);
  if (order === 0) {
    return "Reinstall";
  }
  return order < 0 ? "Downgrade" : "Update";
}

/**
 * Orders release versions (`major.minor.patch`, numeric as MSI requires) part by
 * part; text it cannot read compares as equal only when it is identical.
 */
function compareVersions(left: string, right: string): number {
  const leftParts = left.split(".").map(Number);
  const rightParts = right.split(".").map(Number);
  if ([...leftParts, ...rightParts].some(Number.isNaN)) {
    return left === right ? 0 : 1;
  }
  for (
    let index = 0;
    index < Math.max(leftParts.length, rightParts.length);
    index++
  ) {
    const difference = (leftParts[index] ?? 0) - (rightParts[index] ?? 0);
    if (difference !== 0) {
      return difference;
    }
  }
  return 0;
}
