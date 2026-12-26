//! Listens for the laptop's own keys (ASUS WMI key events) and does what a key asks for.
use crate::{brightness, device, display, keyboard, mic};
use control_core::{
    action::{asus_key, next_mode, Action},
    event::{self, failed, feedback, Event},
    settings,
    state::{mode_name, BACKLIGHT, EFFECTS},
};
use serde::{Deserialize, Serialize};
use std::{
    sync::{atomic::{AtomicBool, Ordering}, Mutex},
    time::Duration,
};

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
    /// "starting" | "listening" | "working" | "unavailable", or "none" for keys nobody can hear yet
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

/// The app registers the shortcuts, as they belong to its window.
pub fn set_shortcuts(shortcuts: Vec<Binding>) {
    if let Ok(mut s) = STATUS.lock() {
        s.get_or_insert_with(|| Status { listener: "starting".into(), detail: String::new(), shortcuts: vec![] }).shortcuts = shortcuts;
    }
}

/// Whether the vendor service was seen toggling the mic on M3 (assumed until proven otherwise).
static VENDOR_MIC: AtomicBool = AtomicBool::new(true);

// ---------- actions ----------

pub fn perform(action: Action) {
    if action == Action::TogglePanel {
        return event::post(Event::Toggle);
    }
    if let Action::Gpu(target) = action {
        // GPU switches can close apps or need a restart: always go through the panel's confirmation.
        return event::post(Event::Ask("gpu-request", serde_json::to_value(target).unwrap_or_default()));
    }
    std::thread::spawn(move || match action {
        Action::NextMode | Action::PrevMode | Action::Mode(_) => {
            let (now, lacks) = device::mode_now();
            let Some(next) = next_mode(action, now, lacks) else { return };
            match device::set_mode(next) {
                Ok(()) => feedback("mode", mode_name(next), next),
                Err(e) => failed(e),
            }
        }
        Action::ToggleRefresh => {
            let Some(d) = display::current() else { return failed("Built-in display is not active.") };
            let (lo, hi) = (*d.rates.first().unwrap_or(&60), *d.rates.last().unwrap_or(&60));
            let to = if d.hz == hi { lo } else { hi };
            settings::update(|s| s.auto_hz = false);
            match display::set_hz(to) {
                Ok(()) => feedback("display", format!("{to} Hz"), to),
                Err(e) => failed(e),
            }
        }
        Action::MicMute => {
            let Some(before) = mic::muted() else { return failed("No microphone found.") };
            // If the vendor service handles M3 too, let it act and follow its result
            // instead of toggling a second time. Learn whether it does, so the wait is
            // only paid while it actually reacts.
            let mut after = None;
            if VENDOR_MIC.load(Ordering::Relaxed) && vendor_service_running("ASUSOptimization") {
                for _ in 0..12 {
                    std::thread::sleep(Duration::from_millis(100));
                    if let Some(m) = mic::muted().filter(|m| *m != before) {
                        after = Some(m);
                        break;
                    }
                }
                VENDOR_MIC.store(after.is_some(), Ordering::Relaxed);
            }
            let target = after.unwrap_or(!before);
            // Bring every microphone in line, whoever made the change.
            match mic::set_muted(target) {
                Ok(()) => feedback("mic", if target { "Muted" } else { "Unmuted" }, target as u32),
                Err(e) => failed(e),
            }
        }
        Action::Brightness(up) => {
            // Windows may already step brightness on its own; follow it rather than doubling.
            let before = brightness::get();
            std::thread::sleep(Duration::from_millis(250));
            let now = match brightness::get() {
                Some(after) if Some(after) != before => Ok(after),
                _ => brightness::step(up),
            };
            match now {
                Ok(v) => feedback("brightness", format!("{v}%"), v as u32),
                Err(e) => failed(e),
            }
        }
        Action::NextLighting => match keyboard::next_effect() {
            Ok(l) => feedback("lighting", EFFECTS[l.effect as usize], l.effect as u32),
            Err(e) => failed(e),
        },
        _ => {}
    });
}

// ---------- wiring ----------

// ASUS Optimization keeps a separate level. Let its write finish, then send
// one absolute HID level based on our panel selection and the ordered presses.
fn backlight_worker() -> std::sync::mpsc::Sender<bool> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(up) = rx.recv() {
            let mut presses = vec![up];
            if vendor_service_running("ASUSOptimization") {
                // Before the first panel selection, leave ownership with ASUS.
                if settings::load().keyboard.is_none() { continue; }
                while presses.len() < 6 {
                    let Ok(next) = rx.recv_timeout(Duration::from_millis(150)) else { break };
                    presses.push(next);
                }
            }
            match keyboard::step_brightness(&presses) {
                Ok(to) => feedback("keyboard", BACKLIGHT[to as usize], to),
                Err(e) => failed(e),
            }
        }
    });
    tx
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

pub fn start() {
    if !crate::support::is_asus() {
        return set_listener("none", String::new());
    }
    std::thread::spawn(move || {
        let model = device::model();
        let result = (|| -> Result<(), String> {
            let conn = wmi::WMIConnection::with_namespace_path("ROOT\\WMI").map_err(|e| e.to_string())?;
            #[derive(Deserialize)]
            struct Event {
                #[serde(rename = "EventID")]
                id: u32,
            }
            let events = conn.raw_notification::<Event>("SELECT * FROM AsusAtkWmiEvent").map_err(|e| e.to_string())?;
            let backlight = backlight_worker();
            set_listener("listening", "Waiting for a key press".into());
            for event in events {
                let id = event.map_err(|e| e.to_string())?.id;
                let Some(action) = asus_key(&model, id) else { continue };
                if matches!(action, Action::KeyboardUp | Action::KeyboardDown) {
                    set_listener("working", format!("Last key event {id}"));
                    let _ = backlight.send(action == Action::KeyboardUp);
                    continue;
                }
                if matches!(action, Action::Brightness(_)) && vendor_service_running("ASUSOptimization") {
                    continue;
                }
                if action == Action::NextLighting && vendor_service_running("LightingService") {
                    continue;
                }
                set_listener("working", format!("Last key event {id}"));
                perform(action);
            }
            Err("The event subscription ended".into())
        })();
        if let Err(e) = result {
            set_listener("unavailable", format!("{e}. Use Ctrl+Shift+F12 instead."));
        }
    });
}
