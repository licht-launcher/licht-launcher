use serde::Serialize;
use ts_rs::TS;

use super::install::{content_kind, fits};
use super::sources::installed_copies;
use crate::store::repositories::content_sources::ContentSource;
use crate::{
    DatabaseClient, InstanceEntry, InstancePlatform, InstancePreparationState, ModpackSource,
    ProjectKind, ProjectVersionItem, Result, SharedCache,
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
    /// The newest of the given versions that runs on the instance. `replaces` says
    /// another version of the project is installed and will be removed.
    #[serde(rename_all = "camelCase")]
    Compatible {
        version_id: String,
        version_name: String,
        replaces: bool,
    },
    /// The version that would be installed is already there.
    #[serde(rename_all = "camelCase")]
    Installed { version_name: String },
    /// The instance is still being installed.
    Preparing,
    /// The instance's Minecraft version and loader are not known.
    PlatformUnknown,
    /// The instance's profile or content could not be read.
    Unreadable,
    /// None of the given versions runs on the instance.
    Incompatible,
}

/// What an instance's files say about a project.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Inspection {
    platform: Option<InstancePlatform>,
    /// Versions of the project installed from the store and still unchanged.
    installed: Vec<String>,
}

/// Every instance in the library with the newest of `versions` (newest first) that
/// runs on it, for installing a mod, resource pack or shader of a store project.
pub async fn list_content_targets(
    database: &DatabaseClient,
    cache: &SharedCache,
    source: ModpackSource,
    kind: ProjectKind,
    project_id: &str,
    versions: &[ProjectVersionItem],
) -> Result<Vec<ContentTarget>> {
    content_kind(kind)?;
    let instances_dir = cache.instances_dir()?;
    let instances = crate::list_instances(database, &instances_dir).await?;
    let sources = database
        .project_content_sources(&instances_dir, source, project_id)
        .await?;
    let cache = cache.clone();
    // Profiles and installed files are read with blocking file I/O.
    let inspected = tokio::task::spawn_blocking(move || {
        instances
            .into_iter()
            .map(|instance| {
                let rows = sources
                    .iter()
                    .filter(|(folder, _)| *folder == instance.folder)
                    .map(|(_, row)| row.clone());
                let inspection = inspect(&cache, &instance, rows).inspect_err(|error| {
                    tracing::warn!(error = %error, "Could not read an instance for installing content");
                });
                (instance, inspection)
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|error| std::io::Error::other(format!("content target worker failed: {error}")))?;
    Ok(inspected
        .into_iter()
        .map(|(instance, inspection)| target(instance, inspection.ok().as_ref(), kind, versions))
        .collect())
}

fn inspect(
    cache: &SharedCache,
    instance: &InstanceEntry,
    rows: impl IntoIterator<Item = ContentSource>,
) -> Result<Inspection> {
    let platform = match &instance.version_id {
        Some(version_id) => crate::instance_platform(cache, version_id)?,
        None => None,
    };
    let root = cache.instance_dir(&instance.folder)?;
    let installed = installed_copies(&root, rows)?
        .into_iter()
        .map(|copy| copy.source.version_id)
        .collect();
    Ok(Inspection {
        platform,
        installed,
    })
}

/// `inspection` is `None` when the instance could not be read.
fn target(
    instance: InstanceEntry,
    inspection: Option<&Inspection>,
    kind: ProjectKind,
    versions: &[ProjectVersionItem],
) -> ContentTarget {
    let preparing = instance
        .installation
        .as_ref()
        .is_some_and(|installation| installation.state != InstancePreparationState::Ready);
    let status = match inspection {
        _ if preparing => ContentTargetStatus::Preparing,
        None => ContentTargetStatus::Unreadable,
        Some(Inspection { platform: None, .. }) => ContentTargetStatus::PlatformUnknown,
        Some(Inspection {
            platform: Some(platform),
            installed,
        }) => versions
            .iter()
            .find(|version| fits(&version.game_versions, &version.loaders, kind, platform))
            .map_or(ContentTargetStatus::Incompatible, |version| {
                if installed.contains(&version.id) {
                    ContentTargetStatus::Installed {
                        version_name: version.name.clone(),
                    }
                } else {
                    ContentTargetStatus::Compatible {
                        version_id: version.id.clone(),
                        version_name: version.name.clone(),
                        replaces: !installed.is_empty(),
                    }
                }
            }),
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
    use licht_testkit::temp::TempDir;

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
            playtime_seconds: 0,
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

    fn fabric(installed: &[&str]) -> Inspection {
        seen(LoaderPlatform::Fabric, installed)
    }

    fn seen(loader: LoaderPlatform, installed: &[&str]) -> Inspection {
        Inspection {
            platform: Some(platform(loader)),
            installed: installed.iter().map(|value| value.to_string()).collect(),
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
            Some(&seen(LoaderPlatform::Quilt, &[])),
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
                    replaces: false,
                },
            }
        );
    }

    #[test]
    fn tells_an_installed_version_from_one_it_would_replace() {
        let versions = [
            version("v2", &["1.20.1"], &[ModpackLoader::Fabric]),
            version("v1", &["1.20.1"], &[ModpackLoader::Fabric]),
        ];
        let status = |inspection: Inspection, versions: &[ProjectVersionItem]| {
            target(
                instance(None),
                Some(&inspection),
                ProjectKind::Mod,
                versions,
            )
            .status
        };
        assert_eq!(
            status(fabric(&["v2"]), &versions),
            ContentTargetStatus::Installed {
                version_name: "Version v2".into()
            }
        );
        assert_eq!(
            status(fabric(&["v1"]), &versions),
            ContentTargetStatus::Compatible {
                version_id: "v2".into(),
                version_name: "Version v2".into(),
                replaces: true,
            }
        );
        // Picking an older version on its row replaces the newer one.
        assert_eq!(
            status(fabric(&["v2"]), &versions[1..]),
            ContentTargetStatus::Compatible {
                version_id: "v1".into(),
                version_name: "Version v1".into(),
                replaces: true,
            }
        );
    }

    #[test]
    fn a_resource_pack_ignores_the_loader() {
        let versions = [version("v1", &["1.20.1"], &[])];
        let status = target(
            instance(None),
            Some(&seen(LoaderPlatform::Vanilla, &[])),
            ProjectKind::ResourcePack,
            &versions,
        )
        .status;
        assert!(matches!(status, ContentTargetStatus::Compatible { .. }));
    }

    #[test]
    fn explains_why_an_instance_cannot_take_the_project() {
        let versions = [version("v1", &["1.20.1"], &[ModpackLoader::Forge])];
        let status = |entry: InstanceEntry, inspection: Option<&Inspection>| {
            target(entry, inspection, ProjectKind::Mod, &versions).status
        };
        assert_eq!(
            status(instance(None), Some(&fabric(&[]))),
            ContentTargetStatus::Incompatible
        );
        assert_eq!(
            status(instance(None), Some(&Inspection::default())),
            ContentTargetStatus::PlatformUnknown
        );
        assert_eq!(
            status(instance(None), None),
            ContentTargetStatus::Unreadable
        );
        assert_eq!(
            status(
                instance(Some(installation(InstancePreparationState::Installing))),
                None
            ),
            ContentTargetStatus::Preparing
        );
        assert_eq!(
            target(instance(None), Some(&fabric(&[])), ProjectKind::Mod, &[]).status,
            ContentTargetStatus::Incompatible
        );
    }

    #[test]
    fn a_ready_store_instance_is_a_target() {
        let versions = [version("v1", &["1.20.1"], &[ModpackLoader::Fabric])];
        let status = target(
            instance(Some(installation(InstancePreparationState::Ready))),
            Some(&fabric(&[])),
            ProjectKind::Mod,
            &versions,
        )
        .status;
        assert!(matches!(status, ContentTargetStatus::Compatible { .. }));
    }

    #[test]
    fn an_unreadable_profile_marks_only_that_instance() {
        let temp = TempDir::new("content-target-profile");
        let cache = SharedCache::at(temp.path());
        let entry = instance(None);
        let version_id = entry.version_id.clone().expect("version id");
        let profile = cache.version_json(&version_id).expect("profile path");
        std::fs::create_dir_all(profile.parent().expect("parent")).expect("versions");
        std::fs::write(&profile, "{ not json").expect("profile");

        assert!(inspect(&cache, &entry, Vec::new()).is_err());
    }
}
