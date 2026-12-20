use std::path::Path;

use licht_core::{
    ContentTarget, ContentUpdate, ContentVersion, DatabaseClient, InstanceContentEntry,
    InstanceContentKind, InstanceEntry, InstanceFsEntry, InstanceScreenshot, InstanceSettings,
    LoaderChannel, LoaderPlatform, ModpackSource, ProjectKind, ProjectVersionItem,
    remove_instance_content as remove_content, set_instance_content_enabled as set_content_enabled,
    touch_last_opened as touch_instance_opened, update_instance,
};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use super::{LauncherPaths, failure, http_client, instances_root};

#[tauri::command]
pub async fn list_instances(
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
) -> Result<Vec<InstanceEntry>, String> {
    let root = instances_root(&paths).map_err(failure)?;
    licht_core::list_instances(&database, &root)
        .await
        .map_err(failure)
}

#[tauri::command]
pub async fn create_instance(
    downloads: State<'_, std::sync::Arc<licht_core::DownloadManager>>,
    name: String,
    version_id: String,
) -> Result<InstanceEntry, String> {
    downloads
        .inner()
        .create(
            &name,
            licht_core::InstanceSource::Vanilla {
                game_version: version_id,
            },
        )
        .await
        .map_err(failure)
}

#[tauri::command]
pub async fn list_loader_builds(
    platform: String,
    game_version: String,
) -> Result<Vec<licht_core::LoaderBuild>, String> {
    let platform =
        LoaderPlatform::parse(&platform).ok_or_else(|| "unknown platform".to_string())?;
    let client = http_client().map_err(failure)?;
    licht_core::list_loader_builds(&client, platform, &game_version)
        .await
        .map_err(failure)
}

#[tauri::command]
pub async fn create_instance_with_platform(
    downloads: State<'_, std::sync::Arc<licht_core::DownloadManager>>,
    name: String,
    platform: String,
    game_version: String,
    loader_channel: String,
    loader_version: Option<String>,
) -> Result<InstanceEntry, String> {
    let source = platform_source(&platform, game_version, &loader_channel, loader_version)?;
    downloads
        .inner()
        .create(&name, source)
        .await
        .map_err(failure)
}

/// The instance source a platform form describes.
fn platform_source(
    platform: &str,
    game_version: String,
    loader_channel: &str,
    loader_version: Option<String>,
) -> Result<licht_core::InstanceSource, String> {
    let platform = LoaderPlatform::parse(platform).ok_or_else(|| "unknown platform".to_string())?;
    let channel =
        LoaderChannel::parse(loader_channel).ok_or_else(|| "unknown channel".to_string())?;
    Ok(if platform == LoaderPlatform::Vanilla {
        licht_core::InstanceSource::Vanilla { game_version }
    } else {
        licht_core::InstanceSource::Loader {
            platform,
            game_version,
            channel,
            loader_version,
        }
    })
}

/// Moves a ready, unlinked instance to another platform or game version and waits
/// for the change job.
#[tauri::command]
pub async fn change_instance_base(
    app: AppHandle,
    downloads: State<'_, std::sync::Arc<licht_core::DownloadManager>>,
    folder: String,
    platform: String,
    game_version: String,
    loader_channel: String,
    loader_version: Option<String>,
) -> Result<licht_core::DownloadJobSnapshot, String> {
    let source = platform_source(&platform, game_version, &loader_channel, loader_version)?;
    let changed = downloads.inner().change_base(&folder, source).await;
    // Also after a failure: the instance waits to retry, or a cancel put the old base back.
    super::notify_windows(&app, super::INSTANCES_CHANGED_EVENT);
    changed.map_err(failure)
}

#[tauri::command]
pub async fn rename_instance(
    app: AppHandle,
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    folder: String,
    name: String,
) -> Result<InstanceEntry, String> {
    let root = instances_root(&paths).map_err(failure)?;
    let entry = licht_core::rename_instance(&database, &root, &folder, &name)
        .await
        .map_err(failure)?;
    super::notify_windows(&app, super::INSTANCES_CHANGED_EVENT);
    Ok(entry)
}

#[tauri::command]
pub async fn set_instance_icon(
    app: AppHandle,
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    folder: String,
    path: String,
) -> Result<InstanceEntry, String> {
    let root = instances_root(&paths).map_err(failure)?;
    let entry = licht_core::set_instance_icon(&database, &root, &folder, Path::new(&path))
        .await
        .map_err(failure)?;
    super::notify_windows(&app, super::INSTANCES_CHANGED_EVENT);
    Ok(entry)
}

#[tauri::command]
pub async fn reset_instance_icon(
    app: AppHandle,
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    folder: String,
) -> Result<InstanceEntry, String> {
    let root = instances_root(&paths).map_err(failure)?;
    let entry = licht_core::reset_instance_icon(&database, &root, &folder)
        .await
        .map_err(failure)?;
    super::notify_windows(&app, super::INSTANCES_CHANGED_EVENT);
    Ok(entry)
}

#[tauri::command]
pub async fn unlink_instance_modpack(
    app: AppHandle,
    downloads: State<'_, std::sync::Arc<licht_core::DownloadManager>>,
    folder: String,
) -> Result<InstanceEntry, String> {
    let entry = downloads.inner().unlink(&folder).await.map_err(failure)?;
    super::notify_windows(&app, super::INSTANCES_CHANGED_EVENT);
    Ok(entry)
}

#[tauri::command]
pub async fn duplicate_instance(
    app: AppHandle,
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    folder: String,
    name: String,
) -> Result<InstanceEntry, String> {
    let root = instances_root(&paths).map_err(failure)?;
    let entry = licht_core::duplicate_instance(&database, &root, &folder, &name)
        .await
        .map_err(failure)?;
    super::notify_windows(&app, super::INSTANCES_CHANGED_EVENT);
    Ok(entry)
}

#[tauri::command]
pub async fn delete_instance(
    app: AppHandle,
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    downloads: State<'_, std::sync::Arc<licht_core::DownloadManager>>,
    folder: String,
) -> Result<(), String> {
    downloads.cancel_instance(&folder).await.map_err(failure)?;
    let root = instances_root(&paths).map_err(failure)?;
    licht_core::delete_instance(&database, &root, &folder)
        .await
        .map_err(failure)?;
    crate::instance_settings_window::close_for(&app, &folder);
    super::notify_windows(&app, super::INSTANCES_CHANGED_EVENT);
    Ok(())
}

#[tauri::command]
pub async fn save_instance(
    app: AppHandle,
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    folder: String,
    settings: InstanceSettings,
) -> Result<InstanceEntry, String> {
    let root = instances_root(&paths).map_err(failure)?;
    let entry = update_instance(&database, &root, &folder, &settings)
        .await
        .map_err(failure)?;
    super::notify_windows(&app, super::INSTANCES_CHANGED_EVENT);
    Ok(entry)
}

#[tauri::command]
pub fn open_instance_folder(
    app: AppHandle,
    paths: State<'_, LauncherPaths>,
    folder: String,
) -> Result<(), String> {
    let path = paths.game.instance_dir(&folder).map_err(failure)?;
    if !path.is_dir() {
        return Err("instance directory is missing".to_string());
    }
    app.opener()
        .open_path(path.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|error| super::command_error(&error))
}

#[tauri::command]
pub async fn get_instance_platform(
    paths: State<'_, LauncherPaths>,
    version_id: String,
) -> Result<Option<licht_core::InstancePlatform>, String> {
    let game = paths.game.clone();
    tauri::async_runtime::spawn_blocking(move || {
        licht_core::instance_platform(&game, &version_id).map_err(failure)
    })
    .await
    .map_err(|error| super::command_failure("Platform check failed", &error))?
}

#[tauri::command]
pub fn list_instance_entries(
    paths: State<'_, LauncherPaths>,
    folder: String,
    relative_path: String,
) -> Result<Vec<InstanceFsEntry>, String> {
    licht_core::list_instance_entries(&paths.game, &folder, &relative_path).map_err(failure)
}

#[tauri::command]
pub fn list_instance_screenshots(
    paths: State<'_, LauncherPaths>,
    folder: String,
) -> Result<Vec<InstanceScreenshot>, String> {
    licht_core::list_instance_screenshots(&paths.game, &folder).map_err(failure)
}

#[tauri::command]
pub async fn list_instance_content(
    app: AppHandle,
    paths: State<'_, LauncherPaths>,
    database: State<'_, DatabaseClient>,
    folder: String,
    refresh: bool,
    request_id: String,
) -> Result<Vec<InstanceContentEntry>, String> {
    if request_id.is_empty() || request_id.len() > 128 {
        return Err("invalid content request identifier".to_string());
    }
    let client = http_client().map_err(failure)?;
    licht_core::list_instance_content_progressively(
        &paths.game,
        &database,
        &client,
        &folder,
        refresh,
        |entries| {
            app.emit(
                "instance-content-updated",
                licht_core::InstanceContentUpdate {
                    request_id: request_id.clone(),
                    instance_folder: folder.clone(),
                    entries: entries.to_vec(),
                },
            )
            .map_err(std::io::Error::other)?;
            Ok(())
        },
    )
    .await
    .map_err(failure)
}

#[tauri::command]
pub fn set_instance_content_enabled(
    paths: State<'_, LauncherPaths>,
    folder: String,
    kind: InstanceContentKind,
    name: String,
    enabled: bool,
) -> Result<(), String> {
    set_content_enabled(&paths.game, &folder, kind, &name, enabled).map_err(failure)
}

#[tauri::command]
pub fn remove_instance_content(
    paths: State<'_, LauncherPaths>,
    folder: String,
    kind: InstanceContentKind,
    name: String,
    enabled: bool,
) -> Result<(), String> {
    remove_content(&paths.game, &folder, kind, &name, enabled).map_err(failure)
}

/// Installs the file of a store version, and the mods it requires, into the
/// instance and records their origins. Returns the dependencies' file names.
#[tauri::command]
pub async fn install_instance_content(
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    folder: String,
    source: String,
    kind: ProjectKind,
    project_id: String,
    version_id: String,
) -> Result<Vec<String>, String> {
    let source =
        ModpackSource::parse(&source).ok_or_else(|| "unknown modpack source".to_string())?;
    let client = http_client().map_err(failure)?;
    let version = ContentVersion {
        source,
        kind,
        project_id,
        version_id,
    };
    licht_core::install_content_version(&database, &client, &paths.game, &folder, &version)
        .await
        .map_err(failure)
}

/// Every instance with the newest of `versions` that runs on it, and whether the
/// project is already installed there.
#[tauri::command]
pub async fn list_content_targets(
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    source: String,
    kind: ProjectKind,
    project_id: String,
    versions: Vec<ProjectVersionItem>,
) -> Result<Vec<ContentTarget>, String> {
    let source =
        ModpackSource::parse(&source).ok_or_else(|| "unknown modpack source".to_string())?;
    licht_core::list_content_targets(&database, &paths.game, source, kind, &project_id, &versions)
        .await
        .map_err(failure)
}

/// Newer store versions of the files installed into the instance from Discover.
#[tauri::command]
pub async fn list_content_updates(
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    folder: String,
) -> Result<Vec<ContentUpdate>, String> {
    let client = http_client().map_err(failure)?;
    licht_core::list_content_updates(&database, &client, &paths.game, &folder)
        .await
        .map_err(failure)
}

#[tauri::command]
pub async fn get_last_played_folder(
    database: State<'_, DatabaseClient>,
) -> Result<Option<String>, String> {
    database.last_played_folder().await.map_err(failure)
}

#[tauri::command]
pub async fn set_last_played_folder(
    database: State<'_, DatabaseClient>,
    folder: String,
) -> Result<(), String> {
    database
        .set_last_played_folder(&folder)
        .await
        .map_err(failure)
}

/// Marks the instance as opened now and updates the global last-played folder.
#[tauri::command]
pub async fn touch_last_opened(
    paths: State<'_, LauncherPaths>,
    database: State<'_, DatabaseClient>,
    folder: String,
) -> Result<InstanceEntry, String> {
    let root = instances_root(&paths).map_err(failure)?;
    let entry = touch_instance_opened(&database, &root, &folder)
        .await
        .map_err(failure)?;
    database
        .set_last_played_folder(&folder)
        .await
        .map_err(failure)?;
    Ok(entry)
}

#[tauri::command]
pub async fn clear_last_played_folder(database: State<'_, DatabaseClient>) -> Result<(), String> {
    database.clear_last_played_folder().await.map_err(failure)
}
