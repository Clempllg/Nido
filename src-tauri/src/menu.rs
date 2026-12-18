//! Native macOS menu (SPEC §5.2). Custom items emit [`MENU_EVENT`] with their id.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Runtime};

/// Event name the frontend listens to.
pub const MENU_EVENT: &str = "menu-action";

/// Ids of custom menu items; they are the payload of [`MENU_EVENT`].
pub mod id {
    /// App → Settings…
    pub const SETTINGS: &str = "settings";
    /// File → New Chat
    pub const NEW_CHAT: &str = "new_chat";
    /// View → Marketplace
    pub const MARKETPLACE: &str = "marketplace";
    /// View → Toggle Sidebar
    pub const TOGGLE_SIDEBAR: &str = "toggle_sidebar";
}

const CUSTOM_IDS: [&str; 4] = [
    id::SETTINGS,
    id::NEW_CHAT,
    id::MARKETPLACE,
    id::TOGGLE_SIDEBAR,
];

/// Builds the application menu.
pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let settings = MenuItem::with_id(app, id::SETTINGS, "Settings…", true, Some("Cmd+,"))?;
    let new_chat = MenuItem::with_id(app, id::NEW_CHAT, "New Chat", true, Some("Cmd+N"))?;
    let marketplace = MenuItem::with_id(
        app,
        id::MARKETPLACE,
        "Marketplace",
        true,
        Some("Cmd+Shift+M"),
    )?;
    let toggle_sidebar = MenuItem::with_id(
        app,
        id::TOGGLE_SIDEBAR,
        "Toggle Sidebar",
        true,
        Some("Ctrl+Cmd+S"),
    )?;

    let app_menu = Submenu::with_items(
        app,
        "Nido",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;
    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &new_chat,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let view_menu = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &marketplace,
            &toggle_sidebar,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;
    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
        ],
    )?;
    Menu::with_items(
        app,
        &[&app_menu, &file_menu, &edit_menu, &view_menu, &window_menu],
    )
}

/// Forwards custom menu item activations to the frontend.
pub fn handle_event<R: Runtime>(app: &AppHandle<R>, item_id: &str) {
    if CUSTOM_IDS.contains(&item_id) {
        if let Err(err) = app.emit(MENU_EVENT, item_id) {
            eprintln!("failed to emit menu event: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_ids_are_unique() {
        let mut ids = CUSTOM_IDS.to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CUSTOM_IDS.len());
    }
}
