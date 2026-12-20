use std::path::{Path, PathBuf};

use licht_installer::{Installation, InstallerState, LegalDocument};
use ts_rs::TS;

/// Set by `pnpm bindings`: write the export into `installer/src/lib/generated`
/// instead of comparing it.
const UPDATE_ENV: &str = "LICHT_UPDATE_BINDINGS";

fn generated_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/generated")
}

fn read_normalized(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n")
}

fn file_names(directory: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut names = entries
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    names.sort();
    names
}

#[test]
fn the_committed_bindings_match_ts_rs() {
    let actual =
        std::env::temp_dir().join(format!("licht-installer-bindings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&actual);
    std::fs::create_dir_all(&actual).expect("temp bindings");
    let config = ts_rs::Config::new().with_out_dir(&actual);
    InstallerState::export_all(&config).expect("installer state");
    Installation::export_all(&config).expect("installation");
    LegalDocument::export_all(&config).expect("legal document");

    let expected = generated_dir();
    let expected_names = file_names(&expected);
    let actual_names = file_names(&actual);
    if std::env::var_os(UPDATE_ENV).is_some() {
        std::fs::create_dir_all(&expected).expect("bindings directory");
        for name in &expected_names {
            if !actual_names.contains(name) {
                std::fs::remove_file(expected.join(name)).expect("remove a stale binding");
            }
        }
        for name in &actual_names {
            std::fs::copy(actual.join(name), expected.join(name)).expect("write a binding");
        }
        let _ = std::fs::remove_dir_all(actual);
        return;
    }
    assert_eq!(
        expected_names, actual_names,
        "installer/src/lib/generated is out of date: run `pnpm bindings` and commit it"
    );
    for name in expected_names {
        assert_eq!(
            read_normalized(&expected.join(&name)),
            read_normalized(&actual.join(&name)),
            "{name} is stale: run `pnpm bindings` and commit installer/src/lib/generated"
        );
    }
    let _ = std::fs::remove_dir_all(actual);
}
