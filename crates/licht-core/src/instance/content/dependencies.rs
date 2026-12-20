//! The mods a store version requires, resolved to versions that run on an instance.

use std::collections::{HashSet, VecDeque};

use reqwest::Client;

use super::install::{ContentVersion, fits};
use crate::modpacks::content_file::{ContentDependency, ContentFile, resolve_content_file};
use crate::modpacks::list_game_versions;
use crate::{
    CoreError, InstancePlatform, LoaderPlatform, ModpackSource, ProjectKind, ProjectVersionItem,
    ProjectVersionType, Result, get_project,
};

/// Quilted Fabric API and Fabric API on each store. On Quilt the first provides
/// the second, and the two together refuse to load.
const QUILTED_FABRIC_API: [(ModpackSource, &str, &str); 2] = [
    (ModpackSource::Modrinth, "qvIfYCYJ", "P7dR8mSH"),
    (ModpackSource::Curseforge, "634179", "306612"),
];

/// The project `project_id` stands in for on this instance, if any.
fn provided(
    source: ModpackSource,
    platform: &InstancePlatform,
    project_id: &str,
) -> Option<&'static str> {
    if platform.platform != LoaderPlatform::Quilt {
        return None;
    }
    QUILTED_FABRIC_API
        .iter()
        .find(|(store, quilted, _)| *store == source && *quilted == project_id)
        .map(|(_, _, fabric)| *fabric)
}

/// More dependencies than any real mod needs; a longer chain is a loop or bad data.
const MAX_DEPENDENCIES: usize = 64;

/// Where dependency versions are read from: the store in the app, fixed data in tests.
pub(super) trait DependencySource {
    async fn file(&self, project_id: &str, version_id: &str) -> Result<ContentFile>;
    /// Every mod version of the project, newest first.
    async fn versions(&self, project_id: &str) -> Result<Vec<ProjectVersionItem>>;
    async fn name(&self, project_id: &str) -> Result<String>;
}

/// The store a version came from; its dependencies are projects of the same store.
pub(super) struct StoreDependencies<'a> {
    pub client: &'a Client,
    pub source: ModpackSource,
    /// The instance's Minecraft version, to narrow the version lists.
    pub game_version: &'a str,
}

impl DependencySource for StoreDependencies<'_> {
    async fn file(&self, project_id: &str, version_id: &str) -> Result<ContentFile> {
        resolve_content_file(
            self.client,
            self.source,
            ProjectKind::Mod,
            project_id,
            version_id,
        )
        .await
    }

    async fn versions(&self, project_id: &str) -> Result<Vec<ProjectVersionItem>> {
        list_game_versions(
            self.client,
            self.source,
            ProjectKind::Mod,
            project_id,
            self.game_version,
        )
        .await
    }

    async fn name(&self, project_id: &str) -> Result<String> {
        Ok(
            get_project(self.client, self.source, ProjectKind::Mod, project_id)
                .await?
                .name,
        )
    }
}

/// A required mod to install, with the file of the version picked for the instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Dependency {
    pub version: ContentVersion,
    pub file: ContentFile,
}

/// Every mod `file` requires, directly or through another dependency, that is not
/// one of the `present` projects. Fails before anything is installed when one has
/// no version for the instance.
pub(super) async fn resolve_dependencies(
    store: &impl DependencySource,
    source: ModpackSource,
    platform: &InstancePlatform,
    project_id: &str,
    file: &ContentFile,
    present: HashSet<String>,
) -> Result<Vec<Dependency>> {
    let mut seen = present;
    seen.insert(project_id.to_string());
    let stand_ins: Vec<String> = seen
        .iter()
        .filter_map(|id| provided(source, platform, id))
        .map(str::to_string)
        .collect();
    seen.extend(stand_ins);
    let mut queue: VecDeque<ContentDependency> = file.dependencies.iter().cloned().collect();
    let mut resolved = Vec::new();
    while let Some(dependency) = queue.pop_front() {
        if !seen.insert(dependency.project_id.clone()) {
            continue;
        }
        if resolved.len() == MAX_DEPENDENCIES {
            return Err(CoreError::ContentDependencyLimit);
        }
        let Some((version_id, file)) = pick(store, platform, &dependency).await? else {
            return Err(unavailable(store, &dependency.project_id).await);
        };
        queue.extend(file.dependencies.iter().cloned());
        resolved.push(Dependency {
            version: ContentVersion {
                source,
                kind: ProjectKind::Mod,
                project_id: dependency.project_id,
                version_id,
            },
            file,
        });
    }
    // Fabric API may be reached before the Quilted Fabric API that replaces it.
    let replaced: HashSet<String> = resolved
        .iter()
        .filter_map(|dependency| provided(source, platform, &dependency.version.project_id))
        .map(str::to_string)
        .collect();
    resolved.retain(|dependency| !replaced.contains(&dependency.version.project_id));
    Ok(resolved)
}

/// The version the dependency names when it can be read and runs on the instance, otherwise the
/// newest release that does, otherwise the newest beta or alpha that does.
async fn pick(
    store: &impl DependencySource,
    platform: &InstancePlatform,
    dependency: &ContentDependency,
) -> Result<Option<(String, ContentFile)>> {
    let runs = |file: &ContentFile| {
        fits(
            &file.game_versions,
            &file.loaders,
            ProjectKind::Mod,
            platform,
        )
    };
    if let Some(version_id) = &dependency.version_id {
        // A named version can be deleted or moved later; the project's list still helps.
        match store.file(&dependency.project_id, version_id).await {
            Ok(file) if runs(&file) => return Ok(Some((version_id.clone(), file))),
            Ok(_) => {}
            Err(error) => tracing::warn!(
                error = %error,
                project_id = %dependency.project_id,
                version_id = %version_id,
                "Could not read the version a dependency names; picking another"
            ),
        }
    }
    let versions = store.versions(&dependency.project_id).await?;
    let fitting: Vec<&ProjectVersionItem> = versions
        .iter()
        .filter(|item| {
            fits(
                &item.game_versions,
                &item.loaders,
                ProjectKind::Mod,
                platform,
            )
        })
        .collect();
    let Some(version) = fitting
        .iter()
        .find(|item| item.version_type == ProjectVersionType::Release)
        .or(fitting.first())
    else {
        return Ok(None);
    };
    let file = store.file(&dependency.project_id, &version.id).await?;
    Ok(runs(&file).then(|| (version.id.clone(), file)))
}

async fn unavailable(store: &impl DependencySource, project_id: &str) -> CoreError {
    let name = match store.name(project_id).await {
        Ok(name) => name,
        Err(error) => {
            tracing::warn!(error = %error, project_id, "Could not read a dependency's name");
            project_id.to_string()
        }
    };
    CoreError::ContentDependencyUnavailable { name }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::modpacks::content_file::ContentHashes;
    use crate::{LoaderPlatform, ModpackLoader};

    const GAME: &str = "1.20.1";

    struct Version {
        id: &'static str,
        game: &'static str,
        loader: ModpackLoader,
        version_type: ProjectVersionType,
        requires: Vec<ContentDependency>,
    }

    /// Projects by id, each with its versions newest first.
    #[derive(Default)]
    struct FakeStore {
        projects: HashMap<String, Vec<Version>>,
    }

    impl FakeStore {
        fn with(mut self, project: &str, versions: Vec<Version>) -> Self {
            self.projects.insert(project.to_string(), versions);
            self
        }

        fn version(&self, project_id: &str, version_id: &str) -> Option<&Version> {
            self.projects
                .get(project_id)?
                .iter()
                .find(|version| version.id == version_id)
        }
    }

    impl DependencySource for FakeStore {
        async fn file(&self, project_id: &str, version_id: &str) -> Result<ContentFile> {
            let version = self
                .version(project_id, version_id)
                .ok_or(CoreError::ContentVersionMismatch)?;
            Ok(ContentFile {
                file_name: format!("{project_id}-{version_id}.jar"),
                url: format!("https://cdn.modrinth.com/data/{project_id}.jar"),
                hashes: ContentHashes::Modrinth {
                    sha1: "a".repeat(40),
                    sha512: "b".repeat(128),
                },
                game_versions: vec![version.game.into()],
                loaders: vec![version.loader],
                dependencies: version.requires.clone(),
            })
        }

        async fn versions(&self, project_id: &str) -> Result<Vec<ProjectVersionItem>> {
            Ok(self
                .projects
                .get(project_id)
                .into_iter()
                .flatten()
                .map(|version| ProjectVersionItem {
                    id: version.id.into(),
                    name: version.id.into(),
                    game_versions: vec![version.game.into()],
                    loaders: vec![version.loader],
                    version_type: version.version_type,
                    published_at: None,
                    downloads: 0,
                })
                .collect())
        }

        async fn name(&self, project_id: &str) -> Result<String> {
            if project_id == "nameless" {
                return Err(CoreError::ContentVersionMismatch);
            }
            Ok(format!("{project_id} title"))
        }
    }

    fn release(id: &'static str, requires: &[&str]) -> Version {
        Version {
            id,
            game: GAME,
            loader: ModpackLoader::Fabric,
            version_type: ProjectVersionType::Release,
            requires: requires.iter().map(|project| needs(project)).collect(),
        }
    }

    fn needs(project_id: &str) -> ContentDependency {
        ContentDependency {
            project_id: project_id.into(),
            version_id: None,
        }
    }

    fn platform() -> InstancePlatform {
        on(LoaderPlatform::Quilt)
    }

    fn on(loader: LoaderPlatform) -> InstancePlatform {
        InstancePlatform {
            game_version: GAME.into(),
            platform: loader,
            loader_version: None,
        }
    }

    async fn resolve(
        store: &FakeStore,
        requires: Vec<ContentDependency>,
        present: &[&str],
    ) -> Result<Vec<(String, String)>> {
        resolve_on(store, &platform(), requires, present).await
    }

    async fn resolve_on(
        store: &FakeStore,
        platform: &InstancePlatform,
        requires: Vec<ContentDependency>,
        present: &[&str],
    ) -> Result<Vec<(String, String)>> {
        let main = ContentFile {
            dependencies: requires,
            ..store.file("main", "m1").await.expect("main")
        };
        let resolved = resolve_dependencies(
            store,
            ModpackSource::Modrinth,
            platform,
            "main",
            &main,
            present.iter().map(|id| id.to_string()).collect(),
        )
        .await?;
        Ok(resolved
            .into_iter()
            .map(|dependency| (dependency.version.project_id, dependency.version.version_id))
            .collect())
    }

    fn pairs(values: &[(&str, &str)]) -> Vec<(String, String)> {
        values
            .iter()
            .map(|(project, version)| (project.to_string(), version.to_string()))
            .collect()
    }

    fn main_store() -> FakeStore {
        FakeStore::default().with("main", vec![release("m1", &[])])
    }

    #[tokio::test]
    async fn follows_dependencies_of_dependencies_once_and_skips_present_ones() {
        let store = main_store()
            .with(
                "api",
                vec![release("a2", &["lib", "main"]), release("a1", &[])],
            )
            .with("lib", vec![release("l1", &["api"])])
            .with("present", vec![release("p1", &[])]);
        let resolved = resolve(
            &store,
            vec![needs("api"), needs("present"), needs("api")],
            &["present"],
        )
        .await
        .expect("dependencies");
        assert_eq!(resolved, pairs(&[("api", "a2"), ("lib", "l1")]));
    }

    #[tokio::test]
    async fn picks_the_named_version_or_the_newest_release_that_runs() {
        let mut old_game = release("n2", &[]);
        old_game.game = "1.19.2";
        let mut forge = release("n3", &[]);
        forge.loader = ModpackLoader::Forge;
        let mut beta = release("n4", &[]);
        beta.version_type = ProjectVersionType::Beta;
        let store = main_store()
            .with("named", vec![beta, forge, old_game, release("n1", &[])])
            .with("pinned", vec![release("p2", &[]), release("p1", &[])]);
        let pinned = ContentDependency {
            project_id: "pinned".into(),
            version_id: Some("p1".into()),
        };
        let stale_pin = ContentDependency {
            project_id: "named".into(),
            version_id: Some("n2".into()),
        };
        let resolved = resolve(&store, vec![pinned, stale_pin], &[])
            .await
            .expect("dependencies");
        assert_eq!(resolved, pairs(&[("pinned", "p1"), ("named", "n1")]));
    }

    #[tokio::test]
    async fn a_named_version_that_cannot_be_read_falls_back_to_the_newest_release() {
        let store = main_store().with("dep", vec![release("d2", &[]), release("d1", &[])]);
        let deleted = ContentDependency {
            project_id: "dep".into(),
            version_id: Some("deleted".into()),
        };
        let resolved = resolve(&store, vec![deleted], &[])
            .await
            .expect("dependencies");
        assert_eq!(resolved, pairs(&[("dep", "d2")]));
    }

    #[tokio::test]
    async fn quilted_fabric_api_stands_in_for_fabric_api_on_quilt_only() {
        const QFAPI: &str = "qvIfYCYJ";
        const FABRIC_API: &str = "P7dR8mSH";
        let store = main_store()
            .with(QFAPI, vec![release("q1", &[])])
            .with(FABRIC_API, vec![release("f1", &[])])
            .with("quilt-mod", vec![release("qm1", &[QFAPI])]);
        let quilt = on(LoaderPlatform::Quilt);

        let present = resolve_on(&store, &quilt, vec![needs(FABRIC_API)], &[QFAPI])
            .await
            .expect("dependencies");
        assert!(present.is_empty());

        let resolved = resolve_on(
            &store,
            &quilt,
            vec![needs("quilt-mod"), needs(FABRIC_API)],
            &[],
        )
        .await
        .expect("dependencies");
        assert_eq!(resolved, pairs(&[("quilt-mod", "qm1"), (QFAPI, "q1")]));

        let fabric = resolve_on(
            &store,
            &on(LoaderPlatform::Fabric),
            vec![needs(FABRIC_API)],
            &[QFAPI],
        )
        .await
        .expect("dependencies");
        assert_eq!(fabric, pairs(&[(FABRIC_API, "f1")]));
    }

    #[tokio::test]
    async fn a_beta_is_used_when_no_release_runs() {
        let mut beta = release("b1", &[]);
        beta.version_type = ProjectVersionType::Beta;
        let mut old = release("r1", &[]);
        old.game = "1.19.2";
        let store = main_store().with("dep", vec![beta, old]);
        let resolved = resolve(&store, vec![needs("dep")], &[])
            .await
            .expect("dependencies");
        assert_eq!(resolved, pairs(&[("dep", "b1")]));
    }

    #[tokio::test]
    async fn a_dependency_without_a_fitting_version_fails_with_its_name() {
        let mut forge = release("f1", &[]);
        forge.loader = ModpackLoader::Forge;
        let store = main_store()
            .with("forge-only", vec![forge])
            .with("nameless", Vec::new());
        for (project, name) in [("forge-only", "forge-only title"), ("nameless", "nameless")] {
            match resolve(&store, vec![needs(project)], &[]).await {
                Err(CoreError::ContentDependencyUnavailable { name: actual }) => {
                    assert_eq!(actual, name);
                }
                other => panic!("expected a missing dependency, got {other:?}"),
            }
        }
    }

    #[tokio::test]
    async fn an_endless_chain_of_dependencies_is_refused() {
        let ids: Vec<String> = (0..=MAX_DEPENDENCIES)
            .map(|index| format!("dep{index}"))
            .collect();
        let mut store = main_store();
        for (index, id) in ids.iter().enumerate() {
            let next: Vec<&str> = ids.get(index + 1).map(String::as_str).into_iter().collect();
            store = store.with(id, vec![release("v1", &next)]);
        }
        assert!(matches!(
            resolve(&store, vec![needs(&ids[0])], &[]).await,
            Err(CoreError::ContentDependencyLimit)
        ));
    }
}
