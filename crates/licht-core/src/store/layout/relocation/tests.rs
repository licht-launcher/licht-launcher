use std::fs;

use super::{DirectoryState, PendingMove, write_state};
use crate::store::db::Database;
use crate::store::layout::progress::{StartupPhase, StartupReporter};
use crate::store::layout::{initialize_at, tests::fixture};
use crate::{CoreError, Result, SharedCache};

async fn write_checkpoint(home: &SharedCache, state: &DirectoryState) -> Result<()> {
    let database = Database::open(home).await?;
    let written = write_state(&database, state).await;
    database.close().await;
    written
}

async fn apply(home: &SharedCache, reporter: &StartupReporter) -> Result<()> {
    let database = Database::open(home).await?;
    let applied = super::apply(&database, reporter).await;
    database.close().await;
    applied
}

async fn apply_with(
    home: &SharedCache,
    reporter: &StartupReporter,
    free_space: impl Fn(&std::path::Path) -> Result<u64>,
) -> Result<()> {
    let database = Database::open(home).await?;
    let applied = super::apply_with(&database, reporter, free_space).await;
    database.close().await;
    applied
}

#[tokio::test]
async fn changing_directory_moves_content_after_restart_and_keeps_the_profile() {
    let (_temp, legacy, home) = fixture("relocation");
    initialize_at(&legacy, &home).await.expect("initialize");
    let source = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("source");
    fs::create_dir_all(source.root().join("runtime")).expect("runtime");
    let java = source.root().join("runtime/java");
    fs::write(&java, b"java").expect("java");
    let mut permissions = fs::metadata(&java).expect("Java metadata").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&java, permissions).expect("read-only runtime file");
    let instance = source.instance_dir("Survival").expect("instance");
    fs::create_dir_all(instance.join("saves")).expect("saves");
    fs::write(instance.join("saves/level.dat"), b"world").expect("world");
    fs::write(instance.join("saves/instance.json"), b"user content")
        .expect("unrelated JSON filename");
    fs::write(
        instance.join("instance.json"),
        serde_json::to_vec(&serde_json::json!({"javaPath": java})).expect("legacy profile"),
    )
    .expect("legacy profile file");
    fs::create_dir_all(source.cache_dir().expect("cache").join("icons")).expect("icons");
    fs::write(
        source.cache_dir().expect("cache").join("icons/one.png"),
        b"icon",
    )
    .expect("icon");
    let service =
        crate::DatabaseService::start(crate::Database::open(&home).await.expect("database"))
            .await
            .expect("service");
    let registered = crate::create_instance(
        &service.client(),
        &source.instances_dir().expect("instances"),
        "Registered",
        "1.21",
        &crate::global_launch(
            &crate::settings::load_settings_at(&home)
                .await
                .expect("settings"),
        ),
    )
    .await
    .expect("registered instance");
    let mut profile = crate::load_instance(
        &service.client(),
        &source.instance_dir(&registered.folder).expect("instance"),
    )
    .await
    .expect("profile");
    profile.java_path = Some(java.display().to_string());
    service
        .client()
        .write_instance_profile(
            &source.instance_dir(&registered.folder).expect("instance"),
            &profile,
        )
        .await
        .expect("Java override");
    let job = service
        .client()
        .create_pending_download_job(
            &source,
            "Survival",
            Some("1.21"),
            crate::DownloadJobOperation::Install,
        )
        .await
        .expect("job");
    service
        .client()
        .register_download_artifacts(&source, &job.id, std::slice::from_ref(&java))
        .await
        .expect("artifact");
    service.shutdown().await.expect("shutdown");
    let mut connection = super::super::db::open_migrated(&home)
        .await
        .expect("database");
    sqlx::query("INSERT INTO native_generations VALUES (?1, '1.21', 'fingerprint', 'generation')")
        .bind(source.root().to_str().expect("source path"))
        .execute(&mut connection)
        .await
        .expect("native generation");
    sqlx::query(
        "INSERT INTO native_outputs VALUES (?1, '1.21', 'fingerprint', 'native.dll', 4, '0')",
    )
    .bind(source.root().to_str().expect("source path"))
    .execute(&mut connection)
    .await
    .expect("native output");
    let instances = source.instances_dir().expect("instances");
    sqlx::query("INSERT INTO modpack_indexes (instances_directory, instance_folder, name) VALUES (?1, ?2, 'Pack')")
        .bind(instances.to_str().expect("instances path")).bind(&registered.folder)
        .execute(&mut connection).await.expect("modpack index");
    sqlx::query("INSERT INTO modpack_dependencies VALUES (?1, ?2, 'minecraft', '1.21')")
        .bind(instances.to_str().expect("instances path"))
        .bind(&registered.folder)
        .execute(&mut connection)
        .await
        .expect("modpack dependency");
    sqlx::query("INSERT INTO curseforge_files VALUES (?1, ?2, 0, 'mods/a.jar', 'https://edge.forgecdn.net/files/1/2/a.jar', NULL, '5eb63bbbe01eeed093cb22bb8f5acdc3', 11, 1, 2, 'a.jar', 'A', 1)")
        .bind(instances.to_str().expect("instances path"))
        .bind(&registered.folder)
        .execute(&mut connection)
        .await
        .expect("CurseForge file");
    sqlx::query("INSERT INTO modpack_override_files VALUES (?1, ?2, 'resourcepacks/pack.zip')")
        .bind(instances.to_str().expect("instances path"))
        .bind(&registered.folder)
        .execute(&mut connection)
        .await
        .expect("override file");
    sqlx::query("INSERT INTO instance_content_sources VALUES (?1, ?2, 'mods/sodium.jar', 'modrinth', 'AANobbMI', 'v1', ?3)")
        .bind(instances.to_str().expect("instances path"))
        .bind(&registered.folder)
        .bind("a".repeat(40))
        .execute(&mut connection)
        .await
        .expect("content source");
    use sqlx::Connection;
    connection.close().await.expect("close");
    let mut settings = crate::settings::load_settings_at(&home)
        .await
        .expect("settings");
    settings.java21 = Some(java.to_string_lossy().into_owned());
    settings.data_directory = Some(
        home.root()
            .parent()
            .expect("parent")
            .join("chosen")
            .display()
            .to_string(),
    );
    crate::settings::testing::save_settings_at(&home, &settings)
        .await
        .expect("save destination");
    assert!(java.exists(), "saving must not move live files");
    initialize_at(&legacy, &home)
        .await
        .expect("move on restart");
    let target = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("target");
    assert_eq!(
        fs::read(target.root().join("runtime/java")).expect("moved java"),
        b"java"
    );
    assert!(
        fs::metadata(target.root().join("runtime/java"))
            .expect("moved metadata")
            .permissions()
            .readonly()
    );
    assert_eq!(
        fs::read(
            target
                .instance_dir("Survival")
                .expect("instance")
                .join("saves/level.dat")
        )
        .expect("world"),
        b"world"
    );
    assert!(
        target
            .cache_dir()
            .expect("cache")
            .join("icons/one.png")
            .exists()
    );
    assert!(!java.exists());
    assert!(!instance.exists());
    let legacy_profile: serde_json::Value = serde_json::from_slice(
        &fs::read(
            target
                .instance_dir("Survival")
                .expect("instance")
                .join("instance.json"),
        )
        .expect("moved legacy profile"),
    )
    .expect("profile JSON");
    assert_eq!(
        legacy_profile["javaPath"],
        target.root().join("runtime/java").display().to_string()
    );
    assert!(home.root().join("settings.json").is_file());
    assert!(super::super::db::db_path(&home).is_file());
    assert_eq!(
        crate::settings::load_settings_at(&home)
            .await
            .expect("settings")
            .java21,
        Some(target.root().join("runtime/java").display().to_string())
    );
    let service =
        crate::DatabaseService::start(crate::Database::open(&home).await.expect("database"))
            .await
            .expect("reopen");
    assert_eq!(
        service
            .client()
            .list_download_jobs(&target)
            .await
            .expect("jobs")
            .len(),
        1
    );
    let entries = crate::list_instances(
        &service.client(),
        &target.instances_dir().expect("instances"),
    )
    .await
    .expect("registered instances");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "Registered");
    assert_eq!(
        entries[0].java_path,
        Some(target.root().join("runtime/java").display().to_string())
    );
    service.shutdown().await.expect("shutdown");
    let mut connection = super::super::db::open_migrated(&home)
        .await
        .expect("database");
    let artifact: String =
        sqlx::query_scalar("SELECT path FROM download_job_artifacts WHERE job_id = ?1")
            .bind(&job.id)
            .fetch_one(&mut connection)
            .await
            .expect("artifact path");
    assert_eq!(
        std::path::PathBuf::from(artifact),
        target.root().join("runtime/java")
    );
    let native_directory: String = sqlx::query_scalar("SELECT data_directory FROM native_outputs")
        .fetch_one(&mut connection)
        .await
        .expect("native scope");
    assert_eq!(std::path::PathBuf::from(native_directory), target.root());
    let modpack_directory: String =
        sqlx::query_scalar("SELECT instances_directory FROM modpack_dependencies")
            .fetch_one(&mut connection)
            .await
            .expect("modpack scope");
    assert_eq!(
        std::path::PathBuf::from(modpack_directory),
        target.instances_dir().expect("instances")
    );
    let override_directory: String =
        sqlx::query_scalar("SELECT instances_directory FROM modpack_override_files")
            .fetch_one(&mut connection)
            .await
            .expect("override scope");
    assert_eq!(
        std::path::PathBuf::from(override_directory),
        target.instances_dir().expect("instances")
    );
    let curseforge_directory: String =
        sqlx::query_scalar("SELECT instances_directory FROM curseforge_files")
            .fetch_one(&mut connection)
            .await
            .expect("CurseForge scope");
    assert_eq!(
        std::path::PathBuf::from(curseforge_directory),
        target.instances_dir().expect("instances")
    );
    let source_directory: String =
        sqlx::query_scalar("SELECT instances_directory FROM instance_content_sources")
            .fetch_one(&mut connection)
            .await
            .expect("content source scope");
    assert_eq!(
        std::path::PathBuf::from(source_directory),
        target.instances_dir().expect("instances")
    );
    let foreign_key_errors = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(&mut connection)
        .await
        .expect("foreign keys");
    assert!(foreign_key_errors.is_empty());
    connection.close().await.expect("close");
    initialize_at(&legacy, &home)
        .await
        .expect("idempotent restart");
}

async fn stored_roots(home: &SharedCache) -> (Option<String>, Option<String>, bool) {
    let mut connection = super::super::db::open_migrated(home)
        .await
        .expect("database");
    let roots = sqlx::query_as(
        "SELECT active_content_root, pending_content_root, pending_copied FROM settings",
    )
    .fetch_one(&mut connection)
    .await
    .expect("stored roots");
    use sqlx::Connection;
    connection.close().await.expect("close");
    roots
}

#[tokio::test]
async fn content_roots_live_in_the_settings_row() {
    let (_temp, legacy, home) = fixture("relocation-state");
    initialize_at(&legacy, &home).await.expect("initialize");
    let game = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("game");
    assert_eq!(
        stored_roots(&home).await,
        (Some(game.root().display().to_string()), None, false)
    );
    let mut connection = super::super::db::open_migrated(&home)
        .await
        .expect("database");
    let legacy_state: Option<String> =
        sqlx::query_scalar("SELECT value FROM meta WHERE key = 'content_directory_state'")
            .fetch_optional(&mut connection)
            .await
            .expect("meta");
    use sqlx::Connection;
    connection.close().await.expect("close");
    assert!(legacy_state.is_none());
}

#[tokio::test]
async fn a_row_from_before_content_roots_adopts_the_current_directory() {
    let (_temp, legacy, home) = fixture("relocation-state-upgrade");
    initialize_at(&legacy, &home).await.expect("initialize");
    let game = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("game");
    fs::write(game.root().join("file"), b"original").expect("file");
    // Rows written before schema 12 have no content roots yet.
    let mut connection = super::super::db::open_migrated(&home)
        .await
        .expect("database");
    sqlx::query("UPDATE settings SET active_content_root = NULL, pending_content_root = NULL, pending_copied = 0")
        .execute(&mut connection)
        .await
        .expect("clear roots");
    use sqlx::Connection;
    connection.close().await.expect("close");
    initialize_at(&legacy, &home).await.expect("upgrade");
    assert_eq!(
        stored_roots(&home).await,
        (Some(game.root().display().to_string()), None, false)
    );
    assert_eq!(
        fs::read(game.root().join("file")).expect("content stays"),
        b"original"
    );
}

#[tokio::test]
async fn saving_settings_keeps_the_move_checkpoint() {
    let (_temp, legacy, home) = fixture("relocation-state-save");
    initialize_at(&legacy, &home).await.expect("initialize");
    let source = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("source");
    let destination = home.root().parent().expect("parent").join("chosen/data");
    write_checkpoint(
        &home,
        &DirectoryState {
            active: source.root().to_path_buf(),
            pending: Some(PendingMove {
                destination: destination.clone(),
                copied: true,
            }),
        },
    )
    .await
    .expect("checkpoint");
    let mut settings = crate::settings::load_settings_at(&home)
        .await
        .expect("settings");
    settings.username = "Alex".to_string();
    crate::settings::testing::save_settings_at(&home, &settings)
        .await
        .expect("save settings");
    assert_eq!(
        stored_roots(&home).await,
        (
            Some(source.root().display().to_string()),
            Some(destination.display().to_string()),
            true
        )
    );
}

#[tokio::test]
async fn a_copied_move_finishes_after_its_source_was_cleaned() {
    for copied in [false, true] {
        let (_temp, legacy, home) = fixture(&format!("relocation-state-pending-{copied}"));
        initialize_at(&legacy, &home).await.expect("initialize");
        let source = crate::settings::testing::game_cache_at(&home)
            .await
            .expect("source");
        fs::write(source.root().join("file"), b"original").expect("file");
        let mut settings = crate::settings::load_settings_at(&home)
            .await
            .expect("settings");
        settings.data_directory = Some(
            home.root()
                .parent()
                .expect("parent")
                .join("chosen")
                .display()
                .to_string(),
        );
        crate::settings::testing::save_settings_at(&home, &settings)
            .await
            .expect("save destination");
        let target = crate::settings::testing::game_cache_at(&home)
            .await
            .expect("target");
        if copied {
            // The copy finished and cleanup already removed the source; only the
            // stored `copied` flag lets startup finish instead of failing.
            fs::create_dir_all(target.root()).expect("target");
            fs::write(target.root().join("file"), b"original").expect("copied file");
            fs::remove_dir_all(source.root()).expect("cleaned source");
        }
        write_checkpoint(
            &home,
            &DirectoryState {
                active: source.root().to_path_buf(),
                pending: Some(PendingMove {
                    destination: target.root().to_path_buf(),
                    copied,
                }),
            },
        )
        .await
        .expect("checkpoint");
        initialize_at(&legacy, &home).await.expect("finish move");
        assert_eq!(
            fs::read(target.root().join("file")).expect("moved file"),
            b"original"
        );
        assert!(!source.root().exists());
        assert_eq!(
            stored_roots(&home).await,
            (Some(target.root().display().to_string()), None, false)
        );
    }
}

#[tokio::test]
async fn interrupted_copy_resumes_without_overwriting_different_files() {
    let (_temp, legacy, home) = fixture("relocation-interrupted");
    initialize_at(&legacy, &home).await.expect("initialize");
    let source = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("source");
    fs::write(source.root().join("file"), b"original").expect("file");
    let mut settings = crate::settings::load_settings_at(&home)
        .await
        .expect("settings");
    settings.data_directory = Some(
        home.root()
            .parent()
            .expect("parent")
            .join("chosen")
            .display()
            .to_string(),
    );
    crate::settings::testing::save_settings_at(&home, &settings)
        .await
        .expect("save");
    let interrupted = StartupReporter::new(|progress| {
        if progress.phase == StartupPhase::MigratingDatabase {
            return Err(std::io::Error::other("simulated shutdown after copying").into());
        }
        Ok(())
    });
    assert!(apply(&home, &interrupted).await.is_err());
    let target = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("target");
    assert!(source.root().join("file").exists());
    assert!(target.root().join("file").exists());
    initialize_at(&legacy, &home).await.expect("resume");
    assert_eq!(
        fs::read(target.root().join("file")).expect("target"),
        b"original"
    );
    assert!(!source.root().exists());
}

#[tokio::test]
async fn interrupted_cleanup_preserves_changed_source_and_resumes_after_resolution() {
    let (_temp, legacy, home) = fixture("relocation-cleanup");
    initialize_at(&legacy, &home).await.expect("initialize");
    let source = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("source");
    fs::write(source.root().join("file"), b"original").expect("source");
    let mut settings = crate::settings::load_settings_at(&home)
        .await
        .expect("settings");
    settings.data_directory = Some(
        home.root()
            .parent()
            .expect("parent")
            .join("chosen")
            .display()
            .to_string(),
    );
    crate::settings::testing::save_settings_at(&home, &settings)
        .await
        .expect("save");
    let target = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("target");
    fs::create_dir_all(target.root()).expect("target");
    fs::write(target.root().join("file"), b"older copy").expect("interrupted copy");
    write_checkpoint(
        &home,
        &DirectoryState {
            active: source.root().to_path_buf(),
            pending: Some(PendingMove {
                destination: target.root().to_path_buf(),
                copied: true,
            }),
        },
    )
    .await
    .expect("copied checkpoint");
    assert!(initialize_at(&legacy, &home).await.is_err());
    assert_eq!(
        fs::read(source.root().join("file")).expect("preserved"),
        b"original"
    );
    fs::write(target.root().join("file"), b"original").expect("resolve");
    // A prior cleanup may already have removed an entire source subtree.
    fs::remove_dir(source.instances_dir().expect("instances")).expect("partial cleanup");
    initialize_at(&legacy, &home).await.expect("resume cleanup");
    assert!(!source.root().exists());
}

#[tokio::test]
async fn rejects_overlapping_roots_and_unavailable_previous_directories() {
    for (name, unavailable) in [("nested", false), ("missing", true)] {
        let (_temp, legacy, home) = fixture(name);
        initialize_at(&legacy, &home).await.expect("initialize");
        let source = crate::settings::testing::game_cache_at(&home)
            .await
            .expect("source");
        let mut settings = crate::settings::load_settings_at(&home)
            .await
            .expect("settings");
        let parent = if unavailable {
            fs::remove_dir(source.root()).expect("simulate disconnected source");
            home.root().parent().expect("parent").join("chosen")
        } else {
            source.root().join("nested")
        };
        settings.data_directory = Some(parent.display().to_string());
        crate::settings::testing::save_settings_at(&home, &settings)
            .await
            .expect("save");
        assert!(initialize_at(&legacy, &home).await.is_err());
        assert!(home.root().join("settings.json").is_file());
        if !unavailable {
            assert!(!source.root().join("nested").exists());
            settings.data_directory = None;
            crate::settings::testing::save_settings_at(&home, &settings)
                .await
                .expect("restore previous choice");
            initialize_at(&legacy, &home)
                .await
                .expect("cancel invalid move");
        }
    }
}

#[tokio::test]
async fn isolated_profile_does_not_import_legacy_settings_or_data() {
    let (_temp, legacy, default_home) = fixture("isolated");
    let mut settings = crate::settings::load_settings_at(&legacy)
        .await
        .expect("settings");
    settings.username = "LegacyPlayer".to_string();
    crate::settings::testing::save_settings_at(&legacy, &settings)
        .await
        .expect("legacy settings");
    let isolated = SharedCache::at(
        default_home
            .root()
            .parent()
            .expect("parent")
            .join("isolated"),
    );
    super::super::initialize_at_with_progress(None, &isolated, &StartupReporter::default())
        .await
        .expect("isolated startup");
    assert_eq!(
        crate::settings::load_settings_at(&isolated)
            .await
            .expect("isolated settings")
            .username,
        "Steve"
    );
    assert!(!default_home.root().exists());
    assert_eq!(
        crate::settings::load_settings_at(&legacy)
            .await
            .expect("legacy unchanged")
            .username,
        "LegacyPlayer"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn source_links_are_rejected_without_touching_external_files() {
    let (_temp, legacy, home) = fixture("relocation-link");
    initialize_at(&legacy, &home).await.expect("initialize");
    let source = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("source");
    let external = home.root().parent().expect("parent").join("external");
    fs::write(&external, b"external data").expect("external");
    std::os::unix::fs::symlink(&external, source.root().join("linked")).expect("link");
    let mut settings = crate::settings::load_settings_at(&home)
        .await
        .expect("settings");
    settings.data_directory = Some(
        home.root()
            .parent()
            .expect("parent")
            .join("chosen")
            .display()
            .to_string(),
    );
    crate::settings::testing::save_settings_at(&home, &settings)
        .await
        .expect("save");
    assert!(initialize_at(&legacy, &home).await.is_err());
    assert_eq!(
        fs::read(external).expect("external preserved"),
        b"external data"
    );
    assert!(
        fs::symlink_metadata(source.root().join("linked"))
            .expect("source link")
            .file_type()
            .is_symlink()
    );
}

#[tokio::test]
async fn conflicting_destination_preserves_files_and_can_be_retried() {
    let (_temp, legacy, home) = fixture("relocation-conflict");
    initialize_at(&legacy, &home).await.expect("initialize");
    let source = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("source");
    fs::write(source.root().join("file"), b"original").expect("source");
    let mut settings = crate::settings::load_settings_at(&home)
        .await
        .expect("settings");
    settings.data_directory = Some(
        home.root()
            .parent()
            .expect("parent")
            .join("chosen")
            .display()
            .to_string(),
    );
    crate::settings::testing::save_settings_at(&home, &settings)
        .await
        .expect("save");
    let target = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("target");
    fs::create_dir_all(target.root()).expect("target");
    fs::write(target.root().join("file"), b"different").expect("conflict");
    assert!(initialize_at(&legacy, &home).await.is_err());
    assert_eq!(
        fs::read(source.root().join("file")).expect("source preserved"),
        b"original"
    );
    assert_eq!(
        fs::read(target.root().join("file")).expect("target preserved"),
        b"different"
    );
    fs::remove_file(target.root().join("file")).expect("resolve conflict");
    initialize_at(&legacy, &home).await.expect("retry");
    assert_eq!(
        fs::read(target.root().join("file")).expect("copied"),
        b"original"
    );
    assert!(!source.root().join("file").exists());
    settings.data_directory = None;
    crate::settings::testing::save_settings_at(&home, &settings)
        .await
        .expect("choose default again");
    initialize_at(&legacy, &home).await.expect("move back");
    assert_eq!(
        fs::read(source.root().join("file")).expect("moved back"),
        b"original"
    );
}

async fn choose_sibling_directory(home: &SharedCache) -> SharedCache {
    let mut settings = crate::settings::load_settings_at(home)
        .await
        .expect("settings");
    settings.data_directory = Some(
        home.root()
            .parent()
            .expect("parent")
            .join("chosen")
            .display()
            .to_string(),
    );
    crate::settings::testing::save_settings_at(home, &settings)
        .await
        .expect("save");
    crate::settings::testing::game_cache_at(home)
        .await
        .expect("target")
}

#[tokio::test]
async fn a_destination_without_room_refuses_the_move_and_keeps_the_checkpoint() {
    let (_temp, legacy, home) = fixture("relocation-no-space");
    initialize_at(&legacy, &home).await.expect("initialize");
    let source = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("source");
    fs::write(source.root().join("file"), vec![7; 4096]).expect("source");
    let target = choose_sibling_directory(&home).await;
    let error = apply_with(&home, &StartupReporter::default(), |_| Ok(4096))
        .await
        .expect_err("not enough room");
    let CoreError::InsufficientSpace {
        required,
        available,
    } = error
    else {
        panic!("unexpected error: {error}");
    };
    assert!(required >= 4096 + super::FREE_SPACE_HEADROOM);
    assert_eq!(available, 4096);
    assert_eq!(
        fs::read(source.root().join("file")).expect("source preserved"),
        vec![7; 4096]
    );
    assert!(!target.root().exists());
    let source_root = source.root().display().to_string();
    let (active, _, copied) = stored_roots(&home).await;
    assert_eq!(active.as_deref(), Some(source_root.as_str()));
    assert!(!copied);
    let mut settings = crate::settings::load_settings_at(&home)
        .await
        .expect("settings");
    settings.data_directory = None;
    crate::settings::testing::save_settings_at(&home, &settings)
        .await
        .expect("restore previous choice");
    initialize_at(&legacy, &home).await.expect("cancel move");
    assert_eq!(stored_roots(&home).await, (Some(source_root), None, false));
}

#[tokio::test]
async fn files_already_at_the_destination_do_not_count_toward_the_space_check() {
    let (_temp, legacy, home) = fixture("relocation-resume-space");
    initialize_at(&legacy, &home).await.expect("initialize");
    let source = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("source");
    let copied = vec![1; 1024 * 1024];
    fs::write(source.root().join("copied"), &copied).expect("copied source");
    fs::write(source.root().join("missing"), vec![2; 512]).expect("missing source");
    let target = choose_sibling_directory(&home).await;
    fs::create_dir_all(target.root()).expect("target");
    fs::write(target.root().join("copied"), &copied).expect("interrupted copy");
    let error = apply_with(&home, &StartupReporter::default(), |_| Ok(0))
        .await
        .expect_err("not enough room");
    let CoreError::InsufficientSpace { required, .. } = error else {
        panic!("unexpected error: {error}");
    };
    assert!(required >= 512 + super::FREE_SPACE_HEADROOM);
    assert!(required < copied.len() as u64 + super::FREE_SPACE_HEADROOM);
    apply_with(&home, &StartupReporter::default(), move |_| Ok(required))
        .await
        .expect("exactly enough room");
    assert_eq!(
        fs::read(target.root().join("missing")).expect("moved"),
        vec![2; 512]
    );
    assert!(!source.root().exists());
}

#[tokio::test]
async fn an_unknown_destination_volume_does_not_block_the_move() {
    let (_temp, legacy, home) = fixture("relocation-unknown-volume");
    initialize_at(&legacy, &home).await.expect("initialize");
    let source = crate::settings::testing::game_cache_at(&home)
        .await
        .expect("source");
    fs::write(source.root().join("file"), b"original").expect("source");
    let target = choose_sibling_directory(&home).await;
    apply_with(&home, &StartupReporter::default(), |_| {
        Err(CoreError::StorageUnavailable)
    })
    .await
    .expect("move without a free-space reading");
    assert_eq!(
        fs::read(target.root().join("file")).expect("moved"),
        b"original"
    );
}
