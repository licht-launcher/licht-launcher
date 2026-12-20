import type { InstallerState } from "@installer/lib/generated/InstallerState";
import type { LegalDocument } from "@installer/lib/generated/LegalDocument";
import { invoke } from "@tauri-apps/api/core";

/** Where and how to install the launcher. */
export type InstallOptions = {
  directory: string;
  /** Start menu and desktop shortcuts. */
  shortcuts: boolean;
};

/** The launcher version this installer carries and any installed copy. */
export function getInstallerState(): Promise<InstallerState> {
  return invoke("installer_state");
}

/** Installs the launcher, resolving once the setup finished. */
export function installLauncher(options: InstallOptions): Promise<void> {
  return invoke("install", {
    directory: options.directory,
    shortcuts: options.shortcuts,
  });
}

/** Opens the installed launcher and closes the installer. */
export function launchLauncher(): Promise<void> {
  return invoke("launch");
}

/** Opens the Terms of Use or the Privacy Policy in the browser. */
export function openDocument(document: LegalDocument): Promise<void> {
  return invoke("open_document", { document });
}
