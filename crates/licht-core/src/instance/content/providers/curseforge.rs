use std::path::Path;

use reqwest::Client;
use serde::Deserialize;

use super::{ContentMetadata, InstanceContentKind};
use crate::modpacks::curseforge::{curseforge_fingerprint, identify_curseforge_files};

/// Identifies the file by its CurseForge fingerprint. Nothing is read or sent
/// without an API key.
pub(super) async fn fetch_curseforge_fingerprint(
    client: &Client,
    kind: InstanceContentKind,
    path: &Path,
) -> Option<ContentMetadata> {
    let key = std::env::var("LICHT_CURSEFORGE_API_KEY").ok()?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ModResponse {
        data: ModData,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ModData {
        class_id: Option<u64>,
        name: String,
        logo: Option<Logo>,
    }
    #[derive(Deserialize)]
    struct Logo {
        url: Option<String>,
    }
    let path = path.to_path_buf();
    let fingerprint = tokio::task::spawn_blocking(move || {
        std::fs::read(path).map(|bytes| curseforge_fingerprint(&bytes))
    })
    .await
    .ok()?
    .ok()?;
    let found = identify_curseforge_files(client, &[fingerprint])
        .await
        .ok()?
        .into_iter()
        .next()?;
    let project = client
        .get(format!(
            "https://api.curseforge.com/v1/mods/{}",
            found.mod_id
        ))
        .header("x-api-key", key)
        .send()
        .await
        .ok()?
        .json::<ModResponse>()
        .await
        .ok()?;
    let expected = match kind {
        InstanceContentKind::Mods => 6,
        InstanceContentKind::ResourcePacks => 12,
        InstanceContentKind::ShaderPacks => 6552,
    };
    (project.data.class_id == Some(expected)).then_some(ContentMetadata {
        title: project.data.name,
        version: found.display_name,
        icon_url: project.data.logo.and_then(|logo| logo.url),
    })
}

pub(super) async fn fetch_curseforge_metadata(
    client: &Client,
    kind: InstanceContentKind,
    query: &str,
) -> Option<ContentMetadata> {
    let key = std::env::var("LICHT_CURSEFORGE_API_KEY").ok()?;
    let class_id = match kind {
        InstanceContentKind::Mods => 6,
        InstanceContentKind::ResourcePacks => 12,
        InstanceContentKind::ShaderPacks => 6552,
    };
    #[derive(Deserialize)]
    struct Hit {
        name: String,
        logo: Option<Logo>,
    }
    #[derive(Deserialize)]
    struct Logo {
        url: Option<String>,
    }
    #[derive(Deserialize)]
    struct Response {
        data: Vec<Hit>,
    }
    let url = format!(
        "https://api.curseforge.com/v1/mods/search?{}",
        url::form_urlencoded::Serializer::new(String::new())
            .append_pair("gameId", "432")
            .append_pair("classId", &class_id.to_string())
            .append_pair("searchFilter", query)
            .append_pair("pageSize", "10")
            .finish()
    );
    let response = client
        .get(url)
        .header("x-api-key", key)
        .send()
        .await
        .ok()?
        .json::<Response>()
        .await
        .ok()?;
    response.data.into_iter().next().map(|hit| ContentMetadata {
        title: hit.name,
        version: None,
        icon_url: hit.logo.and_then(|logo| logo.url),
    })
}
