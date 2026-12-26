//! The panel: everything one reaches for, one row each.
use super::parts::{Line, Sheet, Tone, Words};
use crate::control::{Question, Task};
use crate::scene::View;
use control_core::state::{Gpu, State, BACKLIGHT, BALANCED, EFFECTS, SILENT, TURBO};
use control_glass::controls::{Button, Choice, Feel, Point, Pointer, Segments, Switch, SWITCH};
use control_glass::icons::{self, Icon};
use control_glass::paint::{rect, WHITE};
use control_glass::text::{style, Align, Style, Text};
use control_glass::theme::{GREEN, ORANGE, RED};
use control_glass::{Colour, Painter, Rect, Theme};

pub const WIDTH: f32 = 364.0;
/// Room for the shadow and for springs that go too far.
pub const AIR: f32 = 40.0;
const PAD: f32 = 16.0;
const HEAD: f32 = 60.0;
const STATS: f32 = 50.0;
const ROW: f32 = 74.0;
const LINE: f32 = 26.0;
const TALL: f32 = 34.0;
const FOOT: f32 = 36.0;
/// The batteries of everything that is connected.
const LEVELS: f32 = 38.0;
/// How many of them fit beside each other.
const MOST: usize = 5;

const TITLE: Style = style(16.0, 680.0, Align::Left);
const NAME: Style = style(13.5, 580.0, Align::Left);
/// Room for what is wrong with the driver.
const TROUBLE: f32 = 72.0;
/// Room for the offer to let the helper in.
const OFFER: f32 = 58.0;
const NOTE_BELOW: Style = style(12.5, 460.0, Align::Left);
const NOTE: Style = style(12.0, 460.0, Align::Right);
const VALUE: Style = style(20.0, 640.0, Align::Center);
const LEVEL: Style = style(12.5, 560.0, Align::Left);
const SMALL: Style = style(11.5, 480.0, Align::Center);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Mode,
    Graphics,
    Screen,
    Charge,
    Keys,
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Mode(u32),
    Graphics(Gpu),
    Refresh(u32),
    Overdrive(bool),
    Charge(u32),
    Keys(u32),
    Lighting,
    Details,
    Devices,
    /// The page of one of them.
    Device(String),
    Updates,
    Restart,
    /// The helper with administrator rights.
    SetUp,
    Close,
    /// To the question that is open.
    Answer(bool),
}

/// From the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Next,
    Back,
    Left,
    Right,
    Up,
    Down,
    Press,
    Escape,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Row(usize),
    Overdrive,
    Lighting,
    Details,
    Close,
    Level(usize),
    Devices,
    Updates,
    Restart,
    SetUp,
}

/// The battery of something that is connected.
#[derive(Clone)]
pub struct Level {
    pub id: String,
    pub name: String,
    pub icon: &'static Icon,
    pub level: u8,
    pub charging: bool,
}
impl PartialEq for Level {
    fn eq(&self, o: &Self) -> bool {
        (&self.id, &self.name, self.level, self.charging) == (&o.id, &o.name, o.level, o.charging)
    }
}

struct Row {
    what: What,
    top: f32,
    set: Segments,
}

pub struct Panel {
    state: State,
    rows: Vec<Row>,
    levels: Vec<(Level, Rect, Feel)>,
    overdrive: Option<Switch>,
    details: Button,
    close: Button,
    devices: Button,
    updates: Button,
    swatch: (Rect, Feel),
    restart: Button,
    /// Lets the helper in, where the firmware needs one.
    set_up: Button,
    hint: String,
    /// What just happened, until it is taken back.
    notice: Option<(String, bool)>,
    pending: Option<Task>,
    line: Line,
    sheet: Option<Sheet>,
    /// Where the keyboard is, once it is used.
    focus: Option<Spot>,
    /// Runs while something is on its way.
    time: f32,
    /// What has to be drawn again.
    dirty: Vec<Rect>,
    all: bool,
    pub height: f32,
}

const MODES: [(u32, &str, &Icon); 3] =
    [(SILENT, "Silent", &icons::MOON), (BALANCED, "Balanced", &icons::BALANCE), (TURBO, "Turbo", &icons::BOLT)];
const GRAPHICS: [(Gpu, &str, &Icon); 3] = [
    (Gpu::Eco, "Eco", &icons::LEAF), (Gpu::Standard, "Standard", &icons::LAYERS), (Gpu::Ultimate, "Ultimate", &icons::ROCKET),
];
const LIMITS: [(u32, &str); 3] = [(60, "60%"), (80, "80%"), (100, "100%")];
/// Where the maker decides at which level it stops.
const CARE: [(u32, &str); 2] = [(80, "Protect"), (100, "Full")];

/// Only what this laptop has, in the order it is shown.
fn modes(s: &State) -> Vec<(u32, &'static str, &'static Icon)> {
    MODES.into_iter().filter(|m| !s.mode_lacks[m.0 as usize]).collect()
}
fn graphics(s: &State) -> Vec<(Gpu, &'static str, &'static Icon)> {
    GRAPHICS.into_iter().filter(|g| !s.gpu_lacks[g.0 as usize]).collect()
}
fn limits(s: &State) -> &'static [(u32, &'static str)] {
    if s.charge_care { &CARE } else { &LIMITS }
}

fn choices(all: impl IntoIterator<Item = (String, Option<&'static Icon>)>) -> Vec<Choice> {
    all.into_iter().map(|(label, icon)| Choice { label, icon }).collect()
}

/// The rows this laptop has, what they offer and what is chosen.
fn offers(s: &State) -> Vec<(What, Vec<Choice>, Option<usize>)> {
    let mut all = vec![];
    if s.mode_supported {
        let has = modes(s);
        let on = has.iter().position(|m| Some(m.0) == s.mode);
        all.push((What::Mode, choices(has.into_iter().map(|m| (m.1.into(), Some(m.2)))), on));
    }
    if let Some(gpu) = s.gpu {
        let has = graphics(s);
        let on = has.iter().position(|g| g.0 == gpu);
        all.push((What::Graphics, choices(has.into_iter().map(|g| (g.1.into(), Some(g.2)))), on));
    }
    if let Some(d) = s.display.as_ref().filter(|d| d.rates.len() > 1) {
        let on = d.rates.iter().position(|r| *r == d.hz);
        all.push((What::Screen, choices(d.rates.iter().map(|r| (format!("{r} Hz"), None))), on));
    }
    if s.charge_supported {
        let has = limits(s);
        let on = has.iter().position(|l| Some(l.0) == s.charge_limit);
        all.push((What::Charge, choices(has.iter().map(|l| (l.1.into(), None))), on));
    }
    if s.keyboard_supported {
        all.push((What::Keys, choices(BACKLIGHT.map(|l| (l.into(), None))), s.keyboard.map(|k| k as usize)));
    }
    all
}

impl View for Panel {
    fn body(&self) -> Rect {
        rect(0.0, 0.0, WIDTH, self.height)
    }
    /// The one next to the clock.
    fn corner(&self) -> Point {
        (WIDTH, self.height)
    }
    fn touch(&mut self, area: Rect) {
        self.dirty.push(area);
    }

    /// Areas that changed since the last time. No control is only partly in one.
    fn take_dirty(&mut self) -> Vec<Rect> {
        if self.dirty.is_empty() {
            return vec![];
        }
        let mut all: Vec<Rect> = self.rows.iter().map(|r| r.set.area).collect();
        all.extend(self.overdrive.iter().map(|s| s.area));
        all.extend(self.levels.iter().map(|l| l.1));
        all.extend([self.details.area, self.close.area, self.devices.area, self.updates.area, self.swatch.0]);
        all.extend(self.state.offer.iter().map(|_| self.set_up.area));
        if self.sheet.is_some() {
            // It lies over everything.
            self.dirty.clear();
            return vec![self.whole()];
        }
        let mut done: Vec<Rect> = vec![];
        for mut dirty in std::mem::take(&mut self.dirty) {
            // One that is touched has to be drawn as a whole, for what it bends.
            while let Some(i) = all.iter().position(|a| dirty.touches(&a.grow(8.0))) {
                dirty = dirty.join(&all.swap_remove(i).grow(8.0));
            }
            while let Some(i) = done.iter().position(|d| dirty.touches(d)) {
                dirty = dirty.join(&done.swap_remove(i));
            }
            done.push(dirty);
        }
        done
    }

    fn step(&mut self, t: f32) -> bool {
        // Even the last step moves something, so ask before.
        const REACH: f32 = 28.0;
        let foot = self.foot();
        let (mut on, mut dirty) = (false, std::mem::take(&mut self.dirty));
        let mut see = |moved: (bool, bool), area: Rect| {
            on |= moved.1;
            if moved.0 {
                dirty.push(area.grow(REACH));
            }
        };
        if self.pending.is_some() {
            self.time += t;
        }
        for r in &mut self.rows {
            if let Some(time) = &mut r.set.busy {
                *time = self.time;
                see((true, true), r.set.area.grow(-24.0));
            }
            see((r.set.moving(), r.set.step(t)), r.set.area);
        }
        see(self.line.step(t), foot.grow(-20.0));
        if let Some(s) = &mut self.sheet {
            see(s.step(t), foot);
            if s.gone() {
                self.sheet = None;
                self.all = true;
            }
        }
        if let Some(s) = &mut self.overdrive {
            see((s.moving(), s.step(t)), s.area);
        }
        for b in [&mut self.details, &mut self.close, &mut self.devices, &mut self.updates, &mut self.restart] {
            see((b.feel.moving(), b.step(t)), b.area);
        }
        for (_, area, feel) in &mut self.levels {
            see((feel.moving(), feel.step(t)), *area);
        }
        see((self.swatch.1.moving(), self.swatch.1.step(t)), self.swatch.0);
        if std::mem::take(&mut self.all) {
            dirty.push(self.whole());
        }
        self.dirty = dirty;
        on
    }

    /// Only the glass, which changes with what is behind it.
    fn draw(&self, p: &mut Painter, theme: &Theme) {
        p.icon(&icons::MARK, (PAD + 11.0, 30.0), 22.0, WHITE, 1.0);
        p.write("Skylight Control", TITLE, rect(PAD + 30.0, 15.0, 200.0, 30.0), WHITE, 1.0);
        self.details.draw(p, theme);
        self.close.draw(p, theme);
        self.draw_stats(p);
        if let Some(why) = &self.state.driver {
            let r = rect(PAD, HEAD + STATS + 8.0, WIDTH - 2.0 * PAD, 20.0);
            p.write("Can't reach the laptop's firmware", NAME, r, ORANGE, 1.0);
            p.paragraph(why, NOTE_BELOW, Rect { y: r.y + 21.0, ..r }, WHITE, 0.6);
        }
        if let Some(maker) = &self.state.offer {
            let r = rect(PAD, self.set_up.area.y - 3.0, self.set_up.area.x - PAD - 8.0, 20.0);
            p.write(&format!("Controls for {maker} laptops"), NAME, r, WHITE, 1.0);
            p.write("Windows asks for permission, once.", NOTE_BELOW, Rect { y: r.y + 19.0, ..r }, WHITE, 0.6);
            self.set_up.draw(p, theme);
        }
        for r in &self.rows {
            self.draw_row(p, theme, r);
        }
        for l in &self.levels {
            draw_level(p, l);
        }
        self.devices.draw(p, theme);
        self.updates.draw(p, theme);
        self.line.draw(p, self.foot(), self.time);
        if self.state.gpu_restart_pending && self.pending.is_none() {
            self.restart.draw(p, theme);
        }
        if let Some(s) = &self.sheet {
            s.draw(p, theme, rect(0.0, 0.0, WIDTH, self.height));
        }
        self.draw_focus(p);
    }
}

impl Panel {
    pub fn new(state: State) -> Self {
        let mut me = Self {
            state: State::default(), rows: vec![], levels: vec![], overdrive: None, details: Button::new(Some(&icons::MIXER), ""),
            close: Button::new(Some(&icons::CROSS), ""), devices: Button::new(Some(&icons::MOUSE), "My devices"),
            updates: Button::new(Some(&icons::DOWNLOAD), "Updates"), swatch: (Rect::default(), Feel::default()),
            restart: Button::new(None, "Restart"), set_up: Button::new(None, "Set up"), hint: String::new(), notice: None, pending: None, line: Line::default(), sheet: None,
            focus: None, time: 0.0, dirty: vec![], all: false, height: 0.0,
        };
        me.set(state);
        me
    }

    /// How much there is behind the buttons at the bottom.
    pub fn counts(&mut self, devices: usize, updates: usize) {
        for (b, n) in [(&mut self.devices, devices), (&mut self.updates, updates)] {
            if std::mem::replace(&mut b.count, n) != n {
                self.dirty.push(b.area.grow(8.0));
            }
        }
    }

    /// Everything with a battery that is connected. Takes no space without any.
    pub fn batteries(&mut self, mut all: Vec<Level>) {
        if all.len() > MOST {
            // The ones that are empty first matter most.
            let mut order: Vec<_> = all.iter().map(|l| l.level).collect();
            order.sort_unstable();
            let last = order[MOST - 1];
            all.retain(|l| l.level <= last);
            all.truncate(MOST);
        }
        if self.levels.iter().map(|l| &l.0).eq(&all) {
            return;
        }
        let mut old = std::mem::take(&mut self.levels);
        self.levels = all.into_iter().map(|l| {
            let feel = old.iter_mut().find(|o| o.0.id == l.id).map(|o| std::mem::take(&mut o.2)).unwrap_or_default();
            (l, Rect::default(), feel)
        }).collect();
        if matches!(self.focus, Some(Spot::Level(i)) if i >= self.levels.len()) {
            self.focus = None;
        }
        self.arrange();
        self.dirty = vec![self.whole()];
    }

    /// Shows which of the side panes is open.
    pub fn mark(&mut self, act: Option<&Act>) {
        for (b, does) in [(&mut self.details, Act::Details), (&mut self.devices, Act::Devices), (&mut self.updates, Act::Updates)] {
            b.on = act == Some(&does);
        }
        self.dirty.push(self.whole());
    }
    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn set(&mut self, state: State) {
        if state == self.state && !self.rows.is_empty() {
            // The thumb may have gone ahead of an answer that never came.
            return self.settle();
        }
        let new = offers(&state);
        let same = new.len() == self.rows.len()
            && new.iter().zip(&self.rows).all(|(n, r)| n.0 == r.what && n.1.iter().map(|c| &c.label).eq(r.set.choices.iter().map(|c| &c.label)));
        if same {
            for (n, r) in new.into_iter().zip(&mut self.rows) {
                r.set.choose(n.2);
            }
        } else {
            self.rows = new.into_iter().map(|n| Row { what: n.0, top: 0.0, set: Segments::new(n.1, n.2) }).collect();
        }
        match (&mut self.overdrive, state.overdrive) {
            (Some(s), Some(on)) => s.set(on),
            (s, on) => *s = on.map(Switch::new),
        }
        self.state = state;
        self.aim();
        self.arrange();
        self.dirty = vec![self.whole()];
        self.talk();
    }

    /// Every control back to what is true.
    pub fn settle(&mut self) {
        for (n, r) in offers(&self.state).into_iter().zip(&mut self.rows) {
            r.set.choose(n.2);
        }
        if let (Some(s), Some(on)) = (&mut self.overdrive, self.state.overdrive) {
            s.set(on);
        }
        self.aim();
    }

    /// While something is asked or on its way, its thumb stays where it is going.
    fn aim(&mut self) {
        let asked = self.sheet.as_ref().filter(|s| s.open()).map(|s| s.task());
        let Some(task) = self.pending.as_ref().or(asked) else { return };
        let number = |name: &str| task.args[name].as_u64();
        let to = match task.what {
            Some(What::Mode) => modes(&self.state).iter().position(|m| Some(m.0 as u64) == number("mode")),
            Some(What::Graphics) => {
                // Without a mode it is the automatic switch, which only ever goes to Eco.
                let to = serde_json::from_value(task.args["mode"].clone()).unwrap_or(Gpu::Eco);
                graphics(&self.state).iter().position(|g| g.0 == to)
            }
            Some(What::Screen) => {
                self.state.display.as_ref().and_then(|d| d.rates.iter().position(|r| Some(*r as u64) == number("hz")))
            }
            Some(What::Charge) => limits(&self.state).iter().position(|l| Some(l.0 as u64) == number("limit")),
            Some(What::Keys) => number("level").map(|l| l as usize),
            None => None,
        };
        if let (Some(to), Some(r)) = (to, self.rows.iter_mut().find(|r| Some(r.what) == task.what)) {
            r.set.choose(Some(to));
        }
    }

    /// Something is on its way, or no longer.
    pub fn wait(&mut self, task: Option<Task>) {
        for r in &mut self.rows {
            let busy = task.as_ref().is_some_and(|t| t.what == Some(r.what));
            r.set.busy = busy.then_some(self.time);
        }
        self.set_up.busy = task.as_ref().filter(|t| t.name == "set_up_helper").map(|_| self.time);
        self.notice = None;
        self.pending = task;
        self.aim();
        self.dirty = vec![self.whole()];
        self.talk();
    }
    #[cfg(test)]
    fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    pub fn say(&mut self, notice: Option<(String, bool)>) {
        self.notice = notice;
        self.talk();
    }

    /// Puts the most important thing into the line at the bottom.
    fn talk(&mut self) {
        let say = |text: &str, tone| Words { text: text.into(), tone };
        let words = match (&self.pending, &self.notice) {
            (Some(t), _) if !t.text.is_empty() => say(&t.text, Tone::Working),
            (_, Some((text, true))) => say(text, Tone::Trouble),
            (_, Some((text, false))) => say(text, Tone::Plain),
            _ if !self.hint.is_empty() => say(&self.hint, Tone::Quiet),
            _ if self.state.gpu_restart_pending => say("Restart to finish switching.", Tone::Plain),
            _ => say(&self.state.model, Tone::Quiet),
        };
        if self.line.say(words) {
            self.dirty.push(self.foot());
        }
    }

    pub fn ask(&mut self, text: &Text, q: Question, from: Option<Rect>) {
        let room = rect(0.0, 0.0, WIDTH, self.height).grow(-12.0);
        let from = from.unwrap_or(rect(WIDTH / 2.0 - 40.0, self.height / 2.0 - 15.0, 80.0, 30.0));
        self.focus = None;
        self.sheet = Some(Sheet::new(text, q, from, room));
        self.aim();
    }
    /// What was asked about, once it is answered with yes.
    pub fn answer(&mut self, yes: bool) -> Option<Task> {
        let sheet = self.sheet.as_mut().filter(|s| s.open())?;
        sheet.close();
        self.focus = None;
        if !yes {
            self.settle();
        }
        yes.then(|| self.sheet.as_ref().map(|s| s.q.task.clone()))?
    }
    pub fn asking(&self) -> bool {
        self.sheet.as_ref().is_some_and(Sheet::open)
    }

    /// Where something was asked for.
    pub fn place(&self, act: &Act) -> Option<Rect> {
        let part = |what, i: usize| {
            let set = &self.rows.iter().find(|r| r.what == what)?.set;
            let w = set.area.w / set.choices.len() as f32;
            Some(rect(set.area.x + w * i as f32, set.area.y, w, set.area.h).grow(-2.5))
        };
        match act {
            Act::Graphics(g) => part(What::Graphics, graphics(&self.state).iter().position(|x| x.0 == *g)?),
            Act::Restart => Some(self.restart.area),
            _ => None,
        }
    }

    fn arrange(&mut self) {
        let right = WIDTH - PAD;
        self.close.area = rect(right - 30.0, 15.0, 30.0, 30.0);
        self.details.area = rect(right - 68.0, 15.0, 30.0, 30.0);
        let mut y = HEAD + STATS + 12.0;
        if self.state.driver.is_some() {
            y += TROUBLE;
        }
        if self.state.offer.is_some() {
            self.set_up.area = rect(right - 76.0, y + 5.0, 76.0, 32.0);
            y += OFFER;
        }
        for r in &mut self.rows {
            r.top = y;
            r.set.area = rect(PAD, y + LINE, WIDTH - 2.0 * PAD, TALL);
            match r.what {
                What::Screen => {
                    if let Some(s) = &mut self.overdrive {
                        s.area = rect(right - SWITCH.0, y - 2.0, SWITCH.0, SWITCH.1);
                    }
                }
                What::Keys => self.swatch.0 = rect(right - 20.0, y, 20.0, 20.0),
                _ => {}
            }
            y += ROW;
        }
        if !self.levels.is_empty() {
            let wide = (WIDTH - 2.0 * PAD) / MOST as f32;
            for (i, l) in self.levels.iter_mut().enumerate() {
                l.1 = rect(PAD + i as f32 * wide, y, wide, LEVELS - 8.0);
            }
            y += LEVELS;
        }
        let half = (WIDTH - 2.0 * PAD - 8.0) / 2.0;
        self.devices.area = rect(PAD, y + 2.0, half, 38.0);
        self.updates.area = rect(PAD + half + 8.0, y + 2.0, half, 38.0);
        self.height = y + 40.0 + FOOT;
        self.restart.area = rect(right - 70.0, self.height - FOOT + 4.0, 70.0, 24.0);
    }

    /// `e` is in the space of the panel, not of the window.
    pub fn pointer(&mut self, e: Pointer) -> Option<Act> {
        if let Some(s) = &mut self.sheet {
            return s.pointer(e).map(Act::Answer);
        }
        if let (Pointer::Down(_), Some(_)) = (e, self.focus) {
            self.focus = None;
            self.dirty.push(self.whole());
        }
        if let Pointer::Move(at) = e {
            let hint = self.hint_at(at);
            if hint != self.hint {
                self.hint = hint;
                self.talk();
            }
        }
        let mut act = None;
        for row in 0..self.rows.len() {
            if let Some(i) = self.rows[row].set.pointer(e) {
                act = self.chosen(row, i);
            }
        }
        if let Some(on) = self.overdrive.as_mut().and_then(|s| s.pointer(e)) {
            act = Some(Act::Overdrive(on));
        }
        for (b, does) in [
            (&mut self.details, Act::Details), (&mut self.close, Act::Close),
            (&mut self.devices, Act::Devices), (&mut self.updates, Act::Updates), (&mut self.restart, Act::Restart),
            (&mut self.set_up, Act::SetUp),
        ] {
            let there = match does {
                Act::Restart => self.state.gpu_restart_pending && self.pending.is_none(),
                Act::SetUp => self.state.offer.is_some(),
                _ => true,
            };
            if there && b.pointer(e) {
                act = Some(does);
            }
        }
        for (l, area, feel) in &mut self.levels {
            if feel.pointer(*area, e) {
                act = Some(Act::Device(l.id.clone()));
            }
        }
        if self.state.lighting.is_some() && self.swatch.1.pointer(self.swatch.0.grow(6.0), e) {
            act = Some(Act::Lighting);
        }
        act
    }

    /// Everything the keyboard can reach, in the order it is read.
    fn spots(&self) -> Vec<Spot> {
        let mut all: Vec<Spot> = self.state.offer.iter().map(|_| Spot::SetUp).collect();
        for (i, r) in self.rows.iter().enumerate() {
            match r.what {
                What::Screen if self.overdrive.is_some() => all.push(Spot::Overdrive),
                What::Keys if self.state.lighting.is_some() => all.push(Spot::Lighting),
                _ => {}
            }
            all.push(Spot::Row(i));
        }
        all.extend((0..self.levels.len()).map(Spot::Level));
        all.extend([Spot::Devices, Spot::Updates]);
        if self.state.gpu_restart_pending {
            all.push(Spot::Restart);
        }
        all.extend([Spot::Details, Spot::Close]);
        all
    }

    pub fn key(&mut self, key: Key) -> Option<Act> {
        if let Some(s) = &mut self.sheet {
            // The careful answer comes first.
            let on = self.focus == Some(Spot::Close);
            match key {
                Key::Escape => return Some(Act::Answer(false)),
                Key::Press if self.focus.is_some() => {
                    let button = if on { &mut s.yes } else { &mut s.no };
                    button.feel.tap(button.area);
                    return Some(Act::Answer(on));
                }
                Key::Press => return None,
                _ => self.focus = Some(if self.focus == Some(Spot::Details) { Spot::Close } else { Spot::Details }),
            }
            self.dirty.push(self.whole());
            return None;
        }
        let all = self.spots();
        let now = self.focus.and_then(|f| all.iter().position(|s| *s == f));
        let to = |i: usize| Some(all[i % all.len()]);
        self.dirty.push(self.whole());
        match key {
            Key::Escape => return Some(Act::Close),
            Key::Next | Key::Down => self.focus = to(now.map_or(0, |n| n + 1)),
            Key::Back | Key::Up => self.focus = to(now.map_or(all.len() - 1, |n| n + all.len() - 1)),
            Key::Left | Key::Right => {
                let Some(Spot::Row(i)) = self.focus else { return None };
                let i = (i, self.rows[i].set.next(if key == Key::Left { -1 } else { 1 })?);
                return self.chosen(i.0, i.1);
            }
            Key::Press => {
                let button = match self.focus? {
                    Spot::Row(_) => return None,
                    Spot::Overdrive => {
                        let s = self.overdrive.as_mut()?;
                        s.set(!s.on);
                        return Some(Act::Overdrive(s.on));
                    }
                    Spot::Lighting => {
                        self.swatch.1.tap(self.swatch.0);
                        return Some(Act::Lighting);
                    }
                    Spot::Level(i) => {
                        let (l, area, feel) = self.levels.get_mut(i)?;
                        feel.tap(*area);
                        return Some(Act::Device(l.id.clone()));
                    }
                    Spot::Details => (&mut self.details, Act::Details),
                    Spot::Close => (&mut self.close, Act::Close),
                    Spot::Devices => (&mut self.devices, Act::Devices),
                    Spot::Updates => (&mut self.updates, Act::Updates),
                    Spot::Restart => (&mut self.restart, Act::Restart),
                    Spot::SetUp => (&mut self.set_up, Act::SetUp),
                };
                button.0.feel.tap(button.0.area);
                return Some(button.1);
            }
        }
        None
    }

    /// Something else was chosen in a row.
    fn chosen(&self, row: usize, i: usize) -> Option<Act> {
        Some(match self.rows[row].what {
            What::Mode => Act::Mode(modes(&self.state).get(i)?.0),
            What::Graphics => Act::Graphics(graphics(&self.state).get(i)?.0),
            What::Screen => Act::Refresh(*self.state.display.as_ref()?.rates.get(i)?),
            What::Charge => Act::Charge(limits(&self.state).get(i)?.0),
            What::Keys => Act::Keys(i as u32),
        })
    }

    fn draw_focus(&self, p: &mut Painter) {
        let ring = |p: &mut Painter, r: Rect| p.ring(r, r.h / 2.0, WHITE, 0.85);
        if let Some(s) = &self.sheet {
            match self.focus {
                Some(Spot::Close) if s.open() => ring(p, s.yes.area),
                Some(_) if s.open() => ring(p, s.no.area),
                _ => {}
            }
            return;
        }
        let r = match self.focus {
            Some(Spot::Row(i)) if i < self.rows.len() => self.rows[i].set.area,
            Some(Spot::Overdrive) => self.overdrive.as_ref().map_or(Rect::default(), |s| s.area),
            Some(Spot::Lighting) => self.swatch.0,
            Some(Spot::Level(i)) if i < self.levels.len() => self.levels[i].1,
            Some(Spot::Details) => self.details.area,
            Some(Spot::Close) => self.close.area,
            Some(Spot::Devices) => self.devices.area,
            Some(Spot::Updates) => self.updates.area,
            Some(Spot::Restart) => self.restart.area,
            Some(Spot::SetUp) => self.set_up.area,
            _ => return,
        };
        ring(p, r);
    }

    /// What the panel can be moved by.
    pub fn title(&self) -> Rect {
        rect(0.0, 0.0, self.details.area.x - 8.0, HEAD - 8.0)
    }

    fn foot(&self) -> Rect {
        // The button takes some of it away.
        let less = if self.state.gpu_restart_pending { 78.0 } else { 0.0 };
        rect(PAD, self.height - FOOT + 1.0, WIDTH - 2.0 * PAD - less, FOOT - 6.0)
    }

    fn hint_at(&self, at: Point) -> String {
        if let Some((l, ..)) = self.levels.iter().find(|l| l.1.holds(at)) {
            return if l.charging { format!("{} \u{b7} charging", l.name) } else { l.name.clone() };
        }
        self.hint_of(at).into()
    }
    fn hint_of(&self, at: Point) -> &'static str {
        if self.overdrive.as_ref().is_some_and(|s| s.area.grow(4.0).holds(at)) {
            return "Speeds up pixels to reduce blur in games.";
        }
        let Some(r) = self.rows.iter().find(|r| r.set.area.holds(at)) else { return "" };
        let i = (((at.0 - r.set.area.x) / r.set.area.w) * r.set.choices.len() as f32) as usize;
        // By what is behind it, since not every laptop has all of them.
        let i = match r.what {
            What::Mode => modes(&self.state).get(i).and_then(|m| MODES.iter().position(|x| x.0 == m.0)),
            What::Graphics => graphics(&self.state).get(i).and_then(|g| GRAPHICS.iter().position(|x| x.0 == g.0)),
            What::Charge => limits(&self.state).get(i).map(|l| if l.0 == 100 { 2 } else { 0 }),
            _ => Some(i),
        }.unwrap_or(0);
        match (r.what, i) {
            // The power modes of Windows know nothing about fans.
            (What::Mode, 0) if !self.state.own => "Lower power. Longest battery life.",
            (What::Mode, 1) if !self.state.own => "Everyday speed.",
            (What::Mode, _) if !self.state.own => "Full speed. Best plugged in.",
            (What::Mode, 0) => "Quiet fans and lower power.",
            (What::Mode, 1) => "Everyday power and fans.",
            (What::Mode, _) => "Full power, louder fans. Best plugged in.",
            (What::Graphics, 0) => "Graphics card off. Longest battery life.",
            (What::Graphics, 1) => "Graphics card wakes when an app needs it.",
            (What::Graphics, _) => "Screen runs on the graphics card. Needs a restart.",
            (What::Screen, 0) => "Saves battery.",
            (What::Screen, _) => "Smoother motion, more power.",
            (What::Charge, 2) => "Use before a day away from a charger.",
            (What::Charge, _) if self.state.charge_care => "Stops where the maker says it is best for the battery.",
            (What::Charge, _) => "Stops early to slow battery wear.",
            (What::Keys, _) => "Keyboard backlight.",
        }
    }

    fn draw_stats(&self, p: &mut Painter) {
        let s = &self.state;
        let heat = |t: Option<u32>| match t {
            Some(95..) => RED,
            Some(85..) => ORANGE,
            _ => WHITE,
        };
        let degrees = |t: Option<u32>, or: &str| t.map_or(or.to_string(), |t| format!("{t}\u{b0}"));
        let watts = match s.power.as_ref().and_then(|p| p.rate_mw) {
            None => "\u{2014}".into(),
            Some(-499..=499) => "AC".into(),
            Some(mw) => format!("{}{} W", if mw > 0 { "+" } else { "\u{2212}" }, (mw.abs() + 500) / 1000),
        };
        let fans = s.cpu_fan.map(|f| f.max(s.gpu_fan.unwrap_or(0)));
        let fans = fans.map_or("\u{2014}".into(), |f| if f == 0 { "Off".into() } else { f.to_string() });
        let off = if s.gpu == Some(Gpu::Eco) { "Off" } else { "Idle" };
        let percent = |v: u32| format!("{v}%");
        let all: Vec<(String, &str, Colour)> = if s.sensors || s.cpu_temp.is_some() {
            vec![
                (degrees(s.cpu_temp, "\u{2014}"), "Processor", heat(s.cpu_temp)),
                (degrees(s.gpu_temp, off), "Graphics", heat(s.gpu_temp)),
                (fans, "Fans, rpm", WHITE),
                (watts, "Power", WHITE),
            ]
        } else {
            // Only what Windows knows about this computer.
            [
                s.load.map(|l| (percent(l), "Processor", WHITE)),
                s.memory.map(|m| (percent(m), "Memory", WHITE)),
                s.gpu_temp.map(|t| (degrees(Some(t), ""), "Graphics", heat(s.gpu_temp))),
                s.gpu_fan.map(|_| (fans, "Fan, rpm", WHITE)),
                s.power.as_ref().and_then(|p| p.rate_mw).map(|_| (watts, "Power", WHITE)),
            ].into_iter().flatten().take(4).collect()
        };
        let w = (WIDTH - 2.0 * PAD) / all.len().max(1) as f32;
        for (i, (value, name, ink)) in all.iter().enumerate() {
            let x = PAD + i as f32 * w;
            p.write(value, VALUE, rect(x, HEAD, w, 26.0), *ink, 1.0);
            p.write(name, SMALL, rect(x, HEAD + 25.0, w, 16.0), WHITE, 0.5);
        }
    }

    fn draw_row(&self, p: &mut Painter, theme: &Theme, r: &Row) {
        let s = &self.state;
        let (icon, name) = match r.what {
            What::Mode => (&icons::FAN, "Mode"),
            What::Graphics => (&icons::CARD, "Graphics"),
            What::Screen => (&icons::SCREEN, "Screen"),
            What::Charge => (&icons::BATTERY, if s.charge_care { "Charging" } else { "Charge limit" }),
            What::Keys => (&icons::KEYBOARD, "Keyboard"),
        };
        let line = rect(PAD, r.top, WIDTH - 2.0 * PAD, 20.0);
        p.icon(icon, (PAD + 9.0, line.center().1), 17.0, WHITE, 0.9);
        p.write(name, NAME, rect(PAD + 25.0, line.y, 160.0, line.h), WHITE, 0.95);
        let note = |p: &mut Painter, text: &str, end: f32| {
            p.write(text, NOTE, rect(PAD, line.y, end - PAD, line.h), WHITE, 0.52)
        };
        let right = WIDTH - PAD;
        match r.what {
            What::Mode => {
                let cap = s.power_cap.map(|w| format!("{w} W cap"));
                let mut all: Vec<&str> = vec![];
                if s.custom_fans {
                    all.push("Custom fans");
                }
                all.extend(cap.as_deref());
                all.extend(s.ac.map(|ac| if ac { "Plugged in" } else { "On battery" }));
                note(p, &all.join(" \u{b7} "), right);
            }
            What::Graphics if s.gpu_restart_pending => note(p, "Restart to finish", right),
            What::Graphics if s.auto_gpu => note(p, "Automatic", right),
            What::Graphics => {}
            What::Screen => match &self.overdrive {
                Some(o) => {
                    note(p, "Overdrive", o.area.x - 8.0);
                    o.draw(p, theme);
                }
                None if s.auto_hz => note(p, "Automatic", right),
                None => {}
            },
            What::Charge => {
                if let Some(level) = s.battery {
                    let (ink, words) = battery(s, level);
                    let text = format!("{level}% \u{b7} {words}");
                    let wide = p.text.width(&text, NOTE);
                    note(p, &text, right);
                    draw_battery(p, (right - wide - 32.0, line.center().1), level, ink);
                }
            }
            What::Keys => {
                if let Some(l) = s.lighting {
                    let dot = self.swatch.1.shape(self.swatch.0);
                    note(p, EFFECTS[l.effect.min(3) as usize], self.swatch.0.x - 8.0);
                    p.fill(dot, dot.h / 2.0, WHITE, 0.9);
                    p.fill(dot.grow(-2.0), dot.h / 2.0, l.color.map(|c| c as f32 / 255.0), 1.0);
                }
            }
        }
        r.set.draw(p, theme);
    }
}

/// Colour and words for the battery.
fn battery(s: &State, level: u8) -> (Colour, String) {
    let power = s.power.as_ref();
    if power.is_some_and(|p| p.charging) {
        return (GREEN, "charging".into());
    }
    if s.ac == Some(true) {
        let held = s.charge_limit.is_some_and(|l| l < 100 && (s.charge_care || level as u32 + 2 >= l));
        return (GREEN, if level >= 99 { "full" } else if held { "holding" } else { "plugged in" }.into());
    }
    let left = power.and_then(|p| Some((p.remaining_mwh?, p.rate_mw.filter(|r| *r < -500)?)));
    let words = left.map_or("on battery".into(), |(left, rate)| {
        let minutes = (left as i64 * 60 / -rate as i64).min(5999);
        format!("{}h {:02}m left", minutes / 60, minutes % 60)
    });
    (if level <= 20 { RED } else { WHITE }, words)
}

fn draw_level(p: &mut Painter, (l, area, feel): &(Level, Rect, Feel)) {
    let r = feel.shape(*area);
    p.fill(r, r.h / 2.0, WHITE, 0.08 * feel.hover());
    let ink = if l.charging { GREEN } else if l.level <= 20 { RED } else { WHITE };
    let words = format!("{}%", l.level);
    let wide = p.text.width(&words, LEVEL);
    let x = r.center().0 - (wide + 21.0) / 2.0;
    p.icon(l.icon, (x + 8.0, r.center().1), 16.0, WHITE, 0.8);
    p.write(&words, LEVEL, rect(x + 21.0, r.y, wide + 2.0, r.h), ink, 0.95);
}

/// 25 wide, from its left end.
fn draw_battery(p: &mut Painter, (x, y): Point, level: u8, ink: Colour) {
    let r = rect(x, y - 5.5, 22.0, 11.0);
    p.fill(r, 3.6, WHITE, 0.30);
    p.fill(Rect { w: (r.w * level as f32 / 100.0).max(3.0), ..r }, 3.6, ink, 1.0);
    p.fill(rect(x + 23.2, y - 2.0, 1.8, 4.0), 0.9, WHITE, 0.4);
}

#[cfg(test)]
pub fn sample() -> State {
    use control_core::state::{Battery, Display, Lighting};
    State {
        model: "Gaming Laptop 16".into(), own: true, sensors: true, curves_supported: true, battery: Some(78), ac: Some(true), cpu_temp: Some(54), gpu_temp: None,
        cpu_fan: Some(2300), gpu_fan: Some(2100), mode: Some(BALANCED), mode_supported: true, gpu: Some(Gpu::Standard),
        charge_limit: Some(80), charge_supported: true, overdrive: Some(true), keyboard: Some(2), keyboard_supported: true,
        display: Some(Display { hz: 240, rates: vec![60, 240] }),
        power: Some(Battery { rate_mw: Some(0), ..Default::default() }),
        lighting: Some(Lighting { effect: 0, color: [40, 160, 255], speed: 1 }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tap(p: &mut Panel, at: Point) -> Option<Act> {
        p.pointer(Pointer::Move(at));
        p.pointer(Pointer::Down(at));
        p.pointer(Pointer::Up(at))
    }

    #[test]
    fn every_control_asks_for_the_right_thing() {
        let mut p = Panel::new(sample());
        let at = |p: &Panel, what, i: usize| {
            let r = &p.rows.iter().find(|r| r.what == what).unwrap().set;
            (r.area.x + r.area.w * (i as f32 + 0.5) / r.choices.len() as f32, r.area.center().1)
        };
        for (what, i, act) in [
            (What::Mode, 0, Act::Mode(SILENT)), (What::Mode, 2, Act::Mode(TURBO)), (What::Graphics, 0, Act::Graphics(Gpu::Eco)),
            (What::Screen, 0, Act::Refresh(60)), (What::Charge, 0, Act::Charge(60)), (What::Keys, 3, Act::Keys(3)),
        ] {
            let at = at(&p, what, i);
            assert_eq!(tap(&mut p, at), Some(act));
        }
        for (area, act) in [
            (p.close.area, Act::Close), (p.details.area, Act::Details), (p.devices.area, Act::Devices),
            (p.updates.area, Act::Updates), (p.swatch.0, Act::Lighting), (p.overdrive.as_ref().unwrap().area, Act::Overdrive(false)),
        ] {
            assert_eq!(tap(&mut p, area.center()), Some(act));
        }
        assert_eq!(tap(&mut p, (150.0, 20.0)), None);
    }

    #[test]
    fn questions_come_first_and_can_be_declined() {
        use crate::control::{plan, Plan};
        let text = Text::new();
        let mut p = Panel::new(sample());
        let eco = p.place(&Act::Graphics(Gpu::Eco)).unwrap();
        assert_eq!(tap(&mut p, eco.center()), Some(Act::Graphics(Gpu::Eco)));
        let ask = |p: &mut Panel| {
            let Plan::Ask(q) = plan(&Act::Graphics(Gpu::Eco), p.state()) else { panic!() };
            p.ask(&text, q, Some(eco));
            while p.step(0.02) {}
        };
        ask(&mut p);
        assert!(p.asking());
        p.set(State { cpu_temp: Some(71), ..sample() });
        p.set(State { cpu_temp: Some(71), ..sample() });
        assert_eq!(p.rows[1].set.chosen, Some(0), "a reading must not move it back");
        let close = p.close.area.center();
        assert_eq!(tap(&mut p, close), None, "everything below waits");
        let (yes, no) = p.sheet.as_ref().map(|s| (s.yes.area.center(), s.no.area.center())).unwrap();
        assert_eq!(tap(&mut p, no), Some(Act::Answer(false)));
        assert_eq!(p.answer(false), None);
        assert_eq!(p.rows[1].set.chosen, Some(1), "back to Standard");
        while p.step(0.02) {}
        assert!(p.sheet.is_none());
        ask(&mut p);
        assert_eq!(tap(&mut p, yes), Some(Act::Answer(true)));
        assert_eq!(p.answer(true).unwrap().name, "set_gpu");
        assert_eq!(p.answer(true), None, "only once");
        // The keyboard starts on the careful answer.
        while p.step(0.02) {}
        ask(&mut p);
        assert_eq!(p.key(Key::Press), None);
        p.key(Key::Next);
        assert_eq!(p.key(Key::Press), Some(Act::Answer(false)));
    }

    #[test]
    fn the_keyboard_reaches_everything() {
        let mut p = Panel::new(State { gpu_restart_pending: true, ..sample() });
        let mut seen = vec![];
        p.key(Key::Next);
        assert_eq!(p.key(Key::Right), Some(Act::Mode(TURBO)));
        assert_eq!(p.key(Key::Right), None, "that was the last one");
        for _ in 0..p.spots().len() {
            seen.extend(p.key(Key::Press));
            p.key(Key::Next);
        }
        for act in [Act::Overdrive(false), Act::Lighting, Act::Devices, Act::Updates, Act::Restart, Act::Details, Act::Close] {
            assert!(seen.contains(&act), "{act:?}");
        }
        p.key(Key::Back);
        assert_eq!(p.key(Key::Press), Some(Act::Close));
        assert_eq!(p.key(Key::Escape), Some(Act::Close));
    }

    #[test]
    fn waiting_shows_and_ends() {
        use crate::control::{plan, Plan};
        let mut p = Panel::new(sample());
        while p.step(0.02) {}
        let Plan::Run(t) = plan(&Act::Mode(TURBO), p.state()) else { panic!() };
        p.wait(Some(t));
        assert_eq!(p.rows[0].set.chosen, Some(2));
        assert!(p.waiting() && p.rows[0].set.busy.is_some() && p.rows[1].set.busy.is_none());
        assert!((0..100).all(|_| p.step(0.02)), "it keeps turning");
        let at = p.rows[0].set.area.center();
        assert_eq!(tap(&mut p, at), None);
        p.wait(None);
        while p.step(0.02) {}
        assert!(p.rows[0].set.busy.is_none());
    }

    #[test]
    fn a_missing_driver_is_explained_above_the_rest() {
        let why = "ASUS System Control Interface driver not found. Install it from the ASUS support page for your model.";
        let s = State { driver: Some(why.into()), display: sample().display, ..Default::default() };
        let p = Panel::new(s);
        let tall = Text::new().height(why, NOTE_BELOW, WIDTH - 2.0 * PAD);
        assert!(21.0 + tall + 8.0 <= TROUBLE, "{tall}");
        assert!(p.rows[0].top >= HEAD + STATS + TROUBLE);
    }

    #[test]
    fn a_laptop_without_some_choices() {
        let mut p = Panel::new(State {
            mode_lacks: [false, false, true], gpu_lacks: [true, false, false], charge_care: true, mode: Some(TURBO), charge_limit: Some(80), ..sample()
        });
        while p.step(0.02) {}
        let labels: Vec<Vec<_>> = p.rows.iter().map(|r| r.set.choices.iter().map(|c| c.label.as_str()).collect()).collect();
        assert_eq!((&labels[0], &labels[1], &labels[3]), (&vec!["Balanced", "Turbo"], &vec!["Standard", "Ultimate"], &vec!["Protect", "Full"]));
        assert_eq!([0, 1, 3].map(|i| p.rows[i].set.chosen), [Some(1), Some(0), Some(0)]);
        let at = |p: &Panel, row: usize, part: f32| {
            let a = p.rows[row].set.area;
            (a.x + a.w * part, a.center().1)
        };
        assert!(p.hint_of(at(&p, 0, 0.2)).starts_with("Everyday"));
        assert!(p.hint_of(at(&p, 1, 0.8)).contains("Needs a restart"));
        let (mode, card, charge) = (at(&p, 0, 0.2), at(&p, 1, 0.8), at(&p, 3, 0.8));
        assert_eq!(tap(&mut p, mode), Some(Act::Mode(BALANCED)));
        assert_eq!(tap(&mut p, card), Some(Act::Graphics(Gpu::Ultimate)));
        assert_eq!(tap(&mut p, charge), Some(Act::Charge(100)));
    }

    #[test]
    fn the_offer_is_only_there_when_it_is_needed() {
        let without = Panel::new(sample());
        let mut p = Panel::new(State { offer: Some("Alienware".into()), ..sample() });
        assert_eq!(p.height - without.height, OFFER);
        let text = Text::new();
        for (words, look) in [("Controls for Alienware laptops", NAME), ("Windows asks for permission, once.", NOTE_BELOW)] {
            assert!(PAD + text.width(words, look) < p.set_up.area.x - 8.0, "{words}");
        }
        let at = p.set_up.area.center();
        assert_eq!(tap(&mut p, at), Some(Act::SetUp));
        p.key(Key::Next);
        assert_eq!(p.key(Key::Press), Some(Act::SetUp));
        let mut without = without;
        assert_ne!(tap(&mut without, at), Some(Act::SetUp));
    }

    #[test]
    fn it_only_shows_what_the_laptop_has() {
        let bare = Panel::new(State { model: "Some laptop".into(), ..Default::default() });
        assert!(bare.rows.is_empty() && bare.overdrive.is_none());
        let full = Panel::new(sample());
        assert_eq!(full.rows.len(), 5);
        assert_eq!(full.height - bare.height, 5.0 * ROW);
        for r in &full.rows {
            assert!(r.set.area.y + r.set.area.h < full.devices.area.y);
        }
    }

    #[test]
    fn batteries_take_space_only_when_there_are_some() {
        let one = |id: &str, level| Level { id: id.into(), name: format!("The {id}"), icon: &icons::MOUSE, level, charging: false };
        let mut p = Panel::new(sample());
        let before = p.height;
        p.batteries(vec![one("mouse", 73), one("keyboard", 12)]);
        assert_eq!(p.height, before + LEVELS);
        let at = p.levels[1].1.center();
        assert_eq!(tap(&mut p, at), Some(Act::Device("keyboard".into())));
        assert_eq!(p.hint, "The keyboard");
        p.batteries((0..9).map(|i| one(&i.to_string(), 90 - i * 10)).collect());
        assert_eq!(p.levels.iter().map(|l| l.0.level).collect::<Vec<_>>(), [50, 40, 30, 20, 10]);
        assert!(p.levels[4].1.x + p.levels[4].1.w <= WIDTH - PAD + 0.1);
        p.batteries(vec![]);
        assert_eq!(p.height, before);
    }

    #[test]
    fn labels_fit() {
        let text = Text::new();
        for r in &Panel::new(sample()).rows {
            for c in &r.set.choices {
                let icon = if c.icon.is_some() { 22.0 } else { 0.0 };
                assert!(text.width(&c.label, style(13.0, 620.0, Align::Left)) + icon + 16.0 < r.set.area.w / r.set.choices.len() as f32, "{}", c.label);
            }
        }
    }

    #[test]
    fn time_left_is_readable() {
        use control_core::state::Battery;
        let mut s = sample();
        s.ac = Some(false);
        s.power = Some(Battery { rate_mw: Some(-15_000), remaining_mwh: Some(61_250), ..Default::default() });
        assert_eq!(battery(&s, 70).1, "4h 05m left");
        assert_eq!(battery(&s, 15).0, RED);
    }
}
