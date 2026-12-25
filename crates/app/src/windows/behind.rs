//! What is on the screen behind a window, for glass. It never leaves memory.
use crate::scene::{backdrop, Area, Behind, Glass, Patch};
use super::surface::Sheet;
use armourless_glass::text::Text;
use armourless_glass::Backdrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Between two looks while something moves.
const LIVELY: Duration = Duration::from_millis(20);
/// And while the pane itself does, which needs the processor more.
const HELD: Duration = Duration::from_millis(300);
/// Without a change for this long it looks less often.
const STILL: Duration = Duration::from_millis(500);
const CALM: Duration = Duration::from_millis(350);
/// How often it asks whether the user does something, which costs next to nothing.
const NAP: Duration = Duration::from_millis(30);
/// Nobody sees it move while the pane itself still opens.
const OPENING: Duration = Duration::from_millis(330);

/// An area of the screen, how large a DIP is there, and the glass in front of it.
#[derive(Clone, Copy, PartialEq)]
pub struct Spot {
    pub area: RECT,
    pub scale: f32,
    /// None if it is drawn anew for every frame anyway.
    pub glass: Option<Glass>,
}

/// What it saw.
pub enum Sight {
    Behind(Backdrop),
    /// The part of the glass that looks different now.
    Glass(Glass, Patch),
}

/// Looks at an area for as long as one is set, and does nothing otherwise.
pub struct Watch {
    spot: Arc<(Mutex<Option<Spot>>, Condvar)>,
    /// The last picture was not drawn yet.
    full: Arc<AtomicBool>,
    held: Arc<AtomicBool>,
}

impl Watch {
    pub fn start(tell: impl Fn(Sight) + Send + 'static) -> Self {
        let spot = Arc::new((Mutex::new(None), Condvar::new()));
        let (full, held) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (mine, state) = (spot.clone(), (full.clone(), held.clone()));
        std::thread::spawn(move || run(&mine, (&state.0, &state.1), tell));
        Self { spot, full, held }
    }

    pub fn set(&self, spot: Option<Spot>) {
        if let Ok(mut now) = self.spot.0.lock() {
            if *now != spot {
                *now = spot;
                self.spot.1.notify_one();
            }
        }
    }

    /// Whether the pane has enough to do with itself.
    pub fn hold(&self, on: bool) {
        self.held.store(on, Ordering::Relaxed);
    }

    /// What it told is drawn, so it may look again.
    pub fn done(&self) {
        self.full.store(false, Ordering::Relaxed);
    }
}

/// When the user last did something, unless the pointer is on `area`: then it is meant for that.
fn busy_since(area: RECT) -> Option<u32> {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let mut at = POINT::default();
    let known = unsafe { GetLastInputInfo(&mut last).as_bool() && GetCursorPos(&mut at).is_ok() };
    let on = at.x >= area.left && at.x < area.right && at.y >= area.top && at.y < area.bottom;
    (known && !on).then(|| unsafe { GetTickCount() }.wrapping_sub(last.dwTime))
}

fn run((lock, wake): &(Mutex<Option<Spot>>, Condvar), (full, held): (&AtomicBool, &AtomicBool), tell: impl Fn(Sight)) {
    let (mut spot, mut last) = (None::<Spot>, None::<Behind>);
    let (mut changed, mut looked) = (Instant::now(), Instant::now());
    let mut eye = Eye::default();
    let (text, mut light) = (Text::new(), 0.0);
    loop {
        let Ok(mut want) = lock.lock() else { return };
        if want.is_none() {
            (spot, last, eye) = (None, None, Eye::default());
            full.store(false, Ordering::Relaxed);
            while want.is_none() {
                let Ok(woken) = wake.wait(want) else { return };
                want = woken;
            }
            let Ok((woken, _)) = wake.wait_timeout_while(want, OPENING, |w| w.is_some()) else { return };
            want = woken;
        } else if *want == spot {
            let lively = changed.elapsed() < STILL;
            let rest = if lively { LIVELY.saturating_sub(looked.elapsed()).max(Duration::from_millis(2)) } else { NAP };
            let Ok((woken, _)) = wake.wait_timeout(want, rest) else { return };
            want = woken;
            let past = looked.elapsed();
            let doing = || spot.and_then(|s| busy_since(s.area)).is_some_and(|ago| ago < 120);
            let due = match held.load(Ordering::Relaxed) {
                true => past >= HELD,
                false => past >= CALM || past >= LIVELY && (lively || doing()),
            };
            if *want == spot && (!due || full.load(Ordering::Relaxed)) {
                continue;
            }
        }
        if *want != spot {
            changed = Instant::now();
            // It only moved if the glass is the same, and then shows what was seen last.
            let glass = |s: &Option<Spot>| s.map(|s| (s.glass, s.scale));
            if glass(&want) != glass(&spot) {
                last = None;
            }
        }
        spot = *want;
        drop(want);
        let Some(Spot { area, scale, glass }) = spot else { continue };
        looked = Instant::now();
        let Some(shot) = eye.see(area) else { continue };
        let part = match &last {
            Some(last) => match difference(last, &shot) {
                None => continue,
                part => part,
            },
            None => None,
        };
        changed = Instant::now();
        full.store(true, Ordering::Relaxed);
        let mut behind = backdrop(shot.clone(), scale);
        match glass {
            None => tell(Sight::Behind(behind)),
            Some(glass) => {
                let new = Glass::brighter(behind.light, light);
                if new || last.is_none() {
                    light = behind.light;
                }
                let area = glass.reach(part.filter(|_| !new));
                if let Some(part) = glass.draw(&text, Some(&mut behind), light, area) {
                    tell(Sight::Glass(glass, part));
                }
            }
        }
        last = Some(shot);
    }
}

/// The smallest box around everything that is not the same in both.
fn difference(a: &Behind, b: &Behind) -> Option<Area> {
    let (w, h) = a.1;
    if a.1 != b.1 {
        return Some((0, 0, b.1 .0 as i32, b.1 .1 as i32));
    }
    let same = |y: &usize| a.0[y * w..(y + 1) * w] == b.0[y * w..(y + 1) * w];
    let top = (0..h).find(|y| !same(y))?;
    let bottom = (0..h).rfind(|y| !same(y))? + 1;
    let (mut left, mut right) = (w, 0);
    for y in top..bottom {
        let (a, b) = (&a.0[y * w..(y + 1) * w], &b.0[y * w..(y + 1) * w]);
        if let Some(x) = (0..left).find(|x| a[*x] != b[*x]) {
            left = x;
        }
        if let Some(x) = (right..w).rfind(|x| a[*x] != b[*x]) {
            right = x + 1;
        }
    }
    Some((left as i32, top as i32, right as i32, bottom as i32))
}

/// Copies parts of the screen into memory it keeps in between.
#[derive(Default)]
pub struct Eye(Option<Sheet>);

impl Eye {
    pub fn see(&mut self, area: RECT) -> Option<Behind> {
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        if w <= 0 || h <= 0 {
            return None;
        }
        if self.0.as_ref().is_none_or(|s| s.size != (w, h)) {
            self.0 = Sheet::new((w, h)).ok();
        }
        let sheet = self.0.as_mut()?;
        unsafe {
            let screen = GetDC(None);
            let done = BitBlt(sheet.dc, 0, 0, w, h, Some(screen), area.left, area.top, SRCCOPY);
            ReleaseDC(None, screen);
            done.ok()?;
            let _ = GdiFlush();
        }
        let mut pixels = vec![[0u8; 4]; (w * h) as usize];
        for (y, row) in pixels.chunks_exact_mut(w as usize).enumerate() {
            armourless_glass::layer::opaque(row, sheet.row(0, y as i32, w));
        }
        Some((pixels, (w as usize, h as usize)))
    }
}

pub fn grab(area: RECT, scale: f32) -> Option<Backdrop> {
    Some(backdrop(Eye::default().see(area)?, scale))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_what_changed() {
        let a: Behind = (vec![[1; 4]; 20 * 10], (20, 10));
        let mut b = a.clone();
        assert_eq!(difference(&a, &b), None);
        b.0[3 * 20 + 7] = [2; 4];
        assert_eq!(difference(&a, &b), Some((7, 3, 8, 4)));
        b.0[5 * 20 + 2] = [2; 4];
        b.0[4 * 20 + 19] = [2; 4];
        assert_eq!(difference(&a, &b), Some((2, 3, 20, 6)));
    }
}
