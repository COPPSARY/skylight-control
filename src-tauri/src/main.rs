#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod hardware;
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Manager,
};
static HARDWARE: Mutex<()> = Mutex::new(());

#[tauri::command]
async fn snapshot() -> Result<hardware::Snapshot, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let _lock = HARDWARE
            .lock()
            .map_err(|_| "Device connection needs an app restart.")?;
        Ok(hardware::snapshot())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn apply_setting(kind: String, value: u32, confirmed: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = HARDWARE
            .lock()
            .map_err(|_| "Device connection needs an app restart.")?;
        hardware::apply(&kind, value, confirmed)
    })
    .await
    .map_err(|e| e.to_string())?
}
fn main() {
    if std::env::args().any(|arg| arg == "--diagnostics") {
        println!(
            "{}",
            serde_json::to_string_pretty(&hardware::snapshot())
                .expect("Snapshot serialization failed")
        );
        return;
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![snapshot, apply_setting])
        .setup(|app| {
            let open = MenuItem::with_id(app, "open", "Open Armourless", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("Armourless")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("Unable to start Armourless");
}
