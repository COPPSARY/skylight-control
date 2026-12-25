//! How long drawing takes: cargo run --release -p armourless-glass --example speed
use armourless_glass::controls::{Choice, Segments};
use armourless_glass::paint::{rect, WHITE};
use armourless_glass::text::{style, Align, Text};
use armourless_glass::{icons, theme, Backdrop, Material, Painter, Pixmap, Theme};
use std::time::Instant;

fn time(name: &str, mut what: impl FnMut()) {
    let start = Instant::now();
    what();
    let first = start.elapsed();
    let mut all: Vec<_> = (0..40).map(|_| { let s = Instant::now(); what(); s.elapsed() }).collect();
    all.sort();
    println!("{name:<28} first {first:>9.1?}   usual {:>9.1?}", all[20]);
}

fn main() {
    let (w, h, scale) = (666u32, 972u32, 1.5);
    let text = Text::new();
    let theme = Theme::default();
    let mut canvas = Pixmap::new(w, h).unwrap();
    for (i, p) in canvas.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *p = [(i % 251) as u8, (i / 977 % 251) as u8, (i % 83) as u8, 255];
    }
    let behind = Backdrop::of(&canvas, (0, 0, w as i32, h as i32), theme::BLUR * scale);
    let pane = theme.pane(behind.light);
    let r = rect(40.0, 40.0, 364.0, 568.0);
    time("blur", || drop(Backdrop::of(&canvas, (0, 0, w as i32, h as i32), theme::BLUR * scale)));
    let mut p = Painter::new(&mut canvas, &text, scale, (0.0, 0.0));
    time("pane", || p.pane(r, 42.0, &pane, Some(&behind)));
    time("pane without shadow", || p.pane(r, 42.0, &Material { shadow: None, ..pane }, Some(&behind)));
    time("pane, black", || p.pane(r, 42.0, &Theme { black: 1.0 }.pane(0.0), None));
    let mut s = Segments::new(["Silent", "Balanced", "Turbo"].map(|l| Choice { label: l.into(), icon: Some(&icons::BOLT) }).into(), Some(1));
    s.area = rect(56.0, 200.0, 332.0, 34.0);
    time("segments", || s.draw(&mut p, &theme));
    time("button", || p.lens(rect(60.0, 300.0, 160.0, 38.0), 19.0, &theme.button(), 0.0));
    time("fill", || p.fill(rect(60.0, 300.0, 332.0, 34.0), 17.0, WHITE, 0.1));
    time("text", || p.write("My devices", style(13.0, 580.0, Align::Left), rect(60.0, 350.0, 200.0, 30.0), WHITE, 1.0));
    time("icon", || p.icon(&icons::GEAR, (80.0, 420.0), 18.0, WHITE, 1.0));
}
