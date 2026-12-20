use crate::{open_migrated, stored_last_played};
use licht_core::{
    CoreError, Database, SharedCache, clear_last_played_folder, db_path, last_played_folder,
    set_last_played_folder,
};
use licht_testkit::temp::TempDir;
use sqlx::{Connection, Row, SqliteConnection, sqlite::SqliteConnectOptions};

/// A cache whose root does not exist yet, inside a folder removed on drop.
fn cache(name: &str) -> (TempDir, SharedCache) {
    let temp = TempDir::new(&format!("db-{name}"));
    let cache = SharedCache::at(temp.path().join("profile"));
    (temp, cache)
}

async fn raw_database(cache: &SharedCache) -> SqliteConnection {
    tokio::fs::create_dir_all(cache.root())
        .await
        .expect("directory");
    SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(db_path(cache))
            .create_if_missing(true),
    )
    .await
    .expect("raw database")
}

async fn scalar(connection: &mut SqliteConnection, query: &'static str) -> i64 {
    sqlx::query_scalar(query)
        .fetch_one(connection)
        .await
        .expect("scalar query")
}

#[tokio::test]
async fn open_creates_the_database_and_is_idempotent() {
    let (_temp, cache) = cache("open");
    open_migrated(&cache)
        .await
        .expect("open")
        .close()
        .await
        .expect("close");
    assert!(db_path(&cache).is_file());
    open_migrated(&cache)
        .await
        .expect("reopen")
        .close()
        .await
        .expect("close");
}

#[tokio::test]
async fn version_nine_downloads_gain_a_persistent_fifo_order_without_losing_state() {
    let (_temp, cache) = cache("version-nine-queue");
    let game = SharedCache::at(cache.root().join("data"));
    open_migrated(&cache)
        .await
        .expect("schema")
        .close()
        .await
        .expect("close");
    let database = Database::open(&cache).await.expect("database");
    let first = licht_core::create_pending_download_job(
        &database,
        &game,
        "First",
        Some("1.21.1"),
        licht_core::DownloadJobOperation::Install,
    )
    .await
    .expect("first");
    let second = licht_core::create_pending_download_job(
        &database,
        &game,
        "Second",
        Some("1.21.1"),
        licht_core::DownloadJobOperation::Install,
    )
    .await
    .expect("second");
    database.close().await;
    let mut connection = open_migrated(&cache).await.expect("legacy fixture");
    sqlx::raw_sql("DROP TABLE settings; DROP INDEX download_jobs_queue; ALTER TABLE download_jobs DROP COLUMN queue_order; DROP TABLE curseforge_files; DROP TABLE modpack_override_files; DROP TABLE instance_content_sources; ALTER TABLE instances DROP COLUMN playtime_seconds; PRAGMA user_version = 9;")
        .execute(&mut connection).await.expect("version nine schema");
    connection.close().await.expect("close legacy");
    let mut migrated = open_migrated(&cache).await.expect("migrate queue");
    let order: Vec<(i64, i64)> =
        sqlx::query_as("SELECT id, queue_order FROM download_jobs ORDER BY queue_order")
            .fetch_all(&mut migrated)
            .await
            .expect("queue order");
    assert_eq!(order, vec![(1, 1), (2, 2)]);
    migrated.close().await.expect("close migrated");
    let database = Database::open(&cache).await.expect("database");
    assert_eq!(
        licht_core::list_download_jobs(&database, &game)
            .await
            .expect("preserved jobs"),
        vec![first, second]
    );
    database.close().await;
}

#[tokio::test]
async fn opening_an_up_to_date_database_can_read_while_another_connection_is_writing() {
    let (_temp, cache) = cache("open-during-write");
    let database = Database::open(&cache).await.expect("database");
    set_last_played_folder(&database, "survival")
        .await
        .expect("committed metadata");
    database.close().await;
    let mut connection = open_migrated(&cache).await.expect("writer connection");
    let mut transaction = connection
        .begin_with("BEGIN IMMEDIATE")
        .await
        .expect("writer transaction");
    sqlx::query("UPDATE meta SET value = 'creative' WHERE key = 'last_played_folder'")
        .execute(&mut *transaction)
        .await
        .expect("pending write");
    let mut reader = open_migrated(&cache)
        .await
        .expect("opening a reader must not require a writer lock");
    let folder: String =
        sqlx::query_scalar("SELECT value FROM meta WHERE key = 'last_played_folder'")
            .fetch_one(&mut reader)
            .await
            .expect("committed metadata");
    assert_eq!(folder, "survival");
    reader.close().await.expect("close reader");
    transaction.commit().await.expect("commit writer");
    assert_eq!(
        stored_last_played(&cache).await.expect("updated"),
        Some("creative".into())
    );
    connection.close().await.expect("close writer");
}

#[tokio::test]
async fn concurrent_first_opens_share_a_complete_migrated_schema() {
    let (_temp, cache) = cache("concurrent-first-open");
    let barrier = tokio::sync::Barrier::new(4);
    futures_util::future::join_all((0..4).map(|_| async {
        barrier.wait().await;
        let mut connection = open_migrated(&cache).await.expect("concurrent open");
        assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
        assert_eq!(scalar(&mut connection, "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('meta', 'download_jobs', 'download_job_artifacts')").await, 3);
        assert_artifact_path_lookup_is_indexed(&mut connection).await;
        connection.close().await.expect("close");
    })).await;
}

#[tokio::test]
async fn artifact_cleanup_seeks_by_path_on_new_and_reopened_databases() {
    let (_temp, cache) = cache("artifact-path-lookup");
    for _ in 0..2 {
        let mut connection = open_migrated(&cache).await.expect("open");
        assert_artifact_path_lookup_is_indexed(&mut connection).await;
        connection.close().await.expect("close");
    }
}

async fn assert_artifact_path_lookup_is_indexed(connection: &mut SqliteConnection) {
    let rows = sqlx::query("EXPLAIN QUERY PLAN SELECT artifact.path FROM download_job_artifacts artifact WHERE artifact.job_id = ?1 AND NOT EXISTS (SELECT 1 FROM download_job_artifacts other JOIN download_jobs job ON job.id = other.job_id WHERE other.path = artifact.path AND other.job_id != ?1 AND job.status NOT IN (?2, ?3))")
        .bind(42_i64).bind("\"completed\"").bind("\"cancelled\"").fetch_all(connection).await.expect("query plan");
    let plan: Vec<String> = rows
        .into_iter()
        .map(|row| row.try_get(3).expect("plan detail"))
        .collect();
    assert!(
        plan.iter()
            .any(|detail| detail.starts_with("SEARCH other ") && detail.contains("path=?")),
        "cleanup must seek by path rather than scan other artifacts: {plan:?}"
    );
}

#[tokio::test]
async fn last_played_folder_round_trips() {
    let (_temp, cache) = cache("last-played");
    let database = Database::open(&cache).await.expect("database");
    assert_eq!(last_played_folder(&database).await.expect("empty"), None);
    set_last_played_folder(&database, "classic")
        .await
        .expect("set");
    assert_eq!(
        last_played_folder(&database)
            .await
            .expect("read")
            .as_deref(),
        Some("classic")
    );
    set_last_played_folder(&database, "survival")
        .await
        .expect("update");
    assert_eq!(
        last_played_folder(&database)
            .await
            .expect("read")
            .as_deref(),
        Some("survival")
    );
    clear_last_played_folder(&database).await.expect("clear");
    assert_eq!(last_played_folder(&database).await.expect("cleared"), None);
    database.close().await;
}

#[tokio::test]
async fn a_version_one_database_gains_download_jobs_without_losing_existing_metadata() {
    let (_temp, cache) = cache("downloads-migration");
    let mut connection = raw_database(&cache).await;
    sqlx::raw_sql("CREATE TABLE meta (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL); INSERT INTO meta VALUES ('last_played_folder', 'survival'); PRAGMA user_version = 1;").execute(&mut connection).await.expect("legacy schema");
    connection.close().await.expect("close");
    let mut connection = open_migrated(&cache).await.expect("migrate");
    assert_eq!(
        scalar(
            &mut connection,
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'download_jobs'"
        )
        .await,
        1
    );
    assert_eq!(
        stored_last_played(&cache).await.expect("metadata"),
        Some("survival".into())
    );
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
    connection.close().await.expect("close");
}

#[tokio::test]
async fn a_newer_database_schema_is_rejected_without_downgrading_it() {
    let (_temp, cache) = cache("future-schema");
    let mut connection = raw_database(&cache).await;
    sqlx::query("PRAGMA user_version = 18")
        .execute(&mut connection)
        .await
        .expect("future schema");
    assert!(matches!(
        open_migrated(&cache).await,
        Err(CoreError::DatabaseSchema { schema: 18 })
    ));
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 18);
    let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&mut connection)
        .await
        .expect("unchanged journal mode");
    assert_eq!(journal, "delete");
    assert_eq!(
        scalar(
            &mut connection,
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'"
        )
        .await,
        0
    );
    connection.close().await.expect("close");
}

#[tokio::test]
async fn a_failed_migration_preserves_the_previous_schema_and_metadata() {
    let (_temp, cache) = cache("failed-migration");
    let mut connection = raw_database(&cache).await;
    sqlx::raw_sql("CREATE TABLE meta (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL); INSERT INTO meta VALUES ('last_played_folder', 'survival'); CREATE TABLE download_jobs (existing TEXT); INSERT INTO download_jobs VALUES ('preserve me'); PRAGMA user_version = 1;").execute(&mut connection).await.expect("conflicting schema");
    assert!(matches!(
        open_migrated(&cache).await,
        Err(CoreError::Database(_))
    ));
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 1);
    let metadata: String =
        sqlx::query_scalar("SELECT value FROM meta WHERE key = 'last_played_folder'")
            .fetch_one(&mut connection)
            .await
            .expect("metadata");
    let existing: String = sqlx::query_scalar("SELECT existing FROM download_jobs")
        .fetch_one(&mut connection)
        .await
        .expect("preserved table");
    assert_eq!(metadata, "survival");
    assert_eq!(existing, "preserve me");
    connection.close().await.expect("close");
}

#[tokio::test]
async fn version_two_jobs_keep_their_identity_and_progress_when_targets_become_optional() {
    let (_temp, cache) = cache("version-two-jobs");
    let game = SharedCache::at(cache.root().join("data"));
    let mut connection = raw_database(&cache).await;
    sqlx::raw_sql("CREATE TABLE meta (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL); INSERT INTO meta VALUES ('last_played_folder', 'Survival'); CREATE TABLE download_jobs (id INTEGER PRIMARY KEY AUTOINCREMENT, data_directory TEXT NOT NULL, instance_folder TEXT NOT NULL, version_id TEXT NOT NULL, operation TEXT NOT NULL, status TEXT NOT NULL, component TEXT, phase TEXT NOT NULL, progress TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL); PRAGMA user_version = 2;").execute(&mut connection).await.expect("legacy schema");
    let progress = licht_core::DownloadProgress {
        finished: 0,
        failed: 0,
        total: 1,
        bytes_done: 5,
        bytes_total: 11,
    };
    sqlx::query(
        "INSERT INTO download_jobs VALUES (42, ?1, 'Survival', '1.21.1', ?2, ?3, ?4, ?5, ?6, 1, 2)",
    )
    .bind(game.root().to_str().expect("path"))
    .bind("\"install\"")
    .bind("\"running\"")
    .bind("\"java\"")
    .bind("\"downloading\"")
    .bind(serde_json::to_string(&progress).expect("progress"))
    .execute(&mut connection)
    .await
    .expect("legacy job");
    connection.close().await.expect("close");
    let database = Database::open(&cache).await.expect("database");
    let job = licht_core::get_download_job(&database, &game, "42")
        .await
        .expect("migrated job");
    assert_eq!(job.progress, progress);
    assert_eq!(job.instance_folder.as_deref(), Some("Survival"));
    assert_eq!(job.version_id.as_deref(), Some("1.21.1"));
    assert_eq!(job.status, licht_core::DownloadJobStatus::Running);
    assert_eq!(job.java_major, None);
    assert_eq!(
        stored_last_played(&cache).await.expect("metadata"),
        Some("Survival".into())
    );
    let pending = licht_core::create_pending_download_job(
        &database,
        &game,
        "Pending",
        None,
        licht_core::DownloadJobOperation::Install,
    )
    .await
    .expect("unresolved version");
    database.close().await;
    assert!(pending.id.parse::<u64>().expect("id") > 42);
    assert_eq!(pending.version_id, None);
}

#[tokio::test]
async fn version_three_gains_indexed_artifact_lookup_without_changing_stored_data() {
    let (_temp, cache) = cache("version-three-artifacts");
    let game = SharedCache::at(cache.root().join("data"));
    let mut connection = raw_database(&cache).await;
    sqlx::raw_sql("CREATE TABLE meta (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL); INSERT INTO meta VALUES ('last_played_folder', 'Survival'); CREATE TABLE download_jobs (id INTEGER PRIMARY KEY AUTOINCREMENT, data_directory TEXT NOT NULL, instance_folder TEXT, version_id TEXT, operation TEXT NOT NULL, status TEXT NOT NULL, component TEXT, phase TEXT NOT NULL, progress TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, error TEXT, java_major INTEGER); CREATE INDEX download_jobs_directory ON download_jobs (data_directory, id); CREATE TABLE download_job_artifacts (job_id INTEGER NOT NULL, path TEXT NOT NULL, PRIMARY KEY(job_id, path)); PRAGMA user_version = 3;").execute(&mut connection).await.expect("legacy schema");
    let progress = licht_core::DownloadProgress {
        finished: 0,
        failed: 0,
        total: 1,
        bytes_done: 5,
        bytes_total: 11,
    };
    sqlx::query("INSERT INTO download_jobs VALUES (42, ?1, 'Survival', NULL, ?2, ?3, ?4, ?5, ?6, 1, 2, NULL, NULL)").bind(game.root().to_str().expect("path")).bind("\"install\"").bind("\"paused\"").bind("\"modpack\"").bind("\"downloading\"").bind(serde_json::to_string(&progress).expect("progress")).execute(&mut connection).await.expect("legacy job");
    sqlx::raw_sql(
        "INSERT INTO download_job_artifacts VALUES (42, 'shared.jar'), (42, 'exclusive.jar');",
    )
    .execute(&mut connection)
    .await
    .expect("associations");
    connection.close().await.expect("close");
    let mut connection = open_migrated(&cache).await.expect("migrate");
    assert_artifact_path_lookup_is_indexed(&mut connection).await;
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
    let associations: Vec<(i64, String)> =
        sqlx::query_as("SELECT job_id, path FROM download_job_artifacts ORDER BY path")
            .fetch_all(&mut connection)
            .await
            .expect("association rows");
    assert_eq!(
        associations,
        vec![(42, "exclusive.jar".into()), (42, "shared.jar".into())]
    );
    connection.close().await.expect("close");
    let database = Database::open(&cache).await.expect("database");
    let job = licht_core::get_download_job(&database, &game, "42")
        .await
        .expect("preserved job");
    assert_eq!(job.progress, progress);
    assert_eq!(job.status, licht_core::DownloadJobStatus::Paused);
    assert_eq!(job.instance_folder.as_deref(), Some("Survival"));
    assert_eq!(job.version_id, None);
    assert_eq!((job.created_at, job.updated_at), (1, 2));
    assert_eq!(
        stored_last_played(&cache).await.expect("metadata"),
        Some("Survival".into())
    );
    database.close().await;
    let database = Database::open(&cache).await.expect("reopen");
    assert_eq!(
        licht_core::get_download_job(&database, &game, "42")
            .await
            .expect("reopened job"),
        job
    );
    database.close().await;
}

#[tokio::test]
async fn version_four_gains_content_fingerprints_without_losing_metadata() {
    let (_temp, cache) = cache("version-four-content");
    let mut connection = raw_database(&cache).await;
    sqlx::raw_sql(
        "CREATE TABLE meta (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL);
        INSERT INTO meta VALUES ('last_played_folder', 'Survival');
        CREATE TABLE download_jobs (
            id INTEGER PRIMARY KEY AUTOINCREMENT, data_directory TEXT NOT NULL,
            instance_folder TEXT, version_id TEXT, operation TEXT NOT NULL,
            status TEXT NOT NULL, component TEXT, phase TEXT NOT NULL,
            progress TEXT NOT NULL, created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL, error TEXT, java_major INTEGER
        ); PRAGMA user_version = 4;",
    )
    .execute(&mut connection)
    .await
    .expect("version four metadata");
    connection.close().await.expect("close legacy database");

    for _ in 0..2 {
        let mut connection = open_migrated(&cache).await.expect("open migrated database");
        assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
        assert_eq!(
            scalar(&mut connection, "SELECT COUNT(*) FROM content_fingerprints").await,
            0
        );
        let folder: String =
            sqlx::query_scalar("SELECT value FROM meta WHERE key = 'last_played_folder'")
                .fetch_one(&mut connection)
                .await
                .expect("preserved metadata");
        assert_eq!(folder, "Survival");
        connection.close().await.expect("close");
    }
}

#[tokio::test]
async fn version_five_gains_modpack_tables_and_preserves_fingerprints() {
    let (_temp, cache) = cache("version-five-modpacks");
    let mut connection = open_migrated(&cache).await.expect("database");
    sqlx::raw_sql("DROP TABLE settings; DROP TABLE native_outputs; DROP TABLE native_generations; DROP TABLE download_job_checkpoints; DROP TABLE instances; DROP TABLE modpack_files; DROP TABLE modpack_dependencies; DROP TABLE modpack_indexes; DROP TABLE curseforge_files; DROP TABLE modpack_override_files; DROP TABLE instance_content_sources; PRAGMA user_version = 5;
        INSERT INTO meta VALUES ('fixture', 'preserved');")
        .execute(&mut connection).await.expect("version five fixture");
    sqlx::query(
        "INSERT INTO content_fingerprints VALUES ('data', 'First', 'mods/a.jar', 10, '100:0', ?1)",
    )
    .bind("a".repeat(40))
    .execute(&mut connection)
    .await
    .expect("fingerprint");
    connection.close().await.expect("close");
    let mut connection = open_migrated(&cache).await.expect("migrate");
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
    assert_eq!(scalar(&mut connection, "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('modpack_indexes', 'modpack_dependencies', 'modpack_files')").await, 3);
    assert_eq!(scalar(&mut connection, "SELECT COUNT(*) FROM content_fingerprints WHERE instance_folder = 'First' AND relative_path = 'mods/a.jar' AND size = 10").await, 1);
    let value: String = sqlx::query_scalar("SELECT value FROM meta WHERE key = 'fixture'")
        .fetch_one(&mut connection)
        .await
        .expect("metadata");
    assert_eq!(value, "preserved");
    connection.close().await.expect("close");
}

#[tokio::test]
async fn version_seven_adds_empty_checkpoints_without_marking_old_jobs_complete() {
    let (_temp, cache) = cache("version-seven-checkpoints");
    let mut connection = open_migrated(&cache).await.expect("database");
    sqlx::raw_sql("DROP TABLE settings; DROP TABLE native_outputs; DROP TABLE native_generations; DROP TABLE download_job_checkpoints; INSERT INTO meta VALUES ('fixture', 'preserved'); DROP TABLE curseforge_files; DROP TABLE modpack_override_files; DROP TABLE instance_content_sources; ALTER TABLE instances DROP COLUMN playtime_seconds; PRAGMA user_version = 7;")
        .execute(&mut connection).await.expect("version seven fixture");
    connection.close().await.expect("close");
    let mut connection = open_migrated(&cache).await.expect("upgrade");
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
    assert_eq!(
        scalar(
            &mut connection,
            "SELECT COUNT(*) FROM download_job_checkpoints"
        )
        .await,
        0
    );
    let value: String = sqlx::query_scalar("SELECT value FROM meta WHERE key = 'fixture'")
        .fetch_one(&mut connection)
        .await
        .expect("metadata");
    assert_eq!(value, "preserved");
    connection.close().await.expect("close");
}

#[tokio::test]
async fn version_eight_adds_native_cache_tables_without_changing_existing_data() {
    let (_temp, cache) = cache("version-eight-native-cache");
    let mut connection = open_migrated(&cache).await.expect("database");
    sqlx::raw_sql("DROP TABLE settings; DROP TABLE native_outputs; DROP TABLE native_generations; INSERT INTO meta VALUES ('native-fixture', 'preserved'); DROP TABLE curseforge_files; DROP TABLE modpack_override_files; DROP TABLE instance_content_sources; ALTER TABLE instances DROP COLUMN playtime_seconds; PRAGMA user_version = 8;")
        .execute(&mut connection).await.expect("version eight fixture");
    connection.close().await.expect("close");
    let mut connection = open_migrated(&cache).await.expect("upgrade");
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
    assert_eq!(
        scalar(&mut connection, "SELECT COUNT(*) FROM native_generations").await,
        0
    );
    assert_eq!(
        scalar(&mut connection, "SELECT COUNT(*) FROM native_outputs").await,
        0
    );
    let value: String = sqlx::query_scalar("SELECT value FROM meta WHERE key = 'native-fixture'")
        .fetch_one(&mut connection)
        .await
        .expect("preserved metadata");
    assert_eq!(value, "preserved");
    connection.close().await.expect("close");
}

#[tokio::test]
async fn version_eleven_gains_content_roots_and_drops_the_old_move_checkpoint() {
    let (_temp, cache) = cache("version-eleven-content-roots");
    let mut connection = open_migrated(&cache).await.expect("database");
    sqlx::raw_sql(
        "DROP TABLE settings;
        CREATE TABLE settings (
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
        INSERT INTO settings VALUES (1, 'Alex', 0, 854, 480, 2048, '[]', NULL, NULL, NULL, NULL, 4, 8, NULL, 0);
        INSERT INTO meta VALUES ('content_directory_state', '{\"active\":\"/old/data\",\"pending\":null}');
        INSERT INTO meta VALUES ('settings-fixture', 'preserved');
        DROP TABLE curseforge_files;
        DROP TABLE modpack_override_files; DROP TABLE instance_content_sources; ALTER TABLE instances DROP COLUMN playtime_seconds; PRAGMA user_version = 11;",
    )
    .execute(&mut connection)
    .await
    .expect("version eleven fixture");
    connection.close().await.expect("close");
    let mut connection = open_migrated(&cache).await.expect("upgrade");
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
    let row: (
        String,
        i64,
        Option<String>,
        Option<String>,
        Option<String>,
        i64,
    ) = sqlx::query_as(
        "SELECT username, download_concurrency, data_directory, active_content_root,
                pending_content_root, pending_copied FROM settings",
    )
    .fetch_one(&mut connection)
    .await
    .expect("preserved row");
    assert_eq!(row, ("Alex".to_string(), 4, None, None, None, 0));
    assert_eq!(
        scalar(
            &mut connection,
            "SELECT COUNT(*) FROM meta WHERE key = 'content_directory_state'"
        )
        .await,
        0
    );
    assert_eq!(
        scalar(
            &mut connection,
            "SELECT COUNT(*) FROM meta WHERE key = 'settings-fixture'"
        )
        .await,
        1
    );
    connection.close().await.expect("close");
}

#[tokio::test]
async fn version_twelve_gains_curseforge_files_and_preserves_modpack_indexes() {
    let (_temp, cache) = cache("version-twelve-curseforge");
    let mut connection = open_migrated(&cache).await.expect("database");
    sqlx::raw_sql(
        "ALTER TABLE settings ADD COLUMN disable_custom_title_bar INTEGER NOT NULL DEFAULT 0
            CHECK(disable_custom_title_bar IN (0, 1));
        DROP TABLE curseforge_files;
        INSERT INTO modpack_indexes (instances_directory, instance_folder, name) VALUES ('/data/instances', 'Pack', 'Fixture');
        DROP TABLE modpack_override_files; DROP TABLE instance_content_sources; ALTER TABLE instances DROP COLUMN playtime_seconds; PRAGMA user_version = 12;",
    )
    .execute(&mut connection)
    .await
    .expect("version twelve fixture");
    connection.close().await.expect("close");
    let mut connection = open_migrated(&cache).await.expect("upgrade");
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
    assert_eq!(
        scalar(&mut connection, "SELECT COUNT(*) FROM curseforge_files").await,
        0
    );
    assert_eq!(
        scalar(&mut connection, "SELECT COUNT(*) FROM modpack_indexes").await,
        1
    );
    let insert = |sha1: Option<&'static str>, md5: Option<&'static str>| {
        sqlx::query(
            "INSERT INTO curseforge_files VALUES ('/data/instances', 'Pack', 0, 'mods/a.jar',
                'https://edge.forgecdn.net/files/1/2/a.jar', ?1, ?2, 11, 1, 2, 'a.jar', 'A', 1)",
        )
        .bind(sha1)
        .bind(md5)
    };
    for (sha1, md5) in [
        (None, None),
        (Some(""), None),
        (Some("  "), Some("")),
        (None, Some(" ")),
    ] {
        assert!(
            insert(sha1, md5).execute(&mut connection).await.is_err(),
            "a file needs a non-blank SHA1 or MD5: {sha1:?} {md5:?}"
        );
    }
    insert(None, Some("5eb63bbbe01eeed093cb22bb8f5acdc3"))
        .execute(&mut connection)
        .await
        .expect("MD5 alone is enough");
    connection.close().await.expect("close");
}

#[tokio::test]
async fn version_thirteen_drops_the_title_bar_column_and_keeps_the_settings_row() {
    let (_temp, cache) = cache("version-thirteen-title-bar");
    let mut connection = open_migrated(&cache).await.expect("database");
    sqlx::raw_sql(
        "ALTER TABLE settings ADD COLUMN disable_custom_title_bar INTEGER NOT NULL DEFAULT 0
            CHECK(disable_custom_title_bar IN (0, 1));
        INSERT INTO settings (id, username, fullscreen, max_memory_mb, jvm_arguments,
            download_concurrency, write_concurrency, data_directory, disable_custom_title_bar)
            VALUES (1, 'Alex', 1, 3072, '[\"-Xss2M\"]', 4, 8, '/data', 1);
        DROP TABLE modpack_override_files; DROP TABLE instance_content_sources; ALTER TABLE instances DROP COLUMN playtime_seconds; PRAGMA user_version = 13;",
    )
    .execute(&mut connection)
    .await
    .expect("version thirteen fixture");
    connection.close().await.expect("close");
    let mut connection = open_migrated(&cache).await.expect("upgrade");
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
    assert_eq!(
        scalar(
            &mut connection,
            "SELECT COUNT(*) FROM pragma_table_info('settings') WHERE name = 'disable_custom_title_bar'"
        )
        .await,
        0
    );
    let row: (String, i64, i64, String, Option<String>) = sqlx::query_as(
        "SELECT username, fullscreen, max_memory_mb, jvm_arguments, data_directory FROM settings",
    )
    .fetch_one(&mut connection)
    .await
    .expect("preserved row");
    assert_eq!(
        row,
        (
            "Alex".to_string(),
            1,
            3072,
            "[\"-Xss2M\"]".to_string(),
            Some("/data".to_string())
        )
    );
    connection.close().await.expect("close");
}

#[tokio::test]
async fn a_copied_move_needs_a_destination() {
    let (_temp, cache) = cache("copied-needs-destination");
    let mut connection = open_migrated(&cache).await.expect("database");
    sqlx::query("INSERT INTO settings (id, username, fullscreen, max_memory_mb, jvm_arguments, download_concurrency, write_concurrency) VALUES (1, 'Steve', 0, 2048, '[]', 8, 8)")
        .execute(&mut connection)
        .await
        .expect("settings row");
    assert!(
        sqlx::query("UPDATE settings SET pending_copied = 1")
            .execute(&mut connection)
            .await
            .is_err()
    );
    sqlx::query("UPDATE settings SET pending_content_root = '/new/data', pending_copied = 1")
        .execute(&mut connection)
        .await
        .expect("copied with destination");
    connection.close().await.expect("close");
}

#[tokio::test]
async fn version_ten_adds_an_empty_settings_table_without_changing_existing_data() {
    let (_temp, cache) = cache("version-ten-settings");
    let mut connection = open_migrated(&cache).await.expect("database");
    sqlx::raw_sql("DROP TABLE settings; INSERT INTO meta VALUES ('settings-fixture', 'preserved'); DROP TABLE curseforge_files; DROP TABLE modpack_override_files; DROP TABLE instance_content_sources; ALTER TABLE instances DROP COLUMN playtime_seconds; PRAGMA user_version = 10;")
        .execute(&mut connection).await.expect("version ten fixture");
    connection.close().await.expect("close");
    let mut connection = open_migrated(&cache).await.expect("upgrade");
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
    assert_eq!(
        scalar(&mut connection, "SELECT COUNT(*) FROM settings").await,
        0
    );
    let value: String = sqlx::query_scalar("SELECT value FROM meta WHERE key = 'settings-fixture'")
        .fetch_one(&mut connection)
        .await
        .expect("preserved metadata");
    assert_eq!(value, "preserved");
    connection.close().await.expect("close");
}

#[tokio::test]
async fn version_fifteen_adds_an_empty_content_sources_table_and_keeps_existing_data() {
    let (_temp, cache) = cache("version-fifteen-content-sources");
    let mut connection = open_migrated(&cache).await.expect("database");
    sqlx::raw_sql(
        "INSERT INTO meta VALUES ('sources-fixture', 'preserved');
        DROP TABLE instance_content_sources; ALTER TABLE instances DROP COLUMN playtime_seconds; PRAGMA user_version = 15;",
    )
    .execute(&mut connection)
    .await
    .expect("version fifteen fixture");
    connection.close().await.expect("close");
    let mut connection = open_migrated(&cache).await.expect("upgrade");
    assert_eq!(scalar(&mut connection, "PRAGMA user_version").await, 17);
    assert_eq!(
        scalar(
            &mut connection,
            "SELECT COUNT(*) FROM instance_content_sources"
        )
        .await,
        0
    );
    assert_eq!(
        scalar(
            &mut connection,
            "SELECT COUNT(*) FROM meta WHERE key = 'sources-fixture' AND value = 'preserved'"
        )
        .await,
        1
    );
    connection.close().await.expect("close");
}

#[tokio::test]
async fn a_content_source_needs_a_known_store_and_identifiers() {
    let (_temp, cache) = cache("content-source-checks");
    let mut connection = open_migrated(&cache).await.expect("database");
    let insert = |source: &'static str, project: &'static str, version: &'static str| {
        sqlx::query("INSERT INTO instance_content_sources VALUES ('/instances', 'First', 'mods/a.jar', ?1, ?2, ?3, ?4)")
            .bind(source)
            .bind(project)
            .bind(version)
            .bind("a".repeat(40))
    };
    for (source, project, version) in [
        ("github", "p", "v"),
        ("modrinth", " ", "v"),
        ("modrinth", "p", ""),
    ] {
        assert!(
            insert(source, project, version)
                .execute(&mut connection)
                .await
                .is_err(),
            "{source}/{project:?}/{version:?} must be rejected"
        );
    }
    insert("curseforge", "238222", "5101366")
        .execute(&mut connection)
        .await
        .expect("valid source");
    connection.close().await.expect("close");
}
