use anyhow::Context;
use serde::Deserialize;
use tauri::Manager;
use tauri_plugin_opener::OpenerExt;
use ts_rs::TS;

mod setup;

pub use setup::{Installation, InstallerState};

const REPOSITORY_URL: &str = "https://github.com/licht-launcher/licht-launcher";

/// A document the installer links to before installing.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum LegalDocument {
    Terms,
    Privacy,
}

impl LegalDocument {
    fn url(self) -> String {
        let file = match self {
            Self::Terms => "TERMS.md",
            Self::Privacy => "PRIVACY.md",
        };
        format!("{REPOSITORY_URL}/blob/main/{file}")
    }
}

#[tauri::command]
async fn installer_state(app: tauri::AppHandle) -> Result<InstallerState, String> {
    let local_data_dir = app
        .path()
        .local_data_dir()
        .map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        setup::state(&local_data_dir, setup::find_installation())
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
async fn install(directory: String, shortcuts: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        setup::ensure_not_running(setup::find_installation().as_ref())?;
        setup::install(setup::PAYLOAD, std::path::Path::new(&directory), shortcuts)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())
}

/// Opens the installed launcher; the installer's work is done, so it closes.
#[tauri::command]
async fn launch(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| setup::launch(setup::find_installation()))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn open_document(app: tauri::AppHandle, document: LegalDocument) -> Result<(), String> {
    app.opener()
        .open_url(document.url(), None::<&str>)
        .map_err(|error| error.to_string())
}

pub fn run() -> anyhow::Result<()> {
    // Without WebView2 this window cannot open; the NSIS wizard can, and installs it.
    if cfg!(windows) && tauri::webview_version().is_err() {
        return setup::install_with_wizard(setup::PAYLOAD)
            .context("could not run the Licht Launcher setup");
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            installer_state,
            install,
            launch,
            open_document
        ])
        .run(tauri::generate_context!())
        .context("could not run the installer")
}
