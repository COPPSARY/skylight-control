//! Window, tray and updater around the hardware crate, until the native app replaces them.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod osd;
mod panel;
mod updates;

use armourless_core::{action::SHORTCUTS, event::{self, Event}};
use armourless_hardware::{brightness, device, downloads, keys, requests, services, startup};
use tauri::{
    ipc::{Invoke, InvokeBody},
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

struct StartupItem(CheckMenuItem<tauri::Wry>);

#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Result<(), String> {
    startup::set(on)?;
    if let Some(item) = app.try_state::<StartupItem>() {
        let _ = item.0.set_checked(on);
    }
    Ok(())
}
#[tauri::command]
fn osd_last() -> Option<event::Notice> {
    osd::last()
}
#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

const WINDOW: [&str; 7] = ["check_update", "install_update", "set_autostart", "osd_last", "quit", "panel_ready", "hide_panel"];

/// Commands about this app's own windows are handled here, the rest is for the hardware crate.
fn invoke(invoke: Invoke<tauri::Wry>) -> bool {
    let name = invoke.message.command().to_owned();
    if WINDOW.contains(&name.as_str()) {
        let own: fn(Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
            updates::check_update, updates::install_update, set_autostart, osd_last, quit, panel::panel_ready, panel::hide_panel
        ];
        return own(invoke);
    }
    let args = match invoke.message.payload() {
        InvokeBody::Json(args) => args.clone(),
        InvokeBody::Raw(_) => return false,
    };
    std::thread::spawn(move || match requests::call(&name, args) {
        Ok(value) => invoke.resolver.resolve(value),
        Err(why) => invoke.resolver.reject(why),
    });
    true
}

fn on_event(app: &AppHandle, event: Event) {
    match event {
        Event::Notice(notice) => osd::show(app, notice),
        Event::Changed => panel::refresh(app),
        Event::Show => panel::show(app),
        Event::Toggle => panel::toggle(app),
        Event::Ask(name, data) => {
            panel::show(app);
            panel::send(app, name, data);
        }
        Event::News(name, data) => panel::tell(app, name, data),
    }
}

fn shortcuts() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|_, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            for (keys, action, _) in SHORTCUTS {
                if keys.parse::<Shortcut>().is_ok_and(|s| &s == shortcut) {
                    keys::perform(*action);
                }
            }
        })
        .build()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--missing-driver") {
        std::process::exit(downloads::drivers::helper(&args));
    }
    // Elevated helper used by the services section.
    if args.get(1).is_some_and(|a| a == "--service-action") {
        let ok = args.len() == 5 && args[4] == "--confirmed" && services::change(&args[3], &args[2], true).is_ok();
        std::process::exit(if ok { 0 } else { 1 });
    }
    // Debug-only: re-sends the current brightness to exercise the write path.
    if cfg!(debug_assertions) && args.iter().any(|a| a == "--brightness-test") {
        let now = brightness::get();
        return println!("brightness={now:?} rewrite -> {:?}", now.map(brightness::set));
    }
    #[cfg(debug_assertions)]
    if args.iter().any(|a| a == "--key-scan") {
        return armourless_hardware::keyscan::run();
    }
    if args.iter().any(|a| a == "--probe") {
        return device::probe();
    }
    // Debug-only: rewrites overdrive with its current value to exercise the write path.
    if cfg!(debug_assertions) && args.iter().any(|a| a == "--write-test") {
        let on = device::state().overdrive.unwrap_or(false);
        return println!("overdrive={on} rewrite -> {:?}", device::set_overdrive(on));
    }
    if args.iter().any(|a| a == "--diagnostics") {
        return println!("{}", serde_json::to_string_pretty(&device::state()).unwrap());
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| panel::show(app)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Updates::default())
        .plugin(shortcuts())
        .invoke_handler(invoke)
        .setup(|app| {
            let handle = app.handle().clone();
            event::listen(move |e| on_event(&handle, e));
            armourless_hardware::start();
            let bound = SHORTCUTS.iter().map(|(keys, _, label)| keys::Binding {
                keys: (*keys).into(),
                action: (*label).into(),
                ok: app.global_shortcut().register(*keys).is_ok(),
            });
            keys::set_shortcuts(bound.collect());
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
                    "open" => panel::show(app),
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
                        panel::toggle(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            // Older installations may still pass --hidden at sign-in.
            panel::show(app.handle());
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_parse() {
        for (keys, _, _) in SHORTCUTS {
            assert!(keys.parse::<Shortcut>().is_ok(), "{keys}");
        }
    }
}
