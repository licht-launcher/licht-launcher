use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ModpackSource {
    Modrinth,
    Curseforge,
}

impl ModpackSource {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "modrinth" => Some(Self::Modrinth),
            "curseforge" => Some(Self::Curseforge),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectListItem {
    pub id: String,
    pub source: ModpackSource,
    pub name: String,
    pub description: String,
    #[ts(type = "number")]
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub author: String,
    /// RFC 3339 UTC timestamp of the last update, as reported by the source.
    pub updated_at: Option<String>,
    /// Loaders the pack's files target, without repeats.
    pub loaders: Vec<ModpackLoader>,
    /// The pack's categories that match Licht's shared list, in source order.
    pub categories: Vec<ProjectCategory>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectVersionItem {
    pub id: String,
    pub name: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<ModpackLoader>,
    pub version_type: ProjectVersionType,
    /// RFC 3339 UTC timestamp of the release, as reported by the source.
    pub published_at: Option<String>,
    #[ts(type = "number")]
    pub downloads: u64,
}

/// Release channel of a pack version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProjectVersionType {
    Release,
    Beta,
    Alpha,
}

/// One page of the merged Modrinth + CurseForge modpack search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSearchPage {
    pub items: Vec<ProjectListItem>,
    /// 1-based page number this result belongs to.
    pub page: u32,
    /// Number of pages the largest source can serve; `0` when nothing matched.
    pub page_count: u32,
    /// Sources that were searched but failed, so the list may be missing results.
    pub unavailable_sources: Vec<ModpackSource>,
    /// A partial result can hide a connection failure from the HTTP client owner.
    #[serde(skip)]
    #[ts(skip)]
    pub connection_failed: bool,
}

/// One modpack's store page data. `description_html` is already sanitized,
/// and every URL here is HTTPS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDetails {
    pub id: String,
    pub source: ModpackSource,
    pub name: String,
    pub summary: String,
    pub author: String,
    #[ts(type = "number")]
    pub downloads: u64,
    /// Followers on Modrinth; CurseForge has no equivalent.
    #[ts(type = "number | null")]
    pub followers: Option<u64>,
    pub icon_url: Option<String>,
    /// The pack's categories that match Licht's shared list, in source order.
    pub categories: Vec<ProjectCategory>,
    pub loaders: Vec<ModpackLoader>,
    /// Minecraft versions the pack supports, newest first.
    pub game_versions: Vec<String>,
    pub license: Option<ProjectLicense>,
    /// RFC 3339 timestamp of the first release, as reported by the source.
    pub published_at: Option<String>,
    /// RFC 3339 timestamp of the last update, as reported by the source.
    pub updated_at: Option<String>,
    /// Images in the order the source lists them.
    pub gallery: Vec<ProjectImage>,
    pub project_url: Option<String>,
    pub links: ProjectLinks,
    pub description_html: String,
    // Compatibility checks on mixed Modrinth projects already fetch the full list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub versions: Option<Vec<ProjectVersionItem>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLicense {
    pub name: String,
    pub url: Option<String>,
}

/// Where to learn more about a pack, when the author provides it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLinks {
    pub source: Option<String>,
    pub issues: Option<String>,
    pub wiki: Option<String>,
    pub discord: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectImage {
    pub url: String,
    pub title: Option<String>,
}

/// Keeps a link only when it is an absolute HTTPS URL.
pub(crate) fn https_only(url: Option<String>) -> Option<String> {
    url.filter(|value| value.starts_with("https://"))
}

/// One source's slice of a search page, with that source's total hit count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourcePage {
    pub(crate) items: Vec<ProjectListItem>,
    pub(crate) total: u64,
}

/// Mod loaders a modpack search can be narrowed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ModpackLoader {
    Fabric,
    Forge,
    Neoforge,
    Quilt,
}

impl ModpackLoader {
    pub const ALL: [Self; 4] = [Self::Fabric, Self::Forge, Self::Neoforge, Self::Quilt];
}

/// The kinds of project the store lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProjectKind {
    #[default]
    Modpack,
    Mod,
    ResourcePack,
    Shader,
    Datapack,
}

impl ProjectKind {
    pub const ALL: [Self; 5] = [
        Self::Modpack,
        Self::Mod,
        Self::ResourcePack,
        Self::Shader,
        Self::Datapack,
    ];

    /// Whether projects of this kind target a mod loader, so the loader filter applies.
    pub fn has_loaders(self) -> bool {
        matches!(self, Self::Modpack | Self::Mod)
    }

    /// The shared categories a search of this kind can be narrowed to, in sidebar order.
    pub fn categories(self) -> &'static [ProjectCategory] {
        use ProjectCategory as C;
        match self {
            Self::Modpack => &[
                C::Adventure,
                C::Challenging,
                C::Combat,
                C::KitchenSink,
                C::Lightweight,
                C::Magic,
                C::Multiplayer,
                C::Optimization,
                C::Quests,
                C::Technology,
            ],
            // Modrinth tags data packs with the mod categories.
            Self::Mod | Self::Datapack => &[
                C::Adventure,
                C::Cursed,
                C::Decoration,
                C::Economy,
                C::Equipment,
                C::Food,
                C::GameMechanics,
                C::Library,
                C::Magic,
                C::Management,
                C::Minigame,
                C::Mobs,
                C::Optimization,
                C::Social,
                C::Storage,
                C::Technology,
                C::Transportation,
                C::Utility,
                C::Worldgen,
            ],
            Self::ResourcePack => &[
                C::Combat,
                C::Cursed,
                C::Decoration,
                C::Modded,
                C::Realistic,
                C::Simplistic,
                C::Themed,
                C::Tweaks,
                C::Utility,
                C::VanillaLike,
                C::Resolution8xOrLower,
                C::Resolution16x,
                C::Resolution32x,
                C::Resolution48x,
                C::Resolution64x,
                C::Resolution128x,
                C::Resolution256x,
                C::Resolution512xOrHigher,
            ],
            Self::Shader => &[
                C::Cartoon,
                C::Cursed,
                C::Fantasy,
                C::Realistic,
                C::SemiRealistic,
                C::VanillaLike,
            ],
        }
    }
}

/// Licht's shared category list; each source maps it to its own categories.
/// Which ones apply depends on the kind: see [`ProjectKind::categories`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProjectCategory {
    Adventure,
    Cartoon,
    Challenging,
    Combat,
    Cursed,
    Decoration,
    Economy,
    Equipment,
    Fantasy,
    Food,
    GameMechanics,
    KitchenSink,
    Library,
    Lightweight,
    Magic,
    Management,
    Minigame,
    Mobs,
    Modded,
    Multiplayer,
    Optimization,
    Quests,
    Realistic,
    SemiRealistic,
    Simplistic,
    Social,
    Storage,
    Technology,
    Themed,
    Transportation,
    Tweaks,
    Utility,
    VanillaLike,
    Worldgen,
    Resolution8xOrLower,
    Resolution16x,
    Resolution32x,
    Resolution48x,
    Resolution64x,
    Resolution128x,
    Resolution256x,
    Resolution512xOrHigher,
}

/// Appends `value` unless the list already has it, keeping first-seen order.
pub(crate) fn push_unique<T: PartialEq>(list: &mut Vec<T>, value: T) {
    if !list.contains(&value) {
        list.push(value);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProjectSort {
    #[default]
    Downloads,
    Updated,
    Relevance,
}

/// What the merged search lists and how it is narrowed. `None` means "any".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSearchFilters {
    pub kind: ProjectKind,
    /// A Minecraft version id such as `1.20.1`.
    pub game_version: Option<String>,
    /// A project matches when it supports any of these; empty means any loader.
    /// Only kinds with loaders accept any.
    pub loaders: Vec<ModpackLoader>,
    /// A project must have every one of these; empty means any category.
    /// Each must belong to the kind.
    pub categories: Vec<ProjectCategory>,
    /// Search only this source; `None` searches both.
    pub source: Option<ModpackSource>,
    pub sort: ProjectSort,
}

impl ProjectSearchFilters {
    /// The game version without surrounding spaces, or `None` when blank.
    pub(crate) fn game_version(&self) -> Option<&str> {
        self.game_version
            .as_deref()
            .map(str::trim)
            .filter(|version| !version.is_empty())
    }
}
