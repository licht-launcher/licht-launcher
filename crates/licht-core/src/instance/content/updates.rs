//! Newer store versions of the content installed into an instance from Discover.

use std::future::Future;

use futures_util::{StreamExt, stream};
use reqwest::Client;
use serde::Serialize;
use ts_rs::TS;

use super::InstanceContentKind;
use super::files::instance_root;
use super::install::{fits, ready_platform};
use super::sources::{InstalledCopy, installed_copies};
use crate::modpacks::list_game_versions;
use crate::{
    CoreError, DatabaseClient, InstancePlatform, ModpackSource, ProjectKind, ProjectVersionItem,
    ProjectVersionType, Result, SharedCache,
};

/// Version lists requested at once.
const VERSION_LIST_CONCURRENCY: usize = 4;

/// A newer version of an installed file's project, ready to pass to the install
/// command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContentUpdate {
    /// The file's enabled name, as the content list shows it.
    pub name: String,
    pub kind: InstanceContentKind,
    pub source: ModpackSource,
    pub project_kind: ProjectKind,
    pub project_id: String,
    pub version_id: String,
    pub version_name: String,
}

/// The newer versions of the files installed into the instance from a store and
/// still unchanged, enabled or not. An instance that is still installing, or whose
/// Minecraft version is unknown, has none. A project whose versions cannot be read
/// is left out and logged.
pub async fn list_content_updates(
    database: &DatabaseClient,
    client: &Client,
    cache: &SharedCache,
    folder: &str,
) -> Result<Vec<ContentUpdate>> {
    let root = instance_root(cache, folder)?;
    let platform = match ready_platform(database, cache, &root).await {
        Ok(platform) => platform,
        Err(CoreError::InstancePreparing | CoreError::InstancePlatformUnknown) => {
            return Ok(Vec::new());
        }
        Err(error) => return Err(error),
    };
    let rows = database
        .instance_content_sources(&cache.instances_dir()?, folder)
        .await?;
    let copies = tokio::task::spawn_blocking(move || installed_copies(&root, rows))
        .await
        .map_err(|error| {
            std::io::Error::other(format!("content update worker failed: {error}"))
        })??;
    let game_version = platform.game_version.as_str();
    Ok(
        updates_for(copies, &platform, |source, kind, project_id| async move {
            list_game_versions(client, source, kind, &project_id, game_version).await
        })
        .await,
    )
}

/// [`list_content_updates`] for `copies`, with the store's version lists (newest
/// first) read by `versions`.
async fn updates_for<F, Fut>(
    copies: Vec<InstalledCopy>,
    platform: &InstancePlatform,
    versions: F,
) -> Vec<ContentUpdate>
where
    F: Fn(ModpackSource, ProjectKind, String) -> Fut,
    Fut: Future<Output = Result<Vec<ProjectVersionItem>>>,
{
    let versions = &versions;
    let mut updates: Vec<ContentUpdate> = stream::iter(copies)
        .map(|copy| async move {
            let source = copy.source;
            let (kind, project_kind, name) = file_kind(&source.relative_path)?;
            let name = name.to_string();
            let listed =
                match versions(source.source, project_kind, source.project_id.clone()).await {
                    Ok(listed) => listed,
                    Err(error) => {
                        tracing::warn!(
                            error = %error,
                            project_id = %source.project_id,
                            "Could not read a project's versions to check for updates"
                        );
                        return None;
                    }
                };
            let newer = newer_version(&listed, &source.version_id, project_kind, platform)?;
            Some(ContentUpdate {
                name,
                kind,
                source: source.source,
                project_kind,
                project_id: source.project_id,
                version_id: newer.id.clone(),
                version_name: newer.name.clone(),
            })
        })
        .buffer_unordered(VERSION_LIST_CONCURRENCY)
        .filter_map(std::future::ready)
        .collect()
        .await;
    updates.sort_by(|left, right| left.name.cmp(&right.name));
    updates
}

/// The kind and file name of a recorded `directory/name` path.
fn file_kind(relative_path: &str) -> Option<(InstanceContentKind, ProjectKind, &str)> {
    let (directory, name) = relative_path.split_once('/')?;
    let (kind, project_kind) = match directory {
        "mods" => (InstanceContentKind::Mods, ProjectKind::Mod),
        "resourcepacks" => (
            InstanceContentKind::ResourcePacks,
            ProjectKind::ResourcePack,
        ),
        "shaderpacks" => (InstanceContentKind::ShaderPacks, ProjectKind::Shader),
        _ => return None,
    };
    Some((kind, project_kind, name))
}

/// The newest version listed before `installed` (the list is newest first) that
/// runs on the instance and is at least as stable as the installed one. `None`
/// when the installed version is no longer listed.
fn newer_version<'a>(
    versions: &'a [ProjectVersionItem],
    installed: &str,
    kind: ProjectKind,
    platform: &InstancePlatform,
) -> Option<&'a ProjectVersionItem> {
    let position = versions
        .iter()
        .position(|version| version.id == installed)?;
    let floor = stability(versions[position].version_type);
    versions[..position].iter().find(|version| {
        stability(version.version_type) >= floor
            && fits(&version.game_versions, &version.loaders, kind, platform)
    })
}

fn stability(version_type: ProjectVersionType) -> u8 {
    match version_type {
        ProjectVersionType::Alpha => 0,
        ProjectVersionType::Beta => 1,
        ProjectVersionType::Release => 2,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::store::repositories::content_sources::ContentSource;
    use crate::{LoaderPlatform, ModpackLoader};

    fn version(id: &str, version_type: ProjectVersionType) -> ProjectVersionItem {
        ProjectVersionItem {
            id: id.into(),
            name: format!("Version {id}"),
            game_versions: vec!["1.20.1".into()],
            loaders: vec![ModpackLoader::Fabric],
            version_type,
            published_at: None,
            downloads: 0,
        }
    }

    fn release(id: &str) -> ProjectVersionItem {
        version(id, ProjectVersionType::Release)
    }

    fn platform() -> InstancePlatform {
        InstancePlatform {
            game_version: "1.20.1".into(),
            platform: LoaderPlatform::Fabric,
            loader_version: None,
        }
    }

    fn newer(versions: &[ProjectVersionItem], installed: &str) -> Option<String> {
        newer_version(versions, installed, ProjectKind::Mod, &platform())
            .map(|version| version.id.clone())
    }

    #[test]
    fn offers_the_newest_version_that_runs_on_the_instance() {
        let mut other_game = release("v4");
        other_game.game_versions = vec!["1.21".into()];
        let mut forge = release("v3");
        forge.loaders = vec![ModpackLoader::Forge];
        let versions = [other_game, forge, release("v2"), release("v1")];

        assert_eq!(newer(&versions, "v1").as_deref(), Some("v2"));
        assert_eq!(newer(&versions, "v2"), None);
    }

    #[test]
    fn never_offers_a_less_stable_channel() {
        let versions = [
            version("a3", ProjectVersionType::Alpha),
            version("b2", ProjectVersionType::Beta),
            release("r1"),
            version("b0", ProjectVersionType::Beta),
            version("a0", ProjectVersionType::Alpha),
        ];

        assert_eq!(newer(&versions, "r1"), None);
        assert_eq!(newer(&versions, "b0").as_deref(), Some("b2"));
        assert_eq!(newer(&versions, "a0").as_deref(), Some("a3"));
    }

    #[test]
    fn a_version_the_store_no_longer_lists_has_no_update() {
        assert_eq!(newer(&[release("v2")], "deleted"), None);
    }

    #[test]
    fn resource_packs_and_shaders_ignore_the_loader() {
        let mut pack = release("p2");
        pack.loaders = Vec::new();
        let versions = [pack, release("p1")];
        let found = newer_version(&versions, "p1", ProjectKind::ResourcePack, &platform());
        assert_eq!(found.map(|version| version.id.as_str()), Some("p2"));
    }

    fn copy(relative_path: &str, source: ModpackSource, project_id: &str) -> InstalledCopy {
        InstalledCopy {
            source: ContentSource {
                relative_path: relative_path.into(),
                source,
                project_id: project_id.into(),
                version_id: "v1".into(),
                sha1: "a".repeat(40),
            },
            path: PathBuf::from(relative_path),
        }
    }

    #[tokio::test]
    async fn lists_updates_by_name_and_skips_projects_that_fail() {
        let copies = vec![
            copy(
                "shaderpacks/complementary.zip",
                ModpackSource::Modrinth,
                "shader",
            ),
            copy("mods/sodium.jar", ModpackSource::Modrinth, "sodium"),
            copy("mods/broken.jar", ModpackSource::Modrinth, "broken"),
            copy("mods/current.jar", ModpackSource::Curseforge, "current"),
            copy("saves/odd.jar", ModpackSource::Modrinth, "odd"),
        ];

        let updates = updates_for(copies, &platform(), |_, kind, project_id| async move {
            match project_id.as_str() {
                "broken" => Err(CoreError::ContentVersionMismatch),
                "current" => Ok(vec![release("v1")]),
                "shader" => {
                    assert_eq!(kind, ProjectKind::Shader);
                    Ok(vec![release("v2"), release("v1")])
                }
                _ => {
                    assert_eq!(kind, ProjectKind::Mod);
                    Ok(vec![release("v2"), release("v1")])
                }
            }
        })
        .await;

        assert_eq!(
            updates,
            vec![
                ContentUpdate {
                    name: "complementary.zip".into(),
                    kind: InstanceContentKind::ShaderPacks,
                    source: ModpackSource::Modrinth,
                    project_kind: ProjectKind::Shader,
                    project_id: "shader".into(),
                    version_id: "v2".into(),
                    version_name: "Version v2".into(),
                },
                ContentUpdate {
                    name: "sodium.jar".into(),
                    kind: InstanceContentKind::Mods,
                    source: ModpackSource::Modrinth,
                    project_kind: ProjectKind::Mod,
                    project_id: "sodium".into(),
                    version_id: "v2".into(),
                    version_name: "Version v2".into(),
                },
            ]
        );
    }
}
