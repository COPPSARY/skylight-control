//! The panel: everything one reaches for, one row each.
use armourless_core::state::{Gpu, State, BACKLIGHT, BALANCED, EFFECTS, SILENT, TURBO};
use armourless_glass::controls::{Button, Choice, Feel, Point, Pointer, Segments, Switch, SWITCH};
use armourless_glass::icons::{self, Icon};
use armourless_glass::paint::{rect, WHITE};
use armourless_glass::text::{style, Align, Style};
use armourless_glass::theme::{CORNER, GREEN, ORANGE, RED};
use armourless_glass::{Backdrop, Colour, Painter, Rect, Theme};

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

const TITLE: Style = style(16.0, 680.0, Align::Left);
const NAME: Style = style(13.5, 580.0, Align::Left);
const NOTE: Style = style(12.0, 460.0, Align::Right);
const VALUE: Style = style(20.0, 640.0, Align::Center);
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
    Updates,
    Close,
}

struct Row {
    what: What,
    top: f32,
    set: Segments,
}

pub struct Panel {
    state: State,
    rows: Vec<Row>,
    overdrive: Option<Switch>,
    details: Button,
    close: Button,
    devices: Button,
    updates: Button,
    swatch: (Rect, Feel),
    hint: &'static str,
    /// What has to be drawn again.
    dirty: Vec<Rect>,
    pub height: f32,
}

const MODES: [(u32, &str, &Icon); 3] =
    [(SILENT, "Silent", &icons::MOON), (BALANCED, "Balanced", &icons::BALANCE), (TURBO, "Turbo", &icons::BOLT)];
const GRAPHICS: [(Gpu, &str, &Icon); 3] = [
    (Gpu::Eco, "Eco", &icons::LEAF), (Gpu::Standard, "Standard", &icons::LAYERS), (Gpu::Ultimate, "Ultimate", &icons::ROCKET),
];
const LIMITS: [u32; 3] = [60, 80, 100];

fn choices(all: impl IntoIterator<Item = (String, Option<&'static Icon>)>) -> Vec<Choice> {
    all.into_iter().map(|(label, icon)| Choice { label, icon }).collect()
}

/// The rows this laptop has, what they offer and what is chosen.
fn offers(s: &State) -> Vec<(What, Vec<Choice>, Option<usize>)> {
    let mut all = vec![];
    if s.mode_supported {
        let on = MODES.iter().position(|m| Some(m.0) == s.mode);
        all.push((What::Mode, choices(MODES.map(|m| (m.1.into(), Some(m.2)))), on));
    }
    if let Some(gpu) = s.gpu {
        let on = GRAPHICS.iter().position(|g| g.0 == gpu);
        all.push((What::Graphics, choices(GRAPHICS.map(|g| (g.1.into(), Some(g.2)))), on));
    }
    if let Some(d) = s.display.as_ref().filter(|d| d.rates.len() > 1) {
        let on = d.rates.iter().position(|r| *r == d.hz);
        all.push((What::Screen, choices(d.rates.iter().map(|r| (format!("{r} Hz"), None))), on));
    }
    if s.charge_supported {
        let on = LIMITS.iter().position(|l| Some(*l) == s.charge_limit);
        all.push((What::Charge, choices(LIMITS.map(|l| (format!("{l}%"), None))), on));
    }
    if s.keyboard_supported {
        all.push((What::Keys, choices(BACKLIGHT.map(|l| (l.into(), None))), s.keyboard.map(|k| k as usize)));
    }
    all
}

impl Panel {
    pub fn new(state: State) -> Self {
        let mut me = Self {
            state: State::default(), rows: vec![], overdrive: None, details: Button::new(Some(&icons::MIXER), ""),
            close: Button::new(Some(&icons::CROSS), ""), devices: Button::new(Some(&icons::MOUSE), "My devices"),
            updates: Button::new(Some(&icons::DOWNLOAD), "Updates"), swatch: (Rect::default(), Feel::default()),
            hint: "", dirty: vec![], height: 0.0,
        };
        me.set(state);
        me
    }

    pub fn counts(&mut self, devices: usize, updates: usize) {
        (self.devices.count, self.updates.count) = (devices, updates);
        self.dirty = vec![self.whole()];
    }

    pub fn set(&mut self, state: State) {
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
        self.arrange();
        self.dirty = vec![self.whole()];
    }

    fn arrange(&mut self) {
        let right = WIDTH - PAD;
        self.close.area = rect(right - 30.0, 15.0, 30.0, 30.0);
        self.details.area = rect(right - 68.0, 15.0, 30.0, 30.0);
        let mut y = HEAD + STATS + 12.0;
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
        let half = (WIDTH - 2.0 * PAD - 8.0) / 2.0;
        self.devices.area = rect(PAD, y + 2.0, half, 38.0);
        self.updates.area = rect(PAD + half + 8.0, y + 2.0, half, 38.0);
        self.height = y + 40.0 + FOOT;
    }

    pub fn whole(&self) -> Rect {
        rect(-AIR, -AIR, WIDTH + 2.0 * AIR, self.height + 2.0 * AIR)
    }

    /// Something behind the panel changed there.
    pub fn touch(&mut self, area: Rect) {
        self.dirty.push(area);
    }

    /// Areas that changed since the last time. No control is only partly in one.
    pub fn take_dirty(&mut self) -> Vec<Rect> {
        if self.dirty.is_empty() {
            return vec![];
        }
        let mut all: Vec<Rect> = self.rows.iter().map(|r| r.set.area).collect();
        all.extend(self.overdrive.iter().map(|s| s.area));
        all.extend([self.details.area, self.close.area, self.devices.area, self.updates.area, self.swatch.0]);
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

    /// Size of the window around it.
    pub fn size(&self) -> Point {
        (WIDTH + 2.0 * AIR, self.height + 2.0 * AIR)
    }

    /// `e` is in the space of the panel, not of the window.
    pub fn pointer(&mut self, e: Pointer) -> Option<Act> {
        if let Pointer::Move(at) = e {
            let hint = self.hint_at(at);
            if hint != self.hint {
                self.hint = hint;
                self.dirty.push(self.foot());
            }
        }
        let mut act = None;
        for r in &mut self.rows {
            if let Some(i) = r.set.pointer(e) {
                act = Some(match r.what {
                    What::Mode => Act::Mode(MODES[i].0),
                    What::Graphics => Act::Graphics(GRAPHICS[i].0),
                    What::Screen => Act::Refresh(self.state.display.as_ref()?.rates[i]),
                    What::Charge => Act::Charge(LIMITS[i]),
                    What::Keys => Act::Keys(i as u32),
                });
            }
        }
        if let Some(on) = self.overdrive.as_mut().and_then(|s| s.pointer(e)) {
            act = Some(Act::Overdrive(on));
        }
        for (b, does) in [
            (&mut self.details, Act::Details), (&mut self.close, Act::Close),
            (&mut self.devices, Act::Devices), (&mut self.updates, Act::Updates),
        ] {
            if b.pointer(e) {
                act = Some(does);
            }
        }
        if self.state.lighting.is_some() && self.swatch.1.pointer(self.swatch.0.grow(6.0), e) {
            act = Some(Act::Lighting);
        }
        act
    }

    /// What the panel can be moved by.
    pub fn title(&self) -> Rect {
        rect(0.0, 0.0, self.details.area.x - 8.0, HEAD - 8.0)
    }

    fn foot(&self) -> Rect {
        rect(PAD, self.height - FOOT + 2.0, WIDTH - 2.0 * PAD, FOOT - 6.0)
    }

    fn hint_at(&self, at: Point) -> &'static str {
        if self.overdrive.as_ref().is_some_and(|s| s.area.grow(4.0).holds(at)) {
            return "Speeds up pixels to reduce blur in games.";
        }
        let Some(r) = self.rows.iter().find(|r| r.set.area.holds(at)) else { return "" };
        let i = (((at.0 - r.set.area.x) / r.set.area.w) * r.set.choices.len() as f32) as usize;
        match (r.what, i) {
            (What::Mode, 0) => "Quiet fans and lower power.",
            (What::Mode, 1) => "Everyday power and fans.",
            (What::Mode, _) => "Full power, louder fans. Best plugged in.",
            (What::Graphics, 0) => "Graphics card off. Longest battery life.",
            (What::Graphics, 1) => "Graphics card wakes when an app needs it.",
            (What::Graphics, _) => "Screen runs on the graphics card. Needs a restart.",
            (What::Screen, 0) => "Saves battery.",
            (What::Screen, _) => "Smoother motion, more power.",
            (What::Charge, 2) => "Use before a day away from a charger.",
            (What::Charge, _) => "Stops early to slow battery wear.",
            (What::Keys, _) => "Keyboard backlight.",
        }
    }

    pub fn step(&mut self, t: f32) -> bool {
        // Even the last step moves something, so ask before.
        const REACH: f32 = 28.0;
        let (mut on, mut dirty) = (false, std::mem::take(&mut self.dirty));
        let mut see = |moved: (bool, bool), area: Rect| {
            on |= moved.1;
            if moved.0 {
                dirty.push(area.grow(REACH));
            }
        };
        for r in &mut self.rows {
            see((r.set.moving(), r.set.step(t)), r.set.area);
        }
        if let Some(s) = &mut self.overdrive {
            see((s.moving(), s.step(t)), s.area);
        }
        for b in [&mut self.details, &mut self.close, &mut self.devices, &mut self.updates] {
            see((b.feel.moving(), b.step(t)), b.area);
        }
        see((self.swatch.1.moving(), self.swatch.1.step(t)), self.swatch.0);
        self.dirty = dirty;
        on
    }

    /// Only the glass, which changes with what is behind it.
    pub fn draw_pane(&self, p: &mut Painter, theme: &Theme, light: f32, behind: Option<&Backdrop>) {
        let m = theme.pane(light);
        p.pane(rect(0.0, 0.0, WIDTH, self.height), CORNER, &m, behind);
    }

    pub fn draw(&self, p: &mut Painter, theme: &Theme) {
        p.icon(&icons::SHIELD, (PAD + 11.0, 30.0), 22.0, WHITE, 1.0);
        p.write("Armourless", TITLE, rect(PAD + 30.0, 15.0, 200.0, 30.0), WHITE, 1.0);
        self.details.draw(p, theme);
        self.close.draw(p, theme);
        self.draw_stats(p);
        for r in &self.rows {
            self.draw_row(p, theme, r);
        }
        self.devices.draw(p, theme);
        self.updates.draw(p, theme);
        let line = if !self.hint.is_empty() { self.hint } else { &self.state.model };
        p.write(line, Style { size: 12.0, ..SMALL }, self.foot(), WHITE, 0.5);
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
        let all = [
            (degrees(s.cpu_temp, "\u{2014}"), "Processor", heat(s.cpu_temp)),
            (degrees(s.gpu_temp, off), "Graphics", heat(s.gpu_temp)),
            (fans, "Fans, rpm", WHITE),
            (watts, "Power", WHITE),
        ];
        let w = (WIDTH - 2.0 * PAD) / 4.0;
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
            What::Charge => (&icons::BATTERY, "Charge limit"),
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
        let held = s.charge_limit.is_some_and(|l| l < 100 && level as u32 + 2 >= l);
        return (GREEN, if level >= 99 { "full" } else if held { "holding" } else { "plugged in" }.into());
    }
    let left = power.and_then(|p| Some((p.remaining_mwh?, p.rate_mw.filter(|r| *r < -500)?)));
    let words = left.map_or("on battery".into(), |(left, rate)| {
        let minutes = (left as i64 * 60 / -rate as i64).min(5999);
        format!("{}h {:02}m left", minutes / 60, minutes % 60)
    });
    (if level <= 20 { RED } else { WHITE }, words)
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
    use armourless_core::state::{Battery, Display, Lighting};
    State {
        model: "ROG Zephyrus M16".into(), battery: Some(78), ac: Some(true), cpu_temp: Some(54), gpu_temp: None,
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
    use armourless_glass::text::Text;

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
        use armourless_core::state::Battery;
        let mut s = sample();
        s.ac = Some(false);
        s.power = Some(Battery { rate_mw: Some(-15_000), remaining_mwh: Some(61_250), ..Default::default() });
        assert_eq!(battery(&s, 70).1, "4h 05m left");
        assert_eq!(battery(&s, 15).0, RED);
    }
}
