use std::fs;
use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

use crate::cache::SharedCache;
use crate::instance::listing::system_time_ms;
use crate::{CoreError, Result};

const SCREENSHOTS_DIR: &str = "screenshots";
const IMAGE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

/// One image in an instance's `screenshots` folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InstanceScreenshot {
    pub name: String,
    /// Absolute path, for loading the image through the asset protocol.
    pub path: String,
    /// Unix epoch milliseconds. Modified time, which survives copying the file.
    #[ts(type = "number | null")]
    pub modified: Option<u64>,
}

/// Lists the images in an instance's `screenshots` folder, newest first.
///
/// An instance that has never taken a screenshot has no such folder, so a
/// missing folder yields an empty list.
pub fn list_instance_screenshots(
    cache: &SharedCache,
    folder: &str,
) -> Result<Vec<InstanceScreenshot>> {
    let root = cache.instance_dir(folder)?;
    if !root.is_dir() {
        return Err(CoreError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "instance directory is missing",
        )));
    }
    let dir = root.join(SCREENSHOTS_DIR);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };

    let mut screenshots = Vec::new();
    for entry in entries {
        let entry = entry?;
        // Symlinks are skipped so the list only names files inside the instance.
        if !entry.file_type()?.is_file() || !is_image(&entry.path()) {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        screenshots.push(InstanceScreenshot {
            name,
            path: entry.path().to_string_lossy().into_owned(),
            modified: entry.metadata()?.modified().ok().and_then(system_time_ms),
        });
    }

    screenshots.sort_by(|left, right| {
        right
            .modified
            .cmp(&left.modified)
            .then_with(|| right.name.cmp(&left.name))
    });
    Ok(screenshots)
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    use super::*;
    use licht_testkit::temp::TempDir;

    fn temp_cache(name: &str) -> (TempDir, SharedCache) {
        let temp = TempDir::new(&format!("instance-screenshots-{name}"));
        // Instances live beside the data directory, so nest it to keep them in `temp`.
        let cache = SharedCache::at(temp.path().join("data"));
        (temp, cache)
    }

    fn prepare_instance(cache: &SharedCache, folder: &str) -> PathBuf {
        let dir = cache.instance_dir(folder).expect("instance dir");
        fs::create_dir_all(&dir).expect("create instance");
        dir
    }

    fn write_at(path: &Path, modified: SystemTime) {
        fs::write(path, b"image").expect("write screenshot");
        fs::File::options()
            .write(true)
            .open(path)
            .expect("open screenshot")
            .set_modified(modified)
            .expect("set modified");
    }

    #[test]
    fn returns_an_empty_list_without_a_screenshots_folder() {
        let (_temp, cache) = temp_cache("none");
        prepare_instance(&cache, "classic");

        let screenshots = list_instance_screenshots(&cache, "classic").expect("list");
        assert!(screenshots.is_empty());
    }

    #[test]
    fn lists_only_image_files_with_absolute_paths() {
        let (_temp, cache) = temp_cache("images");
        let root = prepare_instance(&cache, "classic");
        let dir = root.join(SCREENSHOTS_DIR);
        fs::create_dir_all(dir.join("nested.png")).expect("nested dir");
        fs::write(dir.join("shot.PNG"), b"image").expect("png");
        fs::write(dir.join("notes.txt"), b"text").expect("txt");

        let screenshots = list_instance_screenshots(&cache, "classic").expect("list");
        assert_eq!(screenshots.len(), 1);
        assert_eq!(screenshots[0].name, "shot.PNG");
        assert_eq!(PathBuf::from(&screenshots[0].path), dir.join("shot.PNG"));
        assert!(screenshots[0].modified.is_some());
    }

    #[test]
    fn sorts_newest_first() {
        let (_temp, cache) = temp_cache("order");
        let root = prepare_instance(&cache, "classic");
        let dir = root.join(SCREENSHOTS_DIR);
        fs::create_dir_all(&dir).expect("screenshots dir");
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        write_at(&dir.join("old.png"), base);
        write_at(&dir.join("new.jpg"), base + Duration::from_secs(60));

        let screenshots = list_instance_screenshots(&cache, "classic").expect("list");
        let names: Vec<_> = screenshots.iter().map(|shot| shot.name.as_str()).collect();
        assert_eq!(names, ["new.jpg", "old.png"]);
    }

    #[test]
    fn rejects_missing_instance_directory() {
        let (_temp, cache) = temp_cache("missing");
        let error = list_instance_screenshots(&cache, "gone").expect_err("missing");
        assert!(matches!(error, CoreError::Io(_)));
    }
}
