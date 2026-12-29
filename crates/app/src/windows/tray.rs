//! The icon next to the clock, its menu, and shortcuts that work everywhere.
use control_core::action::SHORTCUTS;
use control_glass::icons;
use control_glass::paint::ink;
use control_glass::Pixmap;
use control_hardware::{keys, startup};
use windows::core::{w, Error, Result, PCSTR, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_TRAY: u32 = WM_APP + 2;

pub enum Choice {
    Show,
    Quit,
}

pub struct Tray(HWND);

/// White on a dark taskbar, black on a light one.
fn light() -> bool {
    let mut value = 0u32;
    let mut size = 4;
    let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER, path, w!("SystemUsesLightTheme"), RRF_RT_REG_DWORD, None,
            Some((&mut value as *mut u32).cast()), Some(&mut size),
        )
    };
    read.is_ok() && value == 1
}

fn icon() -> Option<HICON> {
    let side = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let mut p = Pixmap::new(side as u32, side as u32)?;
    let c = if light() { [0.0; 3] } else { [1.0; 3] };
    icons::draw(&mut p.as_mut(), &icons::MARK, side as f32, &ink(c, 1.0), Default::default());
    let mut pixels: Vec<[u8; 4]> = p.data().as_chunks().0.to_vec();
    for p in &mut pixels {
        // Icons want colours that are not dimmed by their alpha yet.
        let full = |v: u8| (v as u32 * 255 / (p[3] as u32).max(1)).min(255) as u8;
        *p = [full(p[2]), full(p[1]), full(p[0]), p[3]];
    }
    unsafe {
        let colour = CreateBitmap(side, side, 1, 32, Some(pixels.as_ptr().cast()));
        let mask = CreateBitmap(side, side, 1, 1, Some(vec![0u8; (side * side) as usize].as_ptr().cast()));
        let made = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: colour, ..Default::default() });
        let _ = DeleteObject(colour.into());
        let _ = DeleteObject(mask.into());
        made.ok()
    }
}

impl Tray {
    pub fn new(owner: HWND) -> Self {
        dark_menus();
        let me = Self(owner);
        me.tell(NIM_ADD);
        me
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.0, uID: 1, ..Default::default() }
    }

    fn tell(&self, what: NOTIFY_ICON_MESSAGE) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
        data.uCallbackMessage = WM_TRAY;
        for (to, c) in data.szTip.iter_mut().zip("Skylight Control".encode_utf16()) {
            *to = c;
        }
        let icon = icon();
        data.hIcon = icon.unwrap_or_default();
        unsafe {
            let _ = Shell_NotifyIconW(what, &data);
            if let Some(i) = icon {
                let _ = DestroyIcon(i);
            }
        }
    }

    /// The taskbar started anew.
    pub fn again(&self) {
        self.tell(NIM_ADD);
    }
    /// Colours or sizes are different.
    pub fn update(&self) {
        self.tell(NIM_MODIFY);
    }

    /// Waits until something is chosen or the menu is gone.
    pub fn menu(&self) -> Option<Choice> {
        let chosen = unsafe {
            let menu = CreatePopupMenu().ok()?;
            let on = startup::enabled();
            let _ = AppendMenuW(menu, MF_STRING, 1, w!("Show Skylight Control"));
            let _ = AppendMenuW(menu, if on { MF_STRING | MF_CHECKED } else { MF_STRING }, 2, w!("Run on startup"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, 3, w!("Quit"));
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            // Without this the menu would stay after a click somewhere else.
            let _ = SetForegroundWindow(self.0);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, None, self.0, None);
            let _ = DestroyMenu(menu);
            chosen.0
        };
        match chosen {
            1 => Some(Choice::Show),
            2 => {
                if let Err(why) = startup::set(!startup::enabled()) {
                    control_core::event::failed(why);
                }
                None
            }
            3 => Some(Choice::Quit),
            _ => None,
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data()) };
    }
}

/// Lets menus follow the dark setting of Windows. There is no documented way for
/// programs that draw their own windows.
fn dark_menus() {
    unsafe {
        let Ok(theme) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        if let Some(set) = GetProcAddress(theme, PCSTR(135 as *const u8)) {
            // SAFETY: SetPreferredAppMode takes and returns one number since Windows 10 1903.
            let set: extern "system" fn(i32) -> i32 = std::mem::transmute(set);
            const ALLOW_DARK: i32 = 1;
            set(ALLOW_DARK);
        }
    }
}

/// Reads "Ctrl+Shift+F5".
fn parse(keys: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut with = MOD_NOREPEAT;
    let mut key = None;
    for part in keys.split('+') {
        match part {
            "Ctrl" => with |= MOD_CONTROL,
            "Shift" => with |= MOD_SHIFT,
            "Alt" => with |= MOD_ALT,
            f => key = f.strip_prefix('F')?.parse::<u32>().ok().filter(|n| (1..=24).contains(n)).map(|n| 0x6f + n),
        }
    }
    Some((with, key?))
}

/// Asks Windows for every shortcut and reports which ones it got.
pub fn shortcuts(owner: HWND) {
    let bind = |(i, (name, _, label)): (usize, &(&str, _, &str))| {
        let ok = parse(name).is_some_and(|(with, key)| unsafe { RegisterHotKey(Some(owner), i as i32, with, key) }.is_ok());
        keys::Binding { keys: (*name).into(), action: (*label).into(), ok }
    };
    keys::set_shortcuts(SHORTCUTS.iter().enumerate().map(bind).collect());
}

pub fn pressed(id: usize) {
    if let Some((_, action, _)) = SHORTCUTS.get(id) {
        keys::perform(*action);
    }
}

/// Versions called Armourless would set the same hardware at the same time.
fn older() -> bool {
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    [w!("com.nithkidd.armourless-sim"), w!("Local\\com.nithkidd.armourless.native")].into_iter().any(|name| {
        let theirs = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name) };
        theirs.map(|h| unsafe { CloseHandle(h) }).is_ok()
    })
}

const MINE: PCWSTR = w!("Local\\com.nithkidd.skylight-control");
const INPUT: PCWSTR = w!("SkylightControlInput");

/// Asks the window called `class` to end its program as Windows does when the user signs out,
/// and waits until `name` is free. Two of them would set the same hardware.
fn succeed(name: PCWSTR, class: PCWSTR, patience: std::time::Duration) -> Result<()> {
    use windows::Win32::System::Threading::CreateMutexW;
    let start = std::time::Instant::now();
    let mut asked = false;
    loop {
        unsafe {
            // Kept until the program ends, if it is the only one.
            let mine = CreateMutexW(None, false, name)?;
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return Ok(());
            }
            let _ = CloseHandle(mine);
            if start.elapsed() >= patience {
                return Err(Error::new(E_ACCESSDENIED, "Another Skylight Control does not close."));
            }
            if !asked {
                if let Ok(other) = FindWindowW(class, None) {
                    asked = PostMessageW(Some(other), WM_ENDSESSION, WPARAM(1), LPARAM(0)).is_ok();
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}

/// For the one that comes with Skylight: takes the place of an app that runs on its own. If
/// that Skylight opens when the user signs in, the app does not have to.
pub fn take_over() -> Result<()> {
    if older() {
        return Err(Error::new(E_ACCESSDENIED, "Armourless, the older version, is still running."));
    }
    succeed(MINE, INPUT, std::time::Duration::from_secs(6))?;
    if startup::enabled() && startup::with_skylight() {
        let _ = startup::set(false);
    }
    Ok(())
}

/// True for the first one. A second start brings the first one forward and ends.
pub fn alone() -> Result<bool> {
    use windows::Win32::System::Threading::CreateMutexW;
    if older() {
        let text = w!("Armourless, the older version, is still running. Quit it from its icon next to the clock, then start this one again.");
        unsafe { MessageBoxW(None, text, w!("Armourless"), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND) };
        return Ok(false);
    }
    unsafe {
        // Kept until the program ends.
        let _mine = CreateMutexW(None, false, MINE)?;
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return Ok(true);
        }
        if let Ok(other) = FindWindowW(INPUT, None) {
            let mut pid = 0;
            GetWindowThreadProcessId(other, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let _ = PostMessageW(Some(other), super::WM_AGAIN, WPARAM(0), LPARAM(0));
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "system" fn ends(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_ENDSESSION && w.0 != 0 {
            unsafe { PostQuitMessage(0) };
        }
        unsafe { DefWindowProcW(h, m, w, l) }
    }

    /// Made-up names, so the one that really runs is left alone.
    #[test]
    fn one_that_runs_on_its_own_makes_room() {
        use std::time::Duration;
        use windows::Win32::System::Threading::CreateMutexW;
        const NAME: PCWSTR = w!("Local\\skylight-control-test-place");
        const CLASS: PCWSTR = w!("SkylightControlTestPlace");
        let (send, ready) = std::sync::mpsc::channel();
        let other = std::thread::spawn(move || unsafe {
            let held = CreateMutexW(None, false, NAME).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ends), lpszClassName: CLASS, ..Default::default() });
            CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, None, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
            send.send(()).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
            let _ = CloseHandle(held);
        });
        ready.recv().unwrap();
        succeed(NAME, CLASS, Duration::from_secs(5)).unwrap();
        other.join().unwrap();
        // Now it is this one's, and nobody is there to ask.
        assert!(succeed(NAME, CLASS, Duration::from_millis(100)).is_err());
    }

    #[test]
    fn every_shortcut_can_be_read() {
        for (keys, _, _) in SHORTCUTS {
            assert!(parse(keys).is_some(), "{keys}");
        }
        assert_eq!(parse("Ctrl+Shift+F12"), Some((MOD_NOREPEAT | MOD_CONTROL | MOD_SHIFT, 0x7b)));
        assert_eq!(parse("Ctrl+Q"), None);
    }
}
