//! Armourless on Windows: one thread draws, and only while something moves.
mod behind;
mod surface;
mod tray;

use crate::control::{self, Plan, Task};
use crate::scene::{pixels, Area, Behind, PanelScene, PillScene};
use crate::view::panel::{Act, Key, Panel, AIR, WIDTH};
use crate::view::pill::Pill;
use armourless_core::event::{Event, Notice};
use armourless_core::state::State;
use armourless_glass::controls::{Point, Pointer};
use armourless_glass::text::Text;
use armourless_glass::Theme;
use behind::Watch;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;
use surface::{instance, register, Surface};
use tray::{Choice, Tray, WM_TRAY};
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_WAKE: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Someone started the program a second time.
const WM_AGAIN: u32 = WM_APP + 3;
const PILL_TIMER: usize = 1;
const REFRESH_TIMER: usize = 2;
const NOTE_TIMER: usize = 3;
/// How often readings are taken while the panel is open, in milliseconds.
const REFRESH: u32 = 2000;
/// How long the pill stays, in milliseconds.
const STAY: u32 = 1600;
/// Air around the panel on the screen, in DIPs.
const GAP: f32 = 12.0;

/// What windows were told, kept until nobody is in the middle of something.
#[derive(Clone, Copy)]
enum Input {
    Pointer(Pointer),
    Key(VIRTUAL_KEY, bool),
    /// The user turned to another window.
    Away,
    Timer(usize),
    Screen,
    /// Colours or settings of Windows.
    Settings,
    Tray(u32),
    /// The taskbar is new and knows no icons.
    Taskbar,
    Again,
    Shortcut(usize),
}

/// Asks for something from the hardware, or from something that pretends to be it.
type Ask = fn(&str, Value) -> std::result::Result<Value, String>;

static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

thread_local! {
    static INBOX: RefCell<Vec<Input>> = const { RefCell::new(vec![]) };
}

/// From other threads.
enum Post {
    Event(Event),
    PanelBehind(RECT, Behind, Option<Area>),
    PillBehind(Behind),
    State(std::result::Result<Box<State>, String>),
    Done(Task, std::result::Result<Value, String>),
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
            WM_KEYDOWN => tell(Input::Key(VIRTUAL_KEY(w.0 as u16), GetKeyState(VK_SHIFT.0 as i32) < 0)),
            WM_ACTIVATE if w.0 & 0xffff == 0 => tell(Input::Away),
            WM_TIMER => tell(Input::Timer(w.0)),
            WM_SETTINGCHANGE => tell(Input::Settings),
            WM_TRAY => tell(Input::Tray(l.0 as u32)),
            WM_AGAIN => tell(Input::Again),
            WM_HOTKEY => tell(Input::Shortcut(w.0)),
            _ if Some(&m) == TASKBAR.get() => tell(Input::Taskbar),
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
    /// What was last read. None before the first time.
    state: Option<State>,
    ask: Ask,
    /// A reading is on its way.
    reading: bool,
    running: bool,
    tasks: VecDeque<Task>,
    /// Questions from elsewhere, until there is something to show them on.
    asked: Vec<(&'static str, Value)>,
    tray: Option<Tray>,
    /// When the user last turned away from the panel.
    away: Option<Instant>,
    toggled: Option<Instant>,
    quit: bool,
    /// The panel opens as soon as there is something to show.
    wanted: bool,
    /// Shows up in screenshots. Then the glass cannot follow what is behind it.
    seen: bool,
}

impl App {
    fn open(&mut self) -> Result<()> {
        let (_, work, scale) = screen();
        if let Some(p) = &mut self.panel {
            p.open = true;
            p.scene.show(true);
            self.front();
            return Ok(());
        }
        // The answer opens it when there was none before.
        let Some(state) = self.state.clone() else { return Ok(()) };
        let panel = Panel::new(state);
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
        self.panel = Some(p);
        self.front();
        Ok(())
    }

    fn front(&mut self) {
        self.away = None;
        unsafe {
            let _ = ShowWindow(self.input, SW_SHOW);
            let _ = SetForegroundWindow(self.input);
            SetTimer(Some(self.input), REFRESH_TIMER, REFRESH, None);
        }
    }

    /// Opens the panel with fresh readings.
    fn show(&mut self) -> Result<()> {
        self.wanted = true;
        self.read();
        self.open()
    }

    fn toggle(&mut self) -> Result<()> {
        let recent = |t: Option<Instant>, ms| t.is_some_and(|t| t.elapsed().as_millis() < ms);
        // Some keys report twice.
        if recent(self.toggled, 300) {
            return Ok(());
        }
        self.toggled = Some(Instant::now());
        let front = unsafe { GetForegroundWindow() } == self.input;
        // A click on the tray icon takes the focus away first.
        if self.panel.as_ref().is_some_and(|p| p.open) && (front || recent(self.away, 500)) {
            self.close();
            return Ok(());
        }
        self.show()
    }

    fn read(&mut self) {
        // A reading from before a change would undo what the panel shows.
        if self.reading || self.running {
            return;
        }
        self.reading = true;
        let (ask, mail) = (self.ask, self.mail.clone());
        std::thread::spawn(move || {
            let state = ask("get_state", Value::Null).and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()));
            mail.send(Post::State(state));
        });
    }

    fn state(&mut self, new: std::result::Result<Box<State>, String>) -> Result<()> {
        self.reading = false;
        if self.running {
            return Ok(());
        }
        match new {
            Ok(new) => self.state = Some(*new),
            Err(why) => {
                self.say(Some((why, true)));
                return Ok(());
            }
        }
        if std::mem::take(&mut self.wanted) && self.panel.is_none() {
            self.open()?;
        }
        let Some(state) = self.state.clone() else { return Ok(()) };
        if let Some(p) = &mut self.panel {
            let before = p.size();
            p.scene.panel.set(state);
            let after = p.size();
            if before != after {
                // It stands on its lower edge.
                p.surface.at.1 += before.1 - after.1;
                p.fit();
                let area = p.area();
                p.scene.look(&self.text, behind::grab(area), None);
                self.panel_watch.iter().for_each(|w| w.set(Some(area)));
            }
        }
        for (name, data) in std::mem::take(&mut self.asked) {
            let Some(state) = &self.state else { continue };
            let plan = control::asked(name, &data, state);
            self.follow(plan, None);
        }
        Ok(())
    }

    fn follow(&mut self, plan: Plan, act: Option<&Act>) {
        match plan {
            Plan::Run(task) => self.start(task),
            Plan::Refuse(why) => {
                if let Some(p) = &mut self.panel {
                    p.scene.panel.settle();
                }
                self.say(Some((why.into(), true)));
            }
            Plan::Ask(q) => {
                if let Some(p) = &mut self.panel {
                    let from = act.and_then(|a| p.scene.panel.place(a));
                    p.scene.panel.ask(&self.text, q, from);
                }
            }
            Plan::Nothing => {}
        }
    }

    /// One after another. Of the same kind only the last one matters.
    fn start(&mut self, task: Task) {
        self.tasks.retain(|t| t.name != task.name);
        self.tasks.push_back(task);
        self.next();
    }

    fn next(&mut self) {
        if self.running {
            return;
        }
        let task = self.tasks.pop_front();
        if let Some(p) = &mut self.panel {
            p.scene.panel.wait(task.clone());
        }
        let Some(task) = task else { return };
        self.running = true;
        let (ask, mail) = (self.ask, self.mail.clone());
        std::thread::spawn(move || {
            let result = ask(task.name, task.args.clone());
            mail.send(Post::Done(task, result));
        });
    }

    fn done(&mut self, task: Task, result: std::result::Result<Value, String>) {
        self.running = false;
        self.next();
        if let (Err(_), Some(p)) = (&result, &mut self.panel) {
            p.scene.panel.settle();
        }
        if let Some(outcome) = control::outcome(&task, &result) {
            self.say(Some(outcome));
        }
        self.read();
    }

    /// In the panel, or in the pill if nobody would see it there.
    fn say(&mut self, what: Option<(String, bool)>) {
        match (&mut self.panel, what) {
            (Some(p), what) if p.open => {
                let time = if what.as_ref().is_some_and(|w| w.1) { 6000 } else { 2500 };
                if what.is_some() {
                    unsafe { SetTimer(Some(self.input), NOTE_TIMER, time, None) };
                }
                p.scene.panel.say(what);
            }
            (_, Some((why, true))) => armourless_core::event::failed(why),
            _ => {}
        }
    }

    fn act(&mut self, act: Act) -> Result<()> {
        match act {
            Act::Close => self.close(),
            Act::Answer(yes) => {
                let task = self.panel.as_mut().and_then(|p| p.scene.panel.answer(yes));
                if let Some(task) = task {
                    self.start(task);
                }
            }
            Act::Details | Act::Devices | Act::Updates | Act::Lighting => {
                self.say(Some(("This part of the new app is not ready yet.".into(), false)));
            }
            act => {
                let Some(p) = &self.panel else { return Ok(()) };
                let plan = control::plan(&act, p.scene.panel.state());
                self.follow(plan, Some(&act));
            }
        }
        Ok(())
    }

    fn close(&mut self) {
        if let Some(p) = &mut self.panel {
            p.open = false;
            p.scene.show(false);
            self.place = (self.place.is_some()).then_some(p.surface.at);
            self.wanted = false;
            unsafe {
                let _ = ShowWindow(self.input, SW_HIDE);
                let _ = KillTimer(Some(self.input), REFRESH_TIMER);
            }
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
            Event::Show => self.show()?,
            Event::Toggle => self.toggle()?,
            Event::Changed if self.panel.is_some() => self.read(),
            Event::Ask(name, data) => {
                self.asked.push((name, data));
                self.show()?;
            }
            Event::Changed | Event::News(..) => {}
        }
        Ok(())
    }

    fn input(&mut self, i: Input) -> Result<()> {
        match i {
            Input::Pointer(e) => self.pointer(e)?,
            Input::Key(key, shift) => {
                let key = match key {
                    VK_TAB if shift => Key::Back,
                    VK_TAB | VK_DOWN => Key::Next,
                    VK_UP => Key::Back,
                    VK_LEFT => Key::Left,
                    VK_RIGHT => Key::Right,
                    VK_RETURN | VK_SPACE => Key::Press,
                    VK_ESCAPE => Key::Escape,
                    _ => return Ok(()),
                };
                let act = self.panel.as_mut().filter(|p| p.open).and_then(|p| p.scene.panel.key(key));
                if let Some(act) = act {
                    self.act(act)?;
                }
            }
            Input::Away => self.away = Some(Instant::now()),
            Input::Settings => self.tray.iter().for_each(Tray::update),
            Input::Taskbar => self.tray.iter().for_each(Tray::again),
            Input::Again => self.show()?,
            Input::Shortcut(id) => tray::pressed(id),
            Input::Tray(WM_LBUTTONUP) => self.toggle()?,
            Input::Tray(WM_RBUTTONUP) => match self.tray.as_ref().and_then(Tray::menu) {
                Some(Choice::Show) => self.show()?,
                Some(Choice::Quit) => self.quit = true,
                None => {}
            },
            Input::Tray(_) => {}
            Input::Timer(REFRESH_TIMER) => self.read(),
            Input::Timer(NOTE_TIMER) => {
                let _ = unsafe { KillTimer(Some(self.input), NOTE_TIMER) };
                self.say(None);
            }
            Input::Timer(_) => {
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
            Pointer::Down(at) if p.scene.panel.title().holds(at) && !p.scene.panel.asking() => p.drag = Some((mouse, p.surface.at)),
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
            Some(act) => self.act(act),
            None => Ok(()),
        }
    }

    fn mail(&mut self, p: Post) -> Result<()> {
        match p {
            Post::Event(e) => self.event(e)?,
            Post::State(s) => self.state(s)?,
            Post::Done(task, result) => self.done(task, result),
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

/// Things the program is started for that need no window. The code it ends with.
fn errand(args: &[String]) -> Option<i32> {
    use armourless_hardware::{device, downloads, services};
    let is = |name: &str| args.first().is_some_and(|a| a == name);
    if is("--missing-driver") {
        // The rest counts from the name of the program.
        let all: Vec<String> = std::env::args().collect();
        return Some(downloads::drivers::helper(&all));
    }
    // Started with more rights by the services section.
    if is("--service-action") {
        let ok = args.len() == 4 && args[3] == "--confirmed" && services::change(&args[2], &args[1], true).is_ok();
        return Some(!ok as i32);
    }
    if is("--probe") {
        device::probe();
        return Some(0);
    }
    if is("--diagnostics") {
        println!("{}", serde_json::to_string_pretty(&device::state()).unwrap_or_default());
        return Some(0);
    }
    None
}

pub fn run(args: &[String]) -> Result<()> {
    if let Some(code) = errand(args) {
        std::process::exit(code);
    }
    let play = cfg!(feature = "preview") && args.first().is_some_and(|a| a == "--try");
    let has = |name: &str| play && args.iter().any(|a| a == name);
    if !play && !tray::alone()? {
        return Ok(());
    }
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
    #[cfg(feature = "preview")]
    let pretend: Ask = if has("--real") { crate::shot::look } else { crate::shot::pretend };
    #[cfg(not(feature = "preview"))]
    let pretend: Ask = |_, _| Err(String::new());
    let real: Ask = armourless_hardware::requests::call;
    let mut app = App {
        text: Text::new(), theme: Theme::default(), mail, post, input: window, panel: None, panel_watch: None, pill: None,
        pill_watch: None, place: None, state: None, ask: if play { pretend } else { real }, reading: false, running: false,
        tasks: VecDeque::new(), asked: vec![], tray: None, away: None, toggled: None, quit: false, wanted: false,
        seen: has("--seen"),
    };
    if has("--stay") {
        app.tray = Some(Tray::new(window));
    }
    if !play {
        let _ = TASKBAR.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
        app.tray = Some(Tray::new(window));
        tray::shortcuts(window);
        armourless_hardware::start();
    }
    app.show()?;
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
        if app.quit {
            return Ok(());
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
            if play && app.tray.is_none() && !app.wanted && app.panel.is_none() && app.pill.is_none() {
                return Ok(());
            }
            unsafe { WaitMessage()? };
        }
    }
}
