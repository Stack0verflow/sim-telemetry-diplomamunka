use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};

const SHOW_MENU_ID: &str = "tray-show";
const QUIT_MENU_ID: &str = "tray-quit";

pub fn create_system_tray(app: &AppHandle) -> tauri::Result<()> {
    // create the system tray menu items for showing the main window and quitting the app
    let show_item = MenuItem::with_id(app, SHOW_MENU_ID, "Show", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, QUIT_MENU_ID, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    // create the system tray icon with the menu and event handlers for showing the main window and quitting the app
    // on left click, show the main window
    let mut tray = TrayIconBuilder::new()
        .tooltip("Sim Telemetry")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            SHOW_MENU_ID => show_main_window(app),
            QUIT_MENU_ID => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }

    tray.build(app)?;

    Ok(())
}

// show the main window of the app, unminimize it if it's minimized, and focus it
fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };

    if let Err(error) = window.show() {
        tracing::error!(
            error = %error,
            "Failed to show the main window");
        return;
    }

    if let Err(error) = window.unminimize() {
        tracing::error!(
            error = %error,
            "Failed to unminimize the main window"
        );
    }

    if let Err(error) = window.set_focus() {
        tracing::error!(
            error = %error,
            "Failed to focus the main window"
        );
    }
}
