#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod acpi;
mod accessories;
mod automation;
mod audio;
mod battery;
mod brightness;
mod device;
mod display;
mod fans;
mod hotkeys;
mod hardware;
mod keyboard;
#[cfg(debug_assertions)]
mod keyscan;
mod mic;
mod osd;
mod panel;
mod services;
mod settings;
mod startup;
mod support;
mod updates;

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    Manager,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_state() -> Result<device::State, String> {
    blocking(|| Ok(device::state())).await
}
#[tauri::command]
async fn set_mode(mode: u32) -> Result<(), String> {
    blocking(move || device::set_mode(mode)).await
}
#[tauri::command]
async fn set_charge_limit(limit: u32) -> Result<(), String> {
    blocking(move || device::set_charge_limit(limit)).await
}
#[tauri::command]
async fn set_gpu(mode: String, confirmed: bool) -> Result<bool, String> {
    // A fixed choice replaces the automatic rule.
    blocking(move || device::set_gpu(&mode, confirmed).inspect(|_| settings::update(|s| s.auto_gpu = false))).await
}
#[tauri::command]
async fn fan_curves(mode: u32) -> Result<fans::Curves, String> {
    blocking(move || fans::curves(mode)).await
}
#[tauri::command]
async fn set_fan_curve(mode: u32, cpu: [u8; 8], gpu: [u8; 8], confirmed: bool) -> Result<(), String> {
    blocking(move || fans::set(mode, cpu, gpu, confirmed)).await
}
#[tauri::command]
async fn reset_fan_curve(mode: u32) -> Result<(), String> {
    blocking(move || fans::reset(mode)).await
}
#[tauri::command]
async fn set_overdrive(on: bool) -> Result<(), String> {
    blocking(move || device::set_overdrive(on)).await
}
#[tauri::command]
async fn set_refresh(hz: u32) -> Result<(), String> {
    blocking(move || display::set_hz(hz).inspect(|_| settings::update(|s| s.auto_hz = false))).await
}
#[tauri::command]
async fn set_keyboard(level: u32) -> Result<(), String> {
    blocking(move || keyboard::set_brightness(level)).await
}
#[tauri::command]
async fn set_lighting(lighting: keyboard::Lighting) -> Result<(), String> {
    blocking(move || keyboard::set_lighting(lighting)).await
}
#[tauri::command]
async fn set_power_cap(mode: u32, watts: Option<u32>, confirmed: bool) -> Result<(), String> {
    blocking(move || fans::set_power_cap(mode, watts, confirmed)).await
}
#[tauri::command]
async fn set_mic_muted(on: bool) -> Result<(), String> {
    blocking(move || mic::set_muted(on)).await
}
#[tauri::command]
fn open_support(page: String) -> Result<(), String> {
    support::open(&page)
}
#[tauri::command]
async fn list_services() -> Result<Vec<services::Service>, String> {
    blocking(services::list).await
}
#[tauri::command]
async fn change_service(id: String, action: String, confirmed: bool) -> Result<(), String> {
    blocking(move || services::elevated_change(&id, &action, confirmed)).await
}
struct StartupItem(CheckMenuItem<tauri::Wry>);

#[tauri::command]
fn set_autostart(app: tauri::AppHandle, on: bool) -> Result<(), String> {
    startup::set(on)?;
    if let Some(item) = app.try_state::<StartupItem>() {
        let _ = item.0.set_checked(on);
    }
    Ok(())
}
#[tauri::command]
fn osd_last() -> Option<osd::Osd> {
    osd::last()
}
#[tauri::command]
fn hotkey_status() -> hotkeys::Status {
    hotkeys::status()
}
#[tauri::command]
fn restart_pc(confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("Restart needs confirmation.".into());
    }
    std::process::Command::new("shutdown").args(["/r", "/t", "0"]).spawn().map(|_| ()).map_err(|e| e.to_string())
}
#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--missing-driver") {
        std::process::exit(hardware::drivers::helper(&args));
    }
    // Elevated helper used by the services section.
    if args.get(1).is_some_and(|a| a == "--service-action") {
        let ok = args.len() == 5 && args[4] == "--confirmed" && services::change(&args[3], &args[2], true).is_ok();
        std::process::exit(if ok { 0 } else { 1 });
    }
    // Debug-only: re-sends the current brightness to exercise the write path.
    #[cfg(debug_assertions)]
    if args.iter().any(|a| a == "--brightness-test") {
        let now = brightness::get();
        return println!("brightness={now:?} rewrite -> {:?}", now.map(brightness::set));
    }
    #[cfg(debug_assertions)]
    if args.iter().any(|a| a == "--key-scan") {
        return keyscan::run();
    }
    if args.iter().any(|a| a == "--probe") {
        return device::probe();
    }
    // Debug-only: rewrites overdrive with its current value to exercise the write path.
    #[cfg(debug_assertions)]
    if args.iter().any(|a| a == "--write-test") {
        let on = device::state().overdrive.unwrap_or(false);
        return println!("overdrive={on} rewrite -> {:?}", device::set_overdrive(on));
    }
    if args.iter().any(|a| a == "--diagnostics") {
        return println!("{}", serde_json::to_string_pretty(&device::state()).unwrap());
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| hotkeys::show(app)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Updates::default())
        .plugin(hotkeys::plugin())
        .invoke_handler(tauri::generate_handler![
            hardware::drivers::missing_drivers, hardware::drivers::search_drivers, hardware::drivers::install_driver,
            hardware::hardware_updates, hardware::check_hardware_updates,
            hardware::set_hardware_preferences, hardware::download_hardware_update,
            audio::list_audio, audio::set_audio, audio::q45::read_q45, audio::q45::apply_q45,
            accessories::list_devices, accessories::read_device, accessories::apply_device,
            accessories::set_device_rules, accessories::backup_profile, accessories::load_profile,
            updates::check_update, updates::install_update,
            get_state, set_mode, set_charge_limit, set_gpu, set_overdrive, set_refresh, set_keyboard,
            list_services, change_service, hotkey_status, restart_pc, quit, set_autostart, osd_last,
            automation::set_auto_hz, automation::set_auto_gpu,
            fan_curves, set_fan_curve, reset_fan_curve, set_lighting,
            set_power_cap, set_mic_muted, open_support,
            panel::panel_ready, panel::hide_panel
        ])
        .setup(|app| {
            hardware::start(app.handle());
            accessories::start(app.handle());
            std::thread::spawn(device::reapply_saved);
            hotkeys::start(app.handle().clone());
            automation::start(app.handle().clone());
            let open = MenuItem::with_id(app, "open", "Show Armourless", true, None::<&str>)?;
            let auto = CheckMenuItem::with_id(app, "autostart", "Run on startup", true, startup::enabled(), None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &auto, &quit])?;
            app.manage(StartupItem(auto));
            let mut tray = TrayIconBuilder::new()
                .tooltip("Armourless")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => hotkeys::show(app),
                    "quit" => app.exit(0),
                    "autostart" => {
                        let on = !startup::enabled();
                        let _ = startup::set(on);
                        if let Some(item) = app.try_state::<StartupItem>() {
                            let _ = item.0.set_checked(startup::enabled());
                        }
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        hotkeys::toggle(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            // Older installations may still pass --hidden at sign-in.
            hotkeys::show(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    panel::hide(window.app_handle());
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("Unable to start Armourless")
        .run(|_, event| {
            // Windows come and go to save memory; only Quit ends the app.
            if let tauri::RunEvent::ExitRequested { api, code: None, .. } = event {
                api.prevent_exit();
            }
        });
}
