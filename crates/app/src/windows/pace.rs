//! How long frames take, measured the way they are drawn on the screen.
use super::behind;
use super::surface::Surface;
use crate::scene::{backdrop, pixels, Behind, Scene, View};
use crate::view::{panel, side::Side};
use armourless_glass::controls::Pointer;
use armourless_glass::text::Text;
use armourless_glass::Theme;
use std::rc::Rc;
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::HiDpi::*;

fn say(what: &str, mut ms: Vec<f32>) {
    ms.sort_by(f32::total_cmp);
    let at = |p: f32| ms[((ms.len() - 1) as f32 * p) as usize];
    let mean = ms.iter().sum::<f32>() / ms.len() as f32;
    println!("{what:<34} {:>3} frames  mean {mean:>5.1}  half {:>5.1}  most {:>5.1} ms", ms.len(), at(0.5), at(1.0));
}

/// Something with many edges, like a page of text, moved up by `by`.
fn page(size: (u32, u32), by: usize) -> Behind {
    let (w, h) = (size.0 as usize, size.1 as usize);
    let all = (0..w * h).map(|i| {
        let (x, y) = (i % w, i / w + by);
        let v = if y % 22 < 12 && !(x / 9 + y / 22 * 7).is_multiple_of(5) { 210 } else { 24 };
        [v, v, (v / 2) + (y % 256 / 3) as u8, 255]
    });
    (all.collect(), (w, h))
}

fn scene<V: View>(what: &str, view: V, text: &Text, scale: f32, then: impl FnOnce(&mut Scene<V>, &mut dyn FnMut(&mut Scene<V>, &str))) {
    let mut s = Scene::new(view, Theme::default(), scale);
    let size = pixels(s.view.size(), scale);
    let px = (size.0 as i32, size.1 as i32);
    let mut surface = Surface::new(w!("Armourless pace")).ok();
    if let Some(f) = &mut surface {
        f.at = (40, 40);
    }
    s.look(Some(backdrop(page(size, 0), scale)));
    let mut play = |s: &mut Scene<V>, name: &str| {
        let (mut draw, mut show) = (vec![], vec![]);
        loop {
            let start = Instant::now();
            let on = s.step(1.0 / 120.0);
            let patches = s.frame(text);
            draw.push(start.elapsed().as_secs_f32() * 1000.0);
            let start = Instant::now();
            if let Some(f) = &mut surface {
                let _ = f.paint(&patches, px);
                f.show();
            }
            s.reuse(patches);
            show.push(start.elapsed().as_secs_f32() * 1000.0);
            if !on || draw.len() > 400 {
                break;
            }
        }
        say(&format!("{what}: {name}, draw"), draw);
        say(&format!("{what}: {name}, show"), show);
    };
    s.show(true);
    play(&mut s, "open");
    then(&mut s, &mut play);
    let (mut blur, mut look, mut frame) = (vec![], vec![], vec![]);
    for i in 1..40 {
        let b = page(size, i * 9);
        let start = Instant::now();
        let mut b = backdrop(b, scale);
        let (glass, light) = (s.glass(), b.light);
        blur.push(start.elapsed().as_secs_f32() * 1000.0);
        let start = Instant::now();
        let part = glass.draw(text, Some(&mut b), light, glass.reach(None)).unwrap();
        look.push(start.elapsed().as_secs_f32() * 1000.0);
        let start = Instant::now();
        s.take(part);
        let patches = s.frame(text);
        s.reuse(patches);
        frame.push(start.elapsed().as_secs_f32() * 1000.0);
    }
    say(&format!("{what}: scrolling behind, blur aside"), blur);
    say(&format!("{what}: scrolling behind, glass aside"), look);
    say(&format!("{what}: scrolling behind, draw"), frame);
    s.show(false);
    play(&mut s, "close");
}

pub fn run() {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let scale = 1.5;
    let text = Rc::new(Text::new());
    scene("panel", panel::Panel::new(crate::shot::sample()), &text, scale, |_, _| {});
    let view = |v: &str| crate::shot::desk(v).page();
    scene("side", Side::new(text.clone(), view("side:devices:0:ace"), 560.0, true), &text, scale, |s, play| {
        s.view.pointer(Pointer::Move((190.0, 300.0)));
        (0..4).for_each(|_| s.view.wheel(-1.0));
        play(s, "scroll in a tab");
        s.view.set(view("side:devices:1:ace"));
        play(s, "other tab");
    });
    let (w, h) = (640, 975);
    let area = RECT { left: 1200, top: 300, right: 1200 + w, bottom: 300 + h };
    let mut eye = behind::Eye::default();
    let ms = (0..60).filter_map(|_| {
        let start = Instant::now();
        eye.see(area)?;
        Some(start.elapsed().as_secs_f32() * 1000.0)
    });
    say("looking at the screen", ms.collect());
    println!("private memory {:.1} MB", memory());
    println!("private memory {:.1} MB", memory());
}

fn memory() -> f32 {
    use windows::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of_val(&m) as u32;
    let _ = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), size) };
    m.PrivateUsage as f32 / 1e6
}

/// For `--try --pace`: when a frame came, how long its news and how long its drawing took, in ms.
pub fn frame(drawing: Instant, woken: Instant) {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let ms = |d: std::time::Duration| d.as_secs_f32() * 1000.0;
    let start = START.get_or_init(Instant::now);
    println!("{:.1} {:.2} {:.2}", ms(woken.saturating_duration_since(*start)), ms(drawing - woken), ms(drawing.elapsed()));
}
