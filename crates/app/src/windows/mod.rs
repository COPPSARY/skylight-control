//! Skylight Control on Windows: one thread draws, and only while something moves.
mod behind;
mod link;
#[cfg(feature = "preview")]
pub mod pace;
mod surface;
mod plugin;
mod tray;

use crate::control::{self, Plan, Task};
use crate::desk::{Desk, Look, Subject};
use crate::scene::{pixels, PillScene, Scene, View};
use crate::view::panel::{Act, Key, Panel, AIR};
use crate::view::pill::Pill;
use crate::view::side::{self, Side};
use control_core::event::{Event, Notice};
use control_core::state::State;
use control_glass::controls::{Point, Pointer};
use control_glass::text::Text;
use control_glass::Theme;
use behind::{Sight, Spot, Watch};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;
use surface::{instance, register, Surface};
use tray::{Choice, Tray, WM_TRAY};
use windows::core::{w, Result, PCWSTR};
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
/// Between the panel and the side pane.
const BETWEEN: f32 = 10.0;

/// What windows were told, kept until nobody is in the middle of something.
#[derive(Clone, Copy)]
enum Input {
    Pointer(Pointer),
    /// Turns of the wheel, away from the user.
    Wheel(f32),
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
    /// Alt and F4.
    Close,
    /// Windows or the setup ends the program.
    End,
    Shortcut(usize),
}

/// Asks for something from the hardware, or from something that pretends to be it.
type Ask = fn(&str, Value) -> std::result::Result<Value, String>;

static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

thread_local! {
    static INBOX: RefCell<Vec<(HWND, Input)>> = const { RefCell::new(vec![]) };
}

/// From other threads.
enum Post {
    Event(Event),
    /// The island of Skylight does not show this one.
    Pill(Notice),
    Behind(Slot, Sight),
    Got(&'static str, Value, std::result::Result<Value, String>),
    State(std::result::Result<Box<State>, String>),
    Done(Task, std::result::Result<Value, String>),
}

/// Which of the windows.
#[derive(Clone, Copy, PartialEq)]
enum Slot {
    Panel,
    Side,
    Pill,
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
    let tell = |i| INBOX.with_borrow_mut(|all| all.push((h, i)));
    // Pixels of the window. The panel turns them into its own.
    let at = || ((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32);
    // Tells once when the pointer is not here any more.
    let track = || {
        let size = size_of::<TRACKMOUSEEVENT>() as u32;
        let mut t = TRACKMOUSEEVENT { cbSize: size, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut t) };
    };
    unsafe {
        match m {
            WM_MOUSEMOVE => {
                track();
                tell(Input::Pointer(Pointer::Move(at())));
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                tell(Input::Pointer(Pointer::Down(at())));
            }
            WM_LBUTTONUP => {
                tell(Input::Pointer(Pointer::Up(at())));
                let _ = ReleaseCapture();
                // It may have been let go somewhere else.
                track();
            }
            WM_MOUSEWHEEL => tell(Input::Wheel((w.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32)),
            // What is held stays held outside.
            WM_MOUSELEAVE if GetCapture() == h => {}
            WM_MOUSELEAVE => tell(Input::Pointer(Pointer::Leave)),
            WM_KEYDOWN => tell(Input::Key(VIRTUAL_KEY(w.0 as u16), GetKeyState(VK_SHIFT.0 as i32) < 0)),
            WM_ACTIVATE if w.0 & 0xffff == 0 => tell(Input::Away),
            WM_TIMER => tell(Input::Timer(w.0)),
            WM_SETTINGCHANGE => tell(Input::Settings),
            WM_TRAY => tell(Input::Tray(l.0 as u32)),
            WM_AGAIN => tell(Input::Again),
            WM_CLOSE => tell(Input::Close),
            WM_ENDSESSION if w.0 != 0 => {
                tell(Input::End);
                // This one is not in the queue, so it wakes nobody.
                let _ = PostMessageW(Some(h), WM_WAKE, WPARAM(0), LPARAM(0));
            }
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

struct Pane<V> {
    scene: Scene<V>,
    surface: Surface,
    input: HWND,
    open: bool,
}

impl<V: View> Pane<V> {
    fn new(view: V, theme: Theme, scale: f32, title: PCWSTR, input: HWND) -> Result<Self> {
        Ok(Self { scene: Scene::new(view, theme, scale), surface: Surface::new(title)?, input, open: true })
    }
    fn size(&self) -> (i32, i32) {
        let (w, h) = pixels(self.scene.view.size(), self.scene.scale);
        (w as i32, h as i32)
    }
    fn area(&self) -> RECT {
        let (x, y) = self.surface.at;
        let (w, h) = self.size();
        RECT { left: x, top: y, right: x + w, bottom: y + h }
    }
    /// The window for the mouse covers just the pane, so nothing around it blocks the desktop.
    fn fit(&self) {
        let px = |v: f32| (v * self.scene.scale).round() as i32;
        let (x, y) = (self.surface.at.0 + px(AIR), self.surface.at.1 + px(AIR));
        let body = self.scene.view.body();
        let (w, h) = (px(body.w), px(body.h));
        unsafe {
            let _ = SetWindowPos(self.input, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
            let round = CreateRoundRectRgn(0, 0, w + 1, h + 1, px(76.0), px(76.0));
            SetWindowRgn(self.input, Some(round), false);
        }
    }

    /// Looks at what is behind it now, and from now on whenever that changes.
    fn look(&mut self, theme: Theme, seen: bool, watch: &mut Option<Watch>, mail: &Mail, slot: Slot) {
        let follow = !theme.solid() && !seen;
        if theme.solid() {
            self.scene.look(None);
        } else if self.surface.exclude(true) {
            if self.open && unsafe { IsWindowVisible(self.surface.window) }.as_bool() {
                // It is left out of the picture as soon as the screen was drawn once more.
                let _ = unsafe { DwmFlush() };
            }
            self.scene.look(behind::grab(self.area(), self.scene.scale));
        }
        if !follow {
            self.surface.exclude(false);
            watch.iter().for_each(|w| w.set(None));
            return;
        }
        let mail = mail.clone();
        let watch = watch.get_or_insert_with(|| Watch::start(move |s| mail.send(Post::Behind(slot, s))));
        watch.set(Some(self.spot()));
    }

    fn spot(&self) -> Spot {
        Spot { area: self.area(), scale: self.scene.scale, glass: Some(self.scene.glass()) }
    }

    /// Glass from the watch. While the pane is carried it is a little behind.
    fn see(&mut self, s: Sight) {
        match s {
            Sight::Glass(glass, part) if glass == self.scene.glass() => self.scene.take(part),
            _ => {}
        }
    }

    fn raise(&mut self, text: &Text) -> Result<()> {
        self.scene.show(true);
        self.fit();
        let first = self.scene.frame(text);
        self.surface.paint(&first, self.size())?;
        self.surface.show();
        Ok(())
    }

    fn sink(&mut self) {
        self.open = false;
        self.scene.show(false);
        let _ = unsafe { ShowWindow(self.input, SW_HIDE) };
    }

    fn carry(&mut self, at: (i32, i32), watch: &Option<Watch>) {
        self.surface.place(at);
        self.fit();
        watch.iter().for_each(|w| w.set(Some(self.spot())));
    }
}

/// Moves a pane on and draws it. It is dropped once nobody can see it any more.
fn advance<V: View>(pane: &mut Option<Pane<V>>, watch: &Option<Watch>, text: &Text, t: f32) -> Result<bool> {
    let Some(p) = pane else { return Ok(false) };
    let moving = p.scene.step(t);
    if p.scene.gone() {
        p.surface.hide();
        *pane = None;
        watch.iter().for_each(|w| w.set(None));
        return Ok(moving);
    }
    let (patches, size) = (p.scene.frame(text), p.size());
    p.surface.paint(&patches, size)?;
    p.scene.reuse(patches);
    watch.iter().for_each(|w| w.hold(moving && p.scene.busy));
    Ok(moving)
}

struct App {
    text: Rc<Text>,
    theme: Theme,
    mail: Mail,
    post: Receiver<Post>,
    input: HWND,
    panel: Option<Pane<Panel>>,
    panel_watch: Option<Watch>,
    side_input: HWND,
    /// Over the pill while a click on it does something.
    pill_input: HWND,
    side: Option<Pane<Side>>,
    side_watch: Option<Watch>,
    desk: Desk,
    /// Where the pointer took hold of a title, and where the panel was then.
    drag: Option<(POINT, (i32, i32))>,
    /// The pipe of Skylight, and what tells it. None for made-up data.
    island: Option<String>,
    teller: Option<Sender<Notice>>,
    /// What was connected last, and when. And the page to go to.
    arrived: Option<(Instant, String)>,
    goal: Option<String>,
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
    /// Nothing is remembered.
    play: bool,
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
        let mut panel = Panel::new(state);
        panel.batteries(self.desk.batteries());
        let mut p = Pane::new(panel, self.theme, scale, w!("Skylight Control"), self.input)?;
        let (w, h) = p.size();
        let air = ((AIR - GAP) * scale) as i32;
        p.surface.at = self.place.unwrap_or((work.right - w + air, work.bottom - h + air));
        p.look(self.theme, self.desk.look.seen, &mut self.panel_watch, &self.mail, Slot::Panel);
        p.raise(&self.text)?;
        self.panel = Some(p);
        self.count();
        for (name, args) in self.desk.first() {
            self.find(name, args);
        }
        self.front();
        Ok(())
    }

    /// Next to the panel, on the side with room for it.
    fn beside(&self) -> Option<((i32, i32), bool)> {
        let p = self.panel.as_ref()?;
        let px = |v: f32| (v * p.scene.scale).round() as i32;
        let (work, (x, y)) = (screen().1, p.surface.at);
        let left = x - px(side::WIDTH + BETWEEN);
        let fits = left + px(AIR) >= work.left;
        let right = x + px(p.scene.view.body().w + BETWEEN);
        Some(((if fits { left } else { right }, y), fits))
    }

    /// The page of one device. Without a name it is this computer.
    fn visit(&mut self, id: &str) -> Result<()> {
        let subject = if id.is_empty() { Subject::Details } else { Subject::Devices };
        if self.desk.subject != Some(subject) || !self.side.as_ref().is_some_and(|s| s.open) {
            self.turn(subject)?;
        }
        if !id.is_empty() && self.side.is_some() {
            self.desk.visit(id);
            self.fetch();
            self.lay();
        }
        Ok(())
    }

    /// Shows a page in the side pane, or puts it away if it is there already.
    fn turn(&mut self, subject: Subject) -> Result<()> {
        let open = self.side.as_ref().is_some_and(|s| s.open);
        if open && self.desk.subject == Some(subject) {
            self.fold();
            return Ok(());
        }
        self.desk.open(subject);
        if open {
            self.lay();
        } else {
            let (Some(panel), Some((at, left))) = (&self.panel, self.beside()) else { return Ok(()) };
            let (height, scale) = (panel.scene.view.height, panel.scene.scale);
            let view = Side::new(self.text.clone(), self.desk.page(), height, left);
            let mut p = Pane::new(view, self.theme, scale, w!("Skylight Control details"), self.side_input)?;
            p.surface.at = at;
            p.look(self.theme, self.desk.look.seen, &mut self.side_watch, &self.mail, Slot::Side);
            p.raise(&self.text)?;
            let _ = unsafe { ShowWindow(self.side_input, SW_SHOWNA) };
            self.side = Some(p);
        }
        let act = match subject {
            Subject::Details => Act::Details,
            Subject::Lighting => Act::Lighting,
            Subject::Updates => Act::Updates,
            Subject::Devices => Act::Devices,
        };
        self.panel.iter_mut().for_each(|p| p.scene.view.mark(Some(&act)));
        self.fetch();
        Ok(())
    }

    /// Puts the side pane away.
    fn fold(&mut self) {
        if let Some(s) = self.side.as_mut().filter(|s| s.open) {
            let front = unsafe { GetForegroundWindow() } == s.input;
            s.sink();
            if front && self.panel.as_ref().is_some_and(|p| p.open) {
                let _ = unsafe { SetForegroundWindow(self.input) };
            }
        }
        self.desk.subject = None;
        self.panel.iter_mut().for_each(|p| p.scene.view.mark(None));
    }

    /// Shows in the side pane what the desk knows now.
    fn lay(&mut self) {
        if let Some(s) = self.side.as_mut().filter(|s| s.open) {
            s.scene.view.set(self.desk.page());
        }
    }

    /// Finds out what the desk is missing.
    fn fetch(&mut self) {
        for (name, args) in self.desk.wants() {
            self.find(name, args);
        }
    }
    fn find(&self, name: &'static str, args: Value) {
        let (ask, mail) = (self.ask, self.mail.clone());
        std::thread::spawn(move || mail.send(Post::Got(name, args.clone(), ask(name, args))));
    }

    /// Takes over how the user wants it to look.
    fn dress(&mut self, before: Look, end: bool) {
        let look = self.desk.look;
        if look.black != before.black {
            let solid = self.theme.solid();
            self.theme = Theme { black: look.black };
            self.panel.iter_mut().for_each(|p| p.scene.set_theme(self.theme));
            self.side.iter_mut().for_each(|p| p.scene.set_theme(self.theme));
            self.pill = None;
            if solid == self.theme.solid() {
                return self.keep(end);
            }
        } else if look.seen == before.seen {
            return self.keep(end);
        }
        if let Some(p) = &mut self.panel {
            p.look(self.theme, look.seen, &mut self.panel_watch, &self.mail, Slot::Panel);
        }
        if let Some(p) = &mut self.side {
            p.look(self.theme, look.seen, &mut self.side_watch, &self.mail, Slot::Side);
        }
        self.keep(true);
    }

    fn keep(&self, end: bool) {
        if end && !self.play {
            let look = self.desk.look;
            std::thread::spawn(move || {
                control_core::settings::update(|s| (s.black, s.seen) = (Some(look.black), look.seen));
                plugin::look();
            });
        }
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
        let front = [self.input, self.side_input].contains(&unsafe { GetForegroundWindow() });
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
        self.reach()?;
        let Some(state) = self.state.clone() else { return Ok(()) };
        self.desk.set(state.clone());
        let levels = self.desk.batteries();
        self.refit(|p| {
            p.set(state);
            p.batteries(levels);
        });
        self.lay();
        self.fetch();
        for (name, data) in std::mem::take(&mut self.asked) {
            let Some(state) = &self.state else { continue };
            let plan = control::asked(name, &data, state);
            self.follow(plan, None);
        }
        Ok(())
    }

    /// Goes where a message pointed to, as soon as the panel is there.
    fn reach(&mut self) -> Result<()> {
        if self.panel.is_none() {
            return Ok(());
        }
        self.goal.take().map_or(Ok(()), |id| self.visit(&id))
    }

    /// Changes the panel, which may be higher or lower afterwards.
    fn refit(&mut self, change: impl FnOnce(&mut Panel)) {
        if let Some(p) = &mut self.panel {
            let before = p.size();
            change(&mut p.scene.view);
            let after = p.size();
            if before != after {
                // It stands on its lower edge.
                p.surface.at.1 += before.1 - after.1;
                p.fit();
                p.look(self.theme, self.desk.look.seen, &mut self.panel_watch, &self.mail, Slot::Panel);
                let (at, height) = (p.surface.at, p.scene.view.height);
                if let Some(s) = &mut self.side {
                    s.scene.view.resize(height);
                    s.surface.at.1 = at.1;
                    s.fit();
                    s.look(self.theme, self.desk.look.seen, &mut self.side_watch, &self.mail, Slot::Side);
                }
            }
        }
    }

    fn follow(&mut self, plan: Plan, act: Option<&Act>) {
        match plan {
            Plan::Run(task) => self.start(task),
            Plan::Refuse(why) => {
                if let Some(p) = &mut self.panel {
                    p.scene.view.settle();
                }
                self.lay();
                self.say(Some((why, true)));
            }
            Plan::Ask(q) => {
                if let Some(p) = &mut self.panel {
                    let from = act.and_then(|a| p.scene.view.place(a));
                    p.scene.view.ask(&self.text, q, from);
                }
            }
            Plan::Edit(e) => {
                use crate::desk::Edit;
                let before = self.desk.look;
                let end = !matches!(e, Edit::Black(_, false));
                let plan = self.desk.edit(e);
                self.dress(before, end);
                self.lay();
                self.fetch();
                self.follow(plan, None);
            }
            Plan::Nothing => {}
        }
    }

    fn side_act(&mut self, act: side::Act) {
        match act {
            side::Act::Close => self.fold(),
            side::Act::Back => self.follow(Plan::Edit(crate::desk::Edit::Device(crate::desk::devices::Step::Back)), None),
            side::Act::Tab(i) => {
                self.desk.turn(i);
                self.fetch();
                self.lay();
            }
            side::Act::Answer(yes) => {
                let task = self.side.as_mut().and_then(|s| s.scene.view.answer(yes));
                match task {
                    Some(task) => self.start(task),
                    // Switches go back to what is true.
                    None => self.lay(),
                }
            }
            side::Act::Do(Plan::Ask(q)) => {
                if let Some(s) = &mut self.side {
                    s.scene.view.ask(q);
                }
            }
            side::Act::Do(plan) => self.follow(plan, None),
        }
    }

    /// One after another. Of the same kind only the last one matters.
    fn start(&mut self, task: Task) {
        if control::beside(task.name) {
            let mut same = self.desk.busy.iter().rev().filter(|t| t.name == task.name);
            let twice = if control::in_order(task.name) { same.next() == Some(&task) } else { same.any(|t| *t == task) };
            if twice {
                return;
            }
            if !task.text.is_empty() {
                self.say(Some((task.text.clone(), false)));
            }
            // Two of the same kind could overtake each other.
            let first = !self.desk.busy.iter().any(|t| t.name == task.name);
            self.desk.busy.push(task.clone());
            self.lay();
            if first {
                self.send(task);
            }
            return;
        }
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
            p.scene.view.wait(task.clone());
        }
        self.desk.busy.retain(|t| control::beside(t.name));
        self.desk.busy.extend(task.clone());
        self.lay();
        let Some(task) = task else { return };
        self.running = true;
        self.send(task);
    }

    fn send(&self, task: Task) {
        let (ask, mail) = (self.ask, self.mail.clone());
        std::thread::spawn(move || {
            let result = ask(task.name, task.args.clone());
            mail.send(Post::Done(task, result));
        });
    }

    fn done(&mut self, task: Task, result: std::result::Result<Value, String>) {
        let beside = control::beside(task.name);
        if beside {
            if let Some(i) = self.desk.busy.iter().position(|t| *t == task) {
                self.desk.busy.remove(i);
            }
            if let Some(next) = self.desk.busy.iter().find(|t| t.name == task.name) {
                self.send(next.clone());
            }
        } else {
            self.running = false;
            self.next();
            if let (Err(_), Some(p)) = (&result, &mut self.panel) {
                p.scene.view.settle();
            }
        }
        self.desk.after(&task, &result);
        self.count();
        self.lay();
        self.fetch();
        if let Some(outcome) = control::outcome(&task, &result) {
            self.say(Some(outcome));
        }
        if !beside {
            self.read();
        }
    }

    /// Shows how much there is to see behind the buttons.
    fn count(&mut self) {
        let (devices, updates) = self.desk.counts();
        let levels = self.desk.batteries();
        self.refit(|p| {
            p.counts(devices, updates);
            p.batteries(levels);
        });
    }

    /// In the panel, or in the pill if nobody would see it there.
    fn say(&mut self, what: Option<(String, bool)>) {
        match (&mut self.panel, what) {
            (Some(p), what) if p.open => {
                let time = if what.as_ref().is_some_and(|w| w.1) { 6000 } else { 2500 };
                if what.is_some() {
                    unsafe { SetTimer(Some(self.input), NOTE_TIMER, time, None) };
                }
                p.scene.view.say(what);
            }
            (_, Some((why, true))) => control_core::event::failed(why),
            _ => {}
        }
    }

    fn act(&mut self, act: Act) -> Result<()> {
        match act {
            Act::Close => self.close(),
            Act::Answer(yes) => {
                let task = self.panel.as_mut().and_then(|p| p.scene.view.answer(yes));
                if let Some(task) = task {
                    self.start(task);
                }
            }
            Act::Details => self.turn(Subject::Details)?,
            Act::Lighting => self.turn(Subject::Lighting)?,
            Act::Updates => self.turn(Subject::Updates)?,
            Act::Devices => self.turn(Subject::Devices)?,
            Act::Device(id) => self.visit(&id)?,
            act => {
                let Some(p) = &self.panel else { return Ok(()) };
                let plan = control::plan(&act, p.scene.view.state());
                self.follow(plan, Some(&act));
            }
        }
        Ok(())
    }

    fn close(&mut self) {
        self.fold();
        if let Some(p) = &mut self.panel {
            p.sink();
            self.wanted = false;
            let _ = unsafe { KillTimer(Some(self.input), REFRESH_TIMER) };
        }
    }

    /// On the island of Skylight if it is there, or else as the own pill.
    fn tell(&mut self, n: Notice) -> Result<()> {
        let Some(name) = &self.island else { return self.notice(&n) };
        let mail = &self.mail;
        let teller = self.teller.get_or_insert_with(|| {
            let mail = mail.clone();
            link::island(name.clone(), move |n| mail.send(Post::Pill(n)))
        });
        let _ = teller.send(n);
        Ok(())
    }

    fn notice(&mut self, n: &Notice) -> Result<()> {
        let (whole, _, scale) = screen();
        if self.pill.is_none() {
            let mut surface = Surface::new(w!("Skylight Control indicator"))?;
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
            scene.look(behind::grab(area, scene.scale));
            if !self.desk.look.seen && surface.exclude(true) {
                let mail = self.mail.clone();
                let watch = self.pill_watch.get_or_insert_with(|| Watch::start(move |s| mail.send(Post::Behind(Slot::Pill, s))));
                watch.set(Some(Spot { area, scale: scene.scale, glass: None }));
            }
        }
        scene.pill.show(&self.text, n);
        if let Some(patch) = scene.frame(&self.text) {
            surface.paint(&[patch], (w as i32, h as i32))?;
        }
        surface.show();
        if n.kind == "device" {
            let (r, scale) = (scene.pill.rest(), scene.scale);
            let px = |v: f32| (v * scale).round() as i32;
            let _ = unsafe {
                let (x, y, w, h) = (x + px(r.x), y + px(r.y), px(r.w), px(r.h));
                SetWindowPos(self.pill_input, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW)
            };
        } else {
            self.unpress();
        }
        unsafe { SetTimer(Some(self.input), PILL_TIMER, STAY, None) };
        Ok(())
    }

    /// Clicks go through the pill again.
    fn unpress(&self) {
        let _ = unsafe { ShowWindow(self.pill_input, SW_HIDE) };
    }

    fn event(&mut self, e: Event) -> Result<()> {
        match e {
            Event::Notice(n) => {
                if n.kind != "device" {
                    self.arrived = None;
                }
                self.tell(n)?
            }
            Event::Show => {
                self.show()?;
                // A click on what was just said about it.
                if let Some((_, id)) = self.arrived.take().filter(|a| a.0.elapsed().as_secs() < 8) {
                    self.goal = Some(id);
                    self.reach()?;
                }
            }
            Event::Toggle => self.toggle()?,
            Event::Quit => self.quit = true,
            Event::Changed if self.panel.is_some() => self.read(),
            Event::Ask(name, data) => {
                self.asked.push((name, data));
                self.show()?;
            }
            Event::News("device-arrived", id) => self.arrived = id.as_str().map(|id| (Instant::now(), id.into())),
            // Chosen on its page in Skylight, which wrote it down.
            Event::News("look", _) => {
                let (before, saved) = (self.desk.look, control_core::settings::load());
                self.desk.look = Look { black: saved.black.unwrap_or(before.black).clamp(0.0, 1.0), seen: saved.seen };
                self.dress(before, false);
                self.lay();
            }
            Event::News(name, data) => {
                self.desk.news(name, data);
                self.count();
                self.lay();
                self.fetch();
            }
            Event::Changed => {}
        }
        Ok(())
    }

    fn input(&mut self, from: HWND, i: Input) -> Result<()> {
        let side = from == self.side_input;
        match i {
            Input::Pointer(Pointer::Up(_)) if from == self.pill_input => {
                self.unpress();
                self.event(Event::Show)?;
            }
            Input::Pointer(_) | Input::Wheel(_) | Input::Key(..) | Input::Away if from == self.pill_input => {}
            Input::Pointer(e) => self.pointer(side, e)?,
            Input::Wheel(by) => {
                if let Some(s) = self.side.as_mut().filter(|s| s.open && side) {
                    s.scene.view.wheel(by);
                }
            }
            Input::Key(key, shift) => {
                let key = match key {
                    VK_TAB if shift => Key::Back,
                    VK_TAB => Key::Next,
                    VK_DOWN => Key::Down,
                    VK_UP => Key::Up,
                    VK_LEFT => Key::Left,
                    VK_RIGHT => Key::Right,
                    VK_RETURN | VK_SPACE => Key::Press,
                    VK_ESCAPE => Key::Escape,
                    _ => return Ok(()),
                };
                if side {
                    let act = self.side.as_mut().filter(|p| p.open).and_then(|p| p.scene.view.key(key));
                    act.into_iter().for_each(|a| self.side_act(a));
                } else if let Some(act) = self.panel.as_mut().filter(|p| p.open).and_then(|p| p.scene.view.key(key)) {
                    let opens = matches!(act, Act::Details | Act::Lighting | Act::Updates | Act::Devices | Act::Device(_));
                    self.act(act)?;
                    // The keyboard goes along.
                    if opens && self.desk.subject.is_some() {
                        let _ = unsafe { SetForegroundWindow(self.side_input) };
                    }
                }
            }
            Input::Away => self.away = Some(Instant::now()),
            Input::Settings => self.tray.iter().for_each(Tray::update),
            Input::Taskbar => self.tray.iter().for_each(Tray::again),
            Input::Again => self.show()?,
            Input::Close => self.close(),
            Input::End => self.quit = true,
            Input::Shortcut(id) => tray::pressed(id),
            Input::Tray(WM_LBUTTONUP) => self.toggle()?,
            Input::Tray(WM_RBUTTONUP) => match self.tray.as_ref().and_then(Tray::menu) {
                Some(Choice::Show) => self.show()?,
                Some(Choice::Quit) => self.quit = true,
                None => {}
            },
            Input::Tray(_) => {}
            Input::Timer(REFRESH_TIMER) => {
                self.read();
                self.desk.tick();
                self.fetch();
            }
            Input::Timer(NOTE_TIMER) => {
                let _ = unsafe { KillTimer(Some(self.input), NOTE_TIMER) };
                self.say(None);
            }
            Input::Timer(_) => {
                let _ = unsafe { KillTimer(Some(self.input), PILL_TIMER) };
                self.unpress();
                if let Some((scene, _)) = &mut self.pill {
                    scene.pill.hide();
                }
            }
            Input::Screen => {
                // Sizes and places are for the old screen.
                let open = self.panel.take().is_some_and(|p| p.open);
                (self.pill, self.place, self.side) = (None, None, None);
                self.desk.subject = None;
                let _ = unsafe { ShowWindow(self.side_input, SW_HIDE) };
                self.unpress();
                for w in [&self.panel_watch, &self.side_watch, &self.pill_watch].into_iter().flatten() {
                    w.set(None);
                }
                if open {
                    self.open()?;
                }
            }
        }
        Ok(())
    }

    fn pointer(&mut self, side: bool, e: Pointer) -> Result<()> {
        let Some(scale) = self.panel.as_ref().filter(|p| p.open).map(|p| p.scene.scale) else { return Ok(()) };
        let dip = |(x, y): Point| (x / scale, y / scale);
        let mut mouse = POINT::default();
        let _ = unsafe { GetCursorPos(&mut mouse) };
        let e = match e {
            Pointer::Move(at) => Pointer::Move(dip(at)),
            Pointer::Down(at) => Pointer::Down(dip(at)),
            Pointer::Up(at) => Pointer::Up(dip(at)),
            Pointer::Leave => Pointer::Leave,
        };
        let title = |at| if side {
            self.side.as_ref().is_some_and(|s| s.scene.view.title().holds(at) && !s.scene.view.asking())
        } else {
            self.panel.as_ref().is_some_and(|p| p.scene.view.title().holds(at) && !p.scene.view.asking())
        };
        match e {
            Pointer::Down(at) if title(at) => self.drag = self.panel.as_ref().map(|p| (mouse, p.surface.at)),
            Pointer::Move(_) => {
                if let Some((from, at)) = self.drag {
                    let to = (at.0 + mouse.x - from.x, at.1 + mouse.y - from.y);
                    self.panel.iter_mut().for_each(|p| p.carry(to, &self.panel_watch));
                    self.place = Some(to);
                    if let (Some(s), Some(p)) = (&mut self.side, &self.panel) {
                        // It stays on the side where it was opened.
                        let body = if s.scene.view.left { -side::WIDTH } else { p.scene.view.body().w };
                        let by = body + if s.scene.view.left { -BETWEEN } else { BETWEEN };
                        s.carry((to.0 + (by * scale).round() as i32, to.1), &self.side_watch);
                    }
                    return Ok(());
                }
            }
            Pointer::Up(_) if self.drag.take().is_some() => return Ok(()),
            _ => {}
        }
        if side {
            let act = self.side.as_mut().filter(|s| s.open).and_then(|s| s.scene.view.pointer(e));
            act.into_iter().for_each(|a| self.side_act(a));
            return Ok(());
        }
        match self.panel.as_mut().and_then(|p| p.scene.view.pointer(e)) {
            Some(act) => self.act(act),
            None => Ok(()),
        }
    }

    fn mail(&mut self, p: Post) -> Result<()> {
        match p {
            Post::Event(e) => self.event(e)?,
            Post::Pill(n) => self.notice(&n)?,
            Post::State(s) => self.state(s)?,
            Post::Done(task, result) => self.done(task, result),
            Post::Got(name, args, value) => {
                self.desk.got(name, &args, value);
                self.count();
                self.lay();
                self.fetch();
            }
            Post::Behind(Slot::Panel, s) => {
                self.panel_watch.iter().for_each(Watch::done);
                if let Some(p) = &mut self.panel {
                    p.see(s);
                }
            }
            Post::Behind(Slot::Side, s) => {
                self.side_watch.iter().for_each(Watch::done);
                if let Some(p) = &mut self.side {
                    p.see(s);
                }
            }
            Post::Behind(Slot::Pill, s) => {
                self.pill_watch.iter().for_each(Watch::done);
                if let (Some((scene, surface)), Sight::Behind(b)) = (&mut self.pill, s) {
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
        let mut moving = advance(&mut self.panel, &self.panel_watch, &self.text, t)?;
        moving |= advance(&mut self.side, &self.side_watch, &self.text, t)?;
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
    use control_hardware::{device, downloads, services};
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
    if is("--leave") {
        control_core::skylight::leave();
        return Some(0);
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
    if let Some(code) = errand(args).or_else(|| link::command(args)) {
        std::process::exit(code);
    }
    let play = cfg!(feature = "preview") && args.first().is_some_and(|a| a == "--try");
    let has = |name: &str| play && args.iter().any(|a| a == name);
    // Skylight started it, so it is no app of its own.
    let guest = args.first().is_some_and(|a| a == plugin::OPTION);
    if guest {
        control_core::skylight::join();
        tray::take_over()?;
    } else if !play && !tray::alone()? {
        return Ok(());
    }
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    register(w!("SkylightControlInput"), Some(input));
    let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    let make = || unsafe {
        let h = CreateWindowExW(
            style, w!("SkylightControlInput"), w!("Skylight Control"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance()), None,
        )?;
        // Invisible, but it still receives the mouse.
        SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA)?;
        Ok::<_, windows::core::Error>(h)
    };
    let (window, side_input, pill_input) = (make()?, make()?, make()?);
    if !play {
        control_core::paths::adopt();
    }
    let added = !play && !guest && control_core::skylight::renew();
    let saved = if play { Default::default() } else { control_core::settings::load() };
    let black = saved.black.unwrap_or(Theme::default().black).clamp(0.0, 1.0);
    let look = Look { black, seen: saved.seen || has("--seen") };
    let (send, post) = channel();
    let mail = Mail(send, window.0 as isize);
    let events = mail.clone();
    control_core::event::listen(move |e| {
        if matches!(e, Event::Changed) {
            plugin::look();
        }
        events.send(Post::Event(e))
    });
    #[cfg(feature = "preview")]
    let pretend: Ask = if has("--real") { crate::shot::look } else { crate::shot::pretend };
    #[cfg(not(feature = "preview"))]
    let pretend: Ask = |_, _| Err(String::new());
    let real: Ask = control_hardware::requests::call;
    let mut app = App {
        text: Rc::new(Text::new()), theme: Theme { black }, mail, post, input: window, panel: None, panel_watch: None, side_input, pill_input, side: None, side_watch: None,
        desk: Desk::new(look), drag: None, island: (!play).then(|| link::ISLAND.into()), teller: None, arrived: None, goal: None, pill: None,
        pill_watch: None, place: None, state: None, ask: if play { pretend } else { real }, reading: false, running: false,
        tasks: VecDeque::new(), asked: vec![], tray: None, away: None, toggled: None, quit: false, wanted: false, play,
    };
    if has("--stay") {
        app.tray = Some(Tray::new(window));
    }
    if has("--link") {
        link::listen(pretend);
    }
    if !play {
        let _ = TASKBAR.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
        app.tray = (!guest).then(|| Tray::new(window));
        tray::shortcuts(window);
        control_hardware::start();
        link::listen(control_hardware::requests::call);
    }
    if guest {
        plugin::start(control_hardware::requests::call);
    }
    if added {
        control_core::event::notice("skylight", "Switch it on under Plugins", 0);
    }
    if !guest {
        app.show()?;
    }
    if has("--greet") {
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(2));
            control_core::event::news("device-arrived", "ace");
            control_core::event::notice("device", "Wireless Mouse \u{b7} 73%", 1);
        });
    }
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
        #[cfg(feature = "preview")]
        let woken = Instant::now();
        for (from, i) in INBOX.take() {
            app.input(from, i)?;
        }
        while let Ok(p) = app.post.try_recv() {
            app.mail(p)?;
        }
        if app.quit {
            return Ok(());
        }
        let now = Instant::now();
        // After a rest, or a very long frame, motion goes on where it was and skips nothing.
        let t = last.map_or(1.0 / 120.0, |l| (now - l).as_secs_f32().min(0.022));
        let moving = app.frame(t)?;
        #[cfg(feature = "preview")]
        if has("--pace") {
            pace::frame(now, woken);
        }
        if moving {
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
