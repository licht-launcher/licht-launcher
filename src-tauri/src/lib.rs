use anyhow::Context;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};

mod app_updates;
mod commands;
mod desktop;
mod instance_settings_window;
mod logging;
mod progress;
mod settings_window;
mod startup;
mod theme;

/// Logical height of the custom title bar strip (matches frontend `h-9`).
#[cfg(windows)]
const TITLE_BAR_HEIGHT: u32 = 36;

pub fn run() -> anyhow::Result<()> {
    licht_core::load_env_files();
    logging::init()?;

    // Querying the operating system can take a moment, so it must not delay the window.
    tauri::async_runtime::spawn_blocking(|| {
        logging::log_system_information(&commands::shell::collect_build_diagnostics());
    });

    let runtime = startup::state::StartupRuntime::new();
    let updates = app_updates::Runtime::new();
    let startup_runtime = std::sync::Arc::clone(&runtime);
    let (hardware_acceleration, initial_theme) = licht_core::startup_preferences()
        .map(|preferences| (preferences.hardware_acceleration, preferences.theme))
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "Could not read startup appearance preferences; using defaults until settings can be loaded");
            (true, licht_core::LauncherTheme::Dark)
        });

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_window_controls::init());
    // Only end-to-end test builds let WebdriverIO inspect windows and run scripts.
    #[cfg(feature = "e2e")]
    let builder = builder.plugin(tauri_plugin_wdio::init());
    let application = builder
        .manage(std::sync::Arc::clone(&runtime))
        .manage(updates)
        .manage(commands::LaunchSessions::new())
        .manage(commands::modpacks::DiscoverClient::default())
        .manage(commands::frontend_log::FrontendLogLimiter::default())
        .manage(desktop::Runtime::new(hardware_acceleration, initial_theme))
        .setup(move |app| {
            startup::start(app.handle().clone(), startup_runtime)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            startup::commands::get_startup_progress,
            startup::commands::open_startup_preview,
            startup::commands::is_startup_preview_open,
            startup::commands::close_startup_preview,
            startup::commands::restart_startup_preview,
            startup::commands::request_update_restart,
            app_updates::get_app_update_state,
            app_updates::check_app_update,
            app_updates::download_app_update,
            app_updates::install_app_update,
            commands::shell::get_build_diagnostics,
            settings_window::open_settings_window,
            settings_window::settings_window_ready,
            instance_settings_window::open_instance_settings_window,
            instance_settings_window::instance_settings_window_ready,
            commands::downloads::list_download_jobs,
            commands::downloads::reorder_download_jobs,
            commands::downloads::download_telemetry,
            commands::downloads::storage_summary,
            commands::downloads::pause_all_downloads,
            commands::downloads::resume_all_downloads,
            commands::downloads::prepare_instance_download,
            commands::downloads::pause_download_job,
            commands::downloads::resume_download_job,
            commands::downloads::cancel_download_job,
            commands::instances::list_instances,
            commands::instances::create_instance,
            commands::instances::list_loader_builds,
            commands::instances::create_instance_with_platform,
            commands::instances::change_instance_base,
            commands::modpacks::search_projects,
            commands::modpacks::get_project,
            commands::modpacks::modpack_sources,
            commands::modpacks::list_modpack_versions,
            commands::modpacks::refresh_linked_modpack_version,
            commands::modpacks::create_instance_from_modpack,
            commands::modpacks::create_instance_from_modpack_file,
            commands::modpacks::install_modpack_files,
            commands::instances::rename_instance,
            commands::instances::set_instance_icon,
            commands::instances::reset_instance_icon,
            commands::instances::duplicate_instance,
            commands::instances::delete_instance,
            commands::instances::save_instance,
            commands::instances::open_instance_folder,
            commands::instances::list_instance_entries,
            commands::instances::list_instance_screenshots,
            commands::instances::list_instance_content,
            commands::instances::unlink_instance_modpack,
            commands::instances::get_instance_platform,
            commands::instances::set_instance_content_enabled,
            commands::instances::remove_instance_content,
            commands::instances::install_instance_content,
            commands::instances::list_content_targets,
            commands::instances::list_content_updates,
            commands::shell::open_repository,
            commands::shell::open_feedback,
            commands::shell::open_external_url,
            commands::shell::get_logs_folder,
            commands::shell::open_logs_folder,
            commands::shell::restart_app,
            commands::frontend_log::log_frontend_error,
            commands::shell::quit_app,
            commands::instances::get_last_played_folder,
            commands::instances::set_last_played_folder,
            commands::instances::touch_last_opened,
            commands::instances::clear_last_played_folder,
            commands::accounts::list_microsoft_accounts,
            commands::accounts::active_microsoft_account,
            commands::accounts::get_player_head,
            commands::accounts::begin_microsoft_login,
            commands::accounts::set_active_microsoft_account,
            commands::accounts::use_offline_account,
            commands::accounts::logout_microsoft_account,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::applied_hardware_acceleration,
            commands::settings::runtime_java,
            commands::settings::java_installation_status,
            commands::settings::detect_java_installations,
            commands::settings::install_recommended_java,
            commands::settings::browse_java,
            commands::settings::browse_application_directory,
            commands::versions::list_versions,
            commands::versions::is_version_ready_cmd,
            commands::versions::install_version,
            commands::versions::repair_instance,
            commands::versions::reinstall_instance_modpack,
            commands::versions::change_instance_modpack_version,
            commands::launch::launch,
            commands::launch::list_running_games,
            commands::launch::stop_game
        ])
        .build(tauri::generate_context!())
        .context("Failed to build Licht Launcher")?;
    let mut closing = false;
    application.run(move |app, event| {
        if let tauri::RunEvent::ExitRequested { ref api, code, .. } = event
            && !runtime
                .shutdown_complete
                .load(std::sync::atomic::Ordering::SeqCst)
        {
            api.prevent_exit();
            if closing {
                return;
            }
            closing = true;
            let app = app.clone();
            let runtime = std::sync::Arc::clone(&runtime);
            tauri::async_runtime::spawn(async move {
                runtime.shutdown().await;
                runtime
                    .shutdown_complete
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                app.exit(code.unwrap_or(0));
            });
        } else if let tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } = &event
            && label == "main"
        {
            settings_window::close(app);
            instance_settings_window::close_all(app);
        } else if let tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } = &event
            && label == settings_window::LABEL
        {
            settings_window::forget();
        } else if let tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } = &event
            && instance_settings_window::is_instance_settings_window(label)
        {
            instance_settings_window::forget(label);
        } else if let tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } = event
            && label.starts_with("startup-preview-")
        {
            if let Ok(mut sessions) = runtime.sessions.lock() {
                if let Some(session) = sessions.remove(&label) {
                    session.stop();
                }
            } else {
                tracing::error!("Could not remove a closed startup preview session");
            }
            runtime.finish_preview();
            startup::preview::publish_state(app, false);
        }
    });
    Ok(())
}

/// Creates the launcher window, which shows startup and update progress before the
/// launcher itself. Developer startup previews use the same window with their own label.
pub(crate) fn create_launcher_window(app: &tauri::AppHandle, label: &str) -> tauri::Result<()> {
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::default())
        .title("Licht Launcher")
        .inner_size(1200.0, 800.0)
        .min_inner_size(960.0, 560.0)
        .center();
    build_launcher_style_window(app, builder)?;
    Ok(())
}

pub(crate) fn build_launcher_style_window(
    app: &tauri::AppHandle,
    builder: WebviewWindowBuilder<'_, tauri::Wry, tauri::AppHandle>,
) -> tauri::Result<WebviewWindow> {
    let theme = theme::preference(app)?;
    let builder = builder
        // Shown by the page once it has rendered; a window shown while the app is
        // still starting stays unpainted until it receives input.
        .visible(false)
        .fullscreen(false)
        .decorations(false)
        .theme(theme::native_theme(theme))
        .initialization_script(theme::initialization_script(theme)?)
        .background_color(tauri::window::Color(0x16, 0x17, 0x1a, 0xff));

    #[cfg(windows)]
    let builder = match desktop::webview_browser_args(app) {
        Some(args) => builder.additional_browser_args(&args),
        None => builder,
    };

    #[cfg(windows)]
    let window = {
        use tauri_plugin_window_controls::WindowControlsBuilderExt;
        // Native min / max / close above the WebView.
        builder.window_controls_height(TITLE_BAR_HEIGHT).build()?
    };
    #[cfg(not(windows))]
    let window = builder.build()?;
    desktop::configure_webview(&window)?;

    Ok(window)
}
