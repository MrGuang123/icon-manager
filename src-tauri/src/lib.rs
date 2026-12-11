mod builtin;
mod catalog;
mod dock_apps;
mod dock_window;
mod error;
mod icon;
mod key_orbit_input;
mod key_orbit_window;
mod model;
#[cfg(test)]
mod security;
mod selection;
mod snippets;
mod storage;
mod thumbnail;
mod updater;

use catalog::{
    add_managed_icon, apply_all_managed_icons, apply_managed_icon, check_managed_app_versions,
    clear_managed_icon_selection, create_managed_app, delete_managed_app, delete_managed_icon,
    describe_managed_app, dismiss_app_update_notice, list_builtin_icons, list_managed_apps,
    managed_app_system_icon, managed_icon_faithful_preview, managed_icon_large_preview,
    managed_icon_preview, normalize_managed_icon, rename_managed_icon, restore_managed_icon,
    select_managed_icon, update_managed_app,
};
use icon::inspect_icon;
use selection::{inspect_app, inspect_png};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .manage(dock_window::DockWindowState::default())
        .manage(key_orbit_window::KeyOrbitState::default())
        .on_menu_event(|app, event| {
            dock_window::handle_context_menu_event(app, event.id().as_ref());
        })
        .setup(|app| {
            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            catalog::initialize_on_startup(app.handle());
            key_orbit_window::initialize_from_store(app.handle());
            let fullscreen_overlay = dock_window::initial_fullscreen_overlay(app.handle());
            #[cfg(target_os = "macos")]
            app.set_activation_policy(if fullscreen_overlay {
                tauri::ActivationPolicy::Accessory
            } else {
                tauri::ActivationPolicy::Regular
            });
            if let Some(window) = app.get_webview_window(dock_window::DOCK_LABEL) {
                dock_window::setup(app.handle(), &window, fullscreen_overlay)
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
            dock_window::get_dock_ring_style,
            dock_window::set_dock_ring_style,
            dock_window::get_fullscreen_overlay,
            dock_window::set_fullscreen_overlay,
            dock_window::show_dock_context_menu,
            dock_window::quit_app,
            updater::get_updater_info,
            updater::open_release_page,
            dock_window::begin_dock_drag,
            dock_window::finish_dock_drag,
            key_orbit_window::get_key_orbit_status,
            key_orbit_window::set_key_orbit_enabled,
            key_orbit_window::set_key_orbit_theme,
            key_orbit_window::update_key_orbit_preferences,
            key_orbit_window::set_key_orbit_focus_ring,
            key_orbit_window::open_input_monitoring_settings,
            key_orbit_window::key_orbit_ready,
            key_orbit_window::hide_key_orbit_if_idle,
            dock_apps::dock_running_apps,
            dock_apps::launch_dock_app,
            dock_apps::quit_dock_app,
            dock_apps::open_new_finder_window,
            snippets::list_snippets,
            snippets::create_snippet,
            snippets::update_snippet,
            snippets::delete_snippet,
            describe_managed_app,
            create_managed_app,
            update_managed_app,
            delete_managed_app,
            managed_icon_preview,
            managed_icon_faithful_preview,
            managed_icon_large_preview,
            normalize_managed_icon,
            managed_app_system_icon,
            select_managed_icon,
            clear_managed_icon_selection,
            add_managed_icon,
            rename_managed_icon,
            delete_managed_icon,
            apply_managed_icon,
            apply_all_managed_icons,
            restore_managed_icon,
            check_managed_app_versions,
            dismiss_app_update_notice
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
