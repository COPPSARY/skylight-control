//! `--shot <view> <out.png> [--back picture.png] [--scale 2] [--black 0.5] [--touch x,y[,x,y]] [--after 0.2]`
//! draws a screen from made-up data.
use crate::pretend;
use crate::view::{panel, pill, side};
use control_core::event::Notice;
use control_core::state::*;
use control_glass::controls::Pointer;
use control_glass::text::Text;
use control_glass::{theme, Backdrop, Painter, Pixmap, Theme};
use std::time::Instant;

pub fn sample() -> State {
    State {
        model: "Gaming Laptop 16".into(), own: true, sensors: true, curves_supported: true, boost: Some(true), battery: Some(78), ac: Some(true), cpu_temp: Some(54), gpu_temp: Some(47),
        cpu_fan: Some(2300), gpu_fan: Some(2100), mode: Some(BALANCED), mode_supported: true, gpu: Some(Gpu::Standard),
        charge_limit: Some(80), charge_supported: true, overdrive: Some(true), keyboard: Some(2), keyboard_supported: true,
        display: Some(Display { hz: 240, rates: vec![60, 240] }),
        power: Some(Battery {
            rate_mw: Some(0), full_mwh: Some(76_300), design_mwh: Some(90_000), cycles: Some(212), health: Some(85),
            ..Default::default()
        }),
        skylight: Some(true), mic_muted: Some(false), power_cap_supported: true, bios: Some("GL16.313".into()), bios_date: Some("08/13/2024".into()),
        model_code: Some("GL16".into()),
        lighting: Some(Lighting { effect: 0, color: [40, 160, 255], speed: 1 }),
        ..Default::default()
    }
}

/// A computer only Windows knows something about.
fn plain() -> State {
    let s = sample();
    State {
        model: "Everyday Laptop 14".into(), mode: s.mode, mode_supported: true, boost: Some(true), load: Some(12), memory: Some(46),
        battery: s.battery, ac: Some(false), power: Some(Battery { rate_mw: Some(-9_400), remaining_mwh: Some(41_000), ..s.power.unwrap_or_default() }),
        display: s.display, skylight: s.skylight, mic_muted: s.mic_muted, bios: s.bios, bios_date: s.bios_date, support: Some("Lenovo".into()),
        offer: Some("Lenovo".into()), greet: true, ..Default::default()
    }
}

fn curves(mode: &serde_json::Value, own: Option<&(serde_json::Value, serde_json::Value)>) -> serde_json::Value {
    let came = [[10, 13, 15, 18, 31, 54, 54, 54], [18, 20, 23, 25, 46, 92, 92, 92], [0, 0, 0, 0, 15, 31, 31, 31]];
    let mode = mode.as_u64().unwrap_or(0) as usize % 3;
    let fan = |own: Option<&serde_json::Value>| serde_json::json!({"factory": came[mode], "min": came[2], "custom": own});
    serde_json::json!({
        "mode": mode, "grid": control_core::fans::GRID, "cpu": fan(own.map(|o| &o.0)), "gpu": fan(own.map(|o| &o.1)),
    })
}

fn services(stopped: Option<&str>) -> serde_json::Value {
    let one = |id: &str, title: &str, consequence: &str, manageable: bool, replaces: Option<&str>| {
        let state = if stopped == Some(id) { "Stopped" } else { "Running" };
        serde_json::json!({
            "id": id, "title": title, "state": state, "startMode": "Auto", "consequence": consequence,
            "manageable": manageable, "replaces": replaces,
        })
    };
    serde_json::json!([
        one("ASUSOptimization", "Hotkeys and optimization", "Handles the laptop's keys.", false, Some("M3, M4")),
        one("ASUSSystemAnalysis", "System analysis", "Stops usage reporting until it is started again.", true, None),
        one("ASUSSystemDiagnosis", "System diagnosis", "Stops ASUS diagnosis tools.", true, None),
        one("ArmouryCrateService", "ROG service", "Needed by other tools.", false, None),
    ])
}

fn hotkeys() -> serde_json::Value {
    let all = control_core::action::SHORTCUTS.iter().enumerate();
    let all: Vec<_> = all.map(|(i, s)| serde_json::json!({"keys": s.0, "action": s.2, "ok": i != 1})).collect();
    serde_json::json!({"listener": "working", "detail": "", "shortcuts": all})
}

fn updates(automatic: bool, notify: bool) -> serde_json::Value {
    let one = |id: &str, title: &str, version: &str, installed: Option<&str>, device: Option<&str>, status: &str| serde_json::json!({
        "id": id, "title": title, "version": version, "installed": installed, "device": device, "status": status,
        "category": if id == "bios" { "BIOS" } else { "Driver" }, "date": "2026/11/04", "size": "12.4 MB", "severity": "Recommended",
        "description": "Improves stability and how the system handles heat.\nUpdates the security of the firmware.", "checksum": "",
        "firmware": id == "bios", "download": true, "recommended": status == "available",
    });
    let checked = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH).map_or(0, |t| t.as_secs()) - 400;
    serde_json::json!({
        "system": {"model": "GL16", "bios": "GL16.313", "build": 26300}, "checked": checked, "checking": false, "error": null,
        "preferences": {"automatic": automatic, "notify": notify}, "packages": [
            one("bios", "BIOS for GL16", "314", Some("313"), Some("BIOS"), "available"),
            one("sound", "Realtek audio driver", "6.0.9716.1", Some("6.0.9640.1"), Some("Realtek High Definition Audio"), "available"),
            one("wifi", "Intel Wi-Fi driver", "23.60.1", Some("23.60.1"), Some("Intel Wi-Fi 6E AX211 160 MHz"), "current"),
            one("card", "NVIDIA graphics driver", "32.0.15.6094", None, None, "unknown"),
        ],
    })
}
fn missing(any: bool) -> serde_json::Value {
    let one = serde_json::json!({"name": "USB controller", "hardware": ["USB\\VID_0000&PID_0000"]});
    if any { serde_json::json!([one]) } else { serde_json::json!([]) }
}

/// Fills a desk with everything it asks for.
pub fn desk(view: &str) -> crate::desk::Desk {
    use crate::desk::{Desk, Look, Subject};
    let mut d = Desk::new(Look { black: Theme::default().black, seen: false });
    let mut parts = view.split(':').skip(1);
    d.open(match parts.next() {
        Some("lighting") => Subject::Lighting,
        Some("updates") => Subject::Updates,
        Some("devices") => Subject::Devices,
        _ => Subject::Details,
    });
    let tab = parts.next().and_then(|t| t.parse().ok()).unwrap_or(0);
    d.turn(tab);
    d.set(if view.ends_with(":plain") { plain() } else { sample() });
    // side:devices:<tab>:<id>[:<button or key>]
    let what = parts.next();
    if d.subject == Some(Subject::Devices) {
        use crate::desk::{devices::Step, Edit};
        d.got("list_devices", &serde_json::Value::Null, Ok(pretend::devices()));
        d.got("list_audio", &serde_json::Value::Null, Ok(pretend::sound()));
        if let Some(id) = what.filter(|id| ["q45", "hammerhead", "speakers", "mic"].contains(id)) {
            use crate::desk::sound;
            d.edit(Edit::Device(Step::Sound(sound::Step::Open(id.into()))));
            d.got("read_q45", &serde_json::json!({"id": id}), Ok(pretend::q45()));
            d.turn(tab);
            for end in parts {
                d.edit(Edit::Device(Step::Sound(sound::Step::Sides(end.into()))));
            }
        } else if let Some(id) = what {
            d.edit(Edit::Device(Step::Open(id.into())));
            d.got("read_device", &serde_json::json!({"id": id}), Ok(pretend::profile(id)));
            d.turn(tab);
            for key in parts {
                d.edit(Edit::Device(match key.parse() {
                    Ok(key) => Step::Key(key),
                    _ => Step::Button(key.replace('_', " ")),
                }));
            }
        }
        return d;
    }
    for (name, args) in d.wants() {
        d.got(name, &args.clone(), Ok(match name {
            "fan_curves" => curves(&args["mode"], None),
            "list_services" => services(None),
            "hardware_updates" => updates(false, true),
            "app_update" => serde_json::json!({"version": "0.2.0", "new": "0.3.0", "checked": true}),
            "missing_drivers" => missing(true),
            _ => hotkeys(),
        }));
    }
    if let Some(id) = what {
        d.edit(crate::desk::Edit::Unfold(id.into()));
    }
    d
}

/// Reads the real laptop but never changes it.
#[cfg(windows)]
pub fn look(name: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    match name {
        "get_state" | "fan_curves" | "list_services" | "hotkey_status" | "hardware_updates" | "app_update" | "missing_drivers" | "list_devices"
        | "read_device" | "list_audio" | "read_q45" => control_hardware::requests::call(name, args),
        _ => Err("This only looks, so nothing was changed.".into()),
    }
}

/// Answers like a laptop would, for looking at the panel without changing anything.
#[cfg(windows)]
pub fn pretend(name: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    use serde_json::{from_value, json};
    use std::sync::Mutex;
    use std::time::Duration;
    type Known = (State, Option<(serde_json::Value, serde_json::Value)>, Option<String>);
    static STATE: Mutex<Option<Known>> = Mutex::new(None);
    std::thread::sleep(Duration::from_millis(match name {
        "get_state" | "set_lighting" => 0,
        "set_gpu" | "restart_pc" | "change_service" | "check_hardware_updates" | "download_hardware_update" | "search_drivers"
        | "install_driver" => 2500,
        _ => 350,
    }));
    if let Some(answer) = pretend::answer(name, &args) {
        return answer;
    }
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let part = |name: &str| args[name].clone();
    match name {
        "hardware_updates" | "check_hardware_updates" => return Ok(updates(true, true)),
        "set_hardware_preferences" => {
            return Ok(updates(args["preferences"]["automatic"] == true, args["preferences"]["notify"] == true));
        }
        "app_update" => return Ok(json!({"version": "0.2.0", "new": null, "checked": true})),
        "check_app_update" => return Ok(json!({"version": "0.2.0", "new": "0.3.0", "checked": true})),
        "install_app_update" => return Err("Nothing is installed in a preview.".into()),
        "download_hardware_update" => return Ok(json!("nothing, this is a preview")),
        "missing_drivers" => return Ok(missing(!DONE.load(std::sync::atomic::Ordering::Relaxed))),
        "search_drivers" => {
            return Ok(json!([{"id": "1", "revision": 1, "title": "Example USB driver", "hardware": "USB", "size": 3_500_000, "licensed": true}]));
        }
        "install_driver" => {
            DONE.store(true, std::sync::atomic::Ordering::Relaxed);
            return Ok(json!(true));
        }
        _ => {}
    }
    let mut state = STATE.lock().map_err(|e| e.to_string())?;
    let (s, own, stopped) = state.get_or_insert_with(|| (sample(), None, None));
    match name {
        "set_mode" => s.mode = from_value(part("mode")).ok(),
        "set_refresh" => s.display.iter_mut().for_each(|d| d.hz = args["hz"].as_u64().unwrap_or(60) as u32),
        "set_overdrive" => s.overdrive = args["on"].as_bool(),
        "set_charge_limit" => s.charge_limit = from_value(part("limit")).ok(),
        "set_keyboard" => s.keyboard = from_value(part("level")).ok(),
        "set_gpu" => {
            let to = from_value(part("mode")).ok();
            let restart = to == Some(Gpu::Ultimate) || s.gpu == Some(Gpu::Ultimate);
            (s.gpu, s.gpu_restart_pending) = (to, restart);
            return Ok(json!(restart));
        }
        "set_up_helper" => {
            s.offer = None;
            return Ok(json!(true));
        }
        "set_greet" => s.greet = args["on"] == true,
        "set_skylight" => s.skylight = Some(args["on"] == true),
        "set_autostart" => s.autostart = args["on"] == true,
        "set_boost" => s.boost = args["on"].as_bool(),
        "set_auto_hz" => s.auto_hz = args["on"] == true,
        "set_auto_gpu" => s.auto_gpu = args["on"] == true,
        "set_mic_muted" => s.mic_muted = args["on"].as_bool(),
        "set_power_cap" => s.power_cap = args["watts"].as_u64().map(|w| w as u32),
        "set_lighting" => s.lighting = from_value(part("lighting")).ok(),
        "set_fan_curve" => *own = Some((part("cpu"), part("gpu"))),
        "reset_fan_curve" => *own = None,
        "fan_curves" => return Ok(curves(&args["mode"], own.as_ref())),
        "list_services" => return Ok(services(stopped.as_deref())),
        "change_service" => {
            let on = [json!("start"), json!("restore")].contains(&args["action"]);
            *stopped = (!on).then(|| args["id"].as_str().unwrap_or("").to_string());
        }
        "hotkey_status" => return Ok(hotkeys()),
        "open_support" => {}
        "restart_pc" => return Err("This is only a preview, so nothing restarts.".into()),
        "get_state" => return serde_json::to_value(s).map_err(|e| e.to_string()),
        _ => return Err(format!("{name} is not part of the preview.")),
    }
    Ok(json!(null))
}

fn number(s: &str) -> Result<f32, String> {
    s.parse().map_err(|_| format!("{s} is not a number"))
}

pub fn run(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let view = args.next().ok_or("which view?")?;
    let out = args.next().ok_or("into which file?")?;
    let (mut back, mut scale, mut theme, mut touch, mut after) = (None, 2.0, Theme::default(), vec![], 0.0);
    while let Some(a) = args.next() {
        let v = args.next().ok_or(format!("{a} needs a value"))?;
        match a.as_str() {
            "--back" => back = Some(v),
            "--scale" => scale = number(&v)?,
            "--black" => theme = Theme { black: number(&v)? },
            "--touch" => touch = v.split(',').map(number).collect::<Result<Vec<_>, _>>()?,
            "--after" => after = number(&v)?,
            _ => return Err(format!("{a} is unknown")),
        }
    }
    let text = Text::new();
    if view.starts_with("side") {
        let text = std::rc::Rc::new(text);
        let side = side::Side::new(text.clone(), desk(&view).page(), 560.0, true);
        return picture(side, &text, &out, back, scale, theme, &touch, after);
    }
    if view.starts_with("panel") {
        let (mode, fan) = match view.as_str() { "panel:silent" => (SILENT, 0), "panel:turbo" => (TURBO, 4600), _ => (BALANCED, 2300) };
        let mut panel = panel::Panel::new(State { mode: Some(mode), cpu_fan: Some(fan), gpu_fan: Some(fan), ..sample() });
        panel.counts(2, 3);
        if view == "panel:plain" {
            panel.set(plain());
            let mut d = crate::desk::Desk::new(crate::desk::Look { black: 1.0, seen: false });
            d.set(plain());
            panel.batteries(d.batteries());
        }
        if view == "panel:care" {
            panel.set(State {
                mode_lacks: [false, false, true], gpu_lacks: [true, false, false], charge_care: true, overdrive: None, keyboard_supported: false,
                lighting: None, ..sample()
            });
        }
        if view == "panel:levels" {
            let mut d = crate::desk::Desk::new(crate::desk::Look { black: 1.0, seen: false });
            d.got("list_devices", &serde_json::Value::Null, Ok(pretend::devices()));
            panel.batteries(d.batteries());
        }
        if view == "panel:eco" {
            let eco = panel::Act::Graphics(Gpu::Eco);
            if let crate::control::Plan::Ask(q) = crate::control::plan(&eco, panel.state()) {
                let from = panel.place(&eco);
                panel.ask(&text, q, from);
            }
        }
        return picture(panel, &text, &out, back, scale, theme, &touch, after);
    }
    let mut pill = pill::Pill::new();
    let notices: Vec<_> = view.split('+').filter_map(|v| v.strip_prefix("pill:")).map(|v| {
        let mut p = v.split(':');
        let mut next = || p.next().unwrap_or("").to_string();
        Notice { kind: next(), label: next(), value: next().parse().unwrap_or(0) }
    }).collect();
    for (i, n) in notices.iter().enumerate() {
        pill.show(&text, n);
        let time = if i + 1 == notices.len() && after > 0.0 { after } else { 3.0 };
        (0..(time * 240.0) as usize).for_each(|_| { pill.step(1.0 / 240.0); });
    }

    let (w, h) = pill::Pill::size();
    let mut canvas = background(back, ((w * scale) as u32, (h * scale) as u32))?;
    let behind = Backdrop::of(&canvas, (0, 0, canvas.width() as i32, canvas.height() as i32), theme::BLUR * scale);
    pill.draw(&mut Painter::new(&mut canvas, &text, scale, (0.0, 0.0)), &theme, Some(&behind));
    canvas.save_png(&out).map_err(|e| format!("{out}: {e}"))
}

fn background(path: Option<String>, (w, h): (u32, u32)) -> Result<Pixmap, String> {
    let mut canvas = Pixmap::new(w, h).ok_or("that is too large")?;
    match path {
        Some(path) => {
            let whole = Pixmap::load_png(&path).map_err(|e| format!("{path}: {e}"))?;
            let (dx, dy) = ((whole.width().saturating_sub(w) / 2) as i32, (whole.height().saturating_sub(h) / 2) as i32);
            canvas.draw_pixmap(-dx, -dy, whole.as_ref(), &Default::default(), Default::default(), None);
        }
        None => canvas.fill(tiny_skia::Color::from_rgba8(60, 62, 70, 255)),
    }
    Ok(canvas)
}

/// A pane that has been touched.
trait Touch: crate::scene::View {
    fn pointer(&mut self, e: Pointer);
}
impl Touch for panel::Panel {
    fn pointer(&mut self, e: Pointer) {
        self.pointer(e);
    }
}
impl Touch for side::Side {
    fn pointer(&mut self, e: Pointer) {
        self.pointer(e);
    }
}

#[allow(clippy::too_many_arguments)]
fn picture(
    mut view: impl Touch, text: &Text, out: &str, back: Option<String>, scale: f32, theme: Theme, touch: &[f32], after: f32,
) -> Result<(), String> {
    for (i, p) in touch.as_chunks::<2>().0.iter().enumerate() {
        let at = (p[0], p[1]);
        view.pointer(if i == 0 { Pointer::Down(at) } else { Pointer::Move(at) });
    }
    (0..(if after > 0.0 { after } else { 3.0 } * 240.0) as usize).for_each(|_| { view.step(1.0 / 240.0); });
    let (w, h) = view.size();
    let mut canvas = background(back, ((w * scale) as u32, (h * scale) as u32))?;
    let start = Instant::now();
    let behind = Backdrop::of(&canvas, (0, 0, canvas.width() as i32, canvas.height() as i32), theme::BLUR * scale);
    let blurred = start.elapsed();
    let air = panel::AIR * scale;
    let mut p = Painter::new(&mut canvas, text, scale, (-air, -air));
    view.draw_pane(&mut p, &theme, behind.light, Some(&behind));
    let pane = start.elapsed();
    let mut again = p.canvas.clone();
    view.draw(&mut Painter::new(&mut again, text, scale, (-air, -air)), &theme);
    let glass = start.elapsed();
    view.draw(&mut p, &theme);
    println!("{w}x{h}: blur {blurred:.1?}, glass {:.1?}, controls {:.1?}", pane - blurred, start.elapsed() - glass);
    canvas.save_png(out).map_err(|e| format!("{out}: {e}"))
}
