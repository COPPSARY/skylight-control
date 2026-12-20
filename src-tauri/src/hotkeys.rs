//! Laptop keys (ASUS WMI key events) and global keyboard shortcuts, mapped to one set of actions.
use serde::{Deserialize, Serialize};
use std::{
    sync::{atomic::{AtomicBool, Ordering}, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    TogglePanel,
    NextMode,
    PrevMode,
    Mode(u32),
    ToggleRefresh,
    Gpu(&'static str),
    KeyboardUp,
    KeyboardDown,
    NextLighting,
    MicMute,
    Brightness(bool),
}

/// Keyboard shortcuts. Shown in the details pane in this order.
pub const SHORTCUTS: &[(&str, Action, &str)] = &[
    ("Ctrl+Shift+F12", Action::TogglePanel, "Show or hide the panel"),
    ("Ctrl+Shift+F5", Action::NextMode, "Next performance mode"),
    ("Ctrl+Shift+Alt+F5", Action::PrevMode, "Previous performance mode"),
    ("Ctrl+Shift+Alt+F13", Action::ToggleRefresh, "Switch refresh rate"),
    ("Ctrl+Shift+Alt+F14", Action::Gpu("eco"), "GPU Eco (asks first)"),
    ("Ctrl+Shift+Alt+F15", Action::Gpu("standard"), "GPU Standard"),
    ("Ctrl+Shift+Alt+F16", Action::Mode(2), "Silent"),
    ("Ctrl+Shift+Alt+F17", Action::Mode(0), "Balanced"),
    ("Ctrl+Shift+Alt+F18", Action::Mode(1), "Turbo"),
];

/// ASUS hotkey event IDs (AsusAtkWmiEvent.EventID).
fn key_action(model: &str, id: u32) -> Option<Action> {
    let m = model.to_lowercase();
    match id {
        56 => Some(Action::TogglePanel),                               // M4 / ROG key
        95 if m.contains("z13") => Some(Action::TogglePanel),          // Flow Z13 control key
        139 if m.contains("proart") => Some(Action::TogglePanel),      // ProArt dial key
        174 => Some(Action::NextMode),                                 // Fn+F5
        179 => Some(Action::NextLighting),                             // Fn+F4
        124 => Some(Action::MicMute),                                  // M3
        16 => Some(Action::Brightness(false)),                         // Fn+F7
        32 => Some(Action::Brightness(true)),                          // Fn+F8
        196 => Some(Action::KeyboardUp),                               // Fn+F3
        197 => Some(Action::KeyboardDown),                             // Fn+F2
        _ => None,
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub keys: String,
    pub action: String,
    pub ok: bool,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// "starting" | "listening" | "working" | "unavailable"
    pub listener: String,
    pub detail: String,
    pub shortcuts: Vec<Binding>,
}
static STATUS: Mutex<Option<Status>> = Mutex::new(None);

pub fn status() -> Status {
    STATUS.lock().ok().and_then(|s| s.clone()).unwrap_or(Status { listener: "starting".into(), detail: String::new(), shortcuts: vec![] })
}
fn set_listener(state: &str, detail: String) {
    if let Ok(mut s) = STATUS.lock() {
        let shortcuts = s.as_ref().map(|x| x.shortcuts.clone()).unwrap_or_default();
        *s = Some(Status { listener: state.into(), detail, shortcuts });
    }
}

// ---------- panel ----------

static LAST_TOGGLE: Mutex<Option<Instant>> = Mutex::new(None);
static PLACED: AtomicBool = AtomicBool::new(false);
/// Whether the vendor service was seen toggling the mic on M3 (assumed until proven otherwise).
static VENDOR_MIC: AtomicBool = AtomicBool::new(true);

pub fn toggle(app: &AppHandle) {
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

/// Shows the panel. The first time it docks to the bottom-right of the work area;
/// after that it stays wherever the user dragged it.
pub fn show(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    if !PLACED.swap(true, Ordering::Relaxed) {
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

fn panel_visible(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false))
}

// ---------- actions ----------

const MODE_ORDER: [u32; 3] = [0, 1, 2]; // Balanced -> Turbo -> Silent
fn mode_name(m: u32) -> &'static str {
    match m { 1 => "Turbo", 2 => "Silent", _ => "Balanced" }
}

/// Feedback: refresh the panel if it is open, otherwise show the on-screen indicator.
pub fn feedback(app: &AppHandle, osd: crate::osd::Osd) {
    if panel_visible(app) {
        let _ = app.emit_to("main", "state-changed", ());
    } else {
        crate::osd::show(app, osd);
    }
}
fn failed(app: &AppHandle, e: String) {
    crate::osd::show(app, crate::osd::Osd { kind: "error".into(), label: e, value: 0 });
}

pub fn perform(app: &AppHandle, action: Action) {
    use crate::osd::Osd;
    if action == Action::TogglePanel {
        return toggle(app);
    }
    if let Action::Gpu(target) = action {
        // GPU switches can close apps or need a restart: always go through the panel's confirmation.
        show(app);
        let _ = app.emit_to("main", "gpu-request", target);
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || match action {
        Action::NextMode | Action::PrevMode | Action::Mode(_) => {
            let cur = crate::settings::load().mode.unwrap_or(0);
            let i = MODE_ORDER.iter().position(|m| *m == cur).unwrap_or(0);
            let next = match action {
                Action::Mode(m) => m,
                Action::NextMode => MODE_ORDER[(i + 1) % 3],
                _ => MODE_ORDER[(i + 2) % 3],
            };
            match crate::device::set_mode(next) {
                Ok(()) => feedback(&app, Osd { kind: "mode".into(), label: mode_name(next).into(), value: next }),
                Err(e) => failed(&app, e),
            }
        }
        Action::ToggleRefresh => {
            let Some(d) = crate::display::current() else { return failed(&app, "Built-in display is not active.".into()) };
            let (lo, hi) = (*d.rates.first().unwrap_or(&60), *d.rates.last().unwrap_or(&60));
            let to = if d.hz == hi { lo } else { hi };
            crate::settings::update(|s| s.auto_hz = false);
            match crate::display::set_hz(to) {
                Ok(()) => feedback(&app, Osd { kind: "display".into(), label: format!("{to} Hz"), value: to }),
                Err(e) => failed(&app, e),
            }
        }
        Action::KeyboardUp | Action::KeyboardDown => {
            let cur = crate::settings::load().keyboard.unwrap_or(2);
            let to = if action == Action::KeyboardUp { (cur + 1).min(3) } else { cur.saturating_sub(1) };
            match crate::keyboard::set_brightness(to) {
                Ok(()) => feedback(&app, Osd { kind: "keyboard".into(), label: ["Off", "Low", "Mid", "High"][to as usize].into(), value: to }),
                Err(e) => failed(&app, e),
            }
        }
        Action::MicMute => {
            let Some(before) = crate::mic::muted() else { return failed(&app, "No microphone found.".into()) };
            // If the vendor service handles M3 too, let it act and follow its result
            // instead of toggling a second time. Learn whether it does, so the wait is
            // only paid while it actually reacts.
            let mut after = None;
            if VENDOR_MIC.load(Ordering::Relaxed) && vendor_service_running("ASUSOptimization") {
                for _ in 0..12 {
                    std::thread::sleep(Duration::from_millis(100));
                    if let Some(m) = crate::mic::muted().filter(|m| *m != before) {
                        after = Some(m);
                        break;
                    }
                }
                VENDOR_MIC.store(after.is_some(), Ordering::Relaxed);
            }
            let target = after.unwrap_or(!before);
            // Bring every microphone in line, whoever made the change.
            match crate::mic::set_muted(target) {
                Ok(()) => feedback(&app, Osd { kind: "mic".into(), label: if target { "Off" } else { "On" }.into(), value: target as u32 }),
                Err(e) => failed(&app, e),
            }
        }
        Action::Brightness(up) => {
            // Windows may already step brightness on its own; follow it rather than doubling.
            let before = crate::brightness::get();
            std::thread::sleep(Duration::from_millis(250));
            let now = match crate::brightness::get() {
                Some(after) if Some(after) != before => Ok(after),
                _ => crate::brightness::step(up),
            };
            match now {
                Ok(v) => feedback(&app, Osd { kind: "brightness".into(), label: format!("{v}%"), value: v as u32 }),
                Err(e) => failed(&app, e),
            }
        }
        Action::NextLighting => match crate::keyboard::next_effect() {
            Ok(l) => feedback(&app, Osd { kind: "lighting".into(), label: ["Static", "Breathe", "Color cycle", "Rainbow"][l.effect as usize].into(), value: l.effect as u32 }),
            Err(e) => failed(&app, e),
        },
        _ => {}
    });
}

// ---------- wiring ----------

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            for (keys, action, _) in SHORTCUTS {
                if keys.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok_and(|s| &s == shortcut) {
                    perform(app, *action);
                }
            }
        })
        .build()
}

/// True when the vendor service that normally handles Fn+F2/F3 is running,
/// in which case Armourless leaves those keys alone so a press never counts twice.
fn vendor_handles_backlight() -> bool {
    vendor_service_running("ASUSOptimization")
}
fn vendor_service_running(name: &str) -> bool {
    let Ok(c) = wmi::WMIConnection::new() else { return true };
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Svc {
        state: String,
    }
    c.raw_query::<Svc>(format!("SELECT State FROM Win32_Service WHERE Name='{name}'")).map(|v| v.iter().any(|s| s.state == "Running")).unwrap_or(false)
}

pub fn start(app: AppHandle) {
    let shortcuts = SHORTCUTS
        .iter()
        .map(|(keys, _, label)| Binding { keys: (*keys).into(), action: (*label).into(), ok: app.global_shortcut().register(*keys).is_ok() })
        .collect();
    if let Ok(mut s) = STATUS.lock() {
        *s = Some(Status { listener: "starting".into(), detail: String::new(), shortcuts });
    }
    std::thread::spawn(move || {
        let model = crate::device::model();
        let result = (|| -> Result<(), String> {
            let conn = wmi::WMIConnection::with_namespace_path("ROOT\\WMI").map_err(|e| e.to_string())?;
            #[derive(Deserialize)]
            struct Event {
                #[serde(rename = "EventID")]
                id: u32,
            }
            let events = conn.raw_notification::<Event>("SELECT * FROM AsusAtkWmiEvent").map_err(|e| e.to_string())?;
            set_listener("listening", "Waiting for a key press".into());
            for event in events {
                let id = event.map_err(|e| e.to_string())?.id;
                let Some(action) = key_action(&model, id) else { continue };
                if matches!(action, Action::KeyboardUp | Action::KeyboardDown) && vendor_handles_backlight() {
                    continue;
                }
                if matches!(action, Action::Brightness(_)) && vendor_service_running("ASUSOptimization") {
                    continue;
                }
                if action == Action::NextLighting && vendor_service_running("LightingService") {
                    continue;
                }
                set_listener("working", format!("Last key event {id}"));
                perform(&app, action);
            }
            Err("The event subscription ended".into())
        })();
        if let Err(e) = result {
            set_listener("unavailable", format!("{e}. Use Ctrl+Shift+F12 instead."));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_are_scoped_to_models() {
        assert_eq!(key_action("ROG Zephyrus M16 GU604VI", 56), Some(Action::TogglePanel));
        assert_eq!(key_action("ROG Zephyrus M16 GU604VI", 174), Some(Action::NextMode));
        assert_eq!(key_action("ROG Zephyrus M16 GU604VI", 95), None);
        assert_eq!(key_action("ROG Flow Z13", 95), Some(Action::TogglePanel));
    }
    #[test]
    fn shortcuts_parse() {
        for (keys, _, _) in SHORTCUTS {
            assert!(keys.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok(), "{keys}");
        }
    }
}
