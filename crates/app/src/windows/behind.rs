//! What is on the screen behind a window, for glass. It never leaves memory.
use crate::scene::{Area, Behind};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;

const LIVELY: Duration = Duration::from_millis(70);
const CALM: Duration = Duration::from_millis(350);
/// Without a change for this long it looks less often.
const STILL: Duration = Duration::from_secs(2);

/// Looks at an area for as long as one is set, and does nothing otherwise.
pub struct Watch(Arc<(Mutex<Option<RECT>>, Condvar)>);

impl Watch {
    pub fn start(tell: impl Fn(RECT, Behind, Option<Area>) + Send + 'static) -> Self {
        let shared = Arc::new((Mutex::new(None), Condvar::new()));
        let mine = shared.clone();
        std::thread::spawn(move || run(&mine, tell));
        Self(shared)
    }

    pub fn set(&self, area: Option<RECT>) {
        if let Ok(mut now) = self.0 .0.lock() {
            if *now != area {
                *now = area;
                self.0 .1.notify_one();
            }
        }
    }
}

fn run((lock, wake): &(Mutex<Option<RECT>>, Condvar), tell: impl Fn(RECT, Behind, Option<Area>)) {
    let (mut area, mut last, mut changed) = (None, None, Instant::now());
    loop {
        let Ok(mut want) = lock.lock() else { return };
        if *want == area {
            let pause = if changed.elapsed() < STILL { LIVELY } else { CALM };
            let woken = match *want {
                None => wake.wait(want).map_err(|_| ()),
                Some(_) => wake.wait_timeout(want, pause).map(|w| w.0).map_err(|_| ()),
            };
            let Ok(woken) = woken else { return };
            want = woken;
        }
        if *want != area {
            changed = Instant::now();
        }
        area = *want;
        drop(want);
        let Some(now) = area else {
            last = None;
            continue;
        };
        let Some(shot) = grab(now) else { continue };
        let part = match &last {
            Some(last) => match difference(last, &shot) {
                None => continue,
                part => part,
            },
            None => None,
        };
        changed = Instant::now();
        tell(now, shot.clone(), part);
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

/// Copies part of the screen.
pub fn grab(area: RECT) -> Option<Behind> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    let mut pixels = vec![[0u8; 4]; (w * h) as usize];
    let done = unsafe {
        let screen = GetDC(None);
        let copy = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(copy, bitmap.into());
        let mut done = BitBlt(copy, 0, 0, w, h, Some(screen), area.left, area.top, SRCCOPY).is_ok();
        SelectObject(copy, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        done &= GetDIBits(copy, bitmap, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS) == h;
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(copy);
        ReleaseDC(None, screen);
        done
    };
    for p in &mut pixels {
        *p = [p[2], p[1], p[0], 255];
    }
    done.then_some((pixels, (w as usize, h as usize)))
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
