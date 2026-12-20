import type { InstallerState } from "@installer/lib/generated/InstallerState";
import { invoke } from "@tauri-apps/api/core";

/** The launcher version this installer carries and any installed copy. */
export function getInstallerState(): Promise<InstallerState> {
  return invoke("installer_state");
}

/** Installs the launcher into `directory`, resolving once the setup finished. */
export function installLauncher(directory: string): Promise<void> {
  return invoke("install", { directory });
}

/** Opens the installed launcher and closes the installer. */
export function launchLauncher(): Promise<void> {
  return invoke("launch");
}
