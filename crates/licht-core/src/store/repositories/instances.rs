use sqlx::{Connection, Row, SqliteConnection, sqlite::SqliteRow};

use crate::instance::persistence::validate;
use crate::{CoreError, Instance, Result};

pub(crate) struct InstanceRepository;

impl InstanceRepository {
    fn decode(row: SqliteRow) -> Result<(String, Instance)> {
        let installation: Option<String> = row.try_get("installation")?;
        let arguments: String = row.try_get("jvm_arguments")?;
        let instance = Instance {
            schema: crate::instance::SCHEMA,
            name: row.try_get("name")?,
            version_id: row.try_get("version_id")?,
            installation: installation
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .map_err(CoreError::Instance)?,
            min_memory_mb: row.try_get("min_memory_mb")?,
            max_memory_mb: row.try_get("max_memory_mb")?,
            jvm_arguments: serde_json::from_str(&arguments).map_err(CoreError::Instance)?,
            fullscreen: row.try_get("fullscreen")?,
            width: row.try_get("width")?,
            height: row.try_get("height")?,
            override_window: row.try_get("override_window")?,
            override_memory: row.try_get("override_memory")?,
            override_java: row.try_get("override_java")?,
            override_jvm_arguments: row.try_get("override_jvm_arguments")?,
            java_path: row.try_get("java_path")?,
            last_opened_at: row.try_get("last_opened_at")?,
            playtime_seconds: u64::try_from(row.try_get::<i64, _>("playtime_seconds")?)
                .map_err(|error| sqlx::Error::Decode(Box::new(error)))?,
        };
        validate(&instance)?;
        let folder: String = row.try_get("instance_folder")?;
        crate::instance::single_component(&folder)?;
        Ok((folder, instance))
    }

    pub async fn get(
        connection: &mut SqliteConnection,
        directory: &str,
        folder: &str,
    ) -> Result<Instance> {
        let row = sqlx::query(
            "SELECT * FROM instances WHERE instances_directory = ?1 AND instance_folder = ?2",
        )
        .bind(directory)
        .bind(folder)
        .fetch_optional(connection)
        .await?
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "instance profile is missing")
        })?;
        Ok(Self::decode(row)?.1)
    }

    pub async fn list(
        connection: &mut SqliteConnection,
        directory: &str,
    ) -> Result<Vec<(String, Instance)>> {
        sqlx::query(
            "SELECT * FROM instances WHERE instances_directory = ?1 ORDER BY name, instance_folder",
        )
        .bind(directory)
        .fetch_all(connection)
        .await?
        .into_iter()
        .map(Self::decode)
        .collect()
    }

    pub async fn write(
        connection: &mut SqliteConnection,
        directory: &str,
        folder: &str,
        instance: &Instance,
    ) -> Result<()> {
        validate(instance)?;
        let installation = instance
            .installation
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(CoreError::Instance)?;
        let arguments =
            serde_json::to_string(&instance.jvm_arguments).map_err(CoreError::Instance)?;
        // Playtime is set when the row is created and only `add_playtime` changes it later,
        // so a profile read before a game ended cannot write an older total back.
        sqlx::query("INSERT INTO instances (instances_directory, instance_folder, name, version_id, installation, min_memory_mb, max_memory_mb, jvm_arguments, fullscreen, width, height, override_window, override_memory, override_java, override_jvm_arguments, java_path, last_opened_at, playtime_seconds)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
            ON CONFLICT (instances_directory, instance_folder) DO UPDATE SET name = excluded.name, version_id = excluded.version_id, installation = excluded.installation, min_memory_mb = excluded.min_memory_mb, max_memory_mb = excluded.max_memory_mb, jvm_arguments = excluded.jvm_arguments, fullscreen = excluded.fullscreen, width = excluded.width, height = excluded.height, override_window = excluded.override_window, override_memory = excluded.override_memory, override_java = excluded.override_java, override_jvm_arguments = excluded.override_jvm_arguments, java_path = excluded.java_path, last_opened_at = excluded.last_opened_at")
            .bind(directory).bind(folder).bind(&instance.name).bind(&instance.version_id).bind(installation)
            .bind(instance.min_memory_mb).bind(instance.max_memory_mb).bind(arguments).bind(instance.fullscreen)
            .bind(instance.width).bind(instance.height).bind(instance.override_window).bind(instance.override_memory)
            .bind(instance.override_java).bind(instance.override_jvm_arguments).bind(&instance.java_path).bind(&instance.last_opened_at)
            .bind(seconds(instance.playtime_seconds)?)
            .execute(connection).await?;
        Ok(())
    }

    pub async fn add_playtime(
        connection: &mut SqliteConnection,
        directory: &str,
        folder: &str,
        played_seconds: u64,
    ) -> Result<()> {
        let updated = sqlx::query(
            "UPDATE instances SET playtime_seconds = playtime_seconds + ?3
            WHERE instances_directory = ?1 AND instance_folder = ?2",
        )
        .bind(directory)
        .bind(folder)
        .bind(seconds(played_seconds)?)
        .execute(connection)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "instance profile is missing",
            )
            .into());
        }
        Ok(())
    }

    pub async fn delete(
        connection: &mut SqliteConnection,
        directory: &str,
        folder: &str,
    ) -> Result<()> {
        let mut transaction = connection.begin_with("BEGIN IMMEDIATE").await?;
        super::modpacks::ModpackRepository::delete(&mut transaction, directory, folder).await?;
        super::content_sources::ContentSourceRepository::delete(
            &mut transaction,
            directory,
            folder,
        )
        .await?;
        sqlx::query(
            "DELETE FROM instances WHERE instances_directory = ?1 AND instance_folder = ?2",
        )
        .bind(directory)
        .bind(folder)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(())
    }
}

/// SQLite stores signed 64-bit integers.
fn seconds(value: u64) -> Result<i64> {
    i64::try_from(value).map_err(|error| sqlx::Error::Encode(Box::new(error)).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SharedCache;
    use crate::store::db::open_migrated;
    use licht_testkit::temp::TempDir;

    fn profile(name: &str) -> Instance {
        Instance {
            schema: crate::instance::SCHEMA,
            name: name.to_string(),
            version_id: Some("1.21.1".to_string()),
            installation: None,
            min_memory_mb: 512,
            max_memory_mb: 2048,
            jvm_arguments: Vec::new(),
            fullscreen: false,
            width: None,
            height: None,
            override_window: false,
            override_memory: false,
            override_java: false,
            override_jvm_arguments: false,
            java_path: None,
            last_opened_at: None,
            playtime_seconds: 0,
        }
    }

    #[tokio::test]
    async fn a_profile_read_before_a_session_does_not_overwrite_its_playtime() {
        let temp = TempDir::new("instance-repository-playtime");
        let cache = SharedCache::at(temp.path());
        let mut connection = open_migrated(&cache).await.expect("database");
        InstanceRepository::write(&mut connection, "instances", "world", &profile("World"))
            .await
            .expect("create");
        let mut stale = InstanceRepository::get(&mut connection, "instances", "world")
            .await
            .expect("read before playing");

        InstanceRepository::add_playtime(&mut connection, "instances", "world", 300)
            .await
            .expect("session");
        stale.name = "Renamed".to_string();
        InstanceRepository::write(&mut connection, "instances", "world", &stale)
            .await
            .expect("stale write");

        let stored = InstanceRepository::get(&mut connection, "instances", "world")
            .await
            .expect("reload");
        assert_eq!(stored.name, "Renamed");
        assert_eq!(stored.playtime_seconds, 300);
    }

    #[tokio::test]
    async fn adding_playtime_to_a_missing_profile_is_not_found() {
        let temp = TempDir::new("instance-repository-playtime-missing");
        let cache = SharedCache::at(temp.path());
        let mut connection = open_migrated(&cache).await.expect("database");

        let result =
            InstanceRepository::add_playtime(&mut connection, "instances", "gone", 5).await;

        assert!(
            matches!(&result, Err(CoreError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound),
            "unexpected result {result:?}"
        );
    }
}
