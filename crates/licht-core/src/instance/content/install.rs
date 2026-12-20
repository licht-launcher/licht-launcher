use std::collections::HashSet;
use std::path::{Path, PathBuf};

use reqwest::Client;

use super::InstanceContentKind;
use super::dependencies::{StoreDependencies, resolve_dependencies};
use super::files::{DISABLED_SUFFIX, content_directory, content_file, instance_root};
use super::identify::{identified_projects, unrecorded_mods};
use super::sources::{InstalledCopy, installed_copies};
use crate::modpacks::content_file::{ContentFile, place_content_file, resolve_content_file};
use crate::path_component::path_component_safe;
use crate::store::repositories::content_sources::ContentSource;
use crate::{
    CoreError, DatabaseClient, InstancePlatform, InstancePreparationState, LoaderPlatform,
    ModpackLoader, ModpackSource, ProjectKind, Result, SharedCache,
};

/// Appended to an outdated file while its replacement downloads.
const REPLACED_SUFFIX: &str = ".licht-replaced";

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
/// instance's Minecraft version and, for a mod, its loader. Another version of the
/// same project installed this way is replaced, so the game never sees both.
///
/// The mods a mod requires are installed first, unless the instance already has
/// them. Returns the file names of those dependencies.
pub async fn install_content_version(
    database: &DatabaseClient,
    client: &Client,
    cache: &SharedCache,
    folder: &str,
    version: &ContentVersion,
) -> Result<Vec<String>> {
    content_kind(version.kind)?;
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
    let instances = cache.instances_dir()?;
    let target = Target {
        database,
        instances: &instances,
        root: &root,
        folder,
    };
    let dependencies = if version.kind == ProjectKind::Mod && !file.dependencies.is_empty() {
        let present = present_projects(&target, client, version.source).await?;
        let store = StoreDependencies {
            client,
            source: version.source,
            game_version: &platform.game_version,
        };
        resolve_dependencies(
            &store,
            version.source,
            &platform,
            &version.project_id,
            &file,
            present,
        )
        .await?
    } else {
        Vec::new()
    };
    let mut installed = Vec::with_capacity(dependencies.len());
    for dependency in dependencies {
        place_version(&target, &dependency.version, &dependency.file).await?;
        installed.push(dependency.file.file_name);
    }
    place_version(&target, version, &file).await?;
    Ok(installed)
}

/// The instance content is installed into.
struct Target<'a> {
    database: &'a DatabaseClient,
    instances: &'a Path,
    root: &'a Path,
    folder: &'a str,
}

/// The projects of `source` the instance has, enabled or not: those recorded with
/// their file unchanged, and those the store recognizes among the other mods.
async fn present_projects(
    target: &Target<'_>,
    client: &Client,
    source: ModpackSource,
) -> Result<HashSet<String>> {
    let local = local_mods(target, source).await?;
    let mut projects = identified_projects(client, source, local.unrecorded).await?;
    projects.extend(local.recorded);
    Ok(projects)
}

/// The mods of an instance, split by whether the launcher recorded them from a store.
#[derive(Debug, PartialEq, Eq)]
struct LocalMods {
    /// Projects of the store with an unchanged recorded file.
    recorded: HashSet<String>,
    /// Mod files with no unchanged record from the store.
    unrecorded: Vec<PathBuf>,
}

async fn local_mods(target: &Target<'_>, source: ModpackSource) -> Result<LocalMods> {
    let rows: Vec<ContentSource> = target
        .database
        .instance_content_sources(target.instances, target.folder)
        .await?
        .into_iter()
        .filter(|row| row.source == source)
        .collect();
    let root = target.root.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let copies = installed_copies(&root, rows)?;
        let known: Vec<PathBuf> = copies.iter().map(|copy| copy.path.clone()).collect();
        Ok(LocalMods {
            unrecorded: unrecorded_mods(&root, &known)?,
            recorded: copies
                .into_iter()
                .map(|copy| copy.source.project_id)
                .collect(),
        })
    })
    .await
    .map_err(join_error)?
}

/// Puts the checked file of `version` in the instance, replacing the other versions
/// of its project, and records it.
async fn place_version(
    target: &Target<'_>,
    version: &ContentVersion,
    file: &ContentFile,
) -> Result<()> {
    let kind = content_kind(version.kind)?;
    let name = &file.file_name;
    if !path_component_safe(name) || name.ends_with(DISABLED_SUFFIX) {
        return Err(CoreError::CachePath);
    }
    let root = target.root;
    let directory = content_directory(kind);
    let relative_path = format!("{directory}/{name}");
    let destination = content_file(root, directory, name)?;
    // The disabled copy would be listed under the same name as the new file.
    let disabled = content_file(root, directory, &format!("{name}{DISABLED_SUFFIX}"))?;
    let outdated = outdated_copies(
        target.database,
        target.instances,
        root,
        target.folder,
        version,
    )
    .await?;
    let replaced = outdated
        .iter()
        .map(|copy| copy.source.relative_path.clone())
        .filter(|path| *path != relative_path)
        .collect();
    let keep_disabled = all_disabled(&outdated);
    let sha1 = swap_in(&outdated, &destination, &disabled, name, async {
        tokio::fs::create_dir_all(root.join(directory)).await?;
        let sha1 = place_content_file(file, &destination).await?;
        if keep_disabled {
            disable_placed(&destination, &disabled).await?;
        }
        Ok(sha1)
    })
    .await?;
    target
        .database
        .record_content_source(
            target.instances,
            target.folder,
            ContentSource {
                relative_path,
                source: version.source,
                project_id: version.project_id.clone(),
                version_id: version.version_id.clone(),
                sha1,
            },
            replaced,
        )
        .await
}

/// Whether every copy being replaced is disabled: the user turned the project off,
/// so its new version stays off too.
fn all_disabled(outdated: &[InstalledCopy]) -> bool {
    !outdated.is_empty()
        && outdated.iter().all(|copy| {
            copy.path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with(DISABLED_SUFFIX))
        })
}

/// Moves a file just placed to its disabled name, removing it if that fails.
async fn disable_placed(destination: &Path, disabled: &Path) -> Result<()> {
    if let Err(error) = tokio::fs::rename(destination, disabled).await {
        remove_if_present(destination).await?;
        return Err(error.into());
    }
    Ok(())
}

/// Places the new file with `place` and then deletes the outdated copies. Outdated
/// files under the new file's names are moved aside first and put back if placing
/// fails, so a failed update keeps the old version.
async fn swap_in(
    outdated: &[InstalledCopy],
    destination: &Path,
    disabled: &Path,
    name: &str,
    place: impl Future<Output = Result<String>>,
) -> Result<String> {
    let aside = set_aside(outdated, destination, disabled).await?;
    let placed = async {
        if tokio::fs::try_exists(disabled).await? {
            return Err(CoreError::ContentFileExists {
                name: name.to_string(),
            });
        }
        place.await
    }
    .await;
    let sha1 = match placed {
        Ok(sha1) => sha1,
        Err(error) => {
            restore(&aside).await;
            return Err(error);
        }
    };
    for copy in outdated {
        let path = aside
            .iter()
            .find(|(original, _)| *original == copy.path)
            .map_or(&copy.path, |(_, moved)| moved);
        remove_if_present(path).await?;
    }
    Ok(sha1)
}

/// Other versions of the project still in the instance as they were installed.
async fn outdated_copies(
    database: &DatabaseClient,
    instances: &Path,
    root: &Path,
    folder: &str,
    version: &ContentVersion,
) -> Result<Vec<InstalledCopy>> {
    let rows: Vec<ContentSource> = database
        .project_content_sources(instances, version.source, &version.project_id)
        .await?
        .into_iter()
        .filter(|(owner, row)| owner == folder && row.version_id != version.version_id)
        .map(|(_, row)| row)
        .collect();
    let root = root.to_path_buf();
    tokio::task::spawn_blocking(move || installed_copies(&root, rows))
        .await
        .map_err(join_error)?
}

/// Moves outdated files that hold the new file's names out of the way, so a failed
/// download can put them back.
async fn set_aside(
    outdated: &[InstalledCopy],
    destination: &Path,
    disabled: &Path,
) -> Result<Vec<(PathBuf, PathBuf)>> {
    let mut moved = Vec::new();
    for copy in outdated {
        if copy.path != destination && copy.path != disabled {
            continue;
        }
        let mut aside = copy.path.clone().into_os_string();
        aside.push(REPLACED_SUFFIX);
        let aside = PathBuf::from(aside);
        if let Err(error) = tokio::fs::rename(&copy.path, &aside).await {
            restore(&moved).await;
            return Err(error.into());
        }
        moved.push((copy.path.clone(), aside));
    }
    Ok(moved)
}

async fn restore(moved: &[(PathBuf, PathBuf)]) {
    for (original, aside) in moved {
        if let Err(error) = tokio::fs::rename(aside, original).await {
            tracing::warn!(error = %error, "Could not put back a content file set aside for an update");
        }
    }
}

async fn remove_if_present(path: &Path) -> Result<()> {
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn join_error(error: tokio::task::JoinError) -> CoreError {
    std::io::Error::other(format!("content install worker failed: {error}")).into()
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
pub(super) async fn ready_platform(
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
    use licht_testkit::temp::TempDir;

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
            dependencies: Vec::new(),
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

    fn copy(root: &Path, file: &str, version_id: &str) -> InstalledCopy {
        let path = root.join("mods").join(file);
        InstalledCopy {
            source: ContentSource {
                relative_path: format!("mods/{}", file.trim_end_matches(DISABLED_SUFFIX)),
                source: ModpackSource::Modrinth,
                project_id: "AANobbMI".into(),
                version_id: version_id.into(),
                sha1: "a".repeat(40),
            },
            path,
        }
    }

    fn mods(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(root.join("mods"))
            .expect("mods")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    fn write_mod(root: &Path, file: &str, contents: &str) {
        std::fs::create_dir_all(root.join("mods")).expect("mods");
        std::fs::write(root.join("mods").join(file), contents).expect("mod");
    }

    #[tokio::test]
    async fn local_mods_split_recorded_projects_from_other_files() {
        let temp = TempDir::new("present-projects");
        let cache = SharedCache::at(temp.path());
        let instances = cache.root().join("instances");
        let database = crate::Database::open(&cache).await.expect("database");
        let service = crate::DatabaseService::start(database.clone())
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
        let root = instances.join("First");
        let record = |file: &str, contents: &str, source: ModpackSource, project_id: &str| {
            let relative_path = format!("mods/{}", file.trim_end_matches(DISABLED_SUFFIX));
            write_mod(&root, file, contents);
            ContentSource {
                relative_path,
                source,
                project_id: project_id.into(),
                version_id: "v1".into(),
                sha1: crate::hashes::sha1_hex(contents.as_bytes()),
            }
        };
        let rows = [
            record("api.jar", "api", ModpackSource::Modrinth, "api"),
            record("off.jar.disabled", "off", ModpackSource::Modrinth, "off"),
            record("jei.jar", "jei", ModpackSource::Curseforge, "238222"),
            record("edited.jar", "old", ModpackSource::Modrinth, "edited"),
            ContentSource {
                relative_path: "mods/gone.jar".into(),
                source: ModpackSource::Modrinth,
                project_id: "gone".into(),
                version_id: "v1".into(),
                sha1: "a".repeat(40),
            },
        ];
        for row in rows {
            client
                .record_content_source(&instances, "First", row, Vec::new())
                .await
                .expect("record");
        }
        write_mod(&root, "edited.jar", "new");
        let target = Target {
            database: &client,
            instances: &instances,
            root: &root,
            folder: "First",
        };

        let local = local_mods(&target, ModpackSource::Modrinth)
            .await
            .expect("local mods");

        assert_eq!(
            local,
            LocalMods {
                recorded: ["api", "off"].map(String::from).into(),
                unrecorded: vec![root.join("mods/edited.jar"), root.join("mods/jei.jar")],
            }
        );
    }

    #[test]
    fn a_project_stays_disabled_only_when_every_replaced_copy_is() {
        let root = Path::new("instance");
        let disabled = copy(root, "sodium-0.5.jar.disabled", "v1");
        let enabled = copy(root, "sodium-0.4.jar", "v0");

        assert!(all_disabled(std::slice::from_ref(&disabled)));
        assert!(!all_disabled(&[disabled, enabled]));
        assert!(!all_disabled(&[]));
    }

    #[tokio::test]
    async fn a_placed_file_moves_to_its_disabled_name() {
        let temp = TempDir::new("disable-placed");
        let root = temp.path();
        write_mod(root, "sodium.jar", "new");

        disable_placed(
            &root.join("mods/sodium.jar"),
            &root.join("mods/sodium.jar.disabled"),
        )
        .await
        .expect("disable");

        assert_eq!(mods(root), vec!["sodium.jar.disabled"]);
    }

    #[tokio::test]
    async fn an_update_deletes_the_old_version_under_another_name() {
        let temp = TempDir::new("swap-in-rename");
        let root = temp.path();
        write_mod(root, "sodium-0.5.jar", "old");
        let destination = root.join("mods/sodium-0.6.jar");
        let disabled = root.join("mods/sodium-0.6.jar.disabled");

        let sha1 = swap_in(
            &[copy(root, "sodium-0.5.jar", "v1")],
            &destination,
            &disabled,
            "sodium-0.6.jar",
            async {
                std::fs::write(&destination, "new")?;
                Ok("b".repeat(40))
            },
        )
        .await
        .expect("swap");

        assert_eq!(sha1, "b".repeat(40));
        assert_eq!(mods(root), vec!["sodium-0.6.jar"]);
    }

    #[tokio::test]
    async fn an_update_replaces_an_old_version_with_the_same_name_enabled_or_not() {
        for old in ["sodium.jar", "sodium.jar.disabled"] {
            let temp = TempDir::new("swap-in-same-name");
            let root = temp.path();
            write_mod(root, old, "old");
            let destination = root.join("mods/sodium.jar");
            let disabled = root.join("mods/sodium.jar.disabled");

            swap_in(
                &[copy(root, old, "v1")],
                &destination,
                &disabled,
                "sodium.jar",
                async {
                    assert!(!destination.exists(), "the old file is out of the way");
                    std::fs::write(&destination, "new")?;
                    Ok("b".repeat(40))
                },
            )
            .await
            .expect("swap");

            assert_eq!(mods(root), vec!["sodium.jar"]);
            assert_eq!(std::fs::read_to_string(&destination).expect("new"), "new");
        }
    }

    #[tokio::test]
    async fn a_failed_update_keeps_the_old_version() {
        let temp = TempDir::new("swap-in-failure");
        let root = temp.path();
        write_mod(root, "sodium.jar", "old");
        write_mod(root, "sodium-extra.jar", "extra");
        let destination = root.join("mods/sodium.jar");
        let disabled = root.join("mods/sodium.jar.disabled");

        let result = swap_in(
            &[copy(root, "sodium.jar", "v1")],
            &destination,
            &disabled,
            "sodium.jar",
            async { Err(CoreError::ContentIncompatible) },
        )
        .await;

        assert!(matches!(result, Err(CoreError::ContentIncompatible)));
        assert_eq!(mods(root), vec!["sodium-extra.jar", "sodium.jar"]);
        assert_eq!(std::fs::read_to_string(&destination).expect("old"), "old");
    }

    #[tokio::test]
    async fn a_disabled_file_of_another_project_blocks_the_install() {
        let temp = TempDir::new("swap-in-conflict");
        let root = temp.path();
        write_mod(root, "sodium.jar.disabled", "someone else's");
        write_mod(root, "sodium-0.5.jar", "old");
        let destination = root.join("mods/sodium.jar");
        let disabled = root.join("mods/sodium.jar.disabled");

        let result = swap_in(
            &[copy(root, "sodium-0.5.jar", "v1")],
            &destination,
            &disabled,
            "sodium.jar",
            async { Ok("b".repeat(40)) },
        )
        .await;

        assert!(matches!(result, Err(CoreError::ContentFileExists { .. })));
        assert_eq!(mods(root), vec!["sodium-0.5.jar", "sodium.jar.disabled"]);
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
