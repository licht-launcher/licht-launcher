import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";

/** Asks for a folder, starting at `current`; null when the user cancels. */
export async function chooseFolder(current: string): Promise<string | null> {
  const folder = await open({
    directory: true,
    defaultPath: current,
    title: "Choose where to install Licht Launcher",
  });
  return typeof folder === "string" ? folder : null;
}

export function minimizeWindow(): Promise<void> {
  return getCurrentWindow().minimize();
}

export function closeWindow(): Promise<void> {
  return getCurrentWindow().close();
}
