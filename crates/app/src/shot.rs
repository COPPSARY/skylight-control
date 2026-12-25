//! `--shot <view> <out.png> [--back picture.png] [--scale 2] [--black 0.5] [--touch x,y[,x,y]] [--after 0.2]`
//! draws a screen from made-up data.
use crate::view::{panel, pill};
use armourless_core::event::Notice;
use armourless_core::state::*;
use armourless_glass::controls::Pointer;
use armourless_glass::text::Text;
use armourless_glass::{theme, Backdrop, Painter, Pixmap, Theme};
use std::time::Instant;

pub fn sample() -> State {
    State {
        model: "ROG Zephyrus M16".into(), battery: Some(78), ac: Some(true), cpu_temp: Some(54), gpu_temp: Some(47),
        cpu_fan: Some(2300), gpu_fan: Some(2100), mode: Some(BALANCED), mode_supported: true, gpu: Some(Gpu::Standard),
        charge_limit: Some(80), charge_supported: true, overdrive: Some(true), keyboard: Some(2), keyboard_supported: true,
        display: Some(Display { hz: 240, rates: vec![60, 240] }),
        power: Some(Battery { rate_mw: Some(0), ..Default::default() }),
        lighting: Some(Lighting { effect: 0, color: [40, 160, 255], speed: 1 }),
        ..Default::default()
    }
}

/// Reads the real laptop but never changes it.
#[cfg(windows)]
pub fn look(name: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    match name {
        "get_state" => armourless_hardware::requests::call(name, args),
        _ => Err("This only looks, so nothing was changed.".into()),
    }
}

/// Answers like a laptop would, for looking at the panel without changing anything.
#[cfg(windows)]
pub fn pretend(name: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    use serde_json::{from_value, json};
    use std::sync::Mutex;
    use std::time::Duration;
    static STATE: Mutex<Option<State>> = Mutex::new(None);
    std::thread::sleep(Duration::from_millis(match name {
        "get_state" => 0,
        "set_gpu" | "restart_pc" => 2500,
        _ => 350,
    }));
    let mut state = STATE.lock().map_err(|e| e.to_string())?;
    let s = state.get_or_insert_with(sample);
    let part = |name: &str| args[name].clone();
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
    let mut panel = panel::Panel::new(sample());
    panel.counts(2, 3);
    let points: Vec<_> = touch.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect();
    for (i, at) in points.iter().enumerate() {
        panel.pointer(if i == 0 { Pointer::Down(*at) } else { Pointer::Move(*at) });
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
    (0..(if after > 0.0 { after } else { 3.0 } * 240.0) as usize).for_each(|_| { panel.step(1.0 / 240.0); });

    let (w, h) = if view == "panel" { panel.size() } else { pill::Pill::size() };
    let (w, h) = ((w * scale) as u32, (h * scale) as u32);
    let mut canvas = Pixmap::new(w, h).ok_or("that is too large")?;
    match back {
        Some(path) => {
            let whole = Pixmap::load_png(&path).map_err(|e| format!("{path}: {e}"))?;
            let (dx, dy) = ((whole.width().saturating_sub(w) / 2) as i32, (whole.height().saturating_sub(h) / 2) as i32);
            canvas.draw_pixmap(-dx, -dy, whole.as_ref(), &Default::default(), Default::default(), None);
        }
        None => canvas.fill(tiny_skia::Color::from_rgba8(60, 62, 70, 255)),
    }
    let start = Instant::now();
    let behind = Backdrop::of(&canvas, (0, 0, w as i32, h as i32), theme::BLUR * scale);
    let blurred = start.elapsed();
    if view == "panel" {
        let air = panel::AIR * scale;
        let mut p = Painter::new(&mut canvas, &text, scale, (-air, -air));
        panel.draw_pane(&mut p, &theme, behind.light, Some(&behind));
        let pane = start.elapsed();
        let mut again = p.canvas.clone();
        panel.draw(&mut Painter::new(&mut again, &text, scale, (-air, -air)), &theme);
        let glass = start.elapsed();
        panel.draw(&mut p, &theme);
        println!("{w}x{h}: blur {blurred:.1?}, glass {:.1?}, controls {:.1?}", pane - blurred, start.elapsed() - glass);
    } else {
        let mut p = Painter::new(&mut canvas, &text, scale, (0.0, 0.0));
        pill.draw(&mut p, &theme, Some(&behind));
        println!("{w}x{h}: blur {blurred:.1?}, all {:.1?}", start.elapsed() - blurred);
    }
    canvas.save_png(&out).map_err(|e| format!("{out}: {e}"))
}
