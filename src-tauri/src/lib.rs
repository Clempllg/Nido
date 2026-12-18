//! Tauri adapter for Nido. Keep this crate thin: logic belongs in `nido-core`.

mod commands;
mod menu;
mod state;

use std::sync::Arc;

use nido_core::hardware::HardwareService;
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
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None::<Vec<&str>>,
        ))
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let db = Arc::new(Database::open(&data_dir.join("nido.db"))?);
            let hardware = Arc::new(HardwareService::system());
            // Warm the hardware cache in the background; system_profiler is slow.
            let warm = Arc::clone(&hardware);
            tauri::async_runtime::spawn(async move {
                let _ = warm.profile().await;
            });
            app.manage(AppState {
                hardware,
                settings: Arc::new(SettingsService::new(db, &data_dir)),
            });
            app.set_menu(menu::build(app.handle())?)?;
            Ok(())
        })
        .on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()))
        .invoke_handler(tauri::generate_handler![
            commands::hardware::get_hardware_profile,
            commands::hardware::get_memory_snapshot,
            commands::hardware::rescan_hardware,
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
