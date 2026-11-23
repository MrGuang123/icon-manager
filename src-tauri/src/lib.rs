mod builtin;
mod catalog;
mod dock_apps;
mod dock_window;
mod icon;
#[allow(dead_code)]
mod model;
#[cfg(test)]
mod security;
mod selection;
mod storage;

use catalog::{
    add_managed_icon, apply_all_managed_icons, apply_managed_icon, create_managed_app,
    delete_managed_app, describe_managed_app, list_builtin_icons, list_managed_apps,
    managed_app_system_icon, managed_icon_preview, restore_managed_icon, select_managed_icon,
    update_managed_app,
};
use icon::inspect_icon;
use selection::{inspect_app, inspect_png};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(dock_window::DockWindowState::default())
        .setup(|app| {
            if let Some(window) = app.get_webview_window(dock_window::DOCK_LABEL) {
                dock_window::setup(app.handle(), &window)
                    .map_err(|error| std::io::Error::other(error.message))?;
                dock_apps::observe_running_apps(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            inspect_app,
            inspect_png,
            inspect_icon,
            list_builtin_icons,
            list_managed_apps,
            catalog::reorder_managed_apps,
            dock_window::fit_dock_window,
            dock_window::get_dock_display_mode,
            dock_window::set_dock_display_mode,
            dock_window::dock_pointer_inside,
            dock_window::begin_dock_drag,
            dock_window::finish_dock_drag,
            dock_apps::dock_running_apps,
            dock_apps::launch_dock_app,
            dock_apps::quit_dock_app,
            describe_managed_app,
            create_managed_app,
            update_managed_app,
            delete_managed_app,
            managed_icon_preview,
            managed_app_system_icon,
            select_managed_icon,
            add_managed_icon,
            apply_managed_icon,
            apply_all_managed_icons,
            restore_managed_icon
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
