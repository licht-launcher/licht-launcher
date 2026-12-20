use licht_core::{
    DatabaseClient, DownloadProgress, InstanceEntry, ModpackSource, ProjectDetails, ProjectKind,
    ProjectSearchFilters, ProjectSearchPage, ProjectVersionItem, install_curseforge_files,
    install_mrpack_files, load_instance,
};
use tauri::{AppHandle, State};
use tokio::sync::mpsc;

use crate::progress::ProgressThrottle;

use super::install_progress::emit_install_progress;
use super::{LauncherPaths, failure, http_client};

#[tauri::command]
pub async fn search_projects(
    query: String,
    page: u32,
    filters: ProjectSearchFilters,
) -> Result<ProjectSearchPage, String> {
    let client = http_client().map_err(failure)?;
    licht_core::search_projects(&client, &query, page, &filters)
        .await
        .map_err(failure)
}

/// Modpack sources this build can search; the UI only offers these.
#[tauri::command]
pub fn modpack_sources() -> Vec<ModpackSource> {
    licht_core::available_modpack_sources()
}

#[tauri::command]
pub async fn get_project(
    source: String,
    kind: ProjectKind,
    project_id: String,
) -> Result<ProjectDetails, String> {
    let source =
        ModpackSource::parse(&source).ok_or_else(|| "unknown modpack source".to_string())?;
    let client = http_client().map_err(failure)?;
    licht_core::get_project(&client, source, kind, &project_id)
        .await
        .map_err(failure)
}

#[tauri::command]
pub async fn list_modpack_versions(
    source: String,
    kind: ProjectKind,
    project_id: String,
    project_title: Option<String>,
) -> Result<Vec<ProjectVersionItem>, String> {
    let source =
        ModpackSource::parse(&source).ok_or_else(|| "unknown modpack source".to_string())?;
    let client = http_client().map_err(failure)?;
    licht_core::list_modpack_versions(&client, source, kind, &project_id, project_title.as_deref())
        .await
        .map_err(failure)
}

/// Re-reads the installed version's name from the store for an instance that
/// saved the long form; `None` when nothing changed.
#[tauri::command]
pub async fn refresh_linked_modpack_version(
    app: AppHandle,
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    folder: String,
) -> Result<Option<InstanceEntry>, String> {
    let root = super::instances_root(&paths).map_err(failure)?;
    let client = http_client().map_err(failure)?;
    let entry = licht_core::refresh_linked_modpack_version(&database, &client, &root, &folder)
        .await
        .map_err(failure)?;
    if entry.is_some() {
        super::notify_windows(&app, super::INSTANCES_CHANGED_EVENT);
    }
    Ok(entry)
}

#[tauri::command]
pub async fn create_instance_from_modpack(
    downloads: State<'_, std::sync::Arc<licht_core::DownloadManager>>,
    name: String,
    source: String,
    project_id: String,
    version_id: String,
    icon_url: Option<String>,
) -> Result<InstanceEntry, String> {
    let source =
        ModpackSource::parse(&source).ok_or_else(|| "unknown modpack source".to_string())?;
    downloads
        .inner()
        .create(
            &name,
            licht_core::InstanceSource::Modpack {
                source,
                project_id,
                version_id,
                icon_url,
            },
        )
        .await
        .map_err(failure)
}

#[tauri::command]
pub async fn create_instance_from_modpack_file(
    downloads: State<'_, std::sync::Arc<licht_core::DownloadManager>>,
    name: String,
    path: String,
) -> Result<InstanceEntry, String> {
    downloads
        .inner()
        .create_from_modpack_file(&name, std::path::Path::new(&path))
        .await
        .map_err(failure)
}

#[tauri::command]
pub async fn install_modpack_files(
    app: AppHandle,
    database: State<'_, DatabaseClient>,
    paths: State<'_, LauncherPaths>,
    folder: String,
) -> Result<(), String> {
    let cache = paths.game.clone();
    let settings = paths.settings.clone();
    let dir = cache.instance_dir(&folder).map_err(failure)?;
    let profile = load_instance(&database, &dir).await.map_err(failure)?;
    let progress_version_id = profile
        .version_id
        .clone()
        .ok_or_else(|| failure(licht_core::CoreError::InstancePreparing))?;
    emit_install_progress(
        &app,
        &progress_version_id,
        DownloadProgress {
            finished: 0,
            failed: 0,
            total: 0,
            bytes_done: 0,
            bytes_total: 0,
        },
    );
    let (progress, mut incoming) = mpsc::channel(4096);
    let database = database.inner().clone();
    let installing = tauri::async_runtime::spawn(async move {
        install_mrpack_files(&database, &cache, &settings, &dir, progress.clone()).await?;
        // CurseForge uses its own allowlisted client (forgecdn hosts).
        install_curseforge_files(&database, &cache, &settings, &dir, progress).await
    });
    let mut throttle = ProgressThrottle::new();
    while let Some(progress) = incoming.recv().await {
        if throttle.should_emit(progress, std::time::Instant::now()) {
            emit_install_progress(&app, &progress_version_id, progress);
        }
    }
    installing
        .await
        .map_err(|error| super::command_failure("install task failed", &error))?
        .map_err(failure)
}
