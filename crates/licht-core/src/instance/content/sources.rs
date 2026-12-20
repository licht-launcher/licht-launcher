use std::fs;
use std::path::{Path, PathBuf};

use super::DISABLED_SUFFIX;
use super::files::content_file;
use crate::Result;
use crate::hashes::sha1_hex;
use crate::store::repositories::content_sources::ContentSource;

const CONTENT_DIRECTORIES: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];

/// A recorded file that is still in the instance as it was installed, enabled or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct InstalledCopy {
    pub source: ContentSource,
    pub path: PathBuf,
}

/// The recorded files still on disk unchanged. A row whose file was removed, renamed
/// or replaced describes nothing and is left out.
pub(super) fn installed_copies(
    root: &Path,
    rows: impl IntoIterator<Item = ContentSource>,
) -> Result<Vec<InstalledCopy>> {
    let mut copies = Vec::new();
    for source in rows {
        if let Some(path) = existing_copy(root, &source)? {
            copies.push(InstalledCopy { source, path });
        }
    }
    Ok(copies)
}

fn existing_copy(root: &Path, source: &ContentSource) -> Result<Option<PathBuf>> {
    let Some((directory, name)) = source.relative_path.split_once('/') else {
        return Ok(None);
    };
    if !CONTENT_DIRECTORIES.contains(&directory) {
        return Ok(None);
    }
    let enabled = content_file(root, directory, name)?;
    let disabled = content_file(root, directory, &format!("{name}{DISABLED_SUFFIX}"))?;
    for path in [enabled, disabled] {
        match fs::read(&path) {
            Ok(bytes) if sha1_hex(&bytes) == source.sha1 => return Ok(Some(path)),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ModpackSource;
    use licht_testkit::temp::TempDir;

    fn row(relative_path: &str, contents: &[u8]) -> ContentSource {
        ContentSource {
            relative_path: relative_path.into(),
            source: ModpackSource::Modrinth,
            project_id: "AANobbMI".into(),
            version_id: "v1".into(),
            sha1: sha1_hex(contents),
        }
    }

    #[test]
    fn finds_unchanged_files_enabled_or_disabled() {
        let temp = TempDir::new("installed-copies");
        let root = temp.path();
        fs::create_dir_all(root.join("mods")).expect("mods");
        fs::write(root.join("mods/sodium.jar"), b"sodium").expect("sodium");
        fs::write(root.join("mods/lithium.jar.disabled"), b"lithium").expect("lithium");
        fs::write(root.join("mods/iris.jar"), b"changed").expect("iris");

        let copies = installed_copies(
            root,
            [
                row("mods/sodium.jar", b"sodium"),
                row("mods/lithium.jar", b"lithium"),
                row("mods/iris.jar", b"iris"),
                row("mods/missing.jar", b"missing"),
                row("config/sodium.jar", b"sodium"),
            ],
        )
        .expect("copies");

        assert_eq!(
            copies
                .iter()
                .map(|copy| copy.path.clone())
                .collect::<Vec<_>>(),
            vec![
                root.join("mods/sodium.jar"),
                root.join("mods/lithium.jar.disabled")
            ]
        );
    }
}
