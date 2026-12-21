//! Store-style discovery: the merged project search and one project's details.

use reqwest::Client;

use super::types::{
    ModpackSource, ProjectDetails, ProjectKind, ProjectListItem, ProjectSearchFilters,
    ProjectSearchPage, ProjectSort, SourcePage,
};
use super::{curseforge, modrinth};
use crate::{CoreError, Result};

/// Results each source contributes to one page of the merged search.
const PAGE_SIZE_PER_SOURCE: u32 = 10;

/// Searches Modrinth and CurseForge (when `LICHT_CURSEFORGE_API_KEY` is set)
/// for projects of `filters.kind`, narrowed by `filters`.
///
/// Both sources are asked for the same 1-based `page`, and that page is ordered
/// by `filters.sort`. The order is exact within a page, not across pages.
pub async fn search_projects(
    client: &Client,
    query: &str,
    page: u32,
    filters: &ProjectSearchFilters,
) -> Result<ProjectSearchPage> {
    if page == 0 {
        return Err(CoreError::ModpackMeta {
            detail: "search_page_zero".into(),
        });
    }
    check_filters_fit_kind(filters)?;
    let offset = u64::from(page - 1) * u64::from(PAGE_SIZE_PER_SOURCE);
    let modrinth_search = async {
        if !searches_modrinth(filters) {
            return None;
        }
        Some(modrinth::search_modrinth(client, query, offset, PAGE_SIZE_PER_SOURCE, filters).await)
    };
    let curseforge_search = async {
        if !searches_curseforge(filters) {
            return Ok(SourceOutcome::Skipped);
        }
        let only_curseforge = filters.source == Some(ModpackSource::Curseforge);
        let result =
            curseforge::search_curseforge(client, query, offset, PAGE_SIZE_PER_SOURCE, filters)
                .await;
        curseforge_outcome(result, only_curseforge)
    };
    let (modrinth_page, curseforge_page) = tokio::join!(modrinth_search, curseforge_search);
    assemble_page(page, modrinth_page, curseforge_page?, filters.sort)
}

/// Rejects a loader or category the kind does not have, instead of searching
/// for something no project of that kind can match.
fn check_filters_fit_kind(filters: &ProjectSearchFilters) -> Result<()> {
    if !filters.loaders.is_empty() && !filters.kind.has_loaders() {
        return Err(CoreError::ModpackMeta {
            detail: "search_loaders_not_for_kind".into(),
        });
    }
    let categories = filters.kind.categories();
    if !filters
        .categories
        .iter()
        .all(|category| categories.contains(category))
    {
        return Err(CoreError::ModpackMeta {
            detail: "search_category_not_for_kind".into(),
        });
    }
    Ok(())
}

/// What one source contributed to a search.
#[derive(Debug)]
enum SourceOutcome {
    Found(SourcePage),
    /// Not searched: filtered out, or not offered (no CurseForge key).
    Skipped,
    /// Searched, but the request failed; the page is missing its results.
    Failed,
}

/// When both sources are searched, a CurseForge failure leaves its share out
/// so Modrinth results still show; a CurseForge-only search reports the error.
fn curseforge_outcome(result: Result<SourcePage>, only_curseforge: bool) -> Result<SourceOutcome> {
    match result {
        Ok(found) => Ok(SourceOutcome::Found(found)),
        Err(error) if only_curseforge => Err(error),
        // No key configured is the normal state for many users, not a failure.
        Err(CoreError::CurseforgeKeyMissing) => Ok(SourceOutcome::Skipped),
        Err(error) => {
            tracing::warn!(%error, "CurseForge search failed; showing Modrinth results only");
            Ok(SourceOutcome::Failed)
        }
    }
}

/// Builds the merged page. `modrinth` is `None` when Modrinth was not searched.
///
/// A Modrinth failure mirrors a CurseForge one: when CurseForge found results,
/// the page shows them and reports Modrinth as unavailable; otherwise there is
/// nothing to show and the search fails with Modrinth's error.
fn assemble_page(
    page: u32,
    modrinth: Option<Result<SourcePage>>,
    curseforge: SourceOutcome,
    sort: ProjectSort,
) -> Result<ProjectSearchPage> {
    let mut unavailable_sources = Vec::new();
    let mut sources = Vec::new();
    match modrinth {
        None => {}
        Some(Ok(found)) => sources.push(found),
        Some(Err(error)) => {
            if !matches!(curseforge, SourceOutcome::Found(_)) {
                return Err(error);
            }
            tracing::warn!(%error, "Modrinth search failed; showing CurseForge results only");
            unavailable_sources.push(ModpackSource::Modrinth);
        }
    }
    match curseforge {
        SourceOutcome::Found(found) => sources.push(found),
        SourceOutcome::Skipped => {}
        SourceOutcome::Failed => unavailable_sources.push(ModpackSource::Curseforge),
    }
    Ok(ProjectSearchPage {
        unavailable_sources,
        ..merge_search_pages(page, sources, sort)
    })
}

/// Sources this build can search: Modrinth always, CurseForge with a key.
pub fn available_modpack_sources() -> Vec<ModpackSource> {
    sources_offered(curseforge::curseforge_api_key().is_ok())
}

fn sources_offered(curseforge_configured: bool) -> Vec<ModpackSource> {
    let mut sources = vec![ModpackSource::Modrinth];
    if curseforge_configured {
        sources.push(ModpackSource::Curseforge);
    }
    sources
}

fn searches_modrinth(filters: &ProjectSearchFilters) -> bool {
    filters.source != Some(ModpackSource::Curseforge)
}

/// CurseForge sits out when another source was picked or it has no match for
/// one of the chosen categories.
fn searches_curseforge(filters: &ProjectSearchFilters) -> bool {
    filters.source != Some(ModpackSource::Modrinth)
        && filters
            .categories
            .iter()
            .all(|category| curseforge::serves_category(filters.kind, *category))
}

fn merge_search_pages(page: u32, sources: Vec<SourcePage>, sort: ProjectSort) -> ProjectSearchPage {
    let largest = sources.iter().map(|source| source.total).max().unwrap_or(0);
    let page_count = largest.div_ceil(u64::from(PAGE_SIZE_PER_SOURCE));
    let lists: Vec<Vec<ProjectListItem>> = sources.into_iter().map(|source| source.items).collect();
    let items = match sort {
        ProjectSort::Downloads => {
            let mut items: Vec<ProjectListItem> = lists.into_iter().flatten().collect();
            items.sort_by_key(|item| std::cmp::Reverse(item.downloads));
            items
        }
        ProjectSort::Updated => {
            let mut items: Vec<ProjectListItem> = lists.into_iter().flatten().collect();
            // RFC 3339 UTC timestamps compare correctly as text (to the second);
            // items without a date go last because `None` sorts before `Some`.
            items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            items
        }
        // Relevance scores are not comparable across sources, so take turns
        // and keep each source's own order.
        ProjectSort::Relevance => interleave(lists),
    };
    ProjectSearchPage {
        items,
        page,
        page_count: u32::try_from(page_count).unwrap_or(u32::MAX),
        unavailable_sources: Vec::new(),
    }
}

pub(in crate::modpacks) fn interleave(lists: Vec<Vec<ProjectListItem>>) -> Vec<ProjectListItem> {
    let mut iterators: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut items = Vec::new();
    loop {
        let before = items.len();
        for iterator in &mut iterators {
            items.extend(iterator.next());
        }
        if items.len() == before {
            return items;
        }
    }
}

/// Store page data for one project, with its description already sanitized.
/// Fails when the project is not of `kind`.
pub async fn get_project(
    client: &Client,
    source: ModpackSource,
    kind: ProjectKind,
    project_id: &str,
) -> Result<ProjectDetails> {
    match source {
        ModpackSource::Modrinth => modrinth::get_modrinth_project(client, kind, project_id).await,
        ModpackSource::Curseforge => curseforge::get_curseforge_mod(client, kind, project_id).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modpacks::types::ProjectCategory;

    fn item(name: &str, source: ModpackSource, downloads: u64) -> ProjectListItem {
        ProjectListItem {
            id: name.into(),
            source,
            name: name.into(),
            description: String::new(),
            downloads,
            icon_url: None,
            author: String::new(),
            updated_at: None,
            loaders: Vec::new(),
            categories: Vec::new(),
        }
    }

    fn updated(name: &str, source: ModpackSource, at: Option<&str>) -> ProjectListItem {
        ProjectListItem {
            updated_at: at.map(str::to_string),
            ..item(name, source, 0)
        }
    }

    fn names(page: &ProjectSearchPage) -> Vec<&str> {
        page.items.iter().map(|item| item.name.as_str()).collect()
    }

    fn two_sources(
        modrinth: Vec<ProjectListItem>,
        curseforge: Vec<ProjectListItem>,
    ) -> Vec<SourcePage> {
        vec![
            SourcePage {
                items: modrinth,
                total: 25,
            },
            SourcePage {
                items: curseforge,
                total: 12,
            },
        ]
    }

    #[test]
    fn merges_both_sources_sorted_by_downloads() {
        let page = merge_search_pages(
            2,
            two_sources(
                vec![item("a", ModpackSource::Modrinth, 5)],
                vec![item("b", ModpackSource::Curseforge, 9)],
            ),
            ProjectSort::Downloads,
        );
        assert_eq!(names(&page), vec!["b", "a"]);
        assert_eq!(page.page, 2);
        assert_eq!(page.page_count, 3);
    }

    #[test]
    fn sorts_by_last_update_with_undated_items_last() {
        let page = merge_search_pages(
            1,
            two_sources(
                vec![
                    updated(
                        "old",
                        ModpackSource::Modrinth,
                        Some("2026-01-02T00:00:00.5Z"),
                    ),
                    updated("undated", ModpackSource::Modrinth, None),
                ],
                vec![updated(
                    "new",
                    ModpackSource::Curseforge,
                    Some("2026-11-08T00:51:06.56Z"),
                )],
            ),
            ProjectSort::Updated,
        );
        assert_eq!(names(&page), vec!["new", "old", "undated"]);
    }

    #[test]
    fn relevance_takes_turns_and_keeps_each_source_order() {
        let page = merge_search_pages(
            1,
            two_sources(
                vec![
                    item("m1", ModpackSource::Modrinth, 1),
                    item("m2", ModpackSource::Modrinth, 2),
                    item("m3", ModpackSource::Modrinth, 3),
                ],
                vec![item("c1", ModpackSource::Curseforge, 9)],
            ),
            ProjectSort::Relevance,
        );
        assert_eq!(names(&page), vec!["m1", "c1", "m2", "m3"]);
    }

    #[test]
    fn no_hits_means_no_pages() {
        let page = merge_search_pages(
            1,
            vec![SourcePage {
                items: vec![],
                total: 0,
            }],
            ProjectSort::Downloads,
        );
        assert!(page.items.is_empty());
        assert_eq!(page.page_count, 0);
    }

    #[test]
    fn the_source_filter_picks_which_apis_are_searched() {
        let both = ProjectSearchFilters::default();
        assert!(searches_modrinth(&both) && searches_curseforge(&both));

        let modrinth_only = ProjectSearchFilters {
            source: Some(ModpackSource::Modrinth),
            ..ProjectSearchFilters::default()
        };
        assert!(searches_modrinth(&modrinth_only) && !searches_curseforge(&modrinth_only));

        let curseforge_only = ProjectSearchFilters {
            source: Some(ModpackSource::Curseforge),
            ..ProjectSearchFilters::default()
        };
        assert!(!searches_modrinth(&curseforge_only) && searches_curseforge(&curseforge_only));
    }

    #[test]
    fn a_category_curseforge_lacks_leaves_it_out() {
        let with_optimization = ProjectSearchFilters {
            categories: vec![ProjectCategory::Magic, ProjectCategory::Optimization],
            ..ProjectSearchFilters::default()
        };
        assert!(searches_modrinth(&with_optimization) && !searches_curseforge(&with_optimization));

        let magic_and_tech = ProjectSearchFilters {
            categories: vec![ProjectCategory::Magic, ProjectCategory::Technology],
            ..ProjectSearchFilters::default()
        };
        assert!(searches_curseforge(&magic_and_tech));

        let mod_optimization = ProjectSearchFilters {
            kind: ProjectKind::Mod,
            categories: vec![ProjectCategory::Optimization],
            ..ProjectSearchFilters::default()
        };
        assert!(searches_curseforge(&mod_optimization));
    }

    #[test]
    fn filters_must_fit_the_kind() {
        let fits = |filters: ProjectSearchFilters| check_filters_fit_kind(&filters).is_ok();
        assert!(fits(ProjectSearchFilters {
            kind: ProjectKind::Mod,
            loaders: vec![crate::modpacks::types::ModpackLoader::Fabric],
            categories: vec![ProjectCategory::Worldgen],
            ..ProjectSearchFilters::default()
        }));
        assert!(!fits(ProjectSearchFilters {
            kind: ProjectKind::Shader,
            loaders: vec![crate::modpacks::types::ModpackLoader::Fabric],
            ..ProjectSearchFilters::default()
        }));
        assert!(!fits(ProjectSearchFilters {
            kind: ProjectKind::Modpack,
            categories: vec![ProjectCategory::Worldgen],
            ..ProjectSearchFilters::default()
        }));
    }

    #[tokio::test]
    async fn a_category_of_another_kind_is_rejected_before_any_request() {
        let client = Client::new();
        let filters = ProjectSearchFilters {
            kind: ProjectKind::ResourcePack,
            categories: vec![ProjectCategory::Quests],
            ..ProjectSearchFilters::default()
        };
        assert!(search_projects(&client, "", 1, &filters).await.is_err());
    }

    fn page_of(name: &str) -> SourcePage {
        SourcePage {
            items: vec![item(name, ModpackSource::Curseforge, 1)],
            total: 1,
        }
    }

    #[test]
    fn a_failing_curseforge_leaves_modrinth_results_when_both_are_searched() {
        let failed = curseforge_outcome(Err(CoreError::CurseforgeKeyRejected), false);
        assert!(matches!(failed, Ok(SourceOutcome::Failed)));
        let missing = curseforge_outcome(Err(CoreError::CurseforgeKeyMissing), false);
        assert!(matches!(missing, Ok(SourceOutcome::Skipped)));
        let found = curseforge_outcome(Ok(page_of("c")), false).expect("ok");
        assert!(matches!(found, SourceOutcome::Found(page) if page.items.len() == 1));
    }

    fn modrinth_found() -> Option<Result<SourcePage>> {
        Some(Ok(page_of("m")))
    }

    fn modrinth_failed() -> Option<Result<SourcePage>> {
        Some(Err(CoreError::ModpackMeta {
            detail: "modrinth_search_http_503".into(),
        }))
    }

    #[tokio::test]
    async fn a_failed_source_is_reported_but_a_skipped_one_is_not() {
        let (result, connection_failed) = crate::modpacks::track_store_connections(async {
            let failed = curseforge_outcome(Err(CoreError::CurseforgeKeyRejected), false)?;
            assemble_page(1, modrinth_found(), failed, ProjectSort::Downloads)
        })
        .await;
        let failed = result.expect("page");
        assert_eq!(failed.unavailable_sources, vec![ModpackSource::Curseforge]);
        assert!(!connection_failed);
        assert_eq!(failed.items.len(), 1);

        let skipped = assemble_page(
            1,
            modrinth_found(),
            SourceOutcome::Skipped,
            ProjectSort::Downloads,
        )
        .expect("page");
        assert!(skipped.unavailable_sources.is_empty());

        let found = assemble_page(
            1,
            modrinth_found(),
            SourceOutcome::Found(page_of("c")),
            ProjectSort::Downloads,
        )
        .expect("page");
        assert!(found.unavailable_sources.is_empty());
        assert_eq!(found.items.len(), 2);
    }

    async fn failed_curseforge_search() -> Result<SourceOutcome> {
        let client = Client::builder().no_proxy().build().expect("client");
        let url = crate::test_http::closed_loopback_url().await;
        let error = crate::modpacks::send_store_request(client.get(url))
            .await
            .expect_err("connection refused");
        curseforge_outcome(Err(error), false)
    }

    #[tokio::test]
    async fn a_partial_search_reports_connection_failure_only_to_the_client_owner() {
        let _guard = crate::test_http::lock_local_http().await;
        let (result, failed) = crate::modpacks::track_store_connections(async {
            let curseforge = failed_curseforge_search().await?;
            assemble_page(1, modrinth_found(), curseforge, ProjectSort::Downloads)
        })
        .await;
        let page = result.expect("page");
        assert!(failed);
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.unavailable_sources, [ModpackSource::Curseforge]);
        let json = serde_json::to_value(page).expect("public page");
        assert!(json.get("connectionFailed").is_none());
    }

    #[test]
    fn a_failing_modrinth_leaves_curseforge_results_when_both_are_searched() {
        let page = assemble_page(
            1,
            modrinth_failed(),
            SourceOutcome::Found(page_of("c")),
            ProjectSort::Downloads,
        )
        .expect("CurseForge results still make a page");
        assert_eq!(page.unavailable_sources, vec![ModpackSource::Modrinth]);
        assert_eq!(names(&page), vec!["c"]);
    }

    #[tokio::test]
    async fn a_modrinth_http_error_preserves_the_curseforge_connection_failure() {
        let _guard = crate::test_http::lock_local_http().await;
        let (result, failed) = crate::modpacks::track_store_connections(async {
            let curseforge = failed_curseforge_search().await?;
            assemble_page(1, modrinth_failed(), curseforge, ProjectSort::Downloads)
        })
        .await;
        assert!(
            matches!(result, Err(CoreError::ModpackMeta { detail }) if detail == "modrinth_search_http_503")
        );
        assert!(failed);
    }

    #[test]
    fn a_failing_modrinth_without_curseforge_results_fails_the_search() {
        for curseforge in [SourceOutcome::Skipped, SourceOutcome::Failed] {
            assert!(matches!(
                assemble_page(1, modrinth_failed(), curseforge, ProjectSort::Downloads),
                Err(CoreError::ModpackMeta { detail }) if detail == "modrinth_search_http_503"
            ));
        }
    }

    #[test]
    fn curseforge_is_offered_only_with_a_key() {
        assert_eq!(sources_offered(false), vec![ModpackSource::Modrinth]);
        assert_eq!(
            sources_offered(true),
            vec![ModpackSource::Modrinth, ModpackSource::Curseforge]
        );
    }

    #[test]
    fn a_curseforge_only_search_reports_why_it_failed() {
        assert!(matches!(
            curseforge_outcome(Err(CoreError::CurseforgeKeyRejected), true),
            Err(CoreError::CurseforgeKeyRejected)
        ));
        assert!(matches!(
            curseforge_outcome(Err(CoreError::CurseforgeKeyMissing), true),
            Err(CoreError::CurseforgeKeyMissing)
        ));
    }

    #[tokio::test]
    async fn page_zero_is_rejected_before_any_request() {
        let client = Client::new();
        let filters = ProjectSearchFilters::default();
        assert!(search_projects(&client, "", 0, &filters).await.is_err());
    }
}
