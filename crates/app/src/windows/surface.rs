//! A window that shows a picture with see-through parts and lets every click through.
use crate::scene::Patch;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None) }.map(Into::into).unwrap_or_default()
}

pub fn register(name: PCWSTR, proc: WNDPROC) {
    let class = WNDCLASSW {
        lpfnWndProc: proc,
        hInstance: instance(),
        lpszClassName: name,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        ..Default::default()
    };
    unsafe { RegisterClassW(&class) };
}

unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// Memory the window is painted from. It only exists while the window is shown.
struct Sheet {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut [u8; 4],
    size: (i32, i32),
}

impl Sheet {
    fn new(size: (i32, i32)) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                // Top row first.
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) if !bits.is_null() => b,
                other => {
                    let _ = DeleteDC(dc);
                    return Err(other.err().unwrap_or_else(windows::core::Error::from_thread));
                }
            };
            let before = SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, before, bits: bits.cast(), size })
        }
    }

    fn row(&mut self, x: i32, y: i32, wide: i32) -> &mut [[u8; 4]] {
        assert!(x >= 0 && y >= 0 && wide >= 0 && x + wide <= self.size.0 && y < self.size.1);
        // SAFETY: inside the bitmap, which lives as long as `self`.
        unsafe { std::slice::from_raw_parts_mut(self.bits.offset((y * self.size.0 + x) as isize), wide as usize) }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Surface {
    pub window: HWND,
    sheet: Option<Sheet>,
    pub at: (i32, i32),
}

impl Surface {
    pub fn new(title: PCWSTR) -> Result<Self> {
        register(w!("ArmourlessGlass"), Some(plain));
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let window = unsafe {
            CreateWindowExW(style, w!("ArmourlessGlass"), title, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance()), None)?
        };
        Ok(Self { window, sheet: None, at: (0, 0) })
    }

    /// Leaves it out of what is seen behind it, and out of screenshots with that.
    pub fn exclude(&self, on: bool) -> bool {
        unsafe { SetWindowDisplayAffinity(self.window, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) }.is_ok()
    }

    pub fn paint(&mut self, patches: &[Patch], size: (i32, i32)) -> Result<()> {
        if patches.is_empty() {
            return Ok(());
        }
        if self.sheet.as_ref().is_none_or(|s| s.size != size) {
            self.sheet = Some(Sheet::new(size)?);
        }
        let Some(sheet) = &mut self.sheet else { return Ok(()) };
        let mut dirty = RECT { left: size.0, top: size.1, right: 0, bottom: 0 };
        for patch in patches {
            let (x, y) = patch.at;
            let (wide, tall) = (patch.page.width() as i32, patch.page.height() as i32);
            let from: &[[u8; 4]] = patch.page.data().as_chunks().0;
            for (n, row) in from.chunks_exact(wide as usize).enumerate() {
                for (to, p) in sheet.row(x, y + n as i32, wide).iter_mut().zip(row) {
                    *to = [p[2], p[1], p[0], p[3]];
                }
            }
            dirty = RECT {
                left: dirty.left.min(x), top: dirty.top.min(y),
                right: dirty.right.max(x + wide), bottom: dirty.bottom.max(y + tall),
            };
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let (at, zero) = (POINT { x: self.at.0, y: self.at.1 }, POINT::default());
        let size = SIZE { cx: size.0, cy: size.1 };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &at,
            psize: &size,
            hdcSrc: sheet.dc,
            pptSrc: &zero,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &dirty,
            ..Default::default()
        };
        unsafe { UpdateLayeredWindowIndirect(self.window, &info).ok() }
    }

    pub fn show(&self) {
        let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, keep) };
    }

    pub fn hide(&mut self) {
        let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        self.sheet = None;
    }

    pub fn place(&mut self, at: (i32, i32)) {
        self.at = at;
        let _ = unsafe { SetWindowPos(self.window, None, at.0, at.1, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER) };
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) };
    }
}
