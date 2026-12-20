#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod hardware;
mod hotkeys;
mod services;
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Manager,
};
static HARDWARE: Mutex<()> = Mutex::new(());
static SERVICE_CHANGES: Mutex<()> = Mutex::new(());
#[tauri::command]
fn hotkey_status() -> hotkeys::Status {
    hotkeys::status()
}
#[tauri::command]
fn set_panel_shortcut(app: tauri::AppHandle, shortcut: String) -> Result<(), String> {
    hotkeys::register_fallback(&app, &shortcut)
}

#[tauri::command]
async fn list_services() -> Result<Vec<services::Service>, String> {
    tauri::async_runtime::spawn_blocking(services::list)
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn change_service(id: String, action: String, confirmed: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = SERVICE_CHANGES
            .lock()
            .map_err(|_| "Service manager needs an app restart.")?;
        services::elevated_change(&id, &action, confirmed)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn migration_snapshot(app: tauri::AppHandle, confirmed: bool) -> Result<String, String> {
    if !confirmed {
        return Err("Confirm before saving a device-settings snapshot.".into());
    }
    let directory = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard=HARDWARE.lock().map_err(|_|"Device connection needs an app restart.")?;
        let device=hardware::snapshot();
        let service_state=services::list()?;
        let snapshot=serde_json::json!({"version":1,"device":device,"services":service_state,"scope":"Read-only device snapshot; not a complete import of another application's profiles.","notImported":["Custom fan curves","Per-game profiles","Lighting effects","Key macros","Unreadable firmware settings"],"hardwareChanged":false});
        std::fs::create_dir_all(&directory).map_err(|e|e.to_string())?;
        let timestamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
        let path=directory.join(format!("migration-{timestamp}.json"));
        use std::io::Write;
        let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|e.to_string())?;
        file.write_all(serde_json::to_string_pretty(&snapshot).map_err(|e|e.to_string())?.as_bytes()).map_err(|e|e.to_string())?;
        file.sync_all().map_err(|e|e.to_string())?;
        Ok(path.display().to_string())
    }).await.map_err(|e|e.to_string())?
}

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
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--service-action") {
        let result = if args.len() == 5 && args[4] == "--confirmed" {
            services::change(&args[3], &args[2], true)
        } else {
            Err("Invalid service action.".into())
        };
        if let Err(error) = &result {
            eprintln!("{error}");
        }
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    if args.iter().any(|a| a == "--services-diagnostics") {
        match services::list() {
            Ok(list) => println!("{}", serde_json::to_string_pretty(&list).unwrap()),
            Err(error) => eprintln!("{error}"),
        };
        return;
    }
    if std::env::args().any(|arg| arg == "--diagnostics") {
        println!(
            "{}",
            serde_json::to_string_pretty(&hardware::snapshot())
                .expect("Snapshot serialization failed")
        );
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            hotkeys::toggle(app);
        }))
        .plugin(hotkeys::plugin())
        .invoke_handler(tauri::generate_handler![
            snapshot,
            apply_setting,
            list_services,
            change_service,
            migration_snapshot,
            hotkey_status,
            set_panel_shortcut
        ])
        .setup(|app| {
            hotkeys::start(app.handle().clone());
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
