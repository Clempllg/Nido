// Prevents an extra console window on Windows in release; harmless on macOS.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    if let Some(status) = nido_core::chats::initialize_pdf_worker() {
        return status;
    }
    nido_app_lib::run();
    std::process::ExitCode::SUCCESS
}
