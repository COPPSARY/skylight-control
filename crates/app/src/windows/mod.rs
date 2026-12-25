//! Armourless on Windows: one thread draws, and only while something moves.
mod behind;
mod surface;

use crate::scene::{pixels, Area, Behind, PanelScene, PillScene};
use crate::view::panel::{Act, Panel, AIR, WIDTH};
use crate::view::pill::Pill;
use armourless_core::event::{Event, Notice};
use armourless_core::state::State;
use armourless_glass::controls::{Point, Pointer};
use armourless_glass::text::Text;
use armourless_glass::Theme;
use behind::Watch;
use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;
use surface::{instance, register, Surface};
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_WAKE: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
const PILL_TIMER: usize = 1;
/// How long the pill stays, in milliseconds.
const STAY: u32 = 1600;
/// Air around the panel on the screen, in DIPs.
const GAP: f32 = 12.0;

/// What windows were told, kept until nobody is in the middle of something.
#[derive(Clone, Copy)]
enum Input {
    Pointer(Pointer),
    Key(VIRTUAL_KEY),
    /// The user turned to another window.
    Away,
    Timer,
    Screen,
}

thread_local! {
    static INBOX: RefCell<Vec<Input>> = const { RefCell::new(vec![]) };
}

/// From other threads.
enum Post {
    Event(Event),
    PanelBehind(RECT, Behind, Option<Area>),
    PillBehind(Behind),
}

/// Wakes the drawing thread with something for it.
#[derive(Clone)]
struct Mail(Sender<Post>, isize);
impl Mail {
    fn send(&self, p: Post) {
        if self.0.send(p).is_ok() {
            let _ = unsafe { PostMessageW(Some(HWND(self.1 as _)), WM_WAKE, WPARAM(0), LPARAM(0)) };
        }
    }
}

unsafe extern "system" fn input(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let tell = |i| INBOX.with_borrow_mut(|all| all.push(i));
    // Pixels of the window. The panel turns them into its own.
    let at = || ((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32);
    unsafe {
        match m {
            WM_MOUSEMOVE => {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut track);
                tell(Input::Pointer(Pointer::Move(at())));
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                tell(Input::Pointer(Pointer::Down(at())));
            }
            WM_LBUTTONUP => {
                tell(Input::Pointer(Pointer::Up(at())));
                let _ = ReleaseCapture();
            }
            WM_MOUSELEAVE => tell(Input::Pointer(Pointer::Leave)),
            WM_KEYDOWN => tell(Input::Key(VIRTUAL_KEY(w.0 as u16))),
            WM_ACTIVATE if w.0 & 0xffff == 0 => tell(Input::Away),
            WM_TIMER => tell(Input::Timer),
            WM_DISPLAYCHANGE | WM_DPICHANGED => tell(Input::Screen),
            WM_MOUSEACTIVATE => return LRESULT(MA_ACTIVATE as isize),
            _ => return DefWindowProcW(h, m, w, l),
        }
    }
    LRESULT(0)
}

/// Main screen: all of it, without the taskbar, and its scale.
fn screen() -> (RECT, RECT, f32) {
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (info.rcMonitor, info.rcWork, x as f32 / 96.0)
    }
}

/// Another app that lives at the top of the screen, where the pill would be.
fn island() -> bool {
    unsafe { FindWindowW(w!("SkylightInput"), None) }.is_ok_and(|h| unsafe { IsWindowVisible(h) }.as_bool())
}

struct PanelWindow {
    scene: PanelScene,
    surface: Surface,
    input: HWND,
    /// Where the pointer took hold of the title, on the screen.
    drag: Option<(POINT, (i32, i32))>,
    open: bool,
}

impl PanelWindow {
    fn size(&self) -> (i32, i32) {
        let (w, h) = pixels(self.scene.panel.size(), self.scene.scale);
        (w as i32, h as i32)
    }
    fn area(&self) -> RECT {
        let (x, y) = self.surface.at;
        let (w, h) = self.size();
        RECT { left: x, top: y, right: x + w, bottom: y + h }
    }
    /// The window for the mouse covers just the panel, so nothing around it blocks the desktop.
    fn fit(&self) {
        let px = |v: f32| (v * self.scene.scale).round() as i32;
        let (x, y) = (self.surface.at.0 + px(AIR), self.surface.at.1 + px(AIR));
        let (w, h) = (px(WIDTH), px(self.scene.panel.height));
        unsafe {
            let _ = SetWindowPos(self.input, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
            let round = CreateRoundRectRgn(0, 0, w + 1, h + 1, px(76.0), px(76.0));
            SetWindowRgn(self.input, Some(round), false);
        }
    }
}

struct App {
    text: Text,
    theme: Theme,
    mail: Mail,
    post: Receiver<Post>,
    input: HWND,
    panel: Option<PanelWindow>,
    panel_watch: Option<Watch>,
    pill: Option<(PillScene, Surface)>,
    pill_watch: Option<Watch>,
    /// Where the user left the panel.
    place: Option<(i32, i32)>,
    state: State,
    /// Changes nothing on the computer.
    play: bool,
    /// Shows up in screenshots. Then the glass cannot follow what is behind it.
    seen: bool,
}

impl App {
    fn open(&mut self) -> Result<()> {
        let (_, work, scale) = screen();
        if let Some(p) = &mut self.panel {
            p.open = true;
            p.scene.show(true);
            unsafe {
                let _ = ShowWindow(self.input, SW_SHOW);
                let _ = SetForegroundWindow(self.input);
            }
            return Ok(());
        }
        let mut panel = Panel::new(self.state.clone());
        if self.play {
            panel.counts(2, 3);
        }
        let mut scene = PanelScene::new(panel, self.theme, scale);
        let size = pixels(scene.panel.size(), scale);
        let air = ((AIR - GAP) * scale) as i32;
        let corner = (work.right - size.0 as i32 + air, work.bottom - size.1 as i32 + air);
        let mut surface = Surface::new(w!("Armourless"))?;
        surface.at = self.place.unwrap_or(corner);
        scene.show(true);
        let mut p = PanelWindow { scene, surface, input: self.input, drag: None, open: true };
        if !self.theme.solid() {
            // The first look is taken before there is anything to leave out.
            p.scene.look(&self.text, behind::grab(p.area()), None);
            if !self.seen && p.surface.exclude(true) {
                let mail = self.mail.clone();
                let watch = self.panel_watch.get_or_insert_with(|| Watch::start(move |r, b, c| mail.send(Post::PanelBehind(r, b, c))));
                watch.set(Some(p.area()));
            }
        }
        p.fit();
        let first = p.scene.frame(&self.text);
        p.surface.paint(&first, p.size())?;
        p.surface.show();
        unsafe {
            let _ = ShowWindow(self.input, SW_SHOW);
            let _ = SetForegroundWindow(self.input);
        }
        self.panel = Some(p);
        Ok(())
    }

    fn close(&mut self) {
        if let Some(p) = &mut self.panel {
            p.open = false;
            p.scene.show(false);
            self.place = (self.place.is_some()).then_some(p.surface.at);
            let _ = unsafe { ShowWindow(self.input, SW_HIDE) };
        }
    }

    fn notice(&mut self, n: &Notice) -> Result<()> {
        let (whole, _, scale) = screen();
        if self.pill.is_none() {
            let mut surface = Surface::new(w!("Armourless indicator"))?;
            let (w, _) = pixels(Pill::size(), scale);
            let below = if island() { (44.0 * scale) as i32 } else { 0 };
            surface.at = ((whole.left + whole.right - w as i32) / 2, whole.top + below);
            self.pill = Some((PillScene::new(self.theme, scale), surface));
        }
        let Some((scene, surface)) = &mut self.pill else { return Ok(()) };
        let (w, h) = pixels(Pill::size(), scene.scale);
        let (x, y) = surface.at;
        let area = RECT { left: x, top: y, right: x + w as i32, bottom: y + h as i32 };
        if scene.pill.gone() && !self.theme.solid() {
            scene.look(behind::grab(area));
            if !self.seen && surface.exclude(true) {
                let mail = self.mail.clone();
                let watch = self.pill_watch.get_or_insert_with(|| Watch::start(move |_, b, _| mail.send(Post::PillBehind(b))));
                watch.set(Some(area));
            }
        }
        scene.pill.show(&self.text, n);
        if let Some(patch) = scene.frame(&self.text) {
            surface.paint(&[patch], (w as i32, h as i32))?;
        }
        surface.show();
        unsafe { SetTimer(Some(self.input), PILL_TIMER, STAY, None) };
        Ok(())
    }

    fn event(&mut self, e: Event) -> Result<()> {
        match e {
            Event::Notice(n) => self.notice(&n)?,
            Event::Show => self.open()?,
            Event::Toggle if self.panel.as_ref().is_some_and(|p| p.open) => self.close(),
            Event::Toggle => self.open()?,
            Event::Changed | Event::Ask(..) | Event::News(..) => {}
        }
        Ok(())
    }

    fn input(&mut self, i: Input) -> Result<()> {
        match i {
            Input::Pointer(e) => self.pointer(e)?,
            Input::Key(VK_ESCAPE) => self.close(),
            Input::Key(_) | Input::Away => {}
            Input::Timer => {
                let _ = unsafe { KillTimer(Some(self.input), PILL_TIMER) };
                if let Some((scene, _)) = &mut self.pill {
                    scene.pill.hide();
                }
            }
            Input::Screen => {
                // Sizes and places are for the old screen.
                let open = self.panel.take().is_some_and(|p| p.open);
                (self.pill, self.place) = (None, None);
                for w in [&self.panel_watch, &self.pill_watch].into_iter().flatten() {
                    w.set(None);
                }
                if open {
                    self.open()?;
                }
            }
        }
        Ok(())
    }

    fn pointer(&mut self, e: Pointer) -> Result<()> {
        let Some(p) = self.panel.as_mut().filter(|p| p.open) else { return Ok(()) };
        let scale = p.scene.scale;
        let dip = |(x, y): Point| (x / scale, y / scale);
        let mut mouse = POINT::default();
        let _ = unsafe { GetCursorPos(&mut mouse) };
        let e = match e {
            Pointer::Move(at) => Pointer::Move(dip(at)),
            Pointer::Down(at) => Pointer::Down(dip(at)),
            Pointer::Up(at) => Pointer::Up(dip(at)),
            Pointer::Leave => Pointer::Leave,
        };
        match e {
            Pointer::Down(at) if p.scene.panel.title().holds(at) => p.drag = Some((mouse, p.surface.at)),
            Pointer::Move(_) => {
                if let Some((from, at)) = p.drag {
                    p.surface.place((at.0 + mouse.x - from.x, at.1 + mouse.y - from.y));
                    p.fit();
                    self.place = Some(p.surface.at);
                    if let Some(w) = &self.panel_watch {
                        w.set(Some(p.area()));
                    }
                    return Ok(());
                }
            }
            Pointer::Up(_) if p.drag.take().is_some() => return Ok(()),
            _ => {}
        }
        match p.scene.panel.pointer(e) {
            Some(Act::Close) => self.close(),
            Some(act) if self.play => self.pretend(act)?,
            _ => {}
        }
        Ok(())
    }

    /// Answers like a laptop would, for looking at the panel without one.
    fn pretend(&mut self, act: Act) -> Result<()> {
        use armourless_core::state::{mode_name, BACKLIGHT};
        let s = &mut self.state;
        let say = |kind: &str, label: String, value| Notice { kind: kind.into(), label, value };
        let notice = match act {
            Act::Mode(m) => {
                s.mode = Some(m);
                say("mode", mode_name(m).into(), m)
            }
            Act::Graphics(g) => {
                s.gpu = Some(g);
                return Ok(());
            }
            Act::Refresh(hz) => {
                s.display.iter_mut().for_each(|d| d.hz = hz);
                say("display", format!("{hz} Hz"), hz)
            }
            Act::Overdrive(on) => {
                s.overdrive = Some(on);
                return Ok(());
            }
            Act::Charge(l) => {
                s.charge_limit = Some(l);
                return Ok(());
            }
            Act::Keys(k) => {
                s.keyboard = Some(k);
                say("keyboard", BACKLIGHT[k as usize & 3].into(), k)
            }
            _ => return Ok(()),
        };
        self.notice(&notice)
    }

    fn mail(&mut self, p: Post) -> Result<()> {
        match p {
            Post::Event(e) => self.event(e)?,
            Post::PanelBehind(area, b, changed) => {
                if let Some(p) = self.panel.as_mut().filter(|p| p.area() == area) {
                    p.scene.look(&self.text, Some(b), changed);
                }
            }
            Post::PillBehind(b) => {
                if let Some((scene, surface)) = &mut self.pill {
                    scene.look(Some(b));
                    if let Some(patch) = scene.frame(&self.text) {
                        let size = (patch.page.width() as i32, patch.page.height() as i32);
                        surface.paint(&[patch], size)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Moves everything on by `t` seconds and draws it. True while something moves.
    fn frame(&mut self, t: f32) -> Result<bool> {
        let mut moving = false;
        if let Some(p) = &mut self.panel {
            moving |= p.scene.step(t);
            if p.scene.gone() {
                p.surface.hide();
                self.panel = None;
                self.panel_watch.iter().for_each(|w| w.set(None));
            } else {
                let (patches, size) = (p.scene.frame(&self.text), p.size());
                p.surface.paint(&patches, size)?;
            }
        }
        if let Some((scene, surface)) = &mut self.pill {
            if scene.pill.step(t) {
                moving = true;
                if let Some(patch) = scene.frame(&self.text) {
                    let size = (patch.page.width() as i32, patch.page.height() as i32);
                    surface.paint(&[patch], size)?;
                }
            } else if scene.pill.gone() {
                surface.hide();
                self.pill = None;
                self.pill_watch.iter().for_each(|w| w.set(None));
            }
        }
        Ok(moving)
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    register(w!("ArmourlessInput"), Some(input));
    let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    let window = unsafe {
        let h = CreateWindowExW(
            style, w!("ArmourlessInput"), w!("Armourless"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance()), None,
        )?;
        // Invisible, but it still receives the mouse.
        SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA)?;
        h
    };
    let (send, post) = channel();
    let mail = Mail(send, window.0 as isize);
    let events = mail.clone();
    armourless_core::event::listen(move |e| events.send(Post::Event(e)));
    let mut app = App {
        text: Text::new(), theme: Theme::default(), mail, post, input: window, panel: None, panel_watch: None, pill: None,
        pill_watch: None, place: None, state: State::default(), play: false, seen: false,
    };
    #[cfg(feature = "preview")]
    if args.first().is_some_and(|a| a == "--try") {
        app.play = true;
        app.seen = args.iter().any(|a| a == "--seen");
        app.state = crate::shot::sample();
        app.open()?;
    }
    let _ = args;
    let mut last: Option<Instant> = None;
    loop {
        let mut m = MSG::default();
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        for i in INBOX.take() {
            app.input(i)?;
        }
        while let Ok(p) = app.post.try_recv() {
            app.mail(p)?;
        }
        let now = Instant::now();
        // After a rest, or a very long frame, motion goes on where it was.
        let t = last.map_or(1.0 / 120.0, |l| (now - l).as_secs_f32().min(0.04));
        if app.frame(t)? {
            last = Some(now);
            // Until the screen shows it.
            let _ = unsafe { DwmFlush() };
        } else {
            last = None;
            if app.play && app.panel.is_none() && app.pill.is_none() {
                return Ok(());
            }
            unsafe { WaitMessage()? };
        }
    }
}
