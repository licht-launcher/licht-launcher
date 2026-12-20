//! The single file a store version ships for a mod, resource pack or shader, and
//! its verified download.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use reqwest::Client;

use super::types::{ModpackLoader, ModpackSource, ProjectKind};
use super::{curseforge, modrinth};
use crate::download::{DEFAULT_RETRY, download_file};
use crate::hashes::sha1_hex;
use crate::{CoreError, DownloadControl, Result};

/// The file a version installs, with every hash the store published for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContentFile {
    pub file_name: String,
    pub url: String,
    pub hashes: ContentHashes,
    pub game_versions: Vec<String>,
    pub loaders: Vec<ModpackLoader>,
    /// Projects of the same store this version needs to run.
    pub dependencies: Vec<ContentDependency>,
}

/// A project a version requires, and the exact version it names, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContentDependency {
    pub project_id: String,
    pub version_id: Option<String>,
}

/// Lowercase hex digests. Modrinth always has SHA1 and SHA512; CurseForge has SHA1,
/// MD5 or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ContentHashes {
    Modrinth {
        sha1: String,
        sha512: String,
    },
    Curseforge {
        sha1: Option<String>,
        md5: Option<String>,
    },
}

/// Reads the file `version_id` of `project_id` installs. The store must confirm the
/// version belongs to the project.
pub(crate) async fn resolve_content_file(
    client: &Client,
    source: ModpackSource,
    kind: ProjectKind,
    project_id: &str,
    version_id: &str,
) -> Result<ContentFile> {
    match source {
        ModpackSource::Modrinth => {
            modrinth::get_modrinth_content_file(client, kind, project_id, version_id).await
        }
        ModpackSource::Curseforge => {
            curseforge::get_curseforge_content_file(client, kind, project_id, version_id).await
        }
    }
}

/// Local files, hashed the way their store identifies a file: SHA1 on Modrinth,
/// the fingerprint on CurseForge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StoreKeys {
    Modrinth(Vec<String>),
    Curseforge(Vec<u32>),
}

impl StoreKeys {
    pub(crate) fn new(source: ModpackSource) -> Self {
        match source {
            ModpackSource::Modrinth => Self::Modrinth(Vec::new()),
            ModpackSource::Curseforge => Self::Curseforge(Vec::new()),
        }
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) {
        match self {
            Self::Modrinth(keys) => keys.push(sha1_hex(bytes)),
            Self::Curseforge(keys) => keys.push(curseforge::curseforge_fingerprint(bytes)),
        }
    }
}

/// The store projects the files are versions of. Files the store does not know
/// add nothing.
pub(crate) async fn identify_projects(
    client: &Client,
    keys: &StoreKeys,
) -> Result<HashSet<String>> {
    Ok(match keys {
        StoreKeys::Modrinth(sha1s) => modrinth::identify_modrinth_files(client, sha1s)
            .await?
            .into_values()
            .collect(),
        StoreKeys::Curseforge(fingerprints) => {
            curseforge::identify_curseforge_files(client, fingerprints)
                .await?
                .into_iter()
                .map(|found| found.mod_id.to_string())
                .collect()
        }
    })
}

/// Puts `file` at `destination` and returns its SHA1. A file already there stays
/// when it matches every published hash and is refused otherwise. A new one comes
/// from the store's CDN only and is removed again unless every published hash matches.
pub(crate) async fn place_content_file(file: &ContentFile, destination: &Path) -> Result<String> {
    let client = match file.hashes {
        ContentHashes::Modrinth { .. } => super::mrpack::mrpack_download_client()?,
        ContentHashes::Curseforge { .. } => curseforge::content_cdn_client()?,
    };
    place_with(&client, file, destination).await
}

/// [`place_content_file`] with the download client given, so tests can serve the file.
async fn place_with(client: &Client, file: &ContentFile, destination: &Path) -> Result<String> {
    if tokio::fs::try_exists(destination).await? {
        let (path, hashes) = (destination.to_path_buf(), file.hashes.clone());
        let matches = tokio::task::spawn_blocking(move || matches_hashes(&path, &hashes))
            .await
            .map_err(join_error)??;
        if !matches {
            return Err(CoreError::ContentFileExists {
                name: file.file_name.clone(),
            });
        }
    } else {
        download(client, file, destination).await?;
    }
    let path = destination.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<String> { Ok(sha1_hex(&fs::read(path)?)) })
        .await
        .map_err(join_error)?
}

async fn download(client: &Client, file: &ContentFile, destination: &Path) -> Result<()> {
    match &file.hashes {
        ContentHashes::Modrinth { sha1, sha512 } => {
            download_file(client, &file.url, destination, sha1, DEFAULT_RETRY).await?;
            super::file_hashes::ensure_sha512(destination, sha512, &DownloadControl::new()).await
        }
        ContentHashes::Curseforge { sha1, md5 } => {
            // Without a SHA1 the download itself is unverified, so the MD5 check below is
            // the one that decides whether the file stays.
            let expected_sha1 = sha1.as_deref().unwrap_or_default();
            download_file(client, &file.url, destination, expected_sha1, DEFAULT_RETRY).await?;
            let Some(md5) = md5.clone() else {
                return Ok(());
            };
            let path = destination.to_path_buf();
            tokio::task::spawn_blocking(move || super::file_hashes::ensure_md5(&path, &md5))
                .await
                .map_err(join_error)?
        }
    }
}

fn matches_hashes(path: &Path, hashes: &ContentHashes) -> Result<bool> {
    match hashes {
        ContentHashes::Modrinth { sha1, sha512 } => Ok(super::file_hashes::hash_file(path)?
            .is_some_and(|(actual_sha1, actual_sha512)| {
                actual_sha1 == *sha1 && actual_sha512 == *sha512
            })),
        ContentHashes::Curseforge { sha1, md5 } => {
            if let Some(sha1) = sha1
                && sha1_hex(&fs::read(path)?) != *sha1
            {
                return Ok(false);
            }
            if let Some(md5) = md5
                && super::file_hashes::file_hash_md5(path)?.as_deref() != Some(md5.as_str())
            {
                return Ok(false);
            }
            Ok(true)
        }
    }
}

fn join_error(error: tokio::task::JoinError) -> CoreError {
    std::io::Error::other(format!("content file worker failed: {error}")).into()
}

/// A store hash as lowercase hex of `len` characters, or `None` when it is absent or
/// blank. Anything else cannot be checked, so the version is refused.
pub(super) fn hex_hash(value: Option<&str>, len: usize, label: &str) -> Result<Option<String>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.len() != len || !value.chars().all(|character| character.is_ascii_hexdigit()) {
        return Err(CoreError::ModpackMeta {
            detail: format!("{label}_hash_invalid"),
        });
    }
    Ok(Some(value.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::{lock_local_http, serve_once};
    use licht_testkit::temp::TempDir;
    use sha2::{Digest, Sha512};

    const BODY: &[u8] = b"hello world";
    const RESPONSE: &str =
        "HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nhello world";

    fn modrinth_file(url: &str, sha512: String) -> ContentFile {
        ContentFile {
            file_name: "a.jar".into(),
            url: url.into(),
            hashes: ContentHashes::Modrinth {
                sha1: sha1_hex(BODY),
                sha512,
            },
            game_versions: vec!["1.20.1".into()],
            loaders: vec![ModpackLoader::Fabric],
            dependencies: Vec::new(),
        }
    }

    fn body_sha512() -> String {
        crate::hashes::hex_encode(Sha512::digest(BODY).as_slice())
    }

    #[tokio::test]
    async fn downloads_a_new_file_and_returns_its_sha1() {
        let _guard = lock_local_http().await;
        let temp = TempDir::new("content-place");
        let destination = temp.path().join("a.jar");
        let (url, _server) = serve_once(RESPONSE).await;
        let sha1 = place_with(
            &Client::new(),
            &modrinth_file(&url, body_sha512()),
            &destination,
        )
        .await
        .expect("placed");
        assert_eq!(sha1, sha1_hex(BODY));
        assert_eq!(std::fs::read(&destination).expect("file"), BODY);
    }

    #[tokio::test]
    async fn removes_a_download_whose_sha512_does_not_match() {
        let _guard = lock_local_http().await;
        let temp = TempDir::new("content-place-sha512");
        let destination = temp.path().join("a.jar");
        let (url, _server) = serve_once(RESPONSE).await;
        let result = place_with(
            &Client::new(),
            &modrinth_file(&url, "a".repeat(128)),
            &destination,
        )
        .await;
        assert!(matches!(result, Err(CoreError::Sha512Mismatch { .. })));
        assert!(!destination.exists());
    }

    #[tokio::test]
    async fn removes_a_curseforge_download_whose_md5_does_not_match() {
        let _guard = lock_local_http().await;
        let temp = TempDir::new("content-place-md5");
        let destination = temp.path().join("a.jar");
        let (url, _server) = serve_once(RESPONSE).await;
        let mut file = modrinth_file(&url, body_sha512());
        file.hashes = ContentHashes::Curseforge {
            sha1: None,
            md5: Some("b".repeat(32)),
        };
        let result = place_with(&Client::new(), &file, &destination).await;
        assert!(matches!(result, Err(CoreError::Md5Mismatch { .. })));
        assert!(!destination.exists());
    }

    #[tokio::test]
    async fn keeps_an_identical_file_without_downloading_it() {
        let temp = TempDir::new("content-place-same");
        let destination = temp.path().join("a.jar");
        std::fs::write(&destination, BODY).expect("existing");
        let file = modrinth_file("https://cdn.modrinth.com/unreachable.jar", body_sha512());
        let sha1 = place_with(&Client::new(), &file, &destination)
            .await
            .expect("kept");
        assert_eq!(sha1, sha1_hex(BODY));
    }

    #[tokio::test]
    async fn refuses_to_replace_a_different_file_with_the_same_name() {
        let temp = TempDir::new("content-place-conflict");
        let destination = temp.path().join("a.jar");
        std::fs::write(&destination, b"user file").expect("existing");
        let file = modrinth_file("https://cdn.modrinth.com/unreachable.jar", body_sha512());
        match place_with(&Client::new(), &file, &destination).await {
            Err(CoreError::ContentFileExists { name }) => assert_eq!(name, "a.jar"),
            other => panic!("expected a conflict, got {other:?}"),
        }
        assert_eq!(std::fs::read(&destination).expect("file"), b"user file");
    }

    #[test]
    fn normalizes_a_hash_and_treats_a_blank_one_as_absent() {
        assert_eq!(
            hex_hash(Some(" ABCDEF0123 "), 10, "test").expect("hash"),
            Some("abcdef0123".to_string())
        );
        assert_eq!(hex_hash(Some("  "), 10, "test").expect("blank"), None);
        assert_eq!(hex_hash(None, 10, "test").expect("missing"), None);
    }

    #[test]
    fn refuses_a_hash_of_the_wrong_length_or_alphabet() {
        for value in ["abc", "zzzzzzzzzz"] {
            match hex_hash(Some(value), 10, "modrinth") {
                Err(CoreError::ModpackMeta { detail }) => {
                    assert_eq!(detail, "modrinth_hash_invalid");
                }
                other => panic!("expected an invalid hash for {value}, got {other:?}"),
            }
        }
    }
}
