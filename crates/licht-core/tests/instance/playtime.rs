use std::time::Duration;

use super::*;
use crate::open_migrated;
use licht_core::{SharedCache, record_playtime};
use sqlx::Connection;

fn launch_settings() -> InstanceSettings {
    InstanceSettings {
        override_window: false,
        override_memory: true,
        override_java: false,
        override_jvm_arguments: false,
        java_path: None,
        max_memory_mb: 4096,
        jvm_arguments: Vec::new(),
        fullscreen: false,
        width: None,
        height: None,
    }
}

#[tokio::test]
async fn playtime_adds_up_across_sessions_and_survives_a_restart() {
    let temp = scratch("playtime-sessions");
    let root = temp.path().to_path_buf();
    let instances = root.join("instances");
    let service = database(&root).await;
    let client = service.client();
    let created = create_instance(&client, &instances, "Survival", "1.21.1", &plain_template())
        .await
        .expect("create");
    assert_eq!(created.playtime_seconds, 0);

    record_playtime(
        &client,
        &instances,
        &created.folder,
        Duration::from_secs(90),
    )
    .await
    .expect("first session");
    record_playtime(
        &client,
        &instances,
        &created.folder,
        Duration::from_millis(30_900),
    )
    .await
    .expect("second session");
    service.shutdown().await.expect("shutdown");

    let service = database(&root).await;
    let listed = list_instances(&service.client(), &instances)
        .await
        .expect("list");
    service.shutdown().await.expect("shutdown");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].playtime_seconds, 120);
}

#[tokio::test]
async fn profile_edits_keep_playtime_and_a_duplicate_starts_at_zero() {
    let temp = scratch("playtime-edits");
    let root = temp.path().to_path_buf();
    let instances = root.join("instances");
    let service = database(&root).await;
    let client = service.client();
    let created = create_instance(&client, &instances, "Creative", "1.21.1", &plain_template())
        .await
        .expect("create");
    record_playtime(
        &client,
        &instances,
        &created.folder,
        Duration::from_secs(600),
    )
    .await
    .expect("session");

    touch_last_opened(&client, &instances, &created.folder)
        .await
        .expect("touch");
    update_instance(&client, &instances, &created.folder, &launch_settings())
        .await
        .expect("settings");
    let renamed = rename_instance(&client, &instances, &created.folder, "Creative World")
        .await
        .expect("rename");
    assert_eq!(renamed.playtime_seconds, 600);

    let copy = duplicate_instance(&client, &instances, &renamed.folder, "Creative Copy")
        .await
        .expect("duplicate");
    assert_eq!(copy.playtime_seconds, 0);
    let original = load_instance(&client, &instances.join(&renamed.folder))
        .await
        .expect("reload");
    service.shutdown().await.expect("shutdown");
    assert_eq!(original.playtime_seconds, 600);
}

#[tokio::test]
async fn profiles_from_version_sixteen_start_with_no_playtime() {
    let temp = scratch("playtime-migration");
    let root = temp.path().to_path_buf();
    let instances = root.join("instances");
    let cache = SharedCache::at(&root);
    let service = database(&root).await;
    let created = create_instance(
        &service.client(),
        &instances,
        "Legacy",
        "1.20.1",
        &plain_template(),
    )
    .await
    .expect("create");
    service.shutdown().await.expect("shutdown");
    let mut connection = open_migrated(&cache).await.expect("database");
    sqlx::raw_sql("ALTER TABLE instances DROP COLUMN playtime_seconds; PRAGMA user_version = 16;")
        .execute(&mut connection)
        .await
        .expect("version sixteen fixture");
    connection.close().await.expect("close");

    let service = database(&root).await;
    let client = service.client();
    let migrated = load_instance(&client, &instances.join(&created.folder))
        .await
        .expect("load");
    assert_eq!(migrated.name, "Legacy");
    assert_eq!(migrated.playtime_seconds, 0);
    record_playtime(&client, &instances, &created.folder, Duration::from_secs(5))
        .await
        .expect("session after migration");
    let listed = list_instances(&client, &instances).await.expect("list");
    service.shutdown().await.expect("shutdown");
    assert_eq!(listed[0].playtime_seconds, 5);
}

#[tokio::test]
async fn recording_playtime_needs_a_registered_instance() {
    let temp = scratch("playtime-missing");
    let root = temp.path().to_path_buf();
    let instances = root.join("instances");
    fs::create_dir_all(instances.join("Unregistered")).expect("folder without a profile");
    let service = database(&root).await;
    let client = service.client();
    let played = Duration::from_secs(10);

    let missing_folder = record_playtime(&client, &instances, "Gone", played).await;
    let missing_profile = record_playtime(&client, &instances, "Unregistered", played).await;
    let escaping = record_playtime(&client, &instances, "../outside", played).await;
    service.shutdown().await.expect("shutdown");

    assert!(
        matches!(&missing_folder, Err(CoreError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound),
        "unexpected result {missing_folder:?}"
    );
    assert!(
        matches!(&missing_profile, Err(CoreError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound),
        "unexpected result {missing_profile:?}"
    );
    assert!(escaping.is_err());
}
