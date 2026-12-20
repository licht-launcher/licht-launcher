use std::path::PathBuf;
use std::time::Duration;

use sqlx::pool::PoolConnection;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use sqlx::{Connection, Sqlite, SqliteConnection};

use super::repositories::metadata::MetadataRepository;

use crate::{CoreError, Result, SharedCache};

const DB_FILE: &str = "licht.db";
const SCHEMA_VERSION: u32 = 17;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
// The database actor keeps one connection; the rest serve short reads and writes.
const MAX_CONNECTIONS: u32 = 4;
pub(super) const META_LAST_PLAYED: &str = "last_played_folder";

pub fn db_path(cache: &SharedCache) -> PathBuf {
    cache.root().join(DB_FILE)
}

/// One connection pool for a profile's `licht.db`, opened once and shared by every user.
///
/// Opening creates the file when it is missing, migrates it and enables WAL. Nothing may
/// rename or delete the file while a pool is open, so [`Database::close`] must run first.
#[derive(Clone, Debug)]
pub struct Database {
    cache: SharedCache,
    pool: SqlitePool,
}

impl Database {
    pub async fn open(cache: &SharedCache) -> Result<Self> {
        let _initialization = super::layout::initialization_lock(cache, "database.lock").await?;
        tokio::fs::create_dir_all(cache.root()).await?;
        let pool = SqlitePoolOptions::new()
            .max_connections(MAX_CONNECTIONS)
            .connect_with(connect_options(cache).create_if_missing(true))
            .await?;
        let database = Self {
            cache: cache.clone(),
            pool,
        };
        if let Err(error) = database.prepare().await {
            database.close().await;
            return Err(error);
        }
        // Only the first connection may create the file: a later reconnect must fail rather
        // than replace a missing database with an empty one that has no schema.
        database.pool.set_connect_options(connect_options(cache));
        Ok(database)
    }

    async fn prepare(&self) -> Result<()> {
        let mut connection = self.acquire().await?;
        migrate(&mut connection).await?;
        enable_wal(&mut connection).await
    }

    pub fn cache(&self) -> &SharedCache {
        &self.cache
    }

    pub(crate) async fn acquire(&self) -> Result<PoolConnection<Sqlite>> {
        Ok(self.pool.acquire().await?)
    }

    /// Waits for borrowed connections to return, then closes every connection.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

fn connect_options(cache: &SharedCache) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(db_path(cache))
        .busy_timeout(BUSY_TIMEOUT)
}

async fn enable_wal(connection: &mut SqliteConnection) -> Result<()> {
    let journal: String = sqlx::query_scalar("PRAGMA journal_mode = WAL")
        .fetch_one(connection)
        .await?;
    if journal != "wal" {
        return Err(std::io::Error::other("could not enable SQLite WAL mode").into());
    }
    Ok(())
}

/// A plain connection to a migrated database, apart from any pool, for test fixtures that
/// hold locks or change the schema.
#[cfg(test)]
pub(crate) async fn open_migrated(cache: &SharedCache) -> Result<SqliteConnection> {
    Database::open(cache).await?.close().await;
    Ok(SqliteConnection::connect_with(&connect_options(cache)).await?)
}

async fn schema_version(connection: &mut SqliteConnection) -> Result<u32> {
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(connection)
        .await?;
    u32::try_from(version).map_err(|error| sqlx::Error::Decode(Box::new(error)).into())
}

async fn migrate(connection: &mut SqliteConnection) -> Result<()> {
    let version = schema_version(connection).await?;
    if version > SCHEMA_VERSION {
        return Err(CoreError::DatabaseSchema { schema: version });
    }
    if version == SCHEMA_VERSION {
        return Ok(());
    }

    let mut transaction = connection.begin_with("BEGIN IMMEDIATE").await?;
    // Another connection may have migrated while we waited for the writer lock.
    let version = schema_version(&mut transaction).await?;
    if version > SCHEMA_VERSION {
        return Err(CoreError::DatabaseSchema { schema: version });
    }
    if version < 1 {
        sqlx::raw_sql(
            "CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY NOT NULL,
                value TEXT NOT NULL
            );",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 2 {
        sqlx::raw_sql(
            "CREATE TABLE download_jobs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                data_directory TEXT NOT NULL,
                instance_folder TEXT NOT NULL,
                version_id TEXT NOT NULL,
                operation TEXT NOT NULL,
                status TEXT NOT NULL,
                component TEXT,
                phase TEXT NOT NULL,
                progress TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE INDEX download_jobs_directory ON download_jobs (data_directory, id);",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 3 {
        sqlx::raw_sql(
            "CREATE TABLE download_jobs_next (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                data_directory TEXT NOT NULL, instance_folder TEXT,
                version_id TEXT, operation TEXT NOT NULL, status TEXT NOT NULL,
                component TEXT, phase TEXT NOT NULL, progress TEXT NOT NULL,
                created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, error TEXT, java_major INTEGER
            );
            INSERT INTO download_jobs_next
                SELECT id, data_directory, instance_folder, version_id, operation, status,
                       component, phase, progress, created_at, updated_at, NULL, NULL FROM download_jobs;
            DROP TABLE download_jobs;
            ALTER TABLE download_jobs_next RENAME TO download_jobs;
            CREATE INDEX download_jobs_directory ON download_jobs (data_directory, id);
            CREATE TABLE download_job_artifacts (
                job_id INTEGER NOT NULL, path TEXT NOT NULL,
                PRIMARY KEY (job_id, path)
            );",
        ).execute(&mut *transaction).await?;
    }
    if version < 4 {
        sqlx::raw_sql(
            "CREATE INDEX download_job_artifacts_path ON download_job_artifacts (path, job_id);",
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query("PRAGMA user_version = 4")
            .execute(&mut *transaction)
            .await?;
    }
    if version < 5 {
        sqlx::raw_sql(
            "CREATE TABLE content_fingerprints (
                data_directory TEXT NOT NULL,
                instance_folder TEXT NOT NULL,
                relative_path TEXT NOT NULL,
                size INTEGER NOT NULL CHECK(size >= 0),
                modified TEXT NOT NULL,
                sha1 TEXT NOT NULL CHECK(length(sha1) = 40 AND sha1 NOT GLOB '*[^0-9a-f]*'),
                PRIMARY KEY (data_directory, instance_folder, relative_path)
            );
            PRAGMA user_version = 5;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 6 {
        sqlx::raw_sql(
            "CREATE TABLE modpack_indexes (
                instances_directory TEXT NOT NULL, instance_folder TEXT NOT NULL,
                format_version INTEGER, game TEXT, version_id TEXT, name TEXT, summary TEXT,
                PRIMARY KEY (instances_directory, instance_folder)
            );
            CREATE TABLE modpack_dependencies (
                instances_directory TEXT NOT NULL, instance_folder TEXT NOT NULL,
                name TEXT NOT NULL, version TEXT NOT NULL,
                PRIMARY KEY (instances_directory, instance_folder, name),
                FOREIGN KEY (instances_directory, instance_folder) REFERENCES modpack_indexes (instances_directory, instance_folder)
            );
            CREATE TABLE modpack_files (
                instances_directory TEXT NOT NULL, instance_folder TEXT NOT NULL,
                position INTEGER NOT NULL CHECK(position >= 0), relative_path TEXT NOT NULL,
                sha1 TEXT NOT NULL, sha512 TEXT NOT NULL, url TEXT NOT NULL,
                size INTEGER NOT NULL CHECK(size >= 0),
                PRIMARY KEY (instances_directory, instance_folder, position),
                UNIQUE (instances_directory, instance_folder, relative_path),
                FOREIGN KEY (instances_directory, instance_folder) REFERENCES modpack_indexes (instances_directory, instance_folder)
            );
            PRAGMA user_version = 6;",
        ).execute(&mut *transaction).await?;
    }
    if version < 7 {
        sqlx::raw_sql(
            "CREATE TABLE instances (
                instances_directory TEXT NOT NULL, instance_folder TEXT NOT NULL,
                name TEXT NOT NULL, version_id TEXT,
                installation TEXT,
                min_memory_mb INTEGER NOT NULL CHECK(min_memory_mb > 0 AND min_memory_mb <= 4294967295),
                max_memory_mb INTEGER NOT NULL CHECK(max_memory_mb >= min_memory_mb AND max_memory_mb <= 4294967295),
                jvm_arguments TEXT NOT NULL,
                fullscreen INTEGER NOT NULL CHECK(fullscreen IN (0, 1)),
                width INTEGER CHECK(width BETWEEN 0 AND 4294967295),
                height INTEGER CHECK(height BETWEEN 0 AND 4294967295),
                override_window INTEGER NOT NULL CHECK(override_window IN (0, 1)),
                override_memory INTEGER NOT NULL CHECK(override_memory IN (0, 1)),
                override_java INTEGER NOT NULL CHECK(override_java IN (0, 1)),
                override_jvm_arguments INTEGER NOT NULL CHECK(override_jvm_arguments IN (0, 1)),
                java_path TEXT, last_opened_at TEXT,
                PRIMARY KEY (instances_directory, instance_folder)
            );
            PRAGMA user_version = 7;",
        ).execute(&mut *transaction).await?;
    }
    if version < 8 {
        sqlx::raw_sql(
            "CREATE TABLE download_job_checkpoints (
            job_id INTEGER NOT NULL REFERENCES download_jobs(id) ON DELETE CASCADE,
            stage TEXT NOT NULL CHECK(stage IN ('game', 'modpack')),
            version_id TEXT NOT NULL,
            PRIMARY KEY (job_id, stage)
        ); PRAGMA user_version = 8;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 9 {
        sqlx::raw_sql(
            "CREATE TABLE native_generations (
            data_directory TEXT NOT NULL, version_id TEXT NOT NULL, fingerprint TEXT NOT NULL,
            generation TEXT NOT NULL,
            PRIMARY KEY (data_directory, version_id, fingerprint)
        );
        CREATE TABLE native_outputs (
            data_directory TEXT NOT NULL, version_id TEXT NOT NULL, fingerprint TEXT NOT NULL,
            name TEXT NOT NULL, size INTEGER NOT NULL CHECK(size >= 0), modified TEXT NOT NULL,
            PRIMARY KEY (data_directory, version_id, fingerprint, name),
            FOREIGN KEY (data_directory, version_id, fingerprint)
                REFERENCES native_generations(data_directory, version_id, fingerprint)
        ); PRAGMA user_version = 9;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 10 {
        let has_order: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('download_jobs') WHERE name = 'queue_order')",
        )
        .fetch_one(&mut *transaction)
        .await?;
        if !has_order {
            sqlx::raw_sql(
                "ALTER TABLE download_jobs ADD COLUMN queue_order INTEGER NOT NULL DEFAULT 0;
                 UPDATE download_jobs SET queue_order = id;",
            )
            .execute(&mut *transaction)
            .await?;
        }
        sqlx::raw_sql(
            "CREATE INDEX IF NOT EXISTS download_jobs_queue ON download_jobs (data_directory, queue_order, id);
             PRAGMA user_version = 10;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 11 {
        // Startup preferences stay in settings.json; everything else lives in this single row.
        sqlx::raw_sql(
            "CREATE TABLE settings (
                id INTEGER PRIMARY KEY CHECK(id = 1),
                username TEXT NOT NULL,
                fullscreen INTEGER NOT NULL CHECK(fullscreen IN (0, 1)),
                width INTEGER CHECK(width BETWEEN 1 AND 4294967295),
                height INTEGER CHECK(height BETWEEN 1 AND 4294967295),
                max_memory_mb INTEGER NOT NULL CHECK(max_memory_mb BETWEEN 1 AND 4294967295),
                jvm_arguments TEXT NOT NULL,
                java25 TEXT, java21 TEXT, java17 TEXT, java8 TEXT,
                download_concurrency INTEGER NOT NULL CHECK(download_concurrency BETWEEN 1 AND 16),
                write_concurrency INTEGER NOT NULL CHECK(write_concurrency BETWEEN 1 AND 16),
                download_speed_limit_bytes_per_second INTEGER
                    CHECK(download_speed_limit_bytes_per_second BETWEEN 1 AND 9007199254740991),
                disable_custom_title_bar INTEGER NOT NULL CHECK(disable_custom_title_bar IN (0, 1))
            );
            PRAGMA user_version = 11;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 12 {
        // The chosen application directory and the content move checkpoint join the settings
        // row. Earlier checkpoints only came from unreleased builds, so they are dropped.
        sqlx::raw_sql(
            "ALTER TABLE settings ADD COLUMN data_directory TEXT;
            ALTER TABLE settings ADD COLUMN active_content_root TEXT;
            ALTER TABLE settings ADD COLUMN pending_content_root TEXT;
            ALTER TABLE settings ADD COLUMN pending_copied INTEGER NOT NULL DEFAULT 0
                CHECK(pending_copied IN (0, 1)
                    AND (pending_copied = 0 OR pending_content_root IS NOT NULL));
            DELETE FROM meta WHERE key = 'content_directory_state';
            PRAGMA user_version = 12;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 13 {
        // CurseForge files may carry SHA1, MD5 or both; one is required to verify a download.
        sqlx::raw_sql(
            "CREATE TABLE curseforge_files (
                instances_directory TEXT NOT NULL, instance_folder TEXT NOT NULL,
                position INTEGER NOT NULL CHECK(position >= 0), relative_path TEXT NOT NULL,
                url TEXT NOT NULL, sha1 TEXT, md5 TEXT,
                size INTEGER NOT NULL CHECK(size >= 0),
                project_id INTEGER NOT NULL CHECK(project_id >= 0),
                file_id INTEGER NOT NULL CHECK(file_id >= 0),
                file_name TEXT NOT NULL, name TEXT NOT NULL,
                required INTEGER NOT NULL CHECK(required IN (0, 1)),
                CHECK(trim(coalesce(sha1, '')) <> '' OR trim(coalesce(md5, '')) <> ''),
                PRIMARY KEY (instances_directory, instance_folder, position),
                UNIQUE (instances_directory, instance_folder, relative_path)
            );
            PRAGMA user_version = 13;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 14 {
        // The launcher always uses its own title bar, so the opt-out column is gone.
        sqlx::raw_sql(
            "ALTER TABLE settings DROP COLUMN disable_custom_title_bar;
            PRAGMA user_version = 14;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 15 {
        // Files a pack copies from its overrides folder; with the index rows they make up
        // the content the pack installed.
        sqlx::raw_sql(
            "CREATE TABLE modpack_override_files (
                instances_directory TEXT NOT NULL, instance_folder TEXT NOT NULL,
                relative_path TEXT NOT NULL,
                PRIMARY KEY (instances_directory, instance_folder, relative_path)
            );
            PRAGMA user_version = 15;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 16 {
        // Where content the user installed from a store came from. A row describes the file
        // at `relative_path` (its enabled name) only while that file still has `sha1`.
        sqlx::raw_sql(
            "CREATE TABLE instance_content_sources (
                instances_directory TEXT NOT NULL, instance_folder TEXT NOT NULL,
                relative_path TEXT NOT NULL,
                source TEXT NOT NULL CHECK(source IN ('modrinth', 'curseforge')),
                project_id TEXT NOT NULL CHECK(trim(project_id) <> ''),
                version_id TEXT NOT NULL CHECK(trim(version_id) <> ''),
                sha1 TEXT NOT NULL CHECK(length(sha1) = 40 AND sha1 NOT GLOB '*[^0-9a-f]*'),
                PRIMARY KEY (instances_directory, instance_folder, relative_path)
            );
            PRAGMA user_version = 16;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    if version < 17 {
        // Time played before this column existed was never recorded, so it starts at zero.
        sqlx::raw_sql(
            "ALTER TABLE instances ADD COLUMN playtime_seconds INTEGER NOT NULL DEFAULT 0
                CHECK(playtime_seconds >= 0);
            PRAGMA user_version = 17;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(())
}

pub async fn get_meta(connection: &mut SqliteConnection, key: &str) -> Result<Option<String>> {
    MetadataRepository::get(connection, key).await
}

pub async fn set_meta(connection: &mut SqliteConnection, key: &str, value: &str) -> Result<()> {
    MetadataRepository::set(connection, key, value).await
}

pub async fn clear_meta(connection: &mut SqliteConnection, key: &str) -> Result<()> {
    MetadataRepository::clear(connection, key).await
}

pub async fn last_played_folder(database: &Database) -> Result<Option<String>> {
    let mut connection = database.acquire().await?;
    get_meta(&mut connection, META_LAST_PLAYED).await
}

pub async fn set_last_played_folder(database: &Database, folder: &str) -> Result<()> {
    let folder = validate_last_played_folder(folder)?;
    let mut connection = database.acquire().await?;
    set_meta(&mut connection, META_LAST_PLAYED, folder).await
}

pub(super) fn validate_last_played_folder(folder: &str) -> Result<&str> {
    let folder = folder.trim();
    if folder.is_empty() {
        return Err(CoreError::InstanceName);
    }
    Ok(folder)
}

pub async fn clear_last_played_folder(database: &Database) -> Result<()> {
    let mut connection = database.acquire().await?;
    clear_meta(&mut connection, META_LAST_PLAYED).await
}

#[cfg(test)]
mod tests {
    use licht_testkit::temp::TempDir;

    use super::*;

    #[tokio::test]
    async fn a_reconnect_after_the_file_is_gone_does_not_create_an_empty_database() {
        let temp = TempDir::new("db-reconnect");
        let cache = SharedCache::at(temp.path());
        let database = Database::open(&cache).await.expect("database");
        // Take every pooled connection out of the pool, so the next acquire reconnects.
        while database.pool.size() > 0 {
            database
                .acquire()
                .await
                .expect("connection")
                .detach()
                .close()
                .await
                .expect("close");
        }
        for suffix in ["", "-wal", "-shm"] {
            let path = cache.root().join(format!("{DB_FILE}{suffix}"));
            if path.exists() {
                std::fs::remove_file(path).expect("remove database file");
            }
        }

        assert!(database.acquire().await.is_err());
        assert!(!db_path(&cache).exists());
        database.close().await;
    }
}
