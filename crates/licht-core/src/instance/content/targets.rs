use serde::Serialize;
use ts_rs::TS;

use super::install::{content_kind, fits};
use crate::{
    DatabaseClient, InstanceEntry, InstancePlatform, InstancePreparationState, ProjectKind,
    ProjectVersionItem, Result, SharedCache,
};

/// An instance a project could be installed into, and whether one of its versions fits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContentTarget {
    pub folder: String,
    pub name: String,
    pub icon_path: Option<String>,
    pub status: ContentTargetStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ContentTargetStatus {
    /// The newest of the given versions that runs on the instance.
    #[serde(rename_all = "camelCase")]
    Compatible {
        version_id: String,
        version_name: String,
    },
    /// The instance is still being installed.
    Preparing,
    /// The instance's Minecraft version and loader could not be read.
    PlatformUnknown,
    /// None of the given versions runs on the instance.
    Incompatible,
}

/// Every instance in the library with the newest of `versions` (newest first) that
/// runs on it, for installing a mod, resource pack or shader.
pub async fn list_content_targets(
    database: &DatabaseClient,
    cache: &SharedCache,
    kind: ProjectKind,
    versions: &[ProjectVersionItem],
) -> Result<Vec<ContentTarget>> {
    content_kind(kind)?;
    let instances = crate::list_instances(database, &cache.instances_dir()?).await?;
    let cache = cache.clone();
    // Reading each instance's profile is blocking file I/O.
    let platforms = tokio::task::spawn_blocking(move || {
        instances
            .into_iter()
            .map(|instance| {
                let platform = match &instance.version_id {
                    Some(version_id) => crate::instance_platform(&cache, version_id)?,
                    None => None,
                };
                Ok((instance, platform))
            })
            .collect::<Result<Vec<_>>>()
    })
    .await
    .map_err(|error| std::io::Error::other(format!("content target worker failed: {error}")))??;
    Ok(platforms
        .into_iter()
        .map(|(instance, platform)| target(instance, platform.as_ref(), kind, versions))
        .collect())
}

fn target(
    instance: InstanceEntry,
    platform: Option<&InstancePlatform>,
    kind: ProjectKind,
    versions: &[ProjectVersionItem],
) -> ContentTarget {
    let preparing = instance
        .installation
        .as_ref()
        .is_some_and(|installation| installation.state != InstancePreparationState::Ready);
    let status = if preparing {
        ContentTargetStatus::Preparing
    } else if let Some(platform) = platform {
        versions
            .iter()
            .find(|version| fits(&version.game_versions, &version.loaders, kind, platform))
            .map_or(ContentTargetStatus::Incompatible, |version| {
                ContentTargetStatus::Compatible {
                    version_id: version.id.clone(),
                    version_name: version.name.clone(),
                }
            })
    } else {
        ContentTargetStatus::PlatformUnknown
    };
    ContentTarget {
        folder: instance.folder,
        name: instance.name,
        icon_path: instance.icon_path,
        status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modpacks::ProjectVersionType;
    use crate::{InstanceInstallation, InstanceSource, LoaderPlatform, ModpackLoader};

    fn instance(installation: Option<InstanceInstallation>) -> InstanceEntry {
        InstanceEntry {
            folder: "survival".into(),
            name: "Survival".into(),
            version_id: Some("fabric-loader-0.16.10-1.20.1".into()),
            installation,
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
            icon_path: Some("C:/icons/survival.png".into()),
            custom_icon: false,
        }
    }

    fn installation(state: InstancePreparationState) -> InstanceInstallation {
        InstanceInstallation {
            source: InstanceSource::Vanilla {
                game_version: "1.20.1".into(),
            },
            state,
            modpack: None,
            previous_base: None,
        }
    }

    fn version(id: &str, game_versions: &[&str], loaders: &[ModpackLoader]) -> ProjectVersionItem {
        ProjectVersionItem {
            id: id.into(),
            name: format!("Version {id}"),
            game_versions: game_versions
                .iter()
                .map(|value| value.to_string())
                .collect(),
            loaders: loaders.to_vec(),
            version_type: ProjectVersionType::Release,
            published_at: None,
            downloads: 0,
        }
    }

    fn platform(platform: LoaderPlatform) -> InstancePlatform {
        InstancePlatform {
            platform,
            game_version: "1.20.1".into(),
            loader_version: None,
        }
    }

    #[test]
    fn picks_the_newest_version_that_runs_on_the_instance() {
        let versions = [
            version("v3", &["1.21"], &[ModpackLoader::Fabric]),
            version("v2", &["1.20.1"], &[ModpackLoader::Forge]),
            version("v1", &["1.20.1"], &[ModpackLoader::Fabric]),
            version("v0", &["1.20.1"], &[ModpackLoader::Fabric]),
        ];
        let target = target(
            instance(None),
            Some(&platform(LoaderPlatform::Quilt)),
            ProjectKind::Mod,
            &versions,
        );
        assert_eq!(
            target,
            ContentTarget {
                folder: "survival".into(),
                name: "Survival".into(),
                icon_path: Some("C:/icons/survival.png".into()),
                status: ContentTargetStatus::Compatible {
                    version_id: "v1".into(),
                    version_name: "Version v1".into(),
                },
            }
        );
    }

    #[test]
    fn a_resource_pack_ignores_the_loader() {
        let versions = [version("v1", &["1.20.1"], &[])];
        let status = target(
            instance(None),
            Some(&platform(LoaderPlatform::Vanilla)),
            ProjectKind::ResourcePack,
            &versions,
        )
        .status;
        assert!(matches!(status, ContentTargetStatus::Compatible { .. }));
    }

    #[test]
    fn explains_why_an_instance_cannot_take_the_project() {
        let versions = [version("v1", &["1.20.1"], &[ModpackLoader::Forge])];
        let fabric = platform(LoaderPlatform::Fabric);
        let status = |entry: InstanceEntry, platform: Option<&InstancePlatform>| {
            target(entry, platform, ProjectKind::Mod, &versions).status
        };
        assert_eq!(
            status(instance(None), Some(&fabric)),
            ContentTargetStatus::Incompatible
        );
        assert_eq!(
            status(instance(None), None),
            ContentTargetStatus::PlatformUnknown
        );
        assert_eq!(
            status(
                instance(Some(installation(InstancePreparationState::Installing))),
                Some(&fabric)
            ),
            ContentTargetStatus::Preparing
        );
        assert_eq!(
            target(instance(None), Some(&fabric), ProjectKind::Mod, &[]).status,
            ContentTargetStatus::Incompatible
        );
    }

    #[test]
    fn a_ready_store_instance_is_a_target() {
        let versions = [version("v1", &["1.20.1"], &[ModpackLoader::Fabric])];
        let status = target(
            instance(Some(installation(InstancePreparationState::Ready))),
            Some(&platform(LoaderPlatform::Fabric)),
            ProjectKind::Mod,
            &versions,
        )
        .status;
        assert!(matches!(status, ContentTargetStatus::Compatible { .. }));
    }
}
