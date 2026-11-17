use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

// the argument used to indicate that the app is being launched on system startup
const AUTOSTART_ARGUMENT: &str = "--autostart";

#[tauri::command]
pub fn initialize_startup_window(
    app_handle: AppHandle,
    launch_in_background: bool,
) -> Result<(), String> {
    // check if the app was launched with the autostart argument
    let is_autostart_launch = std::env::args().any(|argument| argument == AUTOSTART_ARGUMENT);

    // if the app was launched on system startup and the user has chosen to launch in the background,
    // don't show the window
    if is_autostart_launch && launch_in_background {
        return Ok(());
    }

    // else show the window and focus it
    let window = app_handle
        .get_webview_window("main")
        .ok_or_else(|| "Main window is not available".to_string())?;

    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn set_launch_on_system_startup(app_handle: AppHandle, enabled: bool) -> Result<(), String> {
    // get the autostart manager for the app and check the autostart if it is enabled or disabled
    let autostart = app_handle.autolaunch();
    let is_enabled = autostart.is_enabled().map_err(|error| error.to_string())?;

    // if the current state matches the desired state (parameter), do nothing
    if enabled == is_enabled {
        return Ok(());
    }

    // enable or disable the autostart based on the parameter
    // if enabled is true, enable autostart, and if false, then disable it
    if enabled {
        autostart.enable().map_err(|error| error.to_string())?;
    } else {
        autostart.disable().map_err(|error| error.to_string())?;
    }

    tracing::info!(enabled, "System startup setting updated");

    Ok(())
}
