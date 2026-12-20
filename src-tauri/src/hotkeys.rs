use serde::{Deserialize, Serialize};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub listener: String,
    pub observed: bool,
    pub fallback: String,
}
static STATUS: Mutex<Option<Status>> = Mutex::new(None);
static LAST_TOGGLE: Mutex<Option<Instant>> = Mutex::new(None);

pub fn status() -> Status {
    STATUS
        .lock()
        .ok()
        .and_then(|s| s.clone())
        .unwrap_or(Status {
            listener: "Starting ASUS event listener".into(),
            observed: false,
            fallback: "Ctrl+Shift+F12".into(),
        })
}
fn update(listener: String, observed: bool) {
    if let Ok(mut state) = STATUS.lock() {
        let old = state
            .as_ref()
            .map(|s| s.fallback.clone())
            .unwrap_or("Ctrl+Shift+F12".into());
        *state = Some(Status {
            listener,
            observed,
            fallback: old,
        });
    }
}
pub fn toggle(app: &tauri::AppHandle) {
    if let Ok(mut last) = LAST_TOGGLE.lock() {
        let now = Instant::now();
        if last.is_some_and(|old| now.duration_since(old) < Duration::from_millis(300)) {
            return;
        }
        *last = Some(now);
    }
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
            let _ = w.hide();
            return;
        }
    }
    show(app);
}

static PLACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Shows the panel. The first time, it is docked to the right edge of the work area;
/// after that it stays wherever the user dragged it.
pub fn show(app: &tauri::AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    if !PLACED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        if let (Ok(Some(m)), Ok(size)) = (w.current_monitor(), w.outer_size()) {
            let area = m.work_area();
            let gap = (12.0 * m.scale_factor()) as i32;
            let x = area.position.x + area.size.width as i32 - size.width as i32 - gap;
            let y = area.position.y + area.size.height as i32 - size.height as i32 - gap;
            let _ = w.set_position(tauri::PhysicalPosition::new(x.max(area.position.x), y.max(area.position.y)));
        }
    }
    let _ = w.emit("panel-open", ());
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

pub fn register_fallback(app: &tauri::AppHandle, choice: &str) -> Result<(), String> {
    if !matches!(choice, "Ctrl+Shift+F12" | "Ctrl+Alt+F12") {
        return Err("Unsupported shortcut.".into());
    }
    let old = status().fallback;
    if old == choice && app.global_shortcut().is_registered(choice) {
        return Ok(());
    }
    app.global_shortcut()
        .register(choice)
        .map_err(|e| format!("Shortcut is unavailable: {e}"))?;
    if old != choice {
        let _ = app.global_shortcut().unregister(old.as_str());
    }
    if let Ok(mut state) = STATUS.lock() {
        let s = state.get_or_insert(status_default());
        s.fallback = choice.into();
    }
    Ok(())
}
fn status_default() -> Status {
    Status {
        listener: "Starting ASUS event listener".into(),
        observed: false,
        fallback: "Ctrl+Shift+F12".into(),
    }
}
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _, event| {
            if event.state() == ShortcutState::Pressed {
                toggle(app);
            }
        })
        .build()
}
fn mapped(model: &str, event: u32) -> bool {
    event == 56
        || (event == 95 && model.contains("Z13"))
        || (event == 139 && model.to_lowercase().contains("proart"))
}

pub fn start(app: tauri::AppHandle) {
    if let Err(error) = register_fallback(&app, "Ctrl+Shift+F12") {
        update(format!("Fallback registration failed: {error}"), false);
    }
    std::thread::spawn(move || {
        let model = crate::device::model();
        let result = (|| -> Result<(), String> {
            let connection =
                wmi::WMIConnection::with_namespace_path("ROOT\\WMI").map_err(|e| e.to_string())?;
            #[derive(Deserialize)]
            struct Event {
                #[serde(rename = "EventID")]
                id: u32,
            }
            let events = connection
                .raw_notification::<Event>("SELECT * FROM AsusAtkWmiEvent")
                .map_err(|e| e.to_string())?;
            update(
                "Listening for ASUS control-key events; physical key validation pending".into(),
                false,
            );
            for event in events {
                let event = event.map_err(|e| e.to_string())?;
                if mapped(&model, event.id) {
                    update("ASUS control-key event received".into(), true);
                    toggle(&app);
                }
            }
            Err("The event subscription ended".into())
        })();
        if let Err(error) = result {
            update(format!("ASUS event listener unavailable: {error}. Use the fallback shortcut. No services were changed."),false);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_are_scoped() {
        assert!(mapped("ROG Zephyrus M16 GU604VI", 56));
        assert!(!mapped("ROG Zephyrus M16 GU604VI", 95));
        assert!(!mapped("ROG Zephyrus M16 GU604VI", 124));
        assert!(mapped("ROG Flow Z13", 95));
    }
}
