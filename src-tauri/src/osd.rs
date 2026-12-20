//! Small on-screen indicator for hotkey changes. Created once, reused, never takes focus.
use serde::Serialize;
use std::sync::{atomic::{AtomicU64, Ordering}, Mutex};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

#[derive(Clone, Serialize)]
pub struct Osd {
    /// "mode" | "display" | "keyboard" | "error"
    pub kind: String,
    pub label: String,
    pub value: u32,
}

static LAST: Mutex<Option<Osd>> = Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);
const W: f64 = 200.0;
const H: f64 = 200.0;

/// The indicator page asks for this on first load, so the first message is never lost.
pub fn last() -> Option<Osd> {
    LAST.lock().ok().and_then(|l| l.clone())
}

pub fn show(app: &AppHandle, osd: Osd) {
    if let Ok(mut l) = LAST.lock() {
        *l = Some(osd.clone());
    }
    let app2 = app.clone();
    // Window work must happen on the main thread.
    let _ = app.run_on_main_thread(move || {
        let app = app2;
        let w = match app.get_webview_window("osd") {
            Some(w) => w,
            None => match WebviewWindowBuilder::new(&app, "osd", WebviewUrl::App("index.html#osd".into()))
                .title("Armourless indicator")
                // Must match the panel, or the two windows cannot share one web engine.
                .additional_browser_args(crate::panel::BROWSER_ARGS)
                .inner_size(W, H)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .focused(false)
                .visible(false)
                .build()
            {
                Ok(w) => w,
                Err(_) => return,
            },
        };
        if let Ok(Some(m)) = app.primary_monitor() {
            let a = m.work_area();
            let s = m.scale_factor();
            let x = a.position.x + (a.size.width as i32 - (W * s) as i32) / 2;
            let y = a.position.y + (a.size.height as i32 - (H * s) as i32) / 2;
            let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
        }
        let _ = w.emit("osd", osd);
        show_no_activate(&w);
    });
    let gen = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1600));
        if GENERATION.load(Ordering::SeqCst) == gen {
            if let Some(w) = app.get_webview_window("osd") {
                let _ = w.emit("osd-hide", ());
                std::thread::sleep(std::time::Duration::from_millis(220));
                if GENERATION.load(Ordering::SeqCst) == gen {
                    let _ = w.hide();
                }
                // Free the web engine if no key is pressed for a while.
                std::thread::sleep(std::time::Duration::from_secs(10));
                if GENERATION.load(Ordering::SeqCst) == gen {
                    let _ = w.destroy();
                }
            }
        }
    });
}

/// Show above everything without stealing focus from the game or app in front.
fn show_no_activate(w: &tauri::WebviewWindow) {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
    if let Ok(h) = w.hwnd() {
        let hwnd = HWND(h.0 as _);
        unsafe {
            // Never focusable, so a game or document in front keeps the keyboard.
            // (No WS_EX_LAYERED: WebView2 can't draw inside layered windows.)
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            SetWindowLongW(hwnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as i32 | WS_EX_TOOLWINDOW.0 as i32);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    } else {
        let _ = w.show();
    }
}

