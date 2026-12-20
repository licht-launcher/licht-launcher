//! Mods in an instance that the launcher has no record of, identified by their store.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use reqwest::Client;

use super::DISABLED_SUFFIX;
use crate::modpacks::content_file::{StoreKeys, identify_projects};
use crate::{ModpackSource, Result};

/// The jars in the instance's mods folder, enabled or disabled, other than `known`.
pub(super) fn unrecorded_mods(root: &Path, known: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let directory = root.join("mods");
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let name = name.strip_suffix(DISABLED_SUFFIX).unwrap_or(&name);
        let path = entry.path();
        if name.ends_with(".jar") && !known.contains(&path) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// The projects of `source` the files are versions of. Only hashes leave the
/// device; a file removed meanwhile is skipped.
pub(super) async fn identified_projects(
    client: &Client,
    source: ModpackSource,
    files: Vec<PathBuf>,
) -> Result<HashSet<String>> {
    if files.is_empty() {
        return Ok(HashSet::new());
    }
    let keys = tokio::task::spawn_blocking(move || store_keys(source, &files))
        .await
        .map_err(|error| std::io::Error::other(format!("mod hashing worker failed: {error}")))??;
    identify_projects(client, &keys).await
}

fn store_keys(source: ModpackSource, files: &[PathBuf]) -> Result<StoreKeys> {
    let mut keys = StoreKeys::new(source);
    for path in files {
        match fs::read(path) {
            Ok(bytes) => keys.push(&bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hashes::sha1_hex;
    use crate::modpacks::curseforge::curseforge_fingerprint;
    use licht_testkit::temp::TempDir;

    #[test]
    fn lists_unrecorded_jars_enabled_or_disabled() {
        let temp = TempDir::new("unrecorded-mods");
        let mods = temp.path().join("mods");
        fs::create_dir_all(mods.join("folder.jar")).expect("folder");
        for name in [
            "a.jar",
            "B.JAR.disabled",
            "known.jar",
            "notes.txt",
            "old.jar.licht-replaced",
        ] {
            fs::write(mods.join(name), name).expect("file");
        }

        let files = unrecorded_mods(temp.path(), &[mods.join("known.jar")]).expect("files");

        assert_eq!(files, vec![mods.join("B.JAR.disabled"), mods.join("a.jar")]);
    }

    #[test]
    fn an_instance_without_a_mods_folder_has_no_unrecorded_mods() {
        let temp = TempDir::new("unrecorded-mods-none");
        assert!(unrecorded_mods(temp.path(), &[]).expect("files").is_empty());
    }

    #[test]
    fn hashes_files_the_way_each_store_identifies_them() {
        let temp = TempDir::new("store-keys");
        let present = temp.path().join("a.jar");
        fs::write(&present, b"a b").expect("file");
        let files = [present, temp.path().join("gone.jar")];

        assert_eq!(
            store_keys(ModpackSource::Modrinth, &files).expect("keys"),
            StoreKeys::Modrinth(vec![sha1_hex(b"a b")])
        );
        assert_eq!(
            store_keys(ModpackSource::Curseforge, &files).expect("keys"),
            StoreKeys::Curseforge(vec![curseforge_fingerprint(b"ab")])
        );
    }
}
