use anyhow::Context;
use tauri::Manager;

mod setup;

pub use setup::{Installation, InstallerState};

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
async fn install(directory: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        setup::ensure_not_running(setup::find_installation().as_ref())?;
        setup::install(setup::PAYLOAD, std::path::Path::new(&directory))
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

pub fn run() -> anyhow::Result<()> {
    // Without WebView2 this window cannot open; the NSIS wizard can, and installs it.
    if cfg!(windows) && tauri::webview_version().is_err() {
        return setup::install_with_wizard(setup::PAYLOAD)
            .context("could not run the Licht Launcher setup");
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![installer_state, install, launch])
        .run(tauri::generate_context!())
        .context("could not run the installer")
}
