import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  activateOfflineAccount,
  activeMicrosoftAccount,
  appliedHardwareAcceleration,
  beginMicrosoftLogin,
  browseApplicationDirectory,
  browseInstanceIcon,
  browseJava,
  browseModpackFile,
  cancelDownloadJob,
  changeInstanceBase,
  changeInstanceModpackVersion,
  checkAppUpdate,
  clearLastPlayedFolder,
  closeStartupPreview,
  createInstanceFromModpack,
  createInstanceFromModpackFile,
  createInstanceWithPlatform,
  deleteInstance,
  detectJavaInstallations,
  downloadAppUpdate,
  duplicateInstance,
  getAppUpdateState,
  getBuildDiagnostics,
  getInstancePlatform,
  getLastPlayedFolder,
  getLogsFolder,
  getPlayerHead,
  getProject,
  getSettings,
  getStartupProgress,
  installAppUpdate,
  installInstanceContent,
  installModpackFiles,
  installRecommendedJava,
  installVersion,
  instanceSettingsWindowReady,
  isStartupPreviewOpen,
  isVersionReady,
  javaInstallationStatus,
  launchVersion,
  listContentTargets,
  listContentUpdates,
  listDownloadJobs,
  listInstanceContent,
  listInstanceEntries,
  listInstanceScreenshots,
  listInstances,
  listLoaderBuilds,
  listMicrosoftAccounts,
  listModpackSources,
  listModpackVersions,
  listRunningGames,
  listVersions,
  logFrontendError,
  logoutMicrosoftAccount,
  openExternalUrl,
  openFeedback,
  openInstanceFolder,
  openInstanceSettingsWindow,
  openLogsFolder,
  openRepository,
  openStartupPreview,
  pauseDownloadJob,
  prepareInstanceDownload,
  quitApp,
  refreshLinkedModpackVersion,
  reinstallInstanceModpack,
  renameInstance,
  repairInstance,
  requestUpdateRestart,
  resetInstanceIcon,
  restartApp,
  restartStartupPreview,
  resumeDownloadJob,
  runtimeJava,
  saveInstance,
  saveSettings,
  searchProjects,
  setActiveMicrosoftAccount,
  setInstanceIcon,
  setLastPlayedFolder,
  settingsWindowReady,
  stopGame,
  touchLastOpened,
  unlinkInstanceModpack,
} from "@/api/commands";
import { buildDiagnostics } from "@/features/settings/fixtures/build-diagnostics";
import { appUpdateState } from "@/features/updater/fixtures/state";
import type { DownloadJobSnapshot } from "@/lib/generated/DownloadJobSnapshot";
import type { InstanceContentEntry } from "@/lib/generated/InstanceContentEntry";
import type { InstanceContentUpdate } from "@/lib/generated/InstanceContentUpdate";
import type { ProjectSearchFilters } from "@/lib/generated/ProjectSearchFilters";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

const { contentListeners, unsubscribe } = vi.hoisted(() => ({
  contentListeners: new Set<
    (event: { payload: InstanceContentUpdate }) => void
  >(),
  unsubscribe: vi.fn(),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    async (
      _name: string,
      handler: (event: { payload: InstanceContentUpdate }) => void,
    ) => {
      contentListeners.add(handler);
      return () => {
        unsubscribe();
        contentListeners.delete(handler);
      };
    },
  ),
}));

describe("launcher commands", () => {
  it("loads and validates native build diagnostics", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(buildDiagnostics);
    await expect(getBuildDiagnostics()).resolves.toEqual(buildDiagnostics);
    expect(invoke).toHaveBeenCalledWith("get_build_diagnostics");
    vi.mocked(invoke).mockResolvedValueOnce({ debug: "false" });
    await expect(getBuildDiagnostics()).rejects.toThrow(
      "Invalid build diagnostics",
    );
  });
  it("routes signed application-update operations to the native coordinator", async () => {
    const state = appUpdateState({ phase: "ready", version: "0.4.0" });
    vi.mocked(invoke).mockResolvedValueOnce(state);
    expect(await getAppUpdateState()).toEqual(state);
    expect(invoke).toHaveBeenCalledWith("get_app_update_state");
    await checkAppUpdate();
    await downloadAppUpdate();
    await installAppUpdate();
    expect(invoke).toHaveBeenCalledWith("check_app_update");
    expect(invoke).toHaveBeenCalledWith("download_app_update");
    expect(invoke).toHaveBeenCalledWith("install_app_update");
  });
  it("reads and closes the single startup preview through native commands", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(true);
    expect(await isStartupPreviewOpen()).toBe(true);
    expect(invoke).toHaveBeenCalledWith("is_startup_preview_open");
    await closeStartupPreview();
    expect(invoke).toHaveBeenCalledWith("close_startup_preview");
  });

  it("reads the hardware acceleration the launcher started with", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(false);
    expect(await appliedHardwareAcceleration()).toBe(false);
    expect(invoke).toHaveBeenCalledWith("applied_hardware_acceleration");
    vi.mocked(invoke).mockResolvedValueOnce("off");
    await expect(appliedHardwareAcceleration()).rejects.toThrow(
      "Invalid hardware acceleration state",
    );
  });

  it("reads the section requested while the settings window was loading", async () => {
    vi.mocked(invoke).mockResolvedValueOnce("updater");
    expect(await settingsWindowReady()).toBe("updater");
    expect(invoke).toHaveBeenCalledWith("settings_window_ready");
    vi.mocked(invoke).mockResolvedValueOnce(null);
    expect(await settingsWindowReady()).toBeNull();
    vi.mocked(invoke).mockResolvedValueOnce(7);
    await expect(settingsWindowReady()).rejects.toThrow(
      "Invalid settings section",
    );
  });

  it("opens the settings window of an instance", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(undefined);
    await openInstanceSettingsWindow("survival");
    expect(invoke).toHaveBeenCalledWith("open_instance_settings_window", {
      folder: "survival",
    });
  });

  it("reads the instance an instance settings window was opened for", async () => {
    vi.mocked(invoke).mockResolvedValueOnce("survival");
    expect(await instanceSettingsWindowReady()).toBe("survival");
    expect(invoke).toHaveBeenCalledWith("instance_settings_window_ready");
    vi.mocked(invoke).mockResolvedValueOnce("");
    await expect(instanceSettingsWindowReady()).rejects.toThrow(
      "Invalid instance folder",
    );
  });

  it("rejects an invalid native preview state", async () => {
    vi.mocked(invoke).mockResolvedValueOnce("yes");
    await expect(isStartupPreviewOpen()).rejects.toThrow(
      "Invalid startup preview window state",
    );
  });
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockResolvedValue(undefined);
    contentListeners.clear();
    unsubscribe.mockClear();
    vi.mocked(listen).mockClear();
  });

  it("lists instances without arguments", async () => {
    await listInstances();
    expect(invoke).toHaveBeenCalledWith("list_instances");
  });

  it("routes startup status, isolated previews and update restart to the native coordinator", async () => {
    await getStartupProgress();
    expect(invoke).toHaveBeenCalledWith("get_startup_progress");
    await openStartupPreview("migration");
    expect(invoke).toHaveBeenCalledWith("open_startup_preview", {
      scenario: "migration",
    });
    await restartStartupPreview("migrationAndUpdate");
    expect(invoke).toHaveBeenCalledWith("restart_startup_preview", {
      scenario: "migrationAndUpdate",
    });
    await requestUpdateRestart();
    expect(invoke).toHaveBeenCalledWith("request_update_restart");
  });

  it("returns persisted download snapshots without requesting a new transfer", async () => {
    const jobs: DownloadJobSnapshot[] = [
      {
        id: "17",
        instanceFolder: "Survival",
        versionId: "1.21.1",
        operation: "install",
        status: "interrupted",
        component: "java",
        phase: "downloading",
        progress: {
          finished: 0,
          failed: 0,
          total: 1,
          bytesDone: 5,
          bytesTotal: 11,
        },
        createdAt: 1_700_000_000_000,
        updatedAt: 1_700_000_001_000,
      },
    ];
    vi.mocked(invoke).mockResolvedValueOnce(jobs);

    await expect(listDownloadJobs()).resolves.toEqual(jobs);
    expect(invoke).toHaveBeenCalledExactlyOnceWith("list_download_jobs");
  });

  it("propagates download job listing failures", async () => {
    vi.mocked(invoke).mockRejectedValueOnce(
      new Error("database operation failed"),
    );

    await expect(listDownloadJobs()).rejects.toThrow(
      "database operation failed",
    );
  });

  it("routes preparation and per-job controls through the managed download commands", async () => {
    await prepareInstanceDownload("Survival", "repair");
    expect(invoke).toHaveBeenCalledWith("prepare_instance_download", {
      folder: "Survival",
      operation: "repair",
    });
    await pauseDownloadJob("17");
    expect(invoke).toHaveBeenCalledWith("pause_download_job", { jobId: "17" });
    await resumeDownloadJob("17");
    expect(invoke).toHaveBeenCalledWith("resume_download_job", { jobId: "17" });
    await cancelDownloadJob("17");
    expect(invoke).toHaveBeenCalledWith("cancel_download_job", { jobId: "17" });
  });

  it("creates, renames, duplicates, and deletes an instance", async () => {
    await createInstanceWithPlatform({
      name: "Fabric",
      platform: "fabric",
      gameVersion: "1.20.1",
      loaderChannel: "stable",
      loaderVersion: null,
    });
    expect(invoke).toHaveBeenCalledWith("create_instance_with_platform", {
      name: "Fabric",
      platform: "fabric",
      gameVersion: "1.20.1",
      loaderChannel: "stable",
      loaderVersion: null,
    });
    await listLoaderBuilds("fabric", "1.20.1");
    expect(invoke).toHaveBeenCalledWith("list_loader_builds", {
      platform: "fabric",
      gameVersion: "1.20.1",
    });
    vi.mocked(open).mockResolvedValueOnce("C:\\packs\\cobble.mrpack");
    await expect(browseModpackFile()).resolves.toBe("C:\\packs\\cobble.mrpack");
    expect(open).toHaveBeenCalledWith({
      multiple: false,
      directory: false,
      filters: [{ name: "Modpack", extensions: ["mrpack", "zip"] }],
    });
    vi.mocked(open).mockResolvedValueOnce(null);
    await expect(browseModpackFile()).resolves.toBeNull();
    await createInstanceFromModpackFile({
      name: "Cobblemon",
      path: "C:\\packs\\cobble.mrpack",
    });
    expect(invoke).toHaveBeenCalledWith("create_instance_from_modpack_file", {
      name: "Cobblemon",
      path: "C:\\packs\\cobble.mrpack",
    });
    const filters: ProjectSearchFilters = {
      kind: "modpack",
      gameVersion: "1.20.1",
      loaders: ["fabric"],
      categories: ["magic"],
      source: null,
      sort: "updated",
    };
    await searchProjects("cobble", 2, filters);
    expect(invoke).toHaveBeenCalledWith("search_projects", {
      query: "cobble",
      page: 2,
      filters,
    });
    vi.mocked(invoke).mockResolvedValueOnce(["modrinth"]);
    await expect(listModpackSources()).resolves.toEqual(["modrinth"]);
    expect(invoke).toHaveBeenCalledWith("modpack_sources");
    await getProject("curseforge", "modpack", "381671");
    expect(invoke).toHaveBeenCalledWith("get_project", {
      source: "curseforge",
      kind: "modpack",
      projectId: "381671",
    });
    await installInstanceContent({
      folder: "Survival",
      source: "curseforge",
      kind: "mod",
      projectId: "238222",
      versionId: "5101366",
    });
    expect(invoke).toHaveBeenCalledWith("install_instance_content", {
      folder: "Survival",
      source: "curseforge",
      kind: "mod",
      projectId: "238222",
      versionId: "5101366",
    });
    const version = {
      id: "v1",
      name: "1.0.0",
      gameVersions: ["1.20.1"],
      loaders: ["fabric" as const],
      versionType: "release" as const,
      publishedAt: null,
      downloads: 0,
    };
    await listContentTargets({
      source: "modrinth",
      kind: "mod",
      projectId: "AANobbMI",
      versions: [version],
    });
    expect(invoke).toHaveBeenCalledWith("list_content_targets", {
      source: "modrinth",
      kind: "mod",
      projectId: "AANobbMI",
      versions: [version],
    });
    await listContentUpdates("Survival");
    expect(invoke).toHaveBeenCalledWith("list_content_updates", {
      folder: "Survival",
    });
    await listModpackVersions("modrinth", "datapack", "ABC");
    expect(invoke).toHaveBeenCalledWith("list_modpack_versions", {
      source: "modrinth",
      kind: "datapack",
      projectId: "ABC",
    });
    await createInstanceFromModpack({
      name: "Cobblemon",
      source: "modrinth",
      projectId: "ABC",
      versionId: "v1",
      iconUrl: null,
    });
    expect(invoke).toHaveBeenCalledWith("create_instance_from_modpack", {
      name: "Cobblemon",
      source: "modrinth",
      projectId: "ABC",
      versionId: "v1",
      iconUrl: null,
    });
    await renameInstance("Survival", "Classic");
    expect(invoke).toHaveBeenCalledWith("rename_instance", {
      folder: "Survival",
      name: "Classic",
    });
    vi.mocked(open).mockResolvedValueOnce("C:\\pictures\\creeper.png");
    await expect(browseInstanceIcon()).resolves.toBe(
      "C:\\pictures\\creeper.png",
    );
    expect(open).toHaveBeenCalledWith({
      multiple: false,
      directory: false,
      filters: [
        { name: "Image", extensions: ["png", "jpg", "jpeg", "webp", "gif"] },
      ],
    });
    await setInstanceIcon("Survival", "C:\\pictures\\creeper.png");
    expect(invoke).toHaveBeenCalledWith("set_instance_icon", {
      folder: "Survival",
      path: "C:\\pictures\\creeper.png",
    });
    await resetInstanceIcon("Survival");
    expect(invoke).toHaveBeenCalledWith("reset_instance_icon", {
      folder: "Survival",
    });
    await duplicateInstance("Survival", "Survival copy");
    expect(invoke).toHaveBeenCalledWith("duplicate_instance", {
      folder: "Survival",
      name: "Survival copy",
    });
    await deleteInstance("Survival");
    expect(invoke).toHaveBeenCalledWith("delete_instance", {
      folder: "Survival",
    });
    const settings = {
      overrideWindow: true,
      overrideMemory: false,
      overrideJava: false,
      overrideJvmArguments: false,
      javaPath: null,
      maxMemoryMb: 4096,
      jvmArguments: [],
      fullscreen: true,
      width: 1280,
      height: 720,
    };
    await saveInstance("Survival", settings);
    expect(invoke).toHaveBeenCalledWith("save_instance", {
      folder: "Survival",
      settings,
    });
    await changeInstanceBase("Survival", {
      platform: "fabric",
      gameVersion: "1.21.4",
      loaderChannel: "manual",
      loaderVersion: "0.16.10",
    });
    expect(invoke).toHaveBeenCalledWith("change_instance_base", {
      folder: "Survival",
      platform: "fabric",
      gameVersion: "1.21.4",
      loaderChannel: "manual",
      loaderVersion: "0.16.10",
    });
  });

  it("opens one instance folder by its id", async () => {
    await openInstanceFolder("Survival");
    expect(invoke).toHaveBeenCalledWith("open_instance_folder", {
      folder: "Survival",
    });
  });

  it("lists instance folder entries for a relative path", async () => {
    await listInstanceEntries("Survival", "saves");
    expect(invoke).toHaveBeenCalledWith("list_instance_entries", {
      folder: "Survival",
      relativePath: "saves",
    });
  });

  it("lists the screenshots of an instance folder", async () => {
    await listInstanceScreenshots("Survival");
    expect(invoke).toHaveBeenCalledWith("list_instance_screenshots", {
      folder: "Survival",
    });
  });

  it("subscribes before loading content and routes only matching request events", async () => {
    const updates = vi.fn();
    const entries: InstanceContentEntry[] = [
      {
        name: "one.jar",
        kind: "mods",
        enabled: true,
        size: 3,
        title: "One",
        version: null,
        iconUrl: null,
        fromModpack: false,
      },
    ];
    vi.mocked(invoke).mockImplementationOnce(async (_command, args) => {
      expect(contentListeners.size).toBe(1);
      const request = args as { requestId: string };
      for (const handler of contentListeners) {
        handler({
          payload: {
            requestId: "older-request",
            instanceFolder: "classic",
            entries,
          },
        });
        handler({
          payload: {
            requestId: request.requestId,
            instanceFolder: "other",
            entries,
          },
        });
        handler({
          payload: {
            requestId: request.requestId,
            instanceFolder: "classic",
            entries,
          },
        });
        handler({
          payload: {
            requestId: request.requestId,
            instanceFolder: "classic",
            entries: [{ ...entries[0], version: "1.0" }],
          },
        });
      }
      return entries;
    });
    await expect(
      listInstanceContent("classic", false, updates),
    ).resolves.toEqual(entries);
    expect(updates.mock.calls).toEqual([
      [entries, true],
      [[{ ...entries[0], version: "1.0" }], false],
    ]);
    expect(invoke).toHaveBeenCalledWith("list_instance_content", {
      folder: "classic",
      refresh: false,
      requestId: expect.any(String),
    });
    expect(unsubscribe).toHaveBeenCalledTimes(1);
    expect(contentListeners.size).toBe(0);
  });

  it("cleans up the content subscription and preserves command failures", async () => {
    vi.mocked(invoke).mockRejectedValueOnce(new Error("metadata failed"));
    await expect(
      listInstanceContent("classic", false, vi.fn()),
    ).rejects.toThrow("metadata failed");
    expect(contentListeners.size).toBe(0);
    expect(unsubscribe).toHaveBeenCalledTimes(1);
  });

  it("stops content updates on abort, including events already queued by the bridge", async () => {
    const updates = vi.fn();
    const controller = new AbortController();
    vi.mocked(invoke).mockImplementationOnce(async (_command, args) => {
      const handler = [...contentListeners][0];
      const request = args as { requestId: string };
      controller.abort();
      handler({
        payload: {
          requestId: request.requestId,
          instanceFolder: "classic",
          entries: [],
        },
      });
      return [];
    });
    await listInstanceContent("classic", true, updates, controller.signal);
    expect(updates).not.toHaveBeenCalled();
    expect(unsubscribe).toHaveBeenCalledTimes(1);
    expect(contentListeners.size).toBe(0);
  });

  it("does not start an already aborted content request", async () => {
    const controller = new AbortController();
    controller.abort();
    await expect(
      listInstanceContent("classic", false, vi.fn(), controller.signal),
    ).rejects.toThrow("Content request aborted");
    expect(invoke).not.toHaveBeenCalled();
    expect(contentListeners.size).toBe(0);
  });

  it("reports content event subscription failures before invoking the command", async () => {
    vi.mocked(listen).mockRejectedValueOnce(
      new Error("event bridge unavailable"),
    );
    await expect(
      listInstanceContent("classic", false, vi.fn()),
    ).rejects.toThrow("event bridge unavailable");
    expect(invoke).not.toHaveBeenCalled();
  });

  it("opens the repository", async () => {
    await openRepository();
    expect(invoke).toHaveBeenCalledWith("open_repository");
  });

  it("opens the feedback form through the native command", async () => {
    await openFeedback();
    expect(invoke).toHaveBeenCalledWith("open_feedback");
  });

  it("writes an interface error to the launcher log", async () => {
    await logFrontendError("render", "TypeError: x is undefined");
    expect(invoke).toHaveBeenCalledWith("log_frontend_error", {
      source: "render",
      message: "TypeError: x is undefined",
    });
  });

  it("opens an external link through the native command", async () => {
    await openExternalUrl("https://modrinth.com/modpack/fo");
    expect(invoke).toHaveBeenCalledWith("open_external_url", {
      url: "https://modrinth.com/modpack/fo",
    });
  });

  it("reads the launcher log folder from the native command", async () => {
    vi.mocked(invoke).mockResolvedValueOnce("/data/Licht Launcher/logs");
    await expect(getLogsFolder()).resolves.toBe("/data/Licht Launcher/logs");
    expect(invoke).toHaveBeenCalledWith("get_logs_folder");
  });

  it("opens the launcher log folder through the native command", async () => {
    await openLogsFolder();
    expect(invoke).toHaveBeenCalledWith("open_logs_folder");
  });

  it("reads the cached player head through the native command", async () => {
    const path = "C:\\Licht\\cache\\player-heads\\default.png";
    vi.mocked(invoke).mockResolvedValueOnce(path);
    await expect(getPlayerHead(null)).resolves.toBe(path);
    expect(invoke).toHaveBeenCalledWith("get_player_head", { skinUrl: null });
  });

  it("selects offline mode through the native command without logging out saved accounts", async () => {
    await activateOfflineAccount();
    expect(invoke).toHaveBeenCalledWith("use_offline_account");
    expect(invoke).not.toHaveBeenCalledWith(
      "logout_microsoft_account",
      expect.anything(),
    );
  });

  it("reads and writes the last played folder", async () => {
    await getLastPlayedFolder();
    expect(invoke).toHaveBeenCalledWith("get_last_played_folder");
    await setLastPlayedFolder("classic");
    expect(invoke).toHaveBeenCalledWith("set_last_played_folder", {
      folder: "classic",
    });
    await touchLastOpened("classic");
    expect(invoke).toHaveBeenCalledWith("touch_last_opened", {
      folder: "classic",
    });
    await clearLastPlayedFolder();
    expect(invoke).toHaveBeenCalledWith("clear_last_played_folder");
  });

  it("lists and signs in Microsoft accounts", async () => {
    await listMicrosoftAccounts();
    expect(invoke).toHaveBeenCalledWith("list_microsoft_accounts");
    await activeMicrosoftAccount();
    expect(invoke).toHaveBeenCalledWith("active_microsoft_account");
    await beginMicrosoftLogin();
    expect(invoke).toHaveBeenCalledWith("begin_microsoft_login");
    await setActiveMicrosoftAccount("abc");
    expect(invoke).toHaveBeenCalledWith("set_active_microsoft_account", {
      uuid: "abc",
    });
    await logoutMicrosoftAccount("abc");
    expect(invoke).toHaveBeenCalledWith("logout_microsoft_account", {
      uuid: "abc",
    });
  });

  it("reads settings without arguments", async () => {
    await getSettings();
    expect(invoke).toHaveBeenCalledWith("get_settings");
  });

  it("can request a restart", async () => {
    await restartApp();
    expect(invoke).toHaveBeenCalledWith("restart_app");
  });

  it("requests application exit independently of window-close behavior", async () => {
    await quitApp();
    expect(invoke).toHaveBeenCalledWith("quit_app");
  });

  it("saves settings and asks for Java and folders", async () => {
    const settings = {
      schema: 1,
      theme: "dark" as const,
      username: "Steve",
      fullscreen: false,
      width: null,
      height: null,
      maxMemoryMb: 2048,
      jvmArguments: [],
      java25: null,
      java21: null,
      java17: null,
      java8: null,
      downloadConcurrency: 4,
      writeConcurrency: 8,
      downloadSpeedLimitBytesPerSecond: null,
      dataDirectory: null,
      automaticUpdates: true,
      language: "en" as const,
      hardwareAcceleration: true,
      minimizeOnGameStart: false,
      restoreOnGameExit: false,
    };
    await saveSettings(settings);
    expect(invoke).toHaveBeenCalledWith("save_settings", { settings });
    await detectJavaInstallations();
    expect(invoke).toHaveBeenCalledWith("detect_java_installations");
    await runtimeJava();
    expect(invoke).toHaveBeenCalledWith("runtime_java");
    const paths = {
      java25: null,
      java21: "C:\\runtime\\java.exe",
      java17: null,
      java8: null,
    };
    await javaInstallationStatus(paths);
    expect(invoke).toHaveBeenCalledWith("java_installation_status", { paths });
    await installRecommendedJava(21);
    expect(invoke).toHaveBeenCalledWith("install_recommended_java", {
      major: 21,
    });
    await browseJava("C:\\runtime\\java.exe");
    expect(invoke).toHaveBeenCalledWith("browse_java", {
      path: "C:\\runtime\\java.exe",
    });
    await browseApplicationDirectory("D:\\Games");
    expect(invoke).toHaveBeenCalledWith("browse_application_directory", {
      path: "D:\\Games",
    });
  });

  it("lists versions without arguments", async () => {
    await listVersions();
    expect(invoke).toHaveBeenCalledWith("list_versions");
  });

  it("checks whether a version is ready to launch", async () => {
    await isVersionReady("1.20.1");
    expect(invoke).toHaveBeenCalledWith("is_version_ready_cmd", {
      versionId: "1.20.1",
    });
  });

  it("installs one version by id", async () => {
    await installVersion("1.20.1");
    expect(invoke).toHaveBeenCalledWith("install_version", {
      versionId: "1.20.1",
    });
  });

  it("reads the platform behind a launch version", async () => {
    await getInstancePlatform("fabric-loader-0.19.5-26.3");
    expect(invoke).toHaveBeenCalledWith("get_instance_platform", {
      versionId: "fabric-loader-0.19.5-26.3",
    });
  });

  it("installs another version of an instance's modpack", async () => {
    await changeInstanceModpackVersion("classic", "v16");
    expect(invoke).toHaveBeenCalledWith("change_instance_modpack_version", {
      folder: "classic",
      versionId: "v16",
    });
  });

  it("reinstalls an instance's modpack", async () => {
    await reinstallInstanceModpack("classic");
    expect(invoke).toHaveBeenCalledWith("reinstall_instance_modpack", {
      folder: "classic",
    });
  });

  it("refreshes the saved name of an instance's modpack version", async () => {
    await refreshLinkedModpackVersion("classic");
    expect(invoke).toHaveBeenCalledWith("refresh_linked_modpack_version", {
      folder: "classic",
    });
  });

  it("unlinks an instance from its modpack", async () => {
    await unlinkInstanceModpack("classic");
    expect(invoke).toHaveBeenCalledWith("unlink_instance_modpack", {
      folder: "classic",
    });
  });

  it("repairs an instance folder", async () => {
    await repairInstance("classic");
    expect(invoke).toHaveBeenCalledWith("repair_instance", {
      folder: "classic",
    });
  });

  it("installs modpack files for an instance folder", async () => {
    await installModpackFiles("Cobblemon");
    expect(invoke).toHaveBeenCalledWith("install_modpack_files", {
      folder: "Cobblemon",
    });
  });

  it("launches with the offline username", async () => {
    await launchVersion("classic", "Mateus");
    expect(invoke).toHaveBeenCalledWith("launch", {
      folder: "classic",
      username: "Mateus",
    });
  });

  it("lists running games", async () => {
    vi.mocked(invoke).mockResolvedValue(["classic"]);
    await expect(listRunningGames()).resolves.toEqual(["classic"]);
    expect(invoke).toHaveBeenCalledWith("list_running_games");
  });

  it("stops a running game by folder", async () => {
    await stopGame("classic");
    expect(invoke).toHaveBeenCalledWith("stop_game", { folder: "classic" });
  });
});
