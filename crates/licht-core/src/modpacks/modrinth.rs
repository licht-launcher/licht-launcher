use std::collections::HashMap;

use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;
use url::Url;

use crate::modpacks::content_file::{ContentDependency, ContentFile, ContentHashes, hex_hash};
use crate::modpacks::description::markdown_to_safe_html;
use crate::modpacks::mrpack::MRPACK_DOWNLOAD_HOSTS;
use crate::modpacks::secure_download::download_url_allowed;
use crate::modpacks::types::{
    ModpackLoader, ModpackSource, ProjectCategory, ProjectDetails, ProjectImage, ProjectKind,
    ProjectLicense, ProjectLinks, ProjectListItem, ProjectSearchFilters, ProjectSort,
    ProjectVersionItem, ProjectVersionType, SourcePage, https_only, push_unique,
};
use crate::{CoreError, Result};

const SEARCH_URL: &str = "https://api.modrinth.com/v2/search";
const PROJECT_URL: &str = "https://api.modrinth.com/v2/project";
const VERSION_URL: &str = "https://api.modrinth.com/v2/version";
const VERSION_FILES_URL: &str = "https://api.modrinth.com/v2/version_files";
const USER_AGENT: &str = "licht-launcher/0.1.1 (https://github.com/licht-launcher/licht-launcher)";

#[derive(Debug, Deserialize)]
struct SearchResponse {
    hits: Vec<SearchHit>,
    #[serde(default)]
    total_hits: u64,
}

#[derive(Debug, Deserialize)]
struct SearchHit {
    project_id: String,
    title: String,
    description: String,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    icon_url: Option<String>,
    #[serde(default)]
    author: String,
    #[serde(default)]
    date_modified: Option<String>,
    /// Modrinth lists loaders among the categories.
    #[serde(default)]
    categories: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ProjectResponse {
    id: String,
    slug: String,
    title: String,
    description: String,
    #[serde(default)]
    body: String,
    project_type: String,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    icon_url: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    additional_categories: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    followers: Option<u64>,
    #[serde(default)]
    license: Option<LicenseResponse>,
    #[serde(default)]
    published: Option<String>,
    #[serde(default)]
    updated: Option<String>,
    #[serde(default)]
    source_url: Option<String>,
    #[serde(default)]
    issues_url: Option<String>,
    #[serde(default)]
    wiki_url: Option<String>,
    #[serde(default)]
    discord_url: Option<String>,
    #[serde(default)]
    gallery: Vec<GalleryImage>,
}

#[derive(Debug, Deserialize)]
struct LicenseResponse {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GalleryImage {
    url: String,
    #[serde(default)]
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct VersionEntry {
    id: String,
    #[serde(default)]
    name: Option<String>,
    /// The bare version ("2.0.1"); `name` often repeats the pack title.
    #[serde(default)]
    version_number: Option<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    version_type: Option<String>,
    #[serde(default)]
    date_published: Option<String>,
    #[serde(default)]
    downloads: u64,
}

pub(super) async fn search_modrinth(
    client: &Client,
    query: &str,
    offset: u64,
    limit: u32,
    filters: &ProjectSearchFilters,
) -> Result<SourcePage> {
    let url = search_url(query, offset, limit, filters)?;
    let body = fetch_text(client, url, "modrinth_search").await?;
    parse_search(&body, filters.kind)
}

fn search_url(query: &str, offset: u64, limit: u32, filters: &ProjectSearchFilters) -> Result<Url> {
    let mut url = Url::parse(SEARCH_URL).map_err(|_| CoreError::ModpackMeta {
        detail: "modrinth_search_url".into(),
    })?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("limit", &limit.to_string());
        pairs.append_pair("offset", &offset.to_string());
        pairs.append_pair("index", sort_index(filters.sort));
        pairs.append_pair("facets", &search_facets(filters).to_string());
        if !query.trim().is_empty() {
            pairs.append_pair("query", query.trim());
        }
    }
    Ok(url)
}

/// Facets are ANDed between the inner lists. Loaders share one list, so a pack
/// may use any of them; loaders are categories on Modrinth.
fn search_facets(filters: &ProjectSearchFilters) -> Value {
    let mut facets = vec![vec![format!("project_type:{}", kind_slug(filters.kind))]];
    if let Some(version) = filters.game_version() {
        facets.push(vec![format!("versions:{version}")]);
    }
    if !filters.loaders.is_empty() {
        facets.push(
            filters
                .loaders
                .iter()
                .map(|loader| format!("categories:{}", loader_slug(*loader)))
                .collect(),
        );
    }
    for category in &filters.categories {
        facets.push(vec![format!("categories:{}", category_slug(*category))]);
    }
    serde_json::json!(facets)
}

fn sort_index(sort: ProjectSort) -> &'static str {
    match sort {
        ProjectSort::Downloads => "downloads",
        ProjectSort::Updated => "updated",
        ProjectSort::Relevance => "relevance",
    }
}

fn loader_slug(loader: ModpackLoader) -> &'static str {
    match loader {
        ModpackLoader::Fabric => "fabric",
        ModpackLoader::Forge => "forge",
        ModpackLoader::Neoforge => "neoforge",
        ModpackLoader::Quilt => "quilt",
    }
}

fn loader_from_slug(slug: &str) -> Option<ModpackLoader> {
    ModpackLoader::ALL
        .into_iter()
        .find(|loader| loader_slug(*loader) == slug)
}

/// Modrinth's `project_type` for each kind, as its search facets and web paths spell it.
fn kind_slug(kind: ProjectKind) -> &'static str {
    match kind {
        ProjectKind::Modpack => "modpack",
        ProjectKind::Mod => "mod",
        ProjectKind::ResourcePack => "resourcepack",
        ProjectKind::Shader => "shader",
        ProjectKind::Datapack => "datapack",
    }
}

/// A slug counts as a category only when it belongs to the kind, so a mod's
/// loader or a shader's feature tag never shows up as one.
fn category_from_slug(kind: ProjectKind, slug: &str) -> Option<ProjectCategory> {
    kind.categories()
        .iter()
        .copied()
        .find(|category| category_slug(*category) == slug)
}

/// Modrinth's categories (`GET /v2/tag/category`); the shared list mirrors them.
fn category_slug(category: ProjectCategory) -> &'static str {
    use ProjectCategory as C;
    match category {
        C::Adventure => "adventure",
        C::Cartoon => "cartoon",
        C::Challenging => "challenging",
        C::Combat => "combat",
        C::Cursed => "cursed",
        C::Decoration => "decoration",
        C::Economy => "economy",
        C::Equipment => "equipment",
        C::Fantasy => "fantasy",
        C::Food => "food",
        C::GameMechanics => "game-mechanics",
        C::KitchenSink => "kitchen-sink",
        C::Library => "library",
        C::Lightweight => "lightweight",
        C::Magic => "magic",
        C::Management => "management",
        C::Minigame => "minigame",
        C::Mobs => "mobs",
        C::Modded => "modded",
        C::Multiplayer => "multiplayer",
        C::Optimization => "optimization",
        C::Quests => "quests",
        C::Realistic => "realistic",
        C::SemiRealistic => "semi-realistic",
        C::Simplistic => "simplistic",
        C::Social => "social",
        C::Storage => "storage",
        C::Technology => "technology",
        C::Themed => "themed",
        C::Transportation => "transportation",
        C::Tweaks => "tweaks",
        C::Utility => "utility",
        C::VanillaLike => "vanilla-like",
        C::Worldgen => "worldgen",
        C::Resolution8xOrLower => "8x-",
        C::Resolution16x => "16x",
        C::Resolution32x => "32x",
        C::Resolution48x => "48x",
        C::Resolution64x => "64x",
        C::Resolution128x => "128x",
        C::Resolution256x => "256x",
        C::Resolution512xOrHigher => "512x+",
    }
}

/// Loaders listed among `slugs`, or none for a kind the loader filter does not apply to.
fn loaders_from_slugs(kind: ProjectKind, slugs: &[String]) -> Vec<ModpackLoader> {
    let mut loaders = Vec::new();
    if kind.has_loaders() {
        for slug in slugs {
            if let Some(loader) = loader_from_slug(slug) {
                push_unique(&mut loaders, loader);
            }
        }
    }
    loaders
}

pub(super) fn parse_search(body: &str, kind: ProjectKind) -> Result<SourcePage> {
    let parsed: SearchResponse = serde_json::from_str(body).map_err(CoreError::LoaderJson)?;
    let items = parsed
        .hits
        .into_iter()
        .map(|hit| {
            let loaders = loaders_from_slugs(kind, &hit.categories);
            let mut categories = Vec::new();
            for slug in &hit.categories {
                if let Some(category) = category_from_slug(kind, slug) {
                    push_unique(&mut categories, category);
                }
            }
            ProjectListItem {
                id: hit.project_id,
                source: ModpackSource::Modrinth,
                name: hit.title,
                description: hit.description,
                downloads: hit.downloads,
                icon_url: hit.icon_url,
                author: hit.author,
                updated_at: hit.date_modified,
                loaders,
                categories,
            }
        })
        .collect();
    Ok(SourcePage {
        items,
        total: parsed.total_hits,
    })
}

/// The project endpoint has no author name for organization-owned packs, so the
/// author comes from the same search index the listing shows. A project with
/// both mod and data pack builds also has its versions read, so its page lists
/// only the game versions of the kind's builds.
pub(super) async fn get_modrinth_project(
    client: &Client,
    kind: ProjectKind,
    project_id: &str,
) -> Result<ProjectDetails> {
    let project_endpoint = project_endpoint(project_id)?;
    let author_url = author_search_url(project_id)?;
    let (project, author) = tokio::join!(
        fetch_text(client, project_endpoint.clone(), "modrinth_project"),
        fetch_text(client, author_url, "modrinth_author"),
    );
    let author = parse_search(&author?, kind)?
        .items
        .into_iter()
        .next()
        .map(|item| item.author)
        .unwrap_or_default();
    let project: ProjectResponse =
        serde_json::from_str(&project?).map_err(CoreError::LoaderJson)?;
    complete_project(client, project_endpoint, project, kind, author).await
}

async fn complete_project(
    client: &Client,
    project_url: Url,
    project: ProjectResponse,
    kind: ProjectKind,
    author: String,
) -> Result<ProjectDetails> {
    let narrow = ships_mods_and_data_packs(&project, kind);
    let mut details = project_details(project, kind, author)?;
    if narrow {
        let mut versions = fetch_versions(client, kind, project_url).await?;
        details.game_versions = shipped_game_versions(details.game_versions, &versions);
        super::sort_versions(&mut versions);
        details.versions = Some(versions);
    }
    Ok(details)
}

/// Whether a project of `kind` also ships builds of another kind, so its
/// project-wide game versions may include some its own builds lack.
fn ships_mods_and_data_packs(project: &ProjectResponse, kind: ProjectKind) -> bool {
    let datapack = |loader: &String| loader == "datapack";
    matches!(kind, ProjectKind::Mod | ProjectKind::Datapack)
        && project.loaders.iter().any(datapack)
        && project.loaders.iter().any(|loader| !datapack(loader))
}

/// `game_versions` narrowed to those some of `versions` ship for, in the same order.
fn shipped_game_versions(
    game_versions: Vec<String>,
    versions: &[ProjectVersionItem],
) -> Vec<String> {
    game_versions
        .into_iter()
        .filter(|game_version| {
            versions
                .iter()
                .any(|version| version.game_versions.contains(game_version))
        })
        .collect()
}

fn project_endpoint(project_id: &str) -> Result<Url> {
    let invalid = || CoreError::ModpackMeta {
        detail: "modrinth_project_id".into(),
    };
    if project_id.trim().is_empty() {
        return Err(invalid());
    }
    let mut url = Url::parse(PROJECT_URL).map_err(|_| invalid())?;
    // `push` percent-encodes, so an id can never add path segments.
    url.path_segments_mut()
        .map_err(|_| invalid())?
        .push(project_id);
    Ok(url)
}

fn author_search_url(project_id: &str) -> Result<Url> {
    let mut url = Url::parse(SEARCH_URL).map_err(|_| CoreError::ModpackMeta {
        detail: "modrinth_search_url".into(),
    })?;
    let facets = serde_json::json!([[format!("project_id:{project_id}")]]);
    url.query_pairs_mut()
        .append_pair("limit", "1")
        .append_pair("facets", &facets.to_string());
    Ok(url)
}

/// Whether the project endpoint's answer is a project of `kind`.
fn is_kind(project: &ProjectResponse, kind: ProjectKind) -> bool {
    match kind {
        // A data pack is a `mod` project that ships for the `datapack` loader.
        ProjectKind::Datapack => {
            project.project_type == "mod"
                && project.loaders.iter().any(|loader| loader == "datapack")
        }
        // One that ships only for `datapack` has no mod builds to list.
        ProjectKind::Mod => {
            project.project_type == "mod"
                && (project.loaders.is_empty()
                    || project.loaders.iter().any(|loader| loader != "datapack"))
        }
        _ => project.project_type == kind_slug(kind),
    }
}

/// Store page data for a project endpoint answer; fails when it is not of `kind`.
fn project_details(
    project: ProjectResponse,
    kind: ProjectKind,
    author: String,
) -> Result<ProjectDetails> {
    if !is_kind(&project, kind) {
        return Err(CoreError::ModpackMeta {
            detail: "modrinth_project_kind_mismatch".into(),
        });
    }
    let mut categories = Vec::new();
    for slug in project
        .categories
        .iter()
        .chain(&project.additional_categories)
    {
        if let Some(category) = category_from_slug(kind, slug) {
            push_unique(&mut categories, category);
        }
    }
    let loaders = loaders_from_slugs(kind, &project.loaders);
    // Modrinth lists game versions oldest first.
    let mut game_versions = project.game_versions;
    game_versions.reverse();
    Ok(ProjectDetails {
        versions: None,
        id: project.id,
        source: ModpackSource::Modrinth,
        name: project.title,
        summary: project.description,
        author,
        downloads: project.downloads,
        followers: project.followers,
        icon_url: project.icon_url,
        categories,
        loaders,
        game_versions,
        license: project.license.map(|license| ProjectLicense {
            // Custom licenses have an id such as `LicenseRef-…` and no name.
            name: if license.name.is_empty() {
                license.id
            } else {
                license.name
            },
            url: https_only(license.url),
        }),
        published_at: project.published,
        updated_at: project.updated,
        gallery: project
            .gallery
            .into_iter()
            .filter(|image| image.url.starts_with("https://"))
            .map(|image| ProjectImage {
                url: image.url,
                title: image.title.filter(|title| !title.is_empty()),
            })
            .collect(),
        project_url: Some(format!(
            "https://modrinth.com/{}/{}",
            kind_slug(kind),
            project.slug
        )),
        links: ProjectLinks {
            source: https_only(project.source_url),
            issues: https_only(project.issues_url),
            wiki: https_only(project.wiki_url),
            discord: https_only(project.discord_url),
        },
        description_html: markdown_to_safe_html(&project.body),
    })
}

async fn fetch_text(client: &Client, url: Url, label: &str) -> Result<String> {
    let request = client.get(url).header("User-Agent", USER_AGENT);
    let response = super::send_store_request(request).await?;
    let status = response.status().as_u16();
    let body = response.text().await?;
    if !(200..300).contains(&status) {
        return Err(CoreError::ModpackMeta {
            detail: format!("{label}_http_{status}"),
        });
    }
    Ok(body)
}

pub(super) async fn list_modrinth_versions(
    client: &Client,
    kind: ProjectKind,
    project_id: &str,
) -> Result<Vec<ProjectVersionItem>> {
    fetch_versions(client, kind, project_endpoint(project_id)?).await
}

async fn fetch_versions(
    client: &Client,
    kind: ProjectKind,
    mut url: Url,
) -> Result<Vec<ProjectVersionItem>> {
    url.path_segments_mut()
        .map_err(|_| CoreError::ModpackMeta {
            detail: "modrinth_project_id".into(),
        })?
        .push("version");
    let body = fetch_text(client, url, "modrinth_versions").await?;
    parse_versions(&body, kind)
}

#[derive(Debug, Deserialize)]
struct VersionDetails {
    project_id: String,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    files: Vec<VersionFile>,
    #[serde(default)]
    dependencies: Vec<VersionDependency>,
}

#[derive(Debug, Deserialize)]
struct VersionDependency {
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    version_id: Option<String>,
    dependency_type: String,
}

#[derive(Debug, Deserialize)]
struct VersionFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    hashes: VersionHashes,
}

#[derive(Debug, Default, Deserialize)]
struct VersionHashes {
    sha1: Option<String>,
    sha512: Option<String>,
}

/// The file version `version_id` of `project_id` installs.
pub(super) async fn get_modrinth_content_file(
    client: &Client,
    kind: ProjectKind,
    project_id: &str,
    version_id: &str,
) -> Result<ContentFile> {
    let invalid = || CoreError::ModpackMeta {
        detail: "modrinth_version_id".into(),
    };
    if version_id.trim().is_empty() {
        return Err(invalid());
    }
    let mut url = Url::parse(VERSION_URL).map_err(|_| invalid())?;
    url.path_segments_mut()
        .map_err(|_| invalid())?
        .push(version_id);
    let body = fetch_text(client, url, "modrinth_version").await?;
    parse_content_file(&body, kind, project_id)
}

/// The primary file of a version (the first when none is marked primary). The
/// version must belong to `project_id` and its file must come from the Modrinth CDN.
pub(super) fn parse_content_file(
    body: &str,
    kind: ProjectKind,
    project_id: &str,
) -> Result<ContentFile> {
    let version: VersionDetails = serde_json::from_str(body).map_err(CoreError::LoaderJson)?;
    if version.project_id != project_id {
        return Err(CoreError::ContentVersionMismatch);
    }
    let loaders = loaders_from_slugs(kind, &version.loaders);
    let dependencies = required_dependencies(version.dependencies);
    let file = match version.files.iter().position(|file| file.primary) {
        Some(index) => version.files.into_iter().nth(index),
        None => version.files.into_iter().next(),
    }
    .ok_or(CoreError::ModpackMeta {
        detail: "modrinth_version_has_no_file".into(),
    })?;
    if !download_url_allowed(&file.url, MRPACK_DOWNLOAD_HOSTS) {
        return Err(CoreError::ModrinthDownloadHost);
    }
    let missing = || CoreError::ModpackMeta {
        detail: "modrinth_hash_missing".into(),
    };
    let sha1 = hex_hash(file.hashes.sha1.as_deref(), 40, "modrinth")?.ok_or_else(missing)?;
    let sha512 = hex_hash(file.hashes.sha512.as_deref(), 128, "modrinth")?.ok_or_else(missing)?;
    Ok(ContentFile {
        file_name: file.filename,
        url: file.url,
        hashes: ContentHashes::Modrinth { sha1, sha512 },
        game_versions: version.game_versions,
        loaders,
        dependencies,
    })
}

/// The projects a version requires. One named only by a version cannot be told
/// apart from the project it belongs to without another request, so it is left
/// out with a warning; Modrinth fills in the project for new uploads.
fn required_dependencies(dependencies: Vec<VersionDependency>) -> Vec<ContentDependency> {
    dependencies
        .into_iter()
        .filter(|dependency| dependency.dependency_type == "required")
        .filter_map(|dependency| {
            let present = |id: Option<String>| id.filter(|id| !id.trim().is_empty());
            let version_id = present(dependency.version_id);
            let Some(project_id) = present(dependency.project_id) else {
                tracing::warn!(
                    version_id = version_id.as_deref().unwrap_or(""),
                    "Modrinth dependency names no project; skipping it"
                );
                return None;
            };
            Some(ContentDependency {
                project_id,
                version_id,
            })
        })
        .collect()
}

/// The project of each local file Modrinth recognizes, by lowercase SHA1.
pub(super) async fn identify_modrinth_files(
    client: &Client,
    sha1s: &[String],
) -> Result<HashMap<String, String>> {
    if sha1s.is_empty() {
        return Ok(HashMap::new());
    }
    let response = client
        .post(VERSION_FILES_URL)
        .header("User-Agent", USER_AGENT)
        .json(&serde_json::json!({ "hashes": sha1s, "algorithm": "sha1" }))
        .send()
        .await?;
    let status = response.status().as_u16();
    let body = response.text().await?;
    if !(200..300).contains(&status) {
        return Err(CoreError::ModpackMeta {
            detail: format!("modrinth_version_files_http_{status}"),
        });
    }
    parse_file_projects(&body)
}

/// `POST /v2/version_files` answers with the version of each known hash.
fn parse_file_projects(body: &str) -> Result<HashMap<String, String>> {
    #[derive(Deserialize)]
    struct Version {
        project_id: String,
    }
    let versions: HashMap<String, Version> =
        serde_json::from_str(body).map_err(CoreError::LoaderJson)?;
    Ok(versions
        .into_iter()
        .map(|(sha1, version)| (sha1.to_ascii_lowercase(), version.project_id))
        .collect())
}

/// Whether a version ships for `kind`: a project with both data pack and mod
/// builds lists the first on its data pack page and the second on its mod page.
fn is_kind_version(entry: &VersionEntry, kind: ProjectKind) -> bool {
    let datapack = |loader: &String| loader == "datapack";
    match kind {
        ProjectKind::Datapack => entry.loaders.iter().any(datapack),
        ProjectKind::Mod => entry.loaders.iter().any(|loader| !datapack(loader)),
        _ => true,
    }
}

pub(super) fn parse_versions(body: &str, kind: ProjectKind) -> Result<Vec<ProjectVersionItem>> {
    let entries: Vec<VersionEntry> = serde_json::from_str(body).map_err(CoreError::LoaderJson)?;
    Ok(entries
        .into_iter()
        .filter(|entry| is_kind_version(entry, kind))
        .map(|entry| {
            let loaders = loaders_from_slugs(kind, &entry.loaders);
            ProjectVersionItem {
                name: entry
                    .version_number
                    .filter(|number| !number.trim().is_empty())
                    .or(entry.name)
                    .unwrap_or_else(|| entry.id.clone()),
                id: entry.id,
                game_versions: entry.game_versions,
                loaders,
                version_type: match entry.version_type.as_deref() {
                    Some("beta") => ProjectVersionType::Beta,
                    Some("alpha") => ProjectVersionType::Alpha,
                    _ => ProjectVersionType::Release,
                },
                published_at: entry.date_published,
                downloads: entry.downloads,
            }
        })
        .collect())
}

pub(super) async fn download_modrinth_mrpack_to(
    client: &Client,
    project_id: &str,
    version_id: &str,
    destination: &std::path::Path,
    context: &crate::InstallationContext,
) -> Result<super::PackVersion> {
    let versions = context
        .metadata(list_modrinth_versions(
            client,
            ProjectKind::Modpack,
            project_id,
        ))
        .await?;
    let version = versions
        .into_iter()
        .find(|version| version.id == version_id)
        .ok_or(CoreError::ModpackMeta {
            detail: "version_not_in_project".into(),
        })?;
    let url = format!("{PROJECT_URL}/{project_id}/version/{version_id}");
    let parsed = context
        .metadata(async {
            let response = client
                .get(&url)
                .header("User-Agent", USER_AGENT)
                .send()
                .await?;
            let status = response.status().as_u16();
            let body = response.text().await?;
            if !(200..300).contains(&status) {
                return Err(CoreError::ModpackMeta {
                    detail: format!("modrinth_version_http_{status}"),
                });
            }
            serde_json::from_str::<Value>(&body).map_err(CoreError::LoaderJson)
        })
        .await?;
    let file = parsed
        .get("files")
        .and_then(Value::as_array)
        .and_then(|files| {
            files
                .iter()
                .find(|file| file.get("primary").and_then(Value::as_bool) == Some(true))
                .or_else(|| files.first())
        })
        .ok_or(CoreError::ModpackMeta {
            detail: "mrpack_file_missing".into(),
        })?;
    let download_url = file
        .get("url")
        .and_then(Value::as_str)
        .ok_or(CoreError::ModpackMeta {
            detail: "mrpack_url_missing".into(),
        })?;
    if !super::secure_download::download_url_allowed(download_url, &["cdn.modrinth.com"]) {
        return Err(CoreError::ModpackMeta {
            detail: "modpack download host is not allowed".into(),
        });
    }
    let checksum = if let Some(value) = file.pointer("/hashes/sha1").and_then(Value::as_str) {
        crate::DownloadChecksum::Sha1(value.to_string())
    } else if let Some(value) = file.pointer("/hashes/sha512").and_then(Value::as_str) {
        crate::DownloadChecksum::Sha512(value.to_string())
    } else {
        return Err(CoreError::ModpackMeta {
            detail: "modpack archive checksum is missing".into(),
        });
    };
    let task = crate::VerifiedDownloadTask {
        url: download_url.to_string(),
        destination: destination.to_path_buf(),
        checksum,
        size: file.get("size").and_then(Value::as_u64).unwrap_or(0),
    };
    context
        .verified_queue(
            &super::mrpack::mrpack_download_client()?,
            &[task],
            context.options().await?,
        )
        .await?;
    context.stage(crate::DownloadPhase::Verifying).await?;
    if let Some(expected) = file.pointer("/hashes/sha512").and_then(Value::as_str) {
        super::file_hashes::ensure_sha512(destination, expected, &context.control).await?;
    }
    Ok(super::PackVersion {
        name: version.name,
        published_at: version.published_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version_body(project_id: &str, files: &str) -> String {
        format!(
            r#"{{"id":"v1","project_id":"{project_id}","game_versions":["1.20.1"],
                "loaders":["fabric","quilt"],"files":{files}}}"#
        )
    }

    fn version_file(name: &str, primary: bool, url: &str) -> String {
        format!(
            r#"{{"url":"{url}","filename":"{name}","primary":{primary},
                "hashes":{{"sha1":"{}","sha512":"{}"}}}}"#,
            "A".repeat(40),
            "b".repeat(128)
        )
    }

    #[test]
    fn reads_the_primary_file_of_a_version_with_both_hashes() {
        let files = format!(
            "[{},{}]",
            version_file(
                "sodium-sources.jar",
                false,
                "https://cdn.modrinth.com/data/a/s.jar"
            ),
            version_file(
                "sodium.jar",
                true,
                "https://cdn.modrinth.com/data/a/sodium.jar"
            )
        );
        let file = parse_content_file(
            &version_body("AANobbMI", &files),
            ProjectKind::Mod,
            "AANobbMI",
        )
        .expect("file");
        assert_eq!(file.file_name, "sodium.jar");
        assert_eq!(file.url, "https://cdn.modrinth.com/data/a/sodium.jar");
        assert_eq!(
            file.hashes,
            ContentHashes::Modrinth {
                sha1: "a".repeat(40),
                sha512: "b".repeat(128)
            }
        );
        assert_eq!(file.game_versions, vec!["1.20.1".to_string()]);
        assert_eq!(
            file.loaders,
            vec![ModpackLoader::Fabric, ModpackLoader::Quilt]
        );
    }

    #[test]
    fn uses_the_first_file_when_none_is_primary_and_drops_loaders_of_packs() {
        let files = format!(
            "[{}]",
            version_file(
                "pack.zip",
                false,
                "https://cdn.modrinth.com/data/a/pack.zip"
            )
        );
        let file = parse_content_file(
            &version_body("pack", &files),
            ProjectKind::ResourcePack,
            "pack",
        )
        .expect("file");
        assert_eq!(file.file_name, "pack.zip");
        assert!(file.loaders.is_empty());
    }

    #[test]
    fn reads_the_project_of_each_known_hash() {
        let projects = parse_file_projects(
            r#"{"AAAA":{"id":"v1","project_id":"P7dR8mSH","files":[]},
                "bbbb":{"id":"v2","project_id":"AANobbMI"}}"#,
        )
        .expect("projects");
        assert_eq!(projects.len(), 2);
        assert_eq!(projects["aaaa"], "P7dR8mSH");
        assert_eq!(projects["bbbb"], "AANobbMI");
    }

    #[test]
    fn reads_the_required_dependencies_of_a_version() {
        let file = version_file("a.jar", true, "https://cdn.modrinth.com/data/a/a.jar");
        let body = format!(
            r#"{{"id":"v1","project_id":"AANobbMI","game_versions":["1.20.1"],"loaders":["fabric"],
                "files":[{file}],"dependencies":[
                {{"project_id":"P7dR8mSH","version_id":null,"dependency_type":"required"}},
                {{"project_id":"Ha28R6CL","version_id":"abc","dependency_type":"required"}},
                {{"project_id":"optional","version_id":null,"dependency_type":"optional"}},
                {{"project_id":"embedded","version_id":null,"dependency_type":"embedded"}},
                {{"project_id":"no","version_id":null,"dependency_type":"incompatible"}},
                {{"project_id":null,"version_id":"xyz","dependency_type":"required"}},
                {{"project_id":"","version_id":"","dependency_type":"required"}}
            ]}}"#
        );
        let file = parse_content_file(&body, ProjectKind::Mod, "AANobbMI").expect("file");
        assert_eq!(
            file.dependencies,
            vec![
                ContentDependency {
                    project_id: "P7dR8mSH".into(),
                    version_id: None,
                },
                ContentDependency {
                    project_id: "Ha28R6CL".into(),
                    version_id: Some("abc".into()),
                },
            ]
        );
    }

    #[test]
    fn refuses_a_version_of_another_project() {
        let files = format!(
            "[{}]",
            version_file("a.jar", true, "https://cdn.modrinth.com/data/a/a.jar")
        );
        assert!(matches!(
            parse_content_file(&version_body("other", &files), ProjectKind::Mod, "AANobbMI"),
            Err(CoreError::ContentVersionMismatch)
        ));
    }

    #[test]
    fn refuses_a_file_outside_the_modrinth_cdn() {
        for url in [
            "https://github.com/owner/repo/releases/a.jar",
            "http://cdn.modrinth.com/data/a/a.jar",
            "https://cdn.modrinth.com.evil.example/a.jar",
        ] {
            let files = format!("[{}]", version_file("a.jar", true, url));
            assert!(
                matches!(
                    parse_content_file(&version_body("p", &files), ProjectKind::Mod, "p"),
                    Err(CoreError::ModrinthDownloadHost)
                ),
                "{url} must be refused"
            );
        }
    }

    #[test]
    fn refuses_a_version_without_files_or_without_both_hashes() {
        let no_files = parse_content_file(&version_body("p", "[]"), ProjectKind::Mod, "p");
        assert!(
            matches!(no_files, Err(CoreError::ModpackMeta { detail }) if detail == "modrinth_version_has_no_file")
        );
        let no_sha512 = version_body(
            "p",
            &format!(
                r#"[{{"url":"https://cdn.modrinth.com/data/a/a.jar","filename":"a.jar","primary":true,
                    "hashes":{{"sha1":"{}"}}}}]"#,
                "a".repeat(40)
            ),
        );
        let missing = parse_content_file(&no_sha512, ProjectKind::Mod, "p");
        assert!(
            matches!(missing, Err(CoreError::ModpackMeta { detail }) if detail == "modrinth_hash_missing")
        );
    }

    #[test]
    fn parses_modrinth_search_hits() {
        let body = r#"{
          "hits":[{
            "project_id":"ABC",
            "title":"Cobblemon",
            "description":"Pokemon",
            "downloads":10,
            "icon_url":null,
            "author":"team"
          }]
        }"#;
        let page = parse_search(body, ProjectKind::Modpack).expect("ok");
        assert_eq!(page.items[0].name, "Cobblemon");
        assert_eq!(page.items[0].source, ModpackSource::Modrinth);
        assert_eq!(page.total, 0);
    }

    #[test]
    fn reads_the_total_hit_count() {
        let page = parse_search(
            r#"{"hits":[],"offset":20,"limit":10,"total_hits":19217}"#,
            ProjectKind::Modpack,
        )
        .expect("ok");
        assert!(page.items.is_empty());
        assert_eq!(page.total, 19217);
    }

    #[test]
    fn search_url_pages_with_offset_and_limit() {
        let url = search_url(" cobble ", 30, 10, &ProjectSearchFilters::default()).expect("url");
        let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        assert!(pairs.contains(&("limit".into(), "10".into())));
        assert!(pairs.contains(&("offset".into(), "30".into())));
        assert!(pairs.contains(&("query".into(), "cobble".into())));
    }

    fn parse_project(body: &str, kind: ProjectKind, author: String) -> Result<ProjectDetails> {
        let project: ProjectResponse = serde_json::from_str(body).map_err(CoreError::LoaderJson)?;
        project_details(project, kind, author)
    }

    fn query_value(url: &Url, key: &str) -> Option<String> {
        url.query_pairs()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.into_owned())
    }

    #[test]
    fn without_filters_searches_every_modpack_by_downloads() {
        let url = search_url("", 0, 10, &ProjectSearchFilters::default()).expect("url");
        assert_eq!(query_value(&url, "index").as_deref(), Some("downloads"));
        assert_eq!(
            query_value(&url, "facets").as_deref(),
            Some(r#"[["project_type:modpack"]]"#)
        );
        assert_eq!(query_value(&url, "query"), None);
    }

    #[test]
    fn filters_become_anded_facets_and_the_sort_index() {
        let filters = ProjectSearchFilters {
            kind: ProjectKind::Modpack,
            game_version: Some(" 1.20.1 ".into()),
            loaders: vec![ModpackLoader::Neoforge],
            categories: vec![ProjectCategory::KitchenSink, ProjectCategory::Quests],
            source: None,
            sort: ProjectSort::Updated,
        };
        let url = search_url("", 0, 10, &filters).expect("url");
        assert_eq!(query_value(&url, "index").as_deref(), Some("updated"));
        // One facet list per category, so a pack must have all of them.
        assert_eq!(
            query_value(&url, "facets").as_deref(),
            Some(
                r#"[["project_type:modpack"],["versions:1.20.1"],["categories:neoforge"],["categories:kitchen-sink"],["categories:quests"]]"#
            )
        );
    }

    #[test]
    fn several_loaders_share_one_facet_group() {
        let filters = ProjectSearchFilters {
            loaders: vec![ModpackLoader::Fabric, ModpackLoader::Quilt],
            ..ProjectSearchFilters::default()
        };
        let url = search_url("", 0, 10, &filters).expect("url");
        assert_eq!(
            query_value(&url, "facets").as_deref(),
            Some(r#"[["project_type:modpack"],["categories:fabric","categories:quilt"]]"#)
        );
    }

    #[test]
    fn a_blank_game_version_is_ignored() {
        let filters = ProjectSearchFilters {
            game_version: Some("  ".into()),
            sort: ProjectSort::Relevance,
            ..ProjectSearchFilters::default()
        };
        let url = search_url("", 0, 10, &filters).expect("url");
        assert_eq!(query_value(&url, "index").as_deref(), Some("relevance"));
        assert_eq!(
            query_value(&url, "facets").as_deref(),
            Some(r#"[["project_type:modpack"]]"#)
        );
    }

    #[test]
    fn splits_loaders_from_shared_categories() {
        let page = parse_search(
            r#"{"hits":[{"project_id":"A","title":"A","description":"","categories":["fabric","lightweight","quilt","fabric","utility","optimization"]}],"total_hits":1}"#,
            ProjectKind::Modpack,
        )
        .expect("ok");
        assert_eq!(
            page.items[0].loaders,
            vec![ModpackLoader::Fabric, ModpackLoader::Quilt]
        );
        assert_eq!(
            page.items[0].categories,
            vec![ProjectCategory::Lightweight, ProjectCategory::Optimization]
        );
    }

    #[test]
    fn every_loader_and_category_of_a_kind_has_a_distinct_slug() {
        for kind in ProjectKind::ALL {
            let mut slugs: Vec<&str> = ModpackLoader::ALL.into_iter().map(loader_slug).collect();
            slugs.extend(kind.categories().iter().copied().map(category_slug));
            let count = slugs.len();
            slugs.sort_unstable();
            slugs.dedup();
            assert_eq!(slugs.len(), count, "{kind:?}");
        }
    }

    #[test]
    fn reads_the_last_update_of_each_hit() {
        let page = parse_search(
            r#"{"hits":[{"project_id":"A","title":"A","description":"","date_modified":"2026-11-01T10:43:19.109719Z"}],"total_hits":1}"#,
            ProjectKind::Modpack,
        )
        .expect("ok");
        assert_eq!(
            page.items[0].updated_at.as_deref(),
            Some("2026-11-01T10:43:19.109719Z")
        );
    }

    #[test]
    fn project_ids_cannot_escape_the_project_path() {
        let url = project_endpoint("../user/x?y").expect("url");
        assert_eq!(
            url.as_str(),
            "https://api.modrinth.com/v2/project/..%2Fuser%2Fx%3Fy"
        );
        assert!(project_endpoint(" ").is_err());
    }

    #[test]
    fn author_lookup_filters_the_search_by_project_id() {
        let url = author_search_url("1KVo5zza").expect("url");
        let facets = url
            .query_pairs()
            .find(|(key, _)| key == "facets")
            .map(|(_, value)| value.into_owned());
        assert_eq!(facets.as_deref(), Some(r#"[["project_id:1KVo5zza"]]"#));
    }

    #[test]
    fn parses_a_project_page_with_a_sanitized_body() {
        let body = r#"{
          "id":"1KVo5zza",
          "slug":"fabulously-optimized",
          "title":"Fabulously Optimized",
          "description":"Fast and pretty",
          "body":"**Hi**<script>alert(1)</script>",
          "project_type":"modpack",
          "downloads":42,
          "icon_url":"https://cdn.modrinth.com/icon.webp",
          "categories":["optimization"],
          "additional_categories":["lightweight","optimization"],
          "loaders":["fabric","datapack"],
          "game_versions":["1.20.1","1.21.1"],
          "followers":5070,
          "license":{"id":"LicenseRef-Custom","name":"","url":"http://insecure.example/license"},
          "published":"2022-02-10T06:28:19.045034Z",
          "source_url":"https://github.com/example/pack",
          "issues_url":"http://insecure.example/issues",
          "discord_url":"https://discord.gg/example",
          "updated":"2026-11-01T10:43:19.109719Z",
          "gallery":[
            {"url":"https://cdn.modrinth.com/a.webp","featured":false,"ordering":1},
            {"url":"http://insecure.example/b.png","featured":false,"ordering":2}
          ]
        }"#;
        let details = parse_project(body, ProjectKind::Modpack, "robotkoer".into()).expect("ok");
        assert_eq!(details.name, "Fabulously Optimized");
        assert_eq!(details.author, "robotkoer");
        assert_eq!(
            details.categories,
            vec![ProjectCategory::Optimization, ProjectCategory::Lightweight]
        );
        assert_eq!(details.loaders, vec![ModpackLoader::Fabric]);
        assert_eq!(details.game_versions, vec!["1.21.1", "1.20.1"]);
        assert_eq!(details.followers, Some(5070));
        assert_eq!(
            details.license,
            Some(ProjectLicense {
                name: "LicenseRef-Custom".into(),
                url: None
            })
        );
        assert_eq!(
            details.published_at.as_deref(),
            Some("2022-02-10T06:28:19.045034Z")
        );
        assert_eq!(
            details.links,
            ProjectLinks {
                source: Some("https://github.com/example/pack".into()),
                issues: None,
                wiki: None,
                discord: Some("https://discord.gg/example".into()),
            }
        );
        assert_eq!(
            details.gallery,
            vec![ProjectImage {
                url: "https://cdn.modrinth.com/a.webp".into(),
                title: None
            }]
        );
        assert_eq!(
            details.project_url.as_deref(),
            Some("https://modrinth.com/modpack/fabulously-optimized")
        );
        assert!(details.description_html.contains("<strong>Hi</strong>"));
        assert!(!details.description_html.contains("script"));
    }

    #[test]
    fn parses_versions_with_type_date_and_downloads() {
        let versions = parse_versions(
            r#"[
              {"id":"v2","name":"2.0.0-beta","game_versions":["1.21.1"],"loaders":["neoforge","minecraft"],
               "version_type":"beta","date_published":"2026-11-01T10:43:19Z","downloads":160447},
              {"id":"v1","game_versions":["1.20.1"],"loaders":["fabric"],"version_type":"release"}
            ]"#,
            ProjectKind::Modpack,
        )
        .expect("ok");
        assert_eq!(versions[0].name, "2.0.0-beta");
        assert_eq!(versions[0].loaders, vec![ModpackLoader::Neoforge]);
        assert_eq!(versions[0].version_type, ProjectVersionType::Beta);
        assert_eq!(
            versions[0].published_at.as_deref(),
            Some("2026-11-01T10:43:19Z")
        );
        assert_eq!(versions[0].downloads, 160447);
        assert_eq!(versions[1].name, "v1");
        assert_eq!(versions[1].version_type, ProjectVersionType::Release);
    }

    #[test]
    fn a_version_is_named_by_its_version_number() {
        let versions = parse_versions(
            r#"[
              {"id":"v3","name":"Homestead 2.0.1","version_number":"2.0.1"},
              {"id":"v2","name":"Homestead 2.0","version_number":" "}
            ]"#,
            ProjectKind::Modpack,
        )
        .expect("ok");
        assert_eq!(versions[0].name, "2.0.1");
        assert_eq!(versions[1].name, "Homestead 2.0");
    }

    #[test]
    fn a_data_pack_lists_only_its_data_pack_builds() {
        let body = r#"[
          {"id":"pack","loaders":["datapack"]},
          {"id":"jar","loaders":["fabric","quilt"]},
          {"id":"both","loaders":["datapack","neoforge"]}
        ]"#;
        let ids = |kind| {
            parse_versions(body, kind)
                .expect("ok")
                .into_iter()
                .map(|version| (version.id, version.loaders))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(ProjectKind::Datapack),
            vec![("pack".into(), vec![]), ("both".into(), vec![])]
        );
        assert_eq!(
            ids(ProjectKind::Mod),
            vec![
                (
                    "jar".into(),
                    vec![ModpackLoader::Fabric, ModpackLoader::Quilt]
                ),
                ("both".into(), vec![ModpackLoader::Neoforge])
            ]
        );
        assert_eq!(ids(ProjectKind::Modpack).len(), 3);
    }

    #[test]
    fn rejects_a_project_of_another_kind() {
        let body = r#"{"id":"A","slug":"a","title":"A","description":"","project_type":"mod"}"#;
        assert!(parse_project(body, ProjectKind::Modpack, String::new()).is_err());
        assert!(parse_project(body, ProjectKind::Shader, String::new()).is_err());
        assert!(parse_project(body, ProjectKind::Mod, String::new()).is_ok());
    }

    #[test]
    fn a_data_pack_without_mod_builds_is_not_a_mod() {
        let only_datapack = r#"{"id":"A","slug":"a","title":"A","description":"",
          "project_type":"mod","loaders":["datapack"]}"#;
        assert!(parse_project(only_datapack, ProjectKind::Mod, String::new()).is_err());
        let both = r#"{"id":"B","slug":"b","title":"B","description":"",
          "project_type":"mod","loaders":["datapack","fabric"]}"#;
        assert!(parse_project(both, ProjectKind::Mod, String::new()).is_ok());
    }

    #[test]
    fn each_kind_searches_its_project_type() {
        let facets = |kind| {
            let filters = ProjectSearchFilters {
                kind,
                ..ProjectSearchFilters::default()
            };
            query_value(&search_url("", 0, 10, &filters).expect("url"), "facets")
        };
        assert_eq!(
            facets(ProjectKind::Mod).as_deref(),
            Some(r#"[["project_type:mod"]]"#)
        );
        assert_eq!(
            facets(ProjectKind::ResourcePack).as_deref(),
            Some(r#"[["project_type:resourcepack"]]"#)
        );
        assert_eq!(
            facets(ProjectKind::Shader).as_deref(),
            Some(r#"[["project_type:shader"]]"#)
        );
        assert_eq!(
            facets(ProjectKind::Datapack).as_deref(),
            Some(r#"[["project_type:datapack"]]"#)
        );
    }

    #[test]
    fn resource_pack_resolutions_are_category_facets() {
        let filters = ProjectSearchFilters {
            kind: ProjectKind::ResourcePack,
            categories: vec![
                ProjectCategory::Resolution8xOrLower,
                ProjectCategory::Resolution512xOrHigher,
            ],
            ..ProjectSearchFilters::default()
        };
        let url = search_url("", 0, 10, &filters).expect("url");
        assert_eq!(
            query_value(&url, "facets").as_deref(),
            Some(r#"[["project_type:resourcepack"],["categories:8x-"],["categories:512x+"]]"#)
        );
    }

    #[test]
    fn a_hit_keeps_only_the_categories_of_its_kind() {
        let body = r#"{"hits":[{"project_id":"A","title":"A","description":"",
          "categories":["atmosphere","fantasy","iris","optifine","potato","vanilla-like"]}],"total_hits":1}"#;
        let page = parse_search(body, ProjectKind::Shader).expect("ok");
        assert_eq!(
            page.items[0].categories,
            vec![ProjectCategory::Fantasy, ProjectCategory::VanillaLike]
        );
        assert!(page.items[0].loaders.is_empty());
    }

    #[test]
    fn loaders_are_only_read_for_kinds_that_have_them() {
        let body = r#"{"hits":[{"project_id":"A","title":"A","description":"",
          "categories":["datapack","fabric","forge","utility"]}],"total_hits":1}"#;
        let datapacks = parse_search(body, ProjectKind::Datapack).expect("ok");
        assert!(datapacks.items[0].loaders.is_empty());
        assert_eq!(
            datapacks.items[0].categories,
            vec![ProjectCategory::Utility]
        );
        let mods = parse_search(body, ProjectKind::Mod).expect("ok");
        assert_eq!(
            mods.items[0].loaders,
            vec![ModpackLoader::Fabric, ModpackLoader::Forge]
        );
    }

    #[tokio::test]
    async fn a_mixed_project_returns_the_same_builds_used_for_compatibility_newest_first() {
        let _guard = crate::test_http::lock_local_http().await;
        let project = serde_json::from_str(
            r#"{"id":"A","slug":"a","title":"A","description":"",
          "project_type":"mod","loaders":["datapack","fabric"],"game_versions":["1.20.1","1.21"]}"#,
        )
        .expect("project");
        let body = r#"[
          {"id":"old","loaders":["fabric"],"game_versions":["1.20.1"]},
          {"id":"pack","loaders":["datapack"],"game_versions":["1.21"]},
          {"id":"new","loaders":["fabric"],"game_versions":["1.20.1"],"date_published":"2026-01-01T00:00:00Z"}
        ]"#;
        let (url, request) = crate::test_http::serve_once(&format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ))
        .await;
        let client = Client::builder().no_proxy().build().expect("client");
        let details = complete_project(
            &client,
            Url::parse(&url).expect("url"),
            project,
            ProjectKind::Mod,
            String::new(),
        )
        .await
        .expect("details");
        assert!(
            request
                .await
                .expect("request")
                .starts_with("GET /file.jar/version ")
        );
        assert_eq!(details.game_versions, ["1.20.1"]);
        let versions = details.versions.expect("included builds");
        assert_eq!(
            versions.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(),
            ["new", "old"]
        );
    }

    #[test]
    fn a_mixed_project_lists_only_the_game_versions_its_kind_ships() {
        let project = r#"{"id":"A","slug":"a","title":"A","description":"",
          "project_type":"mod","loaders":["datapack","fabric"],
          "game_versions":["1.20.1","1.21","1.21.1"]}"#;
        let versions = r#"[
          {"id":"pack","loaders":["datapack"],"game_versions":["1.21.1"]},
          {"id":"jar","loaders":["fabric"],"game_versions":["1.20.1","1.21"]}
        ]"#;
        let shipped = |kind| {
            let details = parse_project(project, kind, String::new()).expect("ok");
            let versions = parse_versions(versions, kind).expect("ok");
            shipped_game_versions(details.game_versions, &versions)
        };
        assert_eq!(shipped(ProjectKind::Datapack), vec!["1.21.1"]);
        assert_eq!(shipped(ProjectKind::Mod), vec!["1.21", "1.20.1"]);
    }

    #[test]
    fn only_a_project_with_mod_and_data_pack_builds_is_narrowed() {
        let project = |loaders: &str| -> ProjectResponse {
            serde_json::from_str(&format!(
                r#"{{"id":"A","slug":"a","title":"A","description":"",
                  "project_type":"mod","loaders":{loaders}}}"#
            ))
            .expect("project")
        };
        let mixed = project(r#"["datapack","fabric"]"#);
        assert!(ships_mods_and_data_packs(&mixed, ProjectKind::Datapack));
        assert!(ships_mods_and_data_packs(&mixed, ProjectKind::Mod));
        assert!(!ships_mods_and_data_packs(&mixed, ProjectKind::Modpack));
        assert!(!ships_mods_and_data_packs(
            &project(r#"["datapack"]"#),
            ProjectKind::Datapack
        ));
        assert!(!ships_mods_and_data_packs(
            &project(r#"["fabric","quilt"]"#),
            ProjectKind::Mod
        ));
    }

    #[test]
    fn a_data_pack_is_a_mod_project_for_the_datapack_loader() {
        let datapack = r#"{"id":"A","slug":"veinminer","title":"A","description":"",
          "project_type":"mod","loaders":["datapack","fabric"]}"#;
        let details = parse_project(datapack, ProjectKind::Datapack, String::new()).expect("ok");
        assert!(details.loaders.is_empty());
        assert_eq!(
            details.project_url.as_deref(),
            Some("https://modrinth.com/datapack/veinminer")
        );
        let plain_mod = r#"{"id":"B","slug":"b","title":"B","description":"",
          "project_type":"mod","loaders":["fabric"]}"#;
        assert!(parse_project(plain_mod, ProjectKind::Datapack, String::new()).is_err());
    }

    #[test]
    fn the_project_page_link_follows_the_kind() {
        let body = r#"{"id":"A","slug":"fresh-animations","title":"A","description":"",
          "project_type":"resourcepack","categories":["16x","realistic","entities"]}"#;
        let details = parse_project(body, ProjectKind::ResourcePack, String::new()).expect("ok");
        assert_eq!(
            details.project_url.as_deref(),
            Some("https://modrinth.com/resourcepack/fresh-animations")
        );
        assert_eq!(
            details.categories,
            vec![ProjectCategory::Resolution16x, ProjectCategory::Realistic]
        );
    }
}
