use sqlx::SqliteConnection;

use crate::{CoreError, ModpackSource, Result};

/// The store project and version a content file was installed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContentSource {
    /// Instance-relative path under the file's enabled name (`mods/sodium.jar`).
    pub relative_path: String,
    pub source: ModpackSource,
    pub project_id: String,
    pub version_id: String,
    /// The installed file's SHA1; the row stops describing the path once the file changes.
    pub sha1: String,
}

#[derive(sqlx::FromRow)]
struct ContentSourceRow {
    relative_path: String,
    source: String,
    project_id: String,
    version_id: String,
    sha1: String,
}

impl TryFrom<ContentSourceRow> for ContentSource {
    type Error = CoreError;

    fn try_from(row: ContentSourceRow) -> Result<Self> {
        let source = ModpackSource::parse(&row.source).ok_or(CoreError::DatabaseService {
            detail: "unknown content source in the database",
        })?;
        Ok(Self {
            relative_path: row.relative_path,
            source,
            project_id: row.project_id,
            version_id: row.version_id,
            sha1: row.sha1,
        })
    }
}

fn source_name(source: ModpackSource) -> &'static str {
    match source {
        ModpackSource::Modrinth => "modrinth",
        ModpackSource::Curseforge => "curseforge",
    }
}

pub(crate) struct ContentSourceRepository;

impl ContentSourceRepository {
    /// Recorded origins, stale ones included. Only tests read them until updates do.
    #[cfg(test)]
    pub async fn list(
        connection: &mut SqliteConnection,
        directory: &str,
        folder: &str,
    ) -> Result<Vec<ContentSource>> {
        let rows: Vec<ContentSourceRow> = sqlx::query_as(
            "SELECT relative_path, source, project_id, version_id, sha1 FROM instance_content_sources
             WHERE instances_directory = ?1 AND instance_folder = ?2 ORDER BY relative_path",
        )
        .bind(directory)
        .bind(folder)
        .fetch_all(connection)
        .await?;
        rows.into_iter().map(ContentSource::try_from).collect()
    }

    /// Installing again at the same path replaces what was recorded for it.
    pub async fn record(
        connection: &mut SqliteConnection,
        directory: &str,
        folder: &str,
        entry: &ContentSource,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO instance_content_sources
                (instances_directory, instance_folder, relative_path, source, project_id, version_id, sha1)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(instances_directory, instance_folder, relative_path) DO UPDATE SET
                source = excluded.source, project_id = excluded.project_id,
                version_id = excluded.version_id, sha1 = excluded.sha1",
        )
        .bind(directory)
        .bind(folder)
        .bind(&entry.relative_path)
        .bind(source_name(entry.source))
        .bind(&entry.project_id)
        .bind(&entry.version_id)
        .bind(&entry.sha1)
        .execute(connection)
        .await?;
        Ok(())
    }

    pub async fn delete(
        connection: &mut SqliteConnection,
        directory: &str,
        folder: &str,
    ) -> Result<()> {
        sqlx::query(
            "DELETE FROM instance_content_sources WHERE instances_directory = ?1 AND instance_folder = ?2",
        )
        .bind(directory)
        .bind(folder)
        .execute(connection)
        .await?;
        Ok(())
    }

    /// Replaces the destination's rows with a copy of the source's.
    pub async fn duplicate(
        connection: &mut SqliteConnection,
        directory: &str,
        source: &str,
        destination: &str,
    ) -> Result<()> {
        Self::delete(&mut *connection, directory, destination).await?;
        sqlx::query(
            "INSERT INTO instance_content_sources
             SELECT instances_directory, ?3, relative_path, source, project_id, version_id, sha1
             FROM instance_content_sources WHERE instances_directory = ?1 AND instance_folder = ?2",
        )
        .bind(directory)
        .bind(source)
        .bind(destination)
        .execute(connection)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DatabaseService, SharedCache};
    use licht_testkit::temp::TempDir;

    fn sodium(version_id: &str, sha1: char) -> ContentSource {
        ContentSource {
            relative_path: "mods/sodium.jar".into(),
            source: ModpackSource::Modrinth,
            project_id: "AANobbMI".into(),
            version_id: version_id.into(),
            sha1: sha1.to_string().repeat(40),
        }
    }

    async fn list(
        cache: &SharedCache,
        instances: &std::path::Path,
        folder: &str,
    ) -> Vec<ContentSource> {
        let mut connection = crate::store::db::open_migrated(cache)
            .await
            .expect("database");
        ContentSourceRepository::list(
            &mut connection,
            instances.to_str().expect("instances path"),
            folder,
        )
        .await
        .expect("sources")
    }

    fn jei() -> ContentSource {
        ContentSource {
            relative_path: "mods/jei.jar".into(),
            source: ModpackSource::Curseforge,
            project_id: "238222".into(),
            version_id: "5101366".into(),
            sha1: "c".repeat(40),
        }
    }

    #[tokio::test]
    async fn records_replaces_isolates_duplicates_and_deletes_with_the_instance() {
        let temp = TempDir::new("content-sources");
        let cache = SharedCache::at(temp.path());
        let instances = cache.root().join("instances");
        let other = cache.root().join("other-instances");
        let database = crate::Database::open(&cache).await.expect("database");
        let service = DatabaseService::start(database.clone())
            .await
            .expect("service");
        let client = service.client();
        let settings = crate::load_settings(&database).await.expect("settings");
        crate::create_instance(
            &client,
            &instances,
            "First",
            "1.20.1",
            &crate::global_launch(&settings),
        )
        .await
        .expect("instance");
        for entry in [sodium("v1", 'a'), jei(), sodium("v2", 'b')] {
            client
                .record_content_source(&instances, "First", entry)
                .await
                .expect("record");
        }
        assert_eq!(
            list(&cache, &instances, "First").await,
            vec![jei(), sodium("v2", 'b')]
        );
        assert!(list(&cache, &other, "First").await.is_empty());

        crate::duplicate_instance(&client, &instances, "First", "Copy")
            .await
            .expect("copy");
        crate::delete_instance(&client, &instances, "First")
            .await
            .expect("delete");

        assert!(list(&cache, &instances, "First").await.is_empty());
        assert_eq!(
            list(&cache, &instances, "Copy").await,
            vec![jei(), sodium("v2", 'b')]
        );
        service.shutdown().await.expect("shutdown");
    }

    #[tokio::test]
    async fn rejects_a_source_whose_sha1_is_not_lowercase_hex() {
        let temp = TempDir::new("content-sources-sha1");
        let cache = SharedCache::at(temp.path());
        let mut connection = crate::store::db::open_migrated(&cache)
            .await
            .expect("database");
        let mut entry = sodium("v1", 'a');
        entry.sha1 = "A".repeat(40);
        assert!(
            ContentSourceRepository::record(&mut connection, "/instances", "First", &entry)
                .await
                .is_err()
        );
        assert!(
            ContentSourceRepository::list(&mut connection, "/instances", "First")
                .await
                .expect("list")
                .is_empty()
        );
    }
}
