import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { parseAppUpdateState } from "@/api/app-update-state";
import { parseBuildDiagnostics } from "@/api/build-info";
import type {
  LoaderChannel,
  PlatformId,
} from "@/features/new-instance/model/create-state";
import type { SectionId } from "@/features/settings/model/sections";
import type { AccountProfile } from "@/lib/generated/AccountProfile";
import type { AppUpdateState } from "@/lib/generated/AppUpdateState";
import type { BuildDiagnostics } from "@/lib/generated/BuildDiagnostics";
import type { ContentTarget } from "@/lib/generated/ContentTarget";
import type { ContentUpdate } from "@/lib/generated/ContentUpdate";
import type { DownloadJobOperation } from "@/lib/generated/DownloadJobOperation";
import type { DownloadJobSnapshot } from "@/lib/generated/DownloadJobSnapshot";
import type { DownloadTelemetry } from "@/lib/generated/DownloadTelemetry";
import type { GameExit } from "@/lib/generated/GameExit";
import type { InstanceContentEntry } from "@/lib/generated/InstanceContentEntry";
import type { InstanceContentKind } from "@/lib/generated/InstanceContentKind";
import type { InstanceContentUpdate } from "@/lib/generated/InstanceContentUpdate";
import type { InstanceEntry } from "@/lib/generated/InstanceEntry";
import type { InstanceFsEntry } from "@/lib/generated/InstanceFsEntry";
import type { InstancePlatform } from "@/lib/generated/InstancePlatform";
import type { InstanceScreenshot } from "@/lib/generated/InstanceScreenshot";
import type { InstanceSettings } from "@/lib/generated/InstanceSettings";
import type { JavaDetections } from "@/lib/generated/JavaDetections";
import type { JavaPaths } from "@/lib/generated/JavaPaths";
import type { JavaStatus } from "@/lib/generated/JavaStatus";
import type { LoaderBuild } from "@/lib/generated/LoaderBuild";
import type { ModpackSource } from "@/lib/generated/ModpackSource";
import type { ProjectDetails } from "@/lib/generated/ProjectDetails";
import type { ProjectKind } from "@/lib/generated/ProjectKind";
import type { ProjectSearchFilters } from "@/lib/generated/ProjectSearchFilters";
import type { ProjectSearchPage } from "@/lib/generated/ProjectSearchPage";
import type { ProjectVersionItem } from "@/lib/generated/ProjectVersionItem";
import type { Settings } from "@/lib/generated/Settings";
import type { SettingsSnapshot } from "@/lib/generated/SettingsSnapshot";
import type { StartupPreviewScenario } from "@/lib/generated/StartupPreviewScenario";
import type { StartupProgress } from "@/lib/generated/StartupProgress";
import type { StorageSummary } from "@/lib/generated/StorageSummary";
import type { VersionSummary } from "@/lib/generated/VersionSummary";

export function listInstances(): Promise<InstanceEntry[]> {
  return invoke("list_instances");
}

export async function getBuildDiagnostics(): Promise<BuildDiagnostics> {
  return parseBuildDiagnostics(await invoke<unknown>("get_build_diagnostics"));
}

export function openSettingsWindow(section: SectionId): Promise<void> {
  return invoke("open_settings_window", { section });
}

export function openInstanceSettingsWindow(folder: string): Promise<void> {
  return invoke("open_instance_settings_window", { folder });
}

/** The instance folder this instance settings window was opened for. */
export async function instanceSettingsWindowReady(): Promise<string> {
  const folder = await invoke<unknown>("instance_settings_window_ready");
  if (typeof folder !== "string" || folder === "")
    throw new Error("Invalid instance folder");
  return folder;
}

export async function settingsWindowReady(): Promise<string | null> {
  const section = await invoke<unknown>("settings_window_ready");
  if (section !== null && typeof section !== "string")
    throw new Error("Invalid settings section");
  return section;
}

export function quitApp(): Promise<void> {
  return invoke("quit_app");
}

export function getStartupProgress(): Promise<StartupProgress> {
  return invoke("get_startup_progress");
}
export async function getAppUpdateState(): Promise<AppUpdateState> {
  return parseAppUpdateState(await invoke<unknown>("get_app_update_state"));
}
export function checkAppUpdate(): Promise<void> {
  return invoke("check_app_update");
}
export function downloadAppUpdate(): Promise<void> {
  return invoke("download_app_update");
}
export function installAppUpdate(): Promise<void> {
  return invoke("install_app_update");
}
export function openStartupPreview(
  scenario: StartupPreviewScenario,
): Promise<void> {
  return invoke("open_startup_preview", { scenario });
}
export async function isStartupPreviewOpen(): Promise<boolean> {
  const open = await invoke<unknown>("is_startup_preview_open");
  if (typeof open !== "boolean")
    throw new Error("Invalid startup preview window state");
  return open;
}
export function closeStartupPreview(): Promise<void> {
  return invoke("close_startup_preview");
}
export function restartStartupPreview(
  scenario: StartupPreviewScenario,
): Promise<void> {
  return invoke("restart_startup_preview", { scenario });
}
export function requestUpdateRestart(): Promise<void> {
  return invoke("request_update_restart");
}

export function listDownloadJobs(): Promise<DownloadJobSnapshot[]> {
  return invoke("list_download_jobs");
}

export function reorderDownloadJobs(
  jobIds: string[],
): Promise<DownloadJobSnapshot[]> {
  return invoke("reorder_download_jobs", { jobIds });
}

export function getDownloadTelemetry(): Promise<DownloadTelemetry> {
  return invoke("download_telemetry");
}

export function getStorageSummary(): Promise<StorageSummary> {
  return invoke("storage_summary");
}

export function pauseAllDownloads(): Promise<void> {
  return invoke("pause_all_downloads");
}

export function resumeAllDownloads(): Promise<void> {
  return invoke("resume_all_downloads");
}

export function prepareInstanceDownload(
  folder: string,
  operation: DownloadJobOperation = "install",
): Promise<DownloadJobSnapshot> {
  return invoke("prepare_instance_download", { folder, operation });
}

export function pauseDownloadJob(jobId: string): Promise<DownloadJobSnapshot> {
  return invoke("pause_download_job", { jobId });
}

export function resumeDownloadJob(jobId: string): Promise<DownloadJobSnapshot> {
  return invoke("resume_download_job", { jobId });
}

export function cancelDownloadJob(jobId: string): Promise<DownloadJobSnapshot> {
  return invoke("cancel_download_job", { jobId });
}

export function listLoaderBuilds(
  platform: PlatformId | string,
  gameVersion: string,
): Promise<LoaderBuild[]> {
  return invoke("list_loader_builds", { platform, gameVersion });
}

export function createInstanceWithPlatform(input: {
  name: string;
  platform: PlatformId;
  gameVersion: string;
  loaderChannel: LoaderChannel;
  loaderVersion: string | null;
}): Promise<InstanceEntry> {
  return invoke("create_instance_with_platform", {
    name: input.name,
    platform: input.platform,
    gameVersion: input.gameVersion,
    loaderChannel: input.loaderChannel,
    loaderVersion: input.loaderVersion,
  });
}

export function searchProjects(
  query: string,
  page: number,
  filters: ProjectSearchFilters,
): Promise<ProjectSearchPage> {
  return invoke("search_projects", { query, page, filters });
}

/** Sources this build can search (CurseForge only when a key is configured). */
export function listModpackSources(): Promise<ModpackSource[]> {
  return invoke("modpack_sources");
}

export function getProject(
  source: ModpackSource,
  kind: ProjectKind,
  projectId: string,
): Promise<ProjectDetails> {
  return invoke("get_project", { source, kind, projectId });
}

export function listModpackVersions(
  source: ModpackSource,
  kind: ProjectKind,
  projectId: string,
  projectTitle?: string,
): Promise<ProjectVersionItem[]> {
  return invoke("list_modpack_versions", {
    source,
    kind,
    projectId,
    projectTitle,
  });
}

export function createInstanceFromModpack(input: {
  name: string;
  source: ModpackSource;
  projectId: string;
  versionId: string;
  iconUrl: string | null;
}): Promise<InstanceEntry> {
  return invoke("create_instance_from_modpack", {
    name: input.name,
    source: input.source,
    projectId: input.projectId,
    versionId: input.versionId,
    iconUrl: input.iconUrl,
  });
}

export function browseModpackFile(): Promise<string | null> {
  return open({
    multiple: false,
    directory: false,
    filters: [{ name: "Modpack", extensions: ["mrpack", "zip"] }],
  });
}

export function createInstanceFromModpackFile(input: {
  name: string;
  path: string;
}): Promise<InstanceEntry> {
  return invoke("create_instance_from_modpack_file", {
    name: input.name,
    path: input.path,
  });
}

/**
 * Re-reads the installed modpack version's name from the store for an
 * instance that saved its long form; `null` when nothing changed.
 */
export function refreshLinkedModpackVersion(
  folder: string,
): Promise<InstanceEntry | null> {
  return invoke("refresh_linked_modpack_version", { folder });
}

/** Turns a modpack instance into a regular one, keeping its files. */
export function unlinkInstanceModpack(folder: string): Promise<InstanceEntry> {
  return invoke("unlink_instance_modpack", { folder });
}

export function renameInstance(
  folder: string,
  name: string,
): Promise<InstanceEntry> {
  return invoke("rename_instance", { folder, name });
}

export function browseInstanceIcon(): Promise<string | null> {
  return open({
    multiple: false,
    directory: false,
    filters: [
      { name: "Image", extensions: ["png", "jpg", "jpeg", "webp", "gif"] },
    ],
  });
}

export function setInstanceIcon(
  folder: string,
  path: string,
): Promise<InstanceEntry> {
  return invoke("set_instance_icon", { folder, path });
}

export function resetInstanceIcon(folder: string): Promise<InstanceEntry> {
  return invoke("reset_instance_icon", { folder });
}

export function duplicateInstance(
  folder: string,
  name: string,
): Promise<InstanceEntry> {
  return invoke("duplicate_instance", { folder, name });
}

export function deleteInstance(folder: string): Promise<void> {
  return invoke("delete_instance", { folder });
}

export function saveInstance(
  folder: string,
  settings: InstanceSettings,
): Promise<InstanceEntry> {
  return invoke("save_instance", { folder, settings });
}

/** The platform, game version and loader an instance launches with. */
export type InstanceBaseInput = {
  platform: PlatformId;
  gameVersion: string;
  loaderChannel: LoaderChannel;
  loaderVersion: string | null;
};

/** Moves a ready, unlinked instance to another base and waits for the change job. */
export function changeInstanceBase(
  folder: string,
  base: InstanceBaseInput,
): Promise<DownloadJobSnapshot> {
  return invoke("change_instance_base", {
    folder,
    platform: base.platform,
    gameVersion: base.gameVersion,
    loaderChannel: base.loaderChannel,
    loaderVersion: base.loaderVersion,
  });
}

export function openInstanceFolder(folder: string): Promise<void> {
  return invoke("open_instance_folder", { folder });
}

export function listInstanceEntries(
  folder: string,
  relativePath: string,
): Promise<InstanceFsEntry[]> {
  return invoke("list_instance_entries", { folder, relativePath });
}

/** Images in the instance's `screenshots` folder, newest first. */
export function listInstanceScreenshots(
  folder: string,
): Promise<InstanceScreenshot[]> {
  return invoke("list_instance_screenshots", { folder });
}

export async function listInstanceContent(
  folder: string,
  refresh = false,
  onUpdate?: (entries: InstanceContentEntry[], initial: boolean) => void,
  signal?: AbortSignal,
): Promise<InstanceContentEntry[]> {
  const requestId = crypto.randomUUID();
  let stopped = false;
  let initial = true;
  const unsubscribe = onUpdate
    ? await listen<InstanceContentUpdate>(
        "instance-content-updated",
        ({ payload }) => {
          if (
            stopped ||
            signal?.aborted ||
            payload.requestId !== requestId ||
            payload.instanceFolder !== folder
          )
            return;
          onUpdate(payload.entries, initial);
          initial = false;
        },
      )
    : undefined;
  const stop = () => {
    if (stopped) return;
    stopped = true;
    unsubscribe?.();
  };
  signal?.addEventListener("abort", stop, { once: true });
  try {
    if (signal?.aborted)
      throw new DOMException("Content request aborted", "AbortError");
    return await invoke("list_instance_content", {
      folder,
      refresh,
      requestId,
    });
  } finally {
    stop();
    signal?.removeEventListener("abort", stop);
  }
}

export function setInstanceContentEnabled(
  folder: string,
  kind: InstanceContentKind,
  name: string,
  enabled: boolean,
): Promise<void> {
  return invoke("set_instance_content_enabled", {
    folder,
    kind,
    name,
    enabled,
  });
}

/** Installs a store version's file into the instance and records where it came from. */
export function installInstanceContent(input: {
  folder: string;
  source: ModpackSource;
  kind: ProjectKind;
  projectId: string;
  versionId: string;
}): Promise<string[]> {
  return invoke("install_instance_content", input);
}

/**
 * Every instance with the newest of `versions` (newest first) that runs on it,
 * and whether the project is already installed there.
 */
export function listContentTargets(input: {
  source: ModpackSource;
  kind: ProjectKind;
  projectId: string;
  versions: readonly ProjectVersionItem[];
}): Promise<ContentTarget[]> {
  return invoke("list_content_targets", input);
}

/**
 * Newer store versions of the files installed into the instance from Discover,
 * no less stable than the installed ones.
 */
export function listContentUpdates(folder: string): Promise<ContentUpdate[]> {
  return invoke("list_content_updates", { folder });
}

export function removeInstanceContent(
  folder: string,
  kind: InstanceContentKind,
  name: string,
  enabled: boolean,
): Promise<void> {
  return invoke("remove_instance_content", {
    folder,
    kind,
    name,
    enabled,
  });
}

export function openRepository(): Promise<void> {
  return invoke("open_repository");
}

export function openFeedback(): Promise<void> {
  return invoke("open_feedback");
}

/** Opens an HTTPS link in the system browser; other URLs are rejected natively. */
export function openExternalUrl(url: string): Promise<void> {
  return invoke("open_external_url", { url });
}

export function getLogsFolder(): Promise<string> {
  return invoke("get_logs_folder");
}

export function openLogsFolder(): Promise<void> {
  return invoke("open_logs_folder");
}

export function getLastPlayedFolder(): Promise<string | null> {
  return invoke("get_last_played_folder");
}

export function setLastPlayedFolder(folder: string): Promise<void> {
  return invoke("set_last_played_folder", { folder });
}

export function touchLastOpened(folder: string): Promise<InstanceEntry> {
  return invoke("touch_last_opened", { folder });
}

export function clearLastPlayedFolder(): Promise<void> {
  return invoke("clear_last_played_folder");
}

export function listMicrosoftAccounts(): Promise<AccountProfile[]> {
  return invoke("list_microsoft_accounts");
}

export function getPlayerHead(skinUrl: string | null): Promise<string> {
  return invoke("get_player_head", { skinUrl });
}

export function activeMicrosoftAccount(): Promise<AccountProfile | null> {
  return invoke("active_microsoft_account");
}

export function beginMicrosoftLogin(): Promise<AccountProfile> {
  return invoke("begin_microsoft_login");
}

export function activateOfflineAccount(): Promise<void> {
  return invoke("use_offline_account");
}

export function setActiveMicrosoftAccount(
  uuid: string,
): Promise<AccountProfile> {
  return invoke("set_active_microsoft_account", { uuid });
}

export function logoutMicrosoftAccount(uuid: string): Promise<void> {
  return invoke("logout_microsoft_account", { uuid });
}

export function getSettings(): Promise<SettingsSnapshot> {
  return invoke("get_settings");
}

/** Where the interface caught an error it reports to the launcher log. */
export type FrontendErrorSource = "render" | "window" | "promise";

export function logFrontendError(
  source: FrontendErrorSource,
  message: string,
): Promise<void> {
  return invoke("log_frontend_error", { source, message });
}

export function restartApp(): Promise<void> {
  return invoke("restart_app");
}

export function saveSettings(settings: Settings): Promise<Settings> {
  return invoke("save_settings", { settings });
}

export async function appliedHardwareAcceleration(): Promise<boolean> {
  const applied = await invoke<unknown>("applied_hardware_acceleration");
  if (typeof applied !== "boolean")
    throw new Error("Invalid hardware acceleration state");
  return applied;
}

export function runtimeJava(): Promise<JavaPaths> {
  return invoke("runtime_java");
}

export function javaInstallationStatus(paths: JavaPaths): Promise<JavaStatus> {
  return invoke("java_installation_status", { paths });
}

export function detectJavaInstallations(): Promise<JavaDetections> {
  return invoke("detect_java_installations");
}

export function installRecommendedJava(major: number): Promise<string | null> {
  return invoke("install_recommended_java", { major });
}

export function browseJava(path: string): Promise<string | null> {
  return invoke("browse_java", { path });
}

export function browseApplicationDirectory(
  path: string,
): Promise<string | null> {
  return invoke("browse_application_directory", { path });
}

export function listVersions(): Promise<VersionSummary[]> {
  return invoke("list_versions");
}

export function isVersionReady(versionId: string): Promise<boolean> {
  return invoke("is_version_ready_cmd", { versionId });
}

export function installVersion(versionId: string): Promise<string> {
  return invoke("install_version", { versionId });
}

/** Which loader and Minecraft version a launch version runs; `null` when unknown. */
export function getInstancePlatform(
  versionId: string,
): Promise<InstancePlatform | null> {
  return invoke("get_instance_platform", { versionId });
}

/** Installs a linked instance's store modpack again over its content folders. */
export function reinstallInstanceModpack(
  folder: string,
): Promise<DownloadJobSnapshot> {
  return invoke("reinstall_instance_modpack", { folder });
}

/** Installs another version of a linked store pack, keeping the user's content. */
export function changeInstanceModpackVersion(
  folder: string,
  versionId: string,
): Promise<DownloadJobSnapshot> {
  return invoke("change_instance_modpack_version", { folder, versionId });
}

export function repairInstance(folder: string): Promise<DownloadJobSnapshot> {
  return invoke("repair_instance", { folder });
}

export function installModpackFiles(folder: string): Promise<void> {
  return invoke("install_modpack_files", { folder });
}

export function launchVersion(
  folder: string,
  username: string,
): Promise<GameExit> {
  return invoke("launch", { folder, username });
}

export function listRunningGames(): Promise<string[]> {
  return invoke("list_running_games");
}

export function stopGame(folder: string): Promise<void> {
  return invoke("stop_game", { folder });
}
