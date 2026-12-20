import type { InstallerState } from "@installer/lib/generated/InstallerState";

/** What installing does to this user's launcher, named for the button. */
export function installAction(
  state: InstallerState,
): "Install" | "Update" | "Reinstall" {
  if (state.installed === null) {
    return "Install";
  }
  return state.installed.version === state.version ? "Reinstall" : "Update";
}
