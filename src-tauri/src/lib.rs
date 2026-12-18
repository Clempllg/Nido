//! Tauri adapter for Nido. Keep this crate thin: logic belongs in `nido-core`.

mod commands;
mod menu;
mod state;

use std::sync::Arc;

use nido_core::catalog::{CatalogService, HfClient};
use nido_core::download::DownloadManager;
use nido_core::hardware::HardwareService;
use nido_core::models::ModelsService;
use nido_core::secrets::{KeychainStore, SecretStore};
use nido_core::settings::SettingsService;
use nido_core::storage::Database;
use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;

use crate::state::AppState;

/// Version of the linked `nido-core` library.
pub fn core_version() -> &'static str {
    nido_core::version()
}

/// Builds and runs the Tauri application.
pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None::<Vec<&str>>,
        ))
        .setup(|app| {
            // `NIDO_DATA_DIR` lets developers run against a scratch directory.
            let data_dir = match std::env::var_os("NIDO_DATA_DIR") {
                Some(dir) => std::path::PathBuf::from(dir),
                None => app.path().app_data_dir()?,
            };
            let db = Arc::new(Database::open(&data_dir.join("nido.db"))?);
            let hardware = Arc::new(HardwareService::system());
            // Warm the hardware cache in the background; system_profiler is slow.
            let warm = Arc::clone(&hardware);
            tauri::async_runtime::spawn(async move {
                let _ = warm.profile().await;
            });
            // The Hugging Face token lives in the macOS Keychain only (SPEC §10).
            let secrets: Arc<dyn SecretStore> = Arc::new(KeychainStore::hf_token());
            let token = secrets.get().unwrap_or(None);
            let hf = HfClient::new(token).map_err(|e| e.to_string())?;
            let catalog = CatalogService::new(Arc::clone(&db), Arc::clone(&hardware), hf.clone());
            let settings = Arc::new(SettingsService::new(Arc::clone(&db), &data_dir));
            let current = tauri::async_runtime::block_on(settings.get())?;
            let downloads = DownloadManager::new(
                Arc::clone(&db),
                hf,
                std::path::PathBuf::from(&current.models.directory),
                usize::from(current.downloads.concurrent),
            )?;
            let models = ModelsService::new(Arc::clone(&db));
            // Unfinished downloads come back paused; models whose files vanished are flagged.
            tauri::async_runtime::block_on(downloads.restore())?;
            tauri::async_runtime::block_on(models.reconcile())?;
            app.manage(AppState {
                catalog,
                hardware,
                settings,
                downloads,
                models,
                secrets,
            });
            app.set_menu(menu::build(app.handle())?)?;
            Ok(())
        })
        .on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()))
        .invoke_handler(tauri::generate_handler![
            commands::hardware::get_hardware_profile,
            commands::hardware::get_memory_snapshot,
            commands::hardware::rescan_hardware,
            commands::catalog::search_models,
            commands::catalog::get_model_details,
            commands::catalog::estimate_variant,
            commands::catalog::estimate_variants,
            commands::catalog::quick_rating,
            commands::catalog::get_recommendations,
            commands::downloads::start_download,
            commands::downloads::pause_download,
            commands::downloads::resume_download,
            commands::downloads::cancel_download,
            commands::downloads::list_downloads,
            commands::downloads::subscribe_downloads,
            commands::downloads::cleanup_incomplete_downloads,
            commands::models::list_installed_models,
            commands::models::delete_model,
            commands::models::reveal_model_in_finder,
            commands::models::get_disk_usage,
            commands::models::reveal_models_directory,
            commands::models::pick_models_directory,
            commands::models::set_hf_token,
            commands::models::has_hf_token,
            commands::settings::get_settings,
            commands::settings::update_settings,
        ])
        .run(tauri::generate_context!());
    if let Err(err) = result {
        eprintln!("error while running Nido: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn core_is_linked() {
        assert!(!super::core_version().is_empty());
    }
}
