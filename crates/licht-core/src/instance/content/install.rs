use reqwest::Client;

use super::InstanceContentKind;
use super::files::{DISABLED_SUFFIX, content_directory, content_file, instance_root};
use crate::modpacks::content_file::{ContentFile, place_content_file, resolve_content_file};
use crate::path_component::path_component_safe;
use crate::store::repositories::content_sources::ContentSource;
use crate::{
    CoreError, DatabaseClient, InstancePlatform, InstancePreparationState, LoaderPlatform,
    ModpackLoader, ModpackSource, ProjectKind, Result, SharedCache,
};

/// The store version to install into an instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentVersion {
    pub source: ModpackSource,
    pub kind: ProjectKind,
    pub project_id: String,
    pub version_id: String,
}

/// Installs the file of a store version into the instance's mods, resource packs or
/// shaders folder and records where it came from. The version must support the
/// instance's Minecraft version and, for a mod, its loader.
pub async fn install_content_version(
    database: &DatabaseClient,
    client: &Client,
    cache: &SharedCache,
    folder: &str,
    version: &ContentVersion,
) -> Result<()> {
    let kind = content_kind(version.kind)?;
    let root = instance_root(cache, folder)?;
    let platform = ready_platform(database, cache, &root).await?;
    let file = resolve_content_file(
        client,
        version.source,
        version.kind,
        &version.project_id,
        &version.version_id,
    )
    .await?;
    ensure_compatible(&file, version.kind, &platform)?;
    let name = &file.file_name;
    if !path_component_safe(name) || name.ends_with(DISABLED_SUFFIX) {
        return Err(CoreError::CachePath);
    }
    let directory = content_directory(kind);
    let destination = content_file(&root, directory, name)?;
    // The disabled copy would be listed under the same name as the new file.
    let disabled = content_file(&root, directory, &format!("{name}{DISABLED_SUFFIX}"))?;
    if tokio::fs::try_exists(&disabled).await? {
        return Err(CoreError::ContentFileExists { name: name.clone() });
    }
    tokio::fs::create_dir_all(root.join(directory)).await?;
    let sha1 = place_content_file(&file, &destination).await?;
    database
        .record_content_source(
            &cache.instances_dir()?,
            folder,
            ContentSource {
                relative_path: format!("{directory}/{name}"),
                source: version.source,
                project_id: version.project_id.clone(),
                version_id: version.version_id.clone(),
                sha1,
            },
        )
        .await
}

pub(super) fn content_kind(kind: ProjectKind) -> Result<InstanceContentKind> {
    match kind {
        ProjectKind::Mod => Ok(InstanceContentKind::Mods),
        ProjectKind::ResourcePack => Ok(InstanceContentKind::ResourcePacks),
        ProjectKind::Shader => Ok(InstanceContentKind::ShaderPacks),
        ProjectKind::Modpack | ProjectKind::Datapack => Err(CoreError::ContentKindUnsupported),
    }
}

/// The Minecraft version and loader of an instance that finished installing.
async fn ready_platform(
    database: &DatabaseClient,
    cache: &SharedCache,
    root: &std::path::Path,
) -> Result<InstancePlatform> {
    let instance = crate::load_instance(database, root).await?;
    if instance
        .installation
        .as_ref()
        .is_some_and(|installation| installation.state != InstancePreparationState::Ready)
    {
        return Err(CoreError::InstancePreparing);
    }
    let version_id = instance
        .version_id
        .ok_or(CoreError::InstancePlatformUnknown)?;
    crate::instance_platform(cache, &version_id)?.ok_or(CoreError::InstancePlatformUnknown)
}

fn ensure_compatible(
    file: &ContentFile,
    kind: ProjectKind,
    platform: &InstancePlatform,
) -> Result<()> {
    if fits(&file.game_versions, &file.loaders, kind, platform) {
        Ok(())
    } else {
        Err(CoreError::ContentIncompatible)
    }
}

/// Whether a build for these game versions and loaders runs on the instance. Only
/// mods need a matching loader.
pub(super) fn fits(
    game_versions: &[String],
    loaders: &[ModpackLoader],
    kind: ProjectKind,
    platform: &InstancePlatform,
) -> bool {
    game_versions.contains(&platform.game_version)
        && (!kind.has_loaders()
            || loaders
                .iter()
                .any(|loader| runs_on(*loader, platform.platform)))
}

/// Quilt also loads Fabric mods, so a Fabric build fits a Quilt instance.
fn runs_on(loader: ModpackLoader, platform: LoaderPlatform) -> bool {
    matches!(
        (loader, platform),
        (
            ModpackLoader::Fabric,
            LoaderPlatform::Fabric | LoaderPlatform::Quilt
        ) | (ModpackLoader::Quilt, LoaderPlatform::Quilt)
            | (ModpackLoader::Forge, LoaderPlatform::Forge)
            | (ModpackLoader::Neoforge, LoaderPlatform::NeoForge)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modpacks::content_file::ContentHashes;

    fn file(game_versions: &[&str], loaders: &[ModpackLoader]) -> ContentFile {
        ContentFile {
            file_name: "a.jar".into(),
            url: "https://cdn.modrinth.com/data/a/a.jar".into(),
            hashes: ContentHashes::Modrinth {
                sha1: "a".repeat(40),
                sha512: "b".repeat(128),
            },
            game_versions: game_versions
                .iter()
                .map(|value| value.to_string())
                .collect(),
            loaders: loaders.to_vec(),
        }
    }

    fn platform(platform: LoaderPlatform, game_version: &str) -> InstancePlatform {
        InstancePlatform {
            platform,
            game_version: game_version.into(),
            loader_version: None,
        }
    }

    #[test]
    fn a_mod_needs_the_instance_game_version_and_a_loader_it_runs_on() {
        let fabric = file(&["1.20.1"], &[ModpackLoader::Fabric]);
        let fits = |file: &ContentFile, target: InstancePlatform| {
            ensure_compatible(file, ProjectKind::Mod, &target).is_ok()
        };
        assert!(fits(&fabric, platform(LoaderPlatform::Fabric, "1.20.1")));
        assert!(fits(&fabric, platform(LoaderPlatform::Quilt, "1.20.1")));
        assert!(!fits(&fabric, platform(LoaderPlatform::Fabric, "1.21")));
        assert!(!fits(&fabric, platform(LoaderPlatform::Forge, "1.20.1")));
        assert!(!fits(&fabric, platform(LoaderPlatform::Vanilla, "1.20.1")));
        let quilt = file(&["1.20.1"], &[ModpackLoader::Quilt]);
        assert!(!fits(&quilt, platform(LoaderPlatform::Fabric, "1.20.1")));
        let neoforge = file(&["1.20.1"], &[ModpackLoader::Neoforge]);
        assert!(fits(
            &neoforge,
            platform(LoaderPlatform::NeoForge, "1.20.1")
        ));
        assert!(!fits(&neoforge, platform(LoaderPlatform::Forge, "1.20.1")));
    }

    #[test]
    fn a_resource_pack_or_shader_only_needs_the_game_version() {
        let pack = file(&["1.20.1"], &[]);
        for kind in [ProjectKind::ResourcePack, ProjectKind::Shader] {
            assert!(
                ensure_compatible(&pack, kind, &platform(LoaderPlatform::Vanilla, "1.20.1"))
                    .is_ok()
            );
            assert!(matches!(
                ensure_compatible(&pack, kind, &platform(LoaderPlatform::Vanilla, "1.19.4")),
                Err(CoreError::ContentIncompatible)
            ));
        }
    }

    #[test]
    fn only_mods_resource_packs_and_shaders_install_into_an_instance() {
        assert_eq!(
            content_kind(ProjectKind::Shader).expect("shader"),
            InstanceContentKind::ShaderPacks
        );
        for kind in [ProjectKind::Modpack, ProjectKind::Datapack] {
            assert!(matches!(
                content_kind(kind),
                Err(CoreError::ContentKindUnsupported)
            ));
        }
    }
}
