use std::path::Path;

use sqlx::SqliteConnection;
use tokio::sync::oneshot;

use super::{DatabaseClient, respond, unavailable};
use crate::store::repositories::content_fingerprints::{
    ContentFingerprint, ContentFingerprintRepository,
};
use crate::store::repositories::content_sources::{ContentSource, ContentSourceRepository};
use crate::{CoreError, ModpackSource, Result, SharedCache};

pub(super) enum Request {
    List(
        String,
        String,
        oneshot::Sender<Result<Vec<ContentFingerprint>>>,
    ),
    Sync {
        directory: String,
        folder: String,
        previous: Vec<ContentFingerprint>,
        current: Vec<ContentFingerprint>,
        reply: oneshot::Sender<Result<()>>,
    },
    RecordSource {
        directory: String,
        folder: String,
        entry: Box<ContentSource>,
        replaced: Vec<String>,
        reply: oneshot::Sender<Result<()>>,
    },
    InstanceSources(String, String, oneshot::Sender<Result<Vec<ContentSource>>>),
    ProjectSources(
        String,
        ModpackSource,
        String,
        oneshot::Sender<Result<Vec<(String, ContentSource)>>>,
    ),
    DuplicateSources(String, String, String, oneshot::Sender<Result<()>>),
}

fn directory(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_string)
        .ok_or(CoreError::CachePath)
}

impl DatabaseClient {
    pub(crate) async fn content_fingerprints(
        &self,
        game: &SharedCache,
        folder: &str,
    ) -> Result<Vec<ContentFingerprint>> {
        let (reply, response) = oneshot::channel();
        self.send(super::Request::Content(Request::List(
            game.root().to_string_lossy().into_owned(),
            folder.to_string(),
            reply,
        )))
        .await?;
        response.await.map_err(|_| unavailable())?
    }

    pub(crate) async fn sync_content_fingerprints(
        &self,
        game: &SharedCache,
        folder: &str,
        previous: Vec<ContentFingerprint>,
        current: Vec<ContentFingerprint>,
    ) -> Result<()> {
        let (reply, response) = oneshot::channel();
        self.send(super::Request::Content(Request::Sync {
            directory: game.root().to_string_lossy().into_owned(),
            folder: folder.to_string(),
            previous,
            current,
            reply,
        }))
        .await?;
        response.await.map_err(|_| unavailable())?
    }

    /// Records where a file came from and forgets the `replaced` paths it took over
    /// from, in one transaction.
    pub(crate) async fn record_content_source(
        &self,
        instances: &Path,
        folder: &str,
        entry: ContentSource,
        replaced: Vec<String>,
    ) -> Result<()> {
        let (reply, response) = oneshot::channel();
        self.send(super::Request::Content(Request::RecordSource {
            directory: directory(instances)?,
            folder: folder.to_string(),
            entry: Box::new(entry),
            replaced,
            reply,
        }))
        .await?;
        response.await.map_err(|_| unavailable())?
    }

    /// Every recorded file of one instance, stale ones included.
    pub(crate) async fn instance_content_sources(
        &self,
        instances: &Path,
        folder: &str,
    ) -> Result<Vec<ContentSource>> {
        let (reply, response) = oneshot::channel();
        self.send(super::Request::Content(Request::InstanceSources(
            directory(instances)?,
            folder.to_string(),
            reply,
        )))
        .await?;
        response.await.map_err(|_| unavailable())?
    }

    /// Every recorded file of one store project across the instances, with its folder.
    pub(crate) async fn project_content_sources(
        &self,
        instances: &Path,
        source: ModpackSource,
        project_id: &str,
    ) -> Result<Vec<(String, ContentSource)>> {
        let (reply, response) = oneshot::channel();
        self.send(super::Request::Content(Request::ProjectSources(
            directory(instances)?,
            source,
            project_id.to_string(),
            reply,
        )))
        .await?;
        response.await.map_err(|_| unavailable())?
    }

    pub(crate) async fn duplicate_content_sources(
        &self,
        instances: &Path,
        source: &str,
        destination: &str,
    ) -> Result<()> {
        let (reply, response) = oneshot::channel();
        self.send(super::Request::Content(Request::DuplicateSources(
            directory(instances)?,
            source.to_string(),
            destination.to_string(),
            reply,
        )))
        .await?;
        response.await.map_err(|_| unavailable())?
    }
}

pub(super) async fn execute(connection: &mut SqliteConnection, request: Request) {
    match request {
        Request::List(directory, folder, reply) => respond(
            reply,
            ContentFingerprintRepository::list(connection, &directory, &folder).await,
        ),
        Request::Sync {
            directory,
            folder,
            previous,
            current,
            reply,
        } => respond(
            reply,
            ContentFingerprintRepository::sync(
                connection, &directory, &folder, &previous, &current,
            )
            .await,
        ),
        Request::RecordSource {
            directory,
            folder,
            entry,
            replaced,
            reply,
        } => {
            use sqlx::Connection;
            let result = async {
                let mut transaction = connection.begin_with("BEGIN IMMEDIATE").await?;
                ContentSourceRepository::forget(&mut transaction, &directory, &folder, &replaced)
                    .await?;
                ContentSourceRepository::record(&mut transaction, &directory, &folder, &entry)
                    .await?;
                transaction.commit().await?;
                Ok(())
            }
            .await;
            respond(reply, result);
        }
        Request::InstanceSources(directory, folder, reply) => respond(
            reply,
            ContentSourceRepository::list(connection, &directory, &folder).await,
        ),
        Request::ProjectSources(directory, source, project_id, reply) => respond(
            reply,
            ContentSourceRepository::project(connection, &directory, source, &project_id).await,
        ),
        Request::DuplicateSources(directory, source, destination, reply) => {
            use sqlx::Connection;
            let result = async {
                let mut transaction = connection.begin_with("BEGIN IMMEDIATE").await?;
                ContentSourceRepository::duplicate(
                    &mut transaction,
                    &directory,
                    &source,
                    &destination,
                )
                .await?;
                transaction.commit().await?;
                Ok(())
            }
            .await;
            respond(reply, result);
        }
    }
}
