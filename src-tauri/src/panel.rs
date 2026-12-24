//! The panel window lives only while it's useful. Hidden for a while, it is destroyed,
//! which shuts down the web engine (~180 MB) and leaves only the small Rust process.
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex,
};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, WebviewWindowBuilder};

/// Lean web engine: software drawing (no separate GPU process) and one shared page process.
/// Keep in sync with additionalBrowserArgs in tauri.conf.json.
pub const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu --renderer-process-limit=1";

/// How long a hidden panel is kept, so hide-then-reopen stays instant.
const KEEP_HIDDEN: Duration = Duration::from_secs(20);

static LAST_TOGGLE: Mutex<Option<Instant>> = Mutex::new(None);
static POSITION: Mutex<Option<PhysicalPosition<i32>>> = Mutex::new(None);
static HIDES: AtomicU64 = AtomicU64::new(0);
/// The page has registered its listeners; events can go straight to it.
static READY: AtomicBool = AtomicBool::new(false);
/// Events sent while the page was still loading, delivered once it is ready.
static QUEUE: Mutex<Vec<(&'static str, serde_json::Value)>> = Mutex::new(Vec::new());

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window("main") {
        return Some(w);
    }
    READY.store(false, Ordering::SeqCst);
    let cfg = app.config().app.windows.iter().find(|w| w.label == "main")?.clone();
    let w = WebviewWindowBuilder::from_config(app, &cfg).ok()?.build().ok()?;
    match *POSITION.lock().ok()? {
        Some(p) => {
            let _ = w.set_position(p);
        }
        None => dock(&w),
    }
    Some(w)
}

/// First time: bottom-right of the work area.
fn dock(w: &WebviewWindow) {
    if let (Ok(Some(m)), Ok(size)) = (w.current_monitor(), w.outer_size()) {
        let area = m.work_area();
        let gap = (12.0 * m.scale_factor()) as i32;
        let x = area.position.x + area.size.width as i32 - size.width as i32 - gap;
        let y = area.position.y + area.size.height as i32 - size.height as i32 - gap;
        let _ = w.set_position(PhysicalPosition::new(x.max(area.position.x), y.max(area.position.y)));
    }
}

pub fn show(app: &AppHandle) {
    HIDES.fetch_add(1, Ordering::SeqCst); // cancels a pending destroy
    let Some(w) = window(app) else { return };
    let _ = w.emit("panel-open", ());
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

pub fn hide(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    if let (Ok(p), Ok(mut pos)) = (w.outer_position(), POSITION.lock()) {
        *pos = Some(p);
    }
    let _ = w.hide();
    let gen = HIDES.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(KEEP_HIDDEN);
        if HIDES.load(Ordering::SeqCst) == gen {
            if let Some(w) = app.get_webview_window("main") {
                READY.store(false, Ordering::SeqCst);
                let _ = w.destroy();
            }
        }
    });
}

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
            return hide(app);
        }
    }
    show(app);
}

/// Sends an event the panel must not miss, even if it is still loading.
pub fn send(app: &AppHandle, event: &'static str, payload: impl serde::Serialize) {
    let payload = serde_json::to_value(payload).unwrap_or_default();
    if READY.load(Ordering::SeqCst) && app.get_webview_window("main").is_some() {
        let _ = app.emit_to("main", event, payload);
    } else if let Ok(mut q) = QUEUE.lock() {
        q.push((event, payload));
    }
}

/// Refresh hint for an open panel; dropped when there is no panel.
pub fn refresh(app: &AppHandle) {
    if READY.load(Ordering::SeqCst) {
        let _ = app.emit_to("main", "state-changed", ());
    }
}

/// News for a panel that exists; nobody else needs it.
pub fn tell(app: &AppHandle, event: &str, payload: serde_json::Value) {
    let _ = app.emit_to("main", event, payload);
}

#[tauri::command]
pub fn panel_ready(app: AppHandle) {
    READY.store(true, Ordering::SeqCst);
    let queued = QUEUE.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
    for (event, payload) in queued {
        let _ = app.emit_to("main", event, payload);
    }
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) {
    hide(&app);
}
