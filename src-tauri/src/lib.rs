//! Tauri adapter for Nido. Keep this crate thin: logic belongs in `nido-core`.

mod commands;
mod logging;
mod menu;
mod state;

use std::sync::Arc;

use nido_core::catalog::{CatalogService, HfClient};
use nido_core::chats::ChatService;
use nido_core::download::DownloadManager;
use nido_core::hardware::HardwareService;
use nido_core::models::ModelsService;
use nido_core::provider::ProviderService;
use nido_core::runtime::{kill_stale_server, ProcessLauncher, Runtime, RuntimeConfig};
use nido_core::secrets::{KeychainProviderSecrets, KeychainStore, SecretStore};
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
            let log_dir = logging::log_dir(&app.config().identifier, &data_dir);
            if let Some(guard) = logging::init(&log_dir) {
                // Dropping the guard would stop the log writer: keep it for the whole run.
                app.manage(guard);
            }
            tracing::info!(version = nido_core::version(), "Nido starting");
            let db = Arc::new(Database::open(&data_dir.join("nido.db"))?);
            let sidecar = sidecar_path(app.handle());
            let hardware = Arc::new(HardwareService::system_with_sidecar(sidecar.clone()));
            // Warm the hardware cache in the background; system_profiler is slow.
            let warm = Arc::clone(&hardware);
            tauri::async_runtime::spawn(async move {
                let _ = warm.profile().await;
            });
            // The Hugging Face token lives in the macOS Keychain only (SPEC §10).
            let secrets: Arc<dyn SecretStore> = Arc::new(KeychainStore::hf_token());
            let token = secrets.get().unwrap_or_else(|_| {
                tracing::warn!("could not read the Hugging Face token from the Keychain");
                None
            });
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
            // Inference runtime: kill a llama-server left over by a crash, then manage a new one.
            let pid_file = data_dir.join("llama-server.pid");
            tauri::async_runtime::block_on(kill_stale_server(&pid_file));
            let launcher = ProcessLauncher::new(sidecar, nido_core::hardware::performance_cores())
                .with_pid_file(pid_file);
            let runtime = Runtime::new(Arc::new(launcher), RuntimeConfig::default());
            // API keys of external providers live in the Keychain, one entry per provider.
            let providers =
                ProviderService::new(Arc::clone(&db), Arc::new(KeychainProviderSecrets));
            let chats = ChatService::new_with_hardware(
                Arc::clone(&db),
                runtime,
                models.clone(),
                Arc::clone(&settings),
                providers.clone(),
                Some(Arc::clone(&hardware)),
            );
            tauri::async_runtime::block_on(chats.prune_empty())?;
            app.manage(AppState {
                catalog,
                catalog_search: std::sync::Mutex::new(None),
                hardware,
                settings,
                downloads,
                models,
                chats,
                providers,
                secrets,
                hf_token_update: tokio::sync::Mutex::new(()),
                log_dir,
            });
            let (app_menu, menu_handles) = menu::build(app.handle())?;
            app.set_menu(app_menu)?;
            app.manage(menu_handles);
            // Termination signals leave through the normal exit path, which stops the sidecar.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                termination_signal().await;
                tracing::info!("termination signal received, shutting down");
                handle.exit(0);
            });
            Ok(())
        })
        .on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()))
        .invoke_handler(tauri::generate_handler![
            commands::hardware::get_hardware_profile,
            commands::hardware::get_memory_snapshot,
            commands::hardware::rescan_hardware,
            commands::catalog::hf_retry_after_seconds,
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
            commands::models::estimate_installed_models,
            commands::models::get_disk_usage,
            commands::models::reveal_models_directory,
            commands::models::pick_models_directory,
            commands::models::scan_importable_models,
            commands::models::import_models,
            commands::providers::list_providers,
            commands::providers::add_provider,
            commands::providers::update_provider,
            commands::providers::remove_provider,
            commands::providers::test_provider,
            commands::providers::test_provider_draft,
            commands::providers::list_provider_models,
            commands::providers::detect_providers,
            commands::models::set_hf_token,
            commands::models::has_hf_token,
            commands::runtime::get_runtime_state,
            commands::runtime::subscribe_runtime,
            commands::runtime::load_model,
            commands::runtime::unload_model,
            commands::chats::list_chats,
            commands::chats::create_chat,
            commands::chats::get_chat,
            commands::chats::rename_chat,
            commands::chats::delete_chat,
            commands::chats::set_chat_model,
            commands::chats::set_chat_options,
            commands::chats::reset_chat_options,
            commands::chats::set_chat_folder,
            commands::chats::get_chat_folder,
            commands::chats::pick_chat_folder,
            commands::chats::get_model_defaults,
            commands::chats::set_model_defaults,
            commands::chats::patch_model_defaults,
            commands::chats::send_message,
            commands::chats::read_chat_document,
            commands::chats::stop_generation,
            commands::chats::regenerate,
            commands::chats::export_chat_markdown,
            commands::chats::save_chat_markdown,
            commands::chats::search_chats,
            commands::system::open_logs_folder,
            commands::system::set_menu_state,
            commands::system::read_third_party_notices,
            commands::settings::get_settings,
            commands::settings::update_settings,
        ])
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(|handle, event| {
            // Never leave a llama-server behind.
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = handle.try_state::<AppState>() {
                    let runtime = state.chats.runtime().clone();
                    tauri::async_runtime::block_on(runtime.shutdown());
                }
            }
        }),
        Err(err) => {
            eprintln!("error while running Nido: {err}");
            std::process::exit(1);
        }
    }
}

/// Location of the bundled `llama-server`. `NIDO_LLAMA_SERVER` overrides it. In a bundle (and in
/// dev builds, where Tauri copies it) it sits next to the executable. Debug builds may also use
/// the `binaries/` folder of the source tree; release builds never look there, so a missing
/// bundled sidecar surfaces as a clear "not found" error at the bundle location.
fn sidecar_path(_app: &tauri::AppHandle) -> std::path::PathBuf {
    let in_tree = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("binaries")
        .join(if cfg!(windows) {
            "llama-server-x86_64-pc-windows-msvc.exe"
        } else {
            "llama-server-aarch64-apple-darwin"
        });
    resolve_sidecar(
        std::env::var_os("NIDO_LLAMA_SERVER").map(std::path::PathBuf::from),
        std::env::current_exe().ok().as_deref(),
        cfg!(debug_assertions).then_some(in_tree),
    )
}

/// Pure part of [`sidecar_path`]: `exe` is the running executable, `in_tree` the optional
/// development fallback (only present in debug builds).
fn resolve_sidecar(
    override_path: Option<std::path::PathBuf>,
    exe: Option<&std::path::Path>,
    in_tree: Option<std::path::PathBuf>,
) -> std::path::PathBuf {
    if let Some(path) = override_path {
        return path;
    }
    let beside_exe = exe
        .and_then(std::path::Path::parent)
        .map(|dir| dir.join(format!("llama-server{}", std::env::consts::EXE_SUFFIX)));
    let usable = |p: &std::path::Path| p.metadata().map(|m| m.len() > 0).unwrap_or(false);
    if let Some(path) = beside_exe.as_ref().filter(|p| usable(p)) {
        return path.clone();
    }
    if let Some(path) = in_tree.as_ref().filter(|p| usable(p)) {
        return path.clone();
    }
    beside_exe.or(in_tree).unwrap_or_else(|| {
        std::path::PathBuf::from(format!("llama-server{}", std::env::consts::EXE_SUFFIX))
    })
}

/// Resolves when the process receives SIGTERM or SIGINT (Ctrl-C).
#[cfg(unix)]
async fn termination_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let (Ok(mut term), Ok(mut int)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) else {
        tracing::warn!("could not install the SIGTERM/SIGINT handlers");
        return std::future::pending().await;
    };
    tokio::select! {
        _ = term.recv() => {}
        _ = int.recv() => {}
    }
}

/// Resolves when the process receives Ctrl-C on Windows.
#[cfg(windows)]
async fn termination_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::warn!(%error, "could not install the Ctrl-C handler");
        std::future::pending::<()>().await;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn core_is_linked() {
        assert!(!super::core_version().is_empty());
    }

    #[test]
    fn release_sidecar_resolution_ignores_the_source_tree() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Nido");
        let tree = dir.path().join("tree-llama");
        std::fs::write(&tree, b"binary").unwrap();
        // Release: no in-tree fallback, so the bundle location is reported even if absent.
        let bundled = format!("llama-server{}", std::env::consts::EXE_SUFFIX);
        let release = super::resolve_sidecar(None, Some(&exe), None);
        assert_eq!(release, dir.path().join(&bundled));
        // Debug: the in-tree binary is used when nothing sits beside the executable.
        let debug = super::resolve_sidecar(None, Some(&exe), Some(tree.clone()));
        assert_eq!(debug, tree);
        // The bundled sidecar wins over the fallback, and the override wins over both.
        std::fs::write(dir.path().join(&bundled), b"bundled").unwrap();
        assert_eq!(
            super::resolve_sidecar(None, Some(&exe), Some(tree.clone())),
            dir.path().join(&bundled)
        );
        let custom = std::path::PathBuf::from("/opt/llama");
        assert_eq!(
            super::resolve_sidecar(Some(custom.clone()), Some(&exe), None),
            custom
        );
    }

    #[test]
    fn windows_override_keeps_shared_window_config_in_sync() {
        let base: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let windows: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.windows.conf.json")).unwrap();
        // The platform override replaces app.windows as an array, so it must repeat
        // the base window's shared options.
        let base_windows = base["app"]["windows"].as_array().unwrap();
        let windows_windows = windows["app"]["windows"].as_array().unwrap();
        assert_eq!(base_windows.len(), windows_windows.len());
        for (base_window, windows_window) in base_windows.iter().zip(windows_windows) {
            for (key, value) in base_window.as_object().unwrap() {
                if !matches!(
                    key.as_str(),
                    "titleBarStyle" | "hiddenTitle" | "trafficLightPosition" | "windowEffects"
                ) {
                    assert_eq!(windows_window.get(key), Some(value), "window option {key}");
                }
            }
        }
    }

    #[test]
    fn the_webview_runs_under_a_strict_csp() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = conf["app"]["security"]["csp"]
            .as_str()
            .expect("tauri.conf.json must set a CSP");
        for needed in [
            "default-src 'self'",
            "object-src 'none'",
            "script-src 'self'",
        ] {
            assert!(csp.contains(needed), "missing {needed}");
        }
        for forbidden in ["unsafe-eval", "https:", " * ", "data: http"] {
            assert!(!csp.contains(forbidden), "CSP must not contain {forbidden}");
        }
        let scripts = csp
            .split(';')
            .find(|d| d.trim().starts_with("script-src "))
            .unwrap();
        assert!(!scripts.contains("unsafe-inline"));
        // Only inline style *attributes* (shiki tokens, Svelte `style:` bindings) are allowed.
        let styles = csp
            .split(';')
            .find(|d| d.trim().starts_with("style-src "))
            .unwrap();
        assert!(!styles.contains("unsafe-inline"));
    }
}
