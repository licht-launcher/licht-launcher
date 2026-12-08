use std::path::{Path, PathBuf};

use licht_core::{
    AccountProfile, DownloadJobSnapshot, DownloadProgress, GameExit, GameLine, GameLogEvent,
    InstallProgress, InstanceContentEntry, InstanceContentUpdate, InstanceEntry, InstanceFsEntry,
    InstancePlatform, InstanceSettings, JavaDetections, JavaPaths, JavaStatus, Settings,
    SettingsSnapshot, VersionSummary,
};
use licht_core::{StartupPreviewScenario, StartupProgress};
use ts_rs::TS;

fn generated_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/lib/generated")
}

fn read_normalized(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n")
}

fn file_names(directory: &Path) -> Vec<String> {
    let mut names = std::fs::read_dir(directory)
        .expect("bindings directory")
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
    let actual = std::env::temp_dir().join(format!("licht-bindings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&actual);
    std::fs::create_dir_all(&actual).expect("temp bindings");
    let config = ts_rs::Config::new().with_out_dir(&actual);
    VersionSummary::export_all(&config).expect("version summary");
    AccountProfile::export_all(&config).expect("account profile");
    InstanceEntry::export_all(&config).expect("instance entry");
    InstanceFsEntry::export_all(&config).expect("instance fs entry");
    licht_core::InstanceScreenshot::export_all(&config).expect("instance screenshot");
    InstanceContentEntry::export_all(&config).expect("instance content entry");
    InstancePlatform::export_all(&config).expect("instance platform");
    InstanceContentUpdate::export_all(&config).expect("instance content update");
    InstanceSettings::export_all(&config).expect("instance settings");
    DownloadProgress::export_all(&config).expect("progress");
    licht_core::DownloadTelemetry::export_all(&config).expect("download telemetry");
    licht_core::StorageSummary::export_all(&config).expect("storage summary");
    licht_core::AppUpdateState::export_all(&config).expect("application update state");
    licht_core::BuildDiagnostics::export_all(&config).expect("build diagnostics");
    DownloadJobSnapshot::export_all(&config).expect("download jobs");
    InstallProgress::export_all(&config).expect("install progress");
    GameLine::export_all(&config).expect("game line");
    GameLogEvent::export_all(&config).expect("game log event");
    GameExit::export_all(&config).expect("game exit");
    Settings::export_all(&config).expect("settings");
    SettingsSnapshot::export_all(&config).expect("settings snapshot");
    JavaDetections::export_all(&config).expect("java detections");
    JavaPaths::export_all(&config).expect("java paths");
    JavaStatus::export_all(&config).expect("java status");
    StartupProgress::export_all(&config).expect("startup progress");
    StartupPreviewScenario::export_all(&config).expect("startup preview scenarios");
    licht_core::LoaderBuild::export_all(&config).expect("loader build");
    licht_core::ModpackSearchPage::export_all(&config).expect("modpack search page");
    licht_core::ModpackDetails::export_all(&config).expect("modpack details");
    licht_core::ModpackSearchFilters::export_all(&config).expect("modpack search filters");
    licht_core::ModpackVersionItem::export_all(&config).expect("modpack version item");

    let expected = generated_dir();
    let expected_names = file_names(&expected);
    let actual_names = file_names(&actual);
    assert_eq!(
        expected_names,
        actual_names,
        "run the export and commit src/lib/generated. exported to {}",
        actual.display()
    );
    for name in expected_names {
        assert_eq!(
            read_normalized(&expected.join(&name)),
            read_normalized(&actual.join(&name)),
            "{name} is stale. exported to {}",
            actual.display()
        );
    }
    let _ = std::fs::remove_dir_all(actual);
}
