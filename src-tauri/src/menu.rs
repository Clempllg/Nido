//! Native macOS menu (SPEC §5.2). Custom items emit [`MENU_EVENT`] with their id.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, Runtime};

/// Event name the frontend listens to.
pub const MENU_EVENT: &str = "menu-action";

/// Ids of custom menu items; they are the payload of [`MENU_EVENT`].
pub mod id {
    /// App → Settings…
    pub const SETTINGS: &str = "settings";
    /// File → New Chat
    pub const NEW_CHAT: &str = "new_chat";
    /// File → Export Chat as Markdown…
    pub const EXPORT_CHAT: &str = "export_chat";
    /// File → Rename Chat…
    pub const RENAME_CHAT: &str = "rename_chat";
    /// File → Delete Chat…
    pub const DELETE_CHAT: &str = "delete_chat";
    /// Edit → Find in Chats…
    pub const FIND: &str = "find";
    /// View → Marketplace
    pub const MARKETPLACE: &str = "marketplace";
    /// View → Show Sidebar / Hide Sidebar
    pub const TOGGLE_SIDEBAR: &str = "toggle_sidebar";
    /// Chat → Stop Generation
    pub const STOP_GENERATION: &str = "stop_generation";
    /// Chat → Regenerate Last Response
    pub const REGENERATE: &str = "regenerate";
    /// Chat → Model Picker…
    pub const MODEL_PICKER: &str = "model_picker";
    /// Chat → Model Options…
    pub const MODEL_OPTIONS: &str = "model_options";
    /// Chat → Unload Model
    pub const UNLOAD_MODEL: &str = "unload_model";
    /// Chat → Add Files…
    pub const ADD_FILES: &str = "add_files";
    /// Chat → Add Folder as Context…
    pub const ADD_FOLDER: &str = "add_folder";
}

const CUSTOM_IDS: [&str; 15] = [
    id::SETTINGS,
    id::NEW_CHAT,
    id::EXPORT_CHAT,
    id::RENAME_CHAT,
    id::DELETE_CHAT,
    id::FIND,
    id::MARKETPLACE,
    id::TOGGLE_SIDEBAR,
    id::STOP_GENERATION,
    id::REGENERATE,
    id::MODEL_PICKER,
    id::MODEL_OPTIONS,
    id::UNLOAD_MODEL,
    id::ADD_FILES,
    id::ADD_FOLDER,
];

/// Items whose enabled flag follows the app state (see [`is_enabled`]).
#[cfg(test)]
const STATEFUL_IDS: [&str; 10] = [
    id::EXPORT_CHAT,
    id::RENAME_CHAT,
    id::DELETE_CHAT,
    id::STOP_GENERATION,
    id::REGENERATE,
    id::MODEL_PICKER,
    id::MODEL_OPTIONS,
    id::UNLOAD_MODEL,
    id::ADD_FILES,
    id::ADD_FOLDER,
];

/// What the frontend reports so the menu can enable and disable chat commands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuState {
    /// A chat is open.
    pub chat_open: bool,
    /// The open chat is generating an answer.
    pub generating: bool,
    /// The open chat has an answer that can be regenerated.
    pub has_response: bool,
    /// A model is loaded (or loading).
    pub model_loaded: bool,
    /// The open chat accepts a context folder (it runs on Nido's local runtime).
    pub folder_allowed: bool,
    /// The sidebar is visible, so the View menu offers to hide it.
    pub sidebar_visible: bool,
}

/// Whether the menu item `item_id` is enabled in `state`. Items that are always available
/// (Settings, New Chat, Find, Marketplace, Toggle Sidebar) stay enabled.
pub fn is_enabled(item_id: &str, state: &MenuState) -> bool {
    match item_id {
        id::EXPORT_CHAT
        | id::RENAME_CHAT
        | id::DELETE_CHAT
        | id::MODEL_PICKER
        | id::MODEL_OPTIONS => state.chat_open,
        id::STOP_GENERATION => state.chat_open && state.generating,
        id::REGENERATE => state.chat_open && state.has_response && !state.generating,
        id::UNLOAD_MODEL => state.model_loaded,
        id::ADD_FILES => state.chat_open && !state.generating,
        id::ADD_FOLDER => state.chat_open && state.folder_allowed && !state.generating,
        _ => true,
    }
}

/// The View menu label for the sidebar item: macOS names the action, not a toggle.
pub fn sidebar_label(state: &MenuState) -> &'static str {
    if state.sidebar_visible {
        "Hide Sidebar"
    } else {
        "Show Sidebar"
    }
}

/// Handles to the items whose enabled flag changes, plus the sidebar item whose label
/// follows the sidebar; kept in the Tauri state.
pub struct MenuHandles<R: Runtime> {
    stateful: Vec<(&'static str, MenuItem<R>)>,
    sidebar: MenuItem<R>,
}

/// Builds the application menu.
pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<(Menu<R>, MenuHandles<R>)> {
    // The sidebar starts visible; the frontend reports the real state once it mounts.
    let initial = MenuState {
        sidebar_visible: true,
        ..MenuState::default()
    };
    let item = |item_id: &'static str, label: &str, accel: Option<&str>| {
        MenuItem::with_id(app, item_id, label, is_enabled(item_id, &initial), accel)
    };
    let settings = item(id::SETTINGS, "Settings…", Some("CmdOrCtrl+,"))?;
    let new_chat = item(id::NEW_CHAT, "New Chat", Some("CmdOrCtrl+N"))?;
    let export_chat = item(id::EXPORT_CHAT, "Export Chat as Markdown…", None)?;
    let rename_chat = item(id::RENAME_CHAT, "Rename Chat…", None)?;
    let delete_chat = item(
        id::DELETE_CHAT,
        "Delete Chat…",
        Some("CmdOrCtrl+Shift+Backspace"),
    )?;
    let find = item(id::FIND, "Find in Chats…", Some("CmdOrCtrl+F"))?;
    let marketplace = item(id::MARKETPLACE, "Marketplace", Some("CmdOrCtrl+Shift+M"))?;
    let toggle_sidebar = item(
        id::TOGGLE_SIDEBAR,
        sidebar_label(&initial),
        Some(if cfg!(target_os = "macos") {
            "Ctrl+Cmd+S"
        } else {
            "CmdOrCtrl+S"
        }),
    )?;
    let stop = item(id::STOP_GENERATION, "Stop Generation", Some("CmdOrCtrl+."))?;
    let regenerate = item(id::REGENERATE, "Regenerate Last Response", None)?;
    let model_picker = item(id::MODEL_PICKER, "Model Picker…", Some("CmdOrCtrl+/"))?;
    let model_options = item(id::MODEL_OPTIONS, "Model Options…", None)?;
    let unload = item(id::UNLOAD_MODEL, "Unload Model", None)?;
    let add_files = item(id::ADD_FILES, "Add Files…", None)?;
    let add_folder = item(id::ADD_FOLDER, "Add Folder as Context…", None)?;

    #[cfg(not(target_os = "windows"))]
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
    #[cfg(not(target_os = "windows"))]
    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &new_chat,
            &PredefinedMenuItem::separator(app)?,
            &export_chat,
            &rename_chat,
            &delete_chat,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    #[cfg(target_os = "windows")]
    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &new_chat,
            &PredefinedMenuItem::separator(app)?,
            &export_chat,
            &rename_chat,
            &delete_chat,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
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
            &PredefinedMenuItem::separator(app)?,
            &find,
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
    let chat_menu = Submenu::with_items(
        app,
        "Chat",
        true,
        &[
            &stop,
            &regenerate,
            &PredefinedMenuItem::separator(app)?,
            &model_picker,
            &model_options,
            &unload,
            &PredefinedMenuItem::separator(app)?,
            &add_files,
            &add_folder,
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
    #[cfg(not(target_os = "windows"))]
    let menu = Menu::with_items(
        app,
        &[
            &app_menu,
            &file_menu,
            &edit_menu,
            &view_menu,
            &chat_menu,
            &window_menu,
        ],
    )?;
    #[cfg(target_os = "windows")]
    let menu = Menu::with_items(
        app,
        &[&file_menu, &edit_menu, &view_menu, &chat_menu, &window_menu],
    )?;
    let handles = [
        (id::EXPORT_CHAT, export_chat),
        (id::RENAME_CHAT, rename_chat),
        (id::DELETE_CHAT, delete_chat),
        (id::STOP_GENERATION, stop),
        (id::REGENERATE, regenerate),
        (id::MODEL_PICKER, model_picker),
        (id::MODEL_OPTIONS, model_options),
        (id::UNLOAD_MODEL, unload),
        (id::ADD_FILES, add_files),
        (id::ADD_FOLDER, add_folder),
    ];
    Ok((
        menu,
        MenuHandles {
            stateful: handles.into(),
            sidebar: toggle_sidebar,
        },
    ))
}

/// Applies the enabled flags for `state` to the stateful menu items.
pub fn apply_state<R: Runtime>(app: &AppHandle<R>, state: &MenuState) {
    let Some(handles) = app.try_state::<MenuHandles<R>>() else {
        return;
    };
    for (item_id, item) in &handles.stateful {
        if let Err(err) = item.set_enabled(is_enabled(item_id, state)) {
            tracing::warn!(item = item_id, %err, "failed to update menu item");
        }
    }
    if let Err(err) = handles.sidebar.set_text(sidebar_label(state)) {
        tracing::warn!(%err, "failed to update the sidebar menu item");
    }
}

/// Forwards custom menu item activations to the frontend.
pub fn handle_event<R: Runtime>(app: &AppHandle<R>, item_id: &str) {
    if CUSTOM_IDS.contains(&item_id) {
        if let Err(err) = app.emit(MENU_EVENT, item_id) {
            tracing::warn!(%err, "failed to emit menu event");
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

    #[test]
    fn stateful_ids_are_custom_ids() {
        for item_id in STATEFUL_IDS {
            assert!(CUSTOM_IDS.contains(&item_id), "{item_id}");
        }
    }

    #[test]
    fn chat_commands_need_an_open_chat() {
        let closed = MenuState::default();
        let open = MenuState {
            chat_open: true,
            ..MenuState::default()
        };
        for item_id in [
            id::EXPORT_CHAT,
            id::RENAME_CHAT,
            id::DELETE_CHAT,
            id::MODEL_PICKER,
            id::MODEL_OPTIONS,
        ] {
            assert!(!is_enabled(item_id, &closed), "{item_id}");
            assert!(is_enabled(item_id, &open), "{item_id}");
        }
    }

    #[test]
    fn stop_only_while_generating_and_regenerate_only_when_idle() {
        let idle = MenuState {
            chat_open: true,
            has_response: true,
            ..MenuState::default()
        };
        let busy = MenuState {
            generating: true,
            ..idle
        };
        assert!(!is_enabled(id::STOP_GENERATION, &idle));
        assert!(is_enabled(id::STOP_GENERATION, &busy));
        assert!(is_enabled(id::REGENERATE, &idle));
        assert!(!is_enabled(id::REGENERATE, &busy));
        let no_answer = MenuState {
            has_response: false,
            ..idle
        };
        assert!(!is_enabled(id::REGENERATE, &no_answer));
    }

    #[test]
    fn unload_follows_the_model_and_global_items_stay_enabled() {
        let none = MenuState::default();
        let loaded = MenuState {
            model_loaded: true,
            ..none
        };
        assert!(!is_enabled(id::UNLOAD_MODEL, &none));
        assert!(is_enabled(id::UNLOAD_MODEL, &loaded));
        for item_id in [
            id::SETTINGS,
            id::NEW_CHAT,
            id::FIND,
            id::MARKETPLACE,
            id::TOGGLE_SIDEBAR,
        ] {
            assert!(is_enabled(item_id, &none), "{item_id}");
        }
    }

    #[test]
    fn attach_items_follow_the_chat() {
        let open = MenuState {
            chat_open: true,
            ..MenuState::default()
        };
        assert!(is_enabled(id::ADD_FILES, &open));
        assert!(!is_enabled(id::ADD_FOLDER, &open));
        let local = MenuState {
            folder_allowed: true,
            ..open
        };
        assert!(is_enabled(id::ADD_FOLDER, &local));
        let busy = MenuState {
            generating: true,
            ..local
        };
        assert!(!is_enabled(id::ADD_FILES, &busy));
        assert!(!is_enabled(id::ADD_FOLDER, &busy));
        assert!(!is_enabled(id::ADD_FILES, &MenuState::default()));
    }

    #[test]
    fn sidebar_item_names_the_action() {
        let shown = MenuState {
            sidebar_visible: true,
            ..MenuState::default()
        };
        assert_eq!(sidebar_label(&shown), "Hide Sidebar");
        assert_eq!(sidebar_label(&MenuState::default()), "Show Sidebar");
    }
}
