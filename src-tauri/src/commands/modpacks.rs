use std::sync::Arc;

use licht_core::{
    DatabaseClient, DownloadProgress, InstanceEntry, ModpackSource, ProjectDetails, ProjectKind,
    ProjectSearchFilters, ProjectSearchPage, ProjectVersionItem, install_curseforge_files,
    install_mrpack_files, load_instance,
};
use tauri::{AppHandle, State};
use tokio::sync::{Mutex, mpsc};

use crate::progress::ProgressThrottle;

use super::install_progress::emit_install_progress;
use super::{LauncherPaths, failure, http_client};

/// One connection pool per launcher session, limited to Discover metadata.
#[derive(Default)]
pub(crate) struct DiscoverClient(Mutex<Option<Arc<reqwest::Client>>>);

impl DiscoverClient {
    async fn get(&self) -> Result<Arc<reqwest::Client>, String> {
        self.get_or_build(async { http_client() })
            .await
            .map_err(failure)
    }

    async fn get_or_build(
        &self,
        build: impl Future<Output = Result<reqwest::Client, licht_core::CoreError>>,
    ) -> Result<Arc<reqwest::Client>, licht_core::CoreError> {
        let mut current = self.0.lock().await;
        if let Some(client) = current.as_ref() {
            return Ok(Arc::clone(client));
        }
        let client = Arc::new(build.await?);
        *current = Some(Arc::clone(&client));
        Ok(client)
    }

    async fn run<T>(
        &self,
        request: impl AsyncFnOnce(&Arc<reqwest::Client>) -> licht_core::Result<T>,
    ) -> Result<T, String> {
        let client = self.get().await?;
        let result = request(&client).await;
        if matches!(&result, Err(licht_core::CoreError::Http(error)) if error.is_connect()) {
            self.invalidate(&client).await;
        }
        result.map_err(failure)
    }

    async fn invalidate(&self, failed: &Arc<reqwest::Client>) {
        let mut current = self.0.lock().await;
        // A different request may have replaced the pool while this one was in flight.
        if current
            .as_ref()
            .is_some_and(|client| Arc::ptr_eq(client, failed))
        {
            *current = None;
        }
    }
}

#[tauri::command]
pub async fn search_projects(
    discover: State<'_, DiscoverClient>,
    query: String,
    page: u32,
    filters: ProjectSearchFilters,
) -> Result<ProjectSearchPage, String> {
    discover
        .run(async |client| {
            let results = licht_core::search_projects(client, &query, page, &filters).await?;
            if results.connection_failed {
                discover.invalidate(client).await;
            }
            Ok(results)
        })
        .await
}

/// Modpack sources this build can search; the UI only offers these.
#[tauri::command]
pub fn modpack_sources() -> Vec<ModpackSource> {
    licht_core::available_modpack_sources()
}

#[tauri::command]
pub async fn get_project(
    discover: State<'_, DiscoverClient>,
    source: String,
    kind: ProjectKind,
    project_id: String,
) -> Result<ProjectDetails, String> {
    let source =
        ModpackSource::parse(&source).ok_or_else(|| "unknown modpack source".to_string())?;
    discover
        .run(async |client| licht_core::get_project(client, source, kind, &project_id).await)
        .await
}

#[tauri::command]
pub async fn list_modpack_versions(
    discover: State<'_, DiscoverClient>,
    source: String,
    kind: ProjectKind,
    project_id: String,
    project_title: Option<String>,
) -> Result<Vec<ProjectVersionItem>, String> {
    let source =
        ModpackSource::parse(&source).ok_or_else(|| "unknown modpack source".to_string())?;
    discover
        .run(async |client| {
            licht_core::list_modpack_versions(
                client,
                source,
                kind,
                &project_id,
                project_title.as_deref(),
            )
            .await
        })
        .await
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    async fn local_client(discover: &DiscoverClient) -> Arc<reqwest::Client> {
        discover
            .get_or_build(async { Ok(reqwest::Client::builder().no_proxy().build()?) })
            .await
            .expect("local client")
    }

    #[tokio::test]
    async fn concurrent_connection_failures_replace_only_the_failed_client() {
        let discover = DiscoverClient::default();
        let first = local_client(&discover).await;
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let address = listener.local_addr().expect("local address");
        drop(listener);
        let url = format!("http://{address}");
        let (replaced, ready) = tokio::sync::oneshot::channel();
        let late = discover.run(async |client| {
            let response = client.get(&url).send().await;
            ready.await.expect("replacement ready");
            Ok(response?)
        });
        let replace = async {
            let result = discover
                .run(async |client| Ok(client.get(&url).send().await?))
                .await;
            assert!(result.is_err());
            let next = local_client(&discover).await;
            assert!(!Arc::ptr_eq(&first, &next));
            replaced.send(()).expect("notify late request");
            next
        };
        let (late, next) = tokio::join!(late, replace);
        assert!(late.is_err());
        assert!(Arc::ptr_eq(
            &next,
            &discover.get().await.expect("replacement")
        ));
    }

    #[tokio::test]
    async fn http_status_errors_keep_the_current_client() {
        let discover = DiscoverClient::default();
        let first = local_client(&discover).await;
        for status in [404, 429, 500] {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let address = listener.local_addr().expect("local address");
            let server = async {
                let (socket, _) = listener.accept().await.expect("accept");
                let mut stream = BufReader::new(socket);
                read_request(&mut stream).await;
                let response = format!(
                    "HTTP/1.1 {status} Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                stream
                    .get_mut()
                    .write_all(response.as_bytes())
                    .await
                    .expect("status");
            };
            let request = discover.run(async |client| {
                let response = client
                    .get(format!("http://{address}"))
                    .send()
                    .await
                    .expect("response");
                assert_eq!(response.status().as_u16(), status);
                Ok(response.error_for_status()?)
            });
            let ((), result) = tokio::join!(server, request);
            assert!(result.is_err());
            assert!(Arc::ptr_eq(&first, &discover.get().await.expect("client")));
        }
    }

    async fn read_request(stream: &mut BufReader<tokio::net::TcpStream>) {
        let mut line = String::new();
        loop {
            line.clear();
            assert_ne!(stream.read_line(&mut line).await.expect("header"), 0);
            if line == "\r\n" {
                break;
            }
        }
    }

    #[tokio::test]
    async fn concurrent_discover_requests_share_one_client() {
        let discover = DiscoverClient::default();
        let builds = std::cell::Cell::new(0);
        let request = || {
            discover.get_or_build(async {
                builds.set(builds.get() + 1);
                // Let the other requests arrive before the first build completes.
                tokio::task::yield_now().await;
                http_client()
            })
        };
        tokio::try_join!(request(), request(), request()).expect("shared client");
        assert_eq!(builds.get(), 1);
    }

    #[tokio::test]
    async fn a_failed_discover_client_build_can_be_retried() {
        let discover = DiscoverClient::default();
        let failed = discover
            .get_or_build(async { Err(std::io::Error::other("offline").into()) })
            .await;
        assert!(matches!(failed, Err(licht_core::CoreError::Io(_))));
        discover.get().await.expect("retry");
    }

    #[tokio::test]
    async fn discover_reuses_the_connection_for_consecutive_requests() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let address = listener.local_addr().expect("local address");
        let server = async {
            let (socket, _) = listener.accept().await.expect("accept");
            // A new connection cannot succeed once the listener is closed.
            drop(listener);
            let mut stream = BufReader::new(socket);
            for _ in 0..2 {
                read_request(&mut stream).await;
                stream
                    .get_mut()
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                    .await
                    .expect("response");
            }
        };
        let requests = async {
            let discover = DiscoverClient::default();
            local_client(&discover).await;
            for path in ["search", "project"] {
                let client = discover.get().await.expect("client");
                let response = client
                    .get(format!("http://{address}/{path}"))
                    .send()
                    .await
                    .expect("request");
                assert_eq!(response.text().await.expect("body"), "ok");
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(server, requests);
        })
        .await
        .expect("both requests should finish on the same connection");
    }
}
