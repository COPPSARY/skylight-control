//! What the side pane is about: the facts it knows and what its rows do.
pub mod devices;
pub mod sound;
mod updates;

use crate::control::{ask, Plan, Task};
use crate::view::chart::Chart;
use crate::view::list::{self, buttons, button, dots, fact, head, keys, pick, slide, switch, text, Item};
use crate::view::panel::Level;
use crate::view::side::Page;
use control_core::fans::{Curves, POWER_CAPS};
use control_core::state::{mode_name, Gpu, Lighting, State, EFFECTS};
use control_glass::icons;
use serde::Deserialize;
use serde_json::{json, Value};
use devices::Devices;
use std::hash::{Hash, Hasher};
use updates::Updates;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Details,
    Lighting,
    Updates,
    Devices,
}

/// Changes only what is shown, until something is applied.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Both fans, processor or graphics.
    Fans(usize),
    Point(usize, f32),
    Discard,
    Light(Lighting, bool),
    Black(f32, bool),
    Seen(bool),
    /// Shows more about a download.
    Unfold(String),
    Device(devices::Step),
}

/// How Skylight Control itself looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub black: f32,
    /// Shows up in screenshots. Then the glass cannot follow what is behind it.
    pub seen: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Service {
    id: String,
    title: String,
    state: String,
    consequence: String,
    manageable: bool,
    replaces: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Binding {
    keys: String,
    action: String,
    ok: bool,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Keys {
    listener: String,
    detail: String,
    shortcuts: Vec<Binding>,
}

/// Something that takes a while to find out.
#[derive(Default)]
enum Got<T> {
    #[default]
    Nothing,
    Asked,
    Here(T),
    Failed(String),
}
impl<T: serde::de::DeserializeOwned> Got<T> {
    /// Whether it has to be found out. True only once.
    fn ask(&mut self) -> bool {
        let new = matches!(self, Self::Nothing);
        if new {
            *self = Self::Asked;
        }
        new
    }
    fn take(&mut self, new: Result<Value, String>) {
        *self = match new.and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string())) {
            Ok(v) => Self::Here(v),
            Err(why) => Self::Failed(why),
        };
    }
}

pub struct Desk {
    pub subject: Option<Subject>,
    /// The tab of each subject.
    tabs: [usize; 4],
    pub state: State,
    pub look: Look,
    /// What is being done right now.
    pub busy: Vec<Task>,
    updates: Updates,
    devices: Devices,
    services: Got<Vec<Service>>,
    keys: Got<Keys>,
    curves: Got<Curves>,
    /// The mode `curves` are for.
    mode: u32,
    /// What the user made of them.
    speeds: [[u8; 8]; 2],
    fans: usize,
    light: Option<Lighting>,
    ticks: u32,
}

const TABS: &[&str] = &["Tuning", "System", "Info", "Settings"];
const COLOURS: [[u8; 3]; 10] = [
    [255, 255, 255], [255, 59, 48], [255, 149, 0], [255, 204, 0], [52, 199, 89],
    [50, 173, 230], [0, 122, 255], [88, 86, 214], [175, 82, 222], [255, 45, 85],
];

fn run(name: &'static str, args: Value, text: impl Into<String>, done: impl Into<String>) -> Task {
    Task { what: None, name, args, text: text.into(), done: done.into() }
}

fn index<T: PartialEq>(all: &[T], what: &T) -> Option<usize> {
    all.iter().position(|v| v == what)
}

fn waits(busy: &[Task], name: &str) -> bool {
    busy.iter().any(|b| b.name == name)
}

/// Moves one point. The others go along so that it never gets slower as it gets hotter.
fn bend(speeds: &mut [u8; 8], min: &[u8; 8], i: usize, to: f32) {
    speeds[i] = (to.round().clamp(0.0, 100.0) as u8).max(min[i]);
    for j in i + 1..8 {
        speeds[j] = speeds[j].max(speeds[i]);
    }
    for j in 0..i {
        speeds[j] = speeds[j].min(speeds[i]).max(min[j]);
    }
}

/// "08/13/2024" as "Aug 2024".
fn month(date: &str) -> Option<String> {
    const NAMES: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut parts = date.split('/');
    let (month, _, year) = (parts.next()?, parts.next()?, parts.next()?);
    Some(format!("{} {year}", NAMES.get(month.parse::<usize>().ok()?.checked_sub(1)?)?))
}

/// Full colour for a place between 0 and 1.
fn hue(at: f32) -> [u8; 3] {
    let part = |shift: f32| (((at + shift).rem_euclid(1.0) * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
    [part(0.0), part(2.0 / 3.0), part(1.0 / 3.0)].map(|v| (v * 255.0).round() as u8)
}
fn hue_of(c: [u8; 3]) -> f32 {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let d = most - least;
    if d < 0.01 {
        return 0.0;
    }
    let sixth = if most == r { (g - b) / d } else if most == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (sixth / 6.0).rem_euclid(1.0)
}

fn wh(mwh: u32) -> String {
    format!("{:.1} Wh", mwh as f32 / 1000.0)
}

impl Desk {
    pub fn new(look: Look) -> Self {
        Self {
            subject: None, tabs: [0; 4], state: State::default(), look, busy: vec![], updates: Updates::default(), devices: Devices::default(), services: Got::Nothing, keys: Got::Nothing,
            curves: Got::Nothing, mode: 0, speeds: [[0; 8]; 2], fans: 0, light: None, ticks: 0,
        }
    }

    pub fn open(&mut self, subject: Subject) {
        self.subject = Some(subject);
        // It may have changed since it was last looked at.
        (self.services, self.keys, self.light) = (Got::Nothing, Got::Nothing, None);
        if !self.edited() {
            self.curves = Got::Nothing;
        }
        if subject == Subject::Updates {
            self.updates.open();
        }
        if subject == Subject::Devices {
            self.devices.open();
            self.turn(0);
        }
    }

    fn tab(&self) -> usize {
        self.subject.map_or(0, |s| self.tabs[s as usize])
    }
    pub fn turn(&mut self, tab: usize) {
        if let Some(s) = self.subject {
            self.tabs[s as usize] = tab;
        }
    }
    /// How many devices and updates there are to look at.
    pub fn counts(&self) -> (usize, usize) {
        (self.devices.count(), self.updates.count())
    }

    /// What is connected and has a battery. The laptop too, where the panel has no other place for it.
    pub fn batteries(&self) -> Vec<Level> {
        let own = self.state.battery.filter(|_| !self.state.charge_supported);
        let charging = self.state.power.as_ref().is_some_and(|p| p.charging);
        let own = own.map(|level| Level { id: String::new(), name: "This computer".into(), icon: &icons::BATTERY, level, charging });
        own.into_iter().chain(self.devices.batteries()).chain(self.devices.sound.batteries()).collect()
    }
    /// Goes to the page of one of them.
    pub fn visit(&mut self, id: &str) {
        self.subject = Some(Subject::Devices);
        self.turn(0);
        let id = id.to_string();
        self.edit(Edit::Device(if self.devices.knows(&id) { devices::Step::Open(id) } else { devices::Step::Sound(sound::Step::Open(id)) }));
    }

    pub fn set(&mut self, state: State) {
        if state.mode.is_some_and(|m| m != self.mode) {
            self.curves = Got::Nothing;
        }
        self.mode = state.mode.unwrap_or(0);
        self.state = state;
    }

    /// What the panel counts, before anything is opened.
    pub fn first(&mut self) -> Vec<(&'static str, Value)> {
        let mut all = vec![("hardware_updates", Value::Null), ("app_update", Value::Null), ("list_devices", Value::Null)];
        self.devices.sound.look();
        self.devices.sound.wants(0, &mut all);
        all
    }
    /// Volume changes without telling, so it is looked at again now and then.
    pub fn tick(&mut self) {
        self.ticks += 1;
        if self.subject == Some(Subject::Devices) && self.ticks.is_multiple_of(4) {
            self.devices.sound.look();
        }
    }

    /// Everything that has to be found out for what is shown now.
    pub fn wants(&mut self) -> Vec<(&'static str, Value)> {
        let mut all = vec![];
        match (self.subject, self.tab()) {
            (Some(Subject::Updates), _) => self.updates.wants(&mut all),
            (Some(Subject::Devices), tab) => {
                self.devices.wants(&mut all);
                self.devices.sound.wants(tab, &mut all);
            }
            (Some(Subject::Details), 0) if self.state.curves_supported && self.state.mode.is_some() => {
                if self.curves.ask() {
                    all.push(("fan_curves", json!({"mode": self.mode})));
                }
            }
            (Some(Subject::Details), tab @ (1 | 3)) => {
                if tab == 1 && self.services.ask() {
                    all.push(("list_services", Value::Null));
                }
                if self.keys.ask() {
                    all.push(("hotkey_status", Value::Null));
                }
            }
            _ => {}
        }
        all
    }

    /// The answer to a question, with what was asked.
    pub fn got(&mut self, name: &str, args: &Value, value: Result<Value, String>) {
        match name {
            "list_services" => self.services.take(value),
            "hotkey_status" => self.keys.take(value),
            "fan_curves" => {
                self.curves.take(value);
                match &self.curves {
                    // The mode was changed in the meantime.
                    Got::Here(c) if c.mode != self.mode => self.curves = Got::Nothing,
                    _ => self.discard(),
                }
            }
            "hardware_updates" | "missing_drivers" | "app_update" => self.updates.got(name, value),
            "list_audio" | "read_q45" => self.devices.sound.got(name, args, value, &self.busy),
            _ => self.devices.got(name, args, value),
        }
    }

    /// Something was found out without asking.
    pub fn news(&mut self, name: &str, data: Value) {
        match name {
            "hardware-updates" => self.updates.got("hardware_updates", Ok(data)),
            "device-connection" | "device-battery" => self.devices.got("list_devices", &Value::Null, Ok(data)),
            "device-configuration" => self.devices.changed(&data, &self.busy),
            _ => {}
        }
    }

    /// Something was applied, so what was known about it is old.
    pub fn after(&mut self, task: &Task, result: &Result<Value, String>) {
        let name = task.name;
        match name {
            "check_app_update" | "check_hardware_updates" | "set_hardware_preferences" | "search_drivers" | "install_driver" => {
                self.updates.got(name, result.clone());
            }
            "set_fan_curve" | "reset_fan_curve" => self.curves = Got::Nothing,
            "change_service" => (self.services, self.keys) = (Got::Nothing, Got::Nothing),
            "set_audio" | "apply_q45" => self.devices.sound.got(name, &task.args, result.clone(), &self.busy),
            _ => self.devices.got(name, &task.args, result.clone()),
        }
    }

    fn saved(&self) -> [[u8; 8]; 2] {
        match &self.curves {
            Got::Here(c) => [c.cpu.custom.unwrap_or(c.cpu.factory), c.gpu.custom.unwrap_or(c.gpu.factory)],
            _ => self.speeds,
        }
    }
    fn edited(&self) -> bool {
        self.speeds != self.saved()
    }
    fn discard(&mut self) {
        self.speeds = self.saved();
    }

    pub fn edit(&mut self, e: Edit) -> Plan {
        match e {
            Edit::Fans(which) => self.fans = which,
            Edit::Point(i, to) => {
                if let Got::Here(c) = &self.curves {
                    let mins = [c.cpu.min, c.gpu.min];
                    let which = self.active();
                    for fan in (0..2).filter(|f| which[*f]) {
                        bend(&mut self.speeds[fan], &mins[fan], i, to);
                    }
                }
            }
            Edit::Discard => self.discard(),
            Edit::Light(l, end) => {
                self.light = Some(l);
                if end {
                    return Plan::Run(run("set_lighting", json!({"lighting": l}), "", ""));
                }
            }
            Edit::Black(v, _) => self.look.black = v,
            Edit::Seen(on) => self.look.seen = on,
            Edit::Unfold(id) => self.updates.unfold(id),
            Edit::Device(step) => {
                use devices::Step;
                if matches!(step, Step::Open(_) | Step::Sound(sound::Step::Open(_))) || step == Step::Back && self.devices.place().1.is_none() {
                    self.turn(0);
                }
                return self.devices.edit(step, &self.busy);
            }
        }
        Plan::Nothing
    }

    fn active(&self) -> [bool; 2] {
        [self.fans != 2, self.fans != 1]
    }

    fn waits(&self, name: &str) -> bool {
        waits(&self.busy, name)
    }

    pub fn page(&self) -> Page {
        let mut foot = None;
        let (title, tabs, items) = match self.subject {
            Some(Subject::Devices) => {
                foot = self.devices.foot(&self.busy);
                (self.devices.title(), self.devices.tabs(), self.devices.items(self.tab(), &self.busy))
            }
            Some(Subject::Lighting) => ("Keyboard light".into(), vec![], self.lighting()),
            Some(Subject::Updates) => ("Updates".into(), self.updates.tabs(), self.updates.items(self.tab(), &self.busy)),
            _ => ("Details".to_string(), TABS.to_vec(), match self.tab() {
                0 => self.tuning(),
                1 => self.system(),
                2 => self.info(),
                _ => self.settings(),
            }),
        };
        let mut place = std::hash::DefaultHasher::new();
        (self.subject.map(|s| s as usize), self.tab(), self.devices.place()).hash(&mut place);
        let back = self.subject == Some(Subject::Devices) && self.devices.deep();
        Page { title, tabs, tab: self.tab(), items, back, foot, place: place.finish() }
    }

    fn tuning(&self) -> Vec<Item> {
        let s = &self.state;
        let mut all = vec![];
        if s.boost.is_some() || s.power_cap_supported && s.mode.is_some() {
            all.push(head("Power"));
        }
        if let Some(on) = s.boost {
            let note = if on { "It speeds up for short work. Off is cooler, quieter and slower." } else { "It stays at its base speed, which is cooler and quieter." };
            all.push(switch("Processor boost", note, on, |on| Plan::Run(run("set_boost", json!({"on": on}), "", ""))));
        }
        let Some(mode) = s.mode.filter(|_| s.mode_supported) else {
            if all.is_empty() {
                all.push(text("This computer has nothing that can be tuned here."));
            }
            return all;
        };
        let name = mode_name(mode);
        if s.power_cap_supported {
            let now = s.power_cap.map_or(0, |w| POWER_CAPS.iter().position(|c| *c == w).map_or(0, |i| i + 1));
            let does = move |i: usize| {
                let Some(watts) = i.checked_sub(1).map(|i| POWER_CAPS[i]) else {
                    return Plan::Run(run("set_power_cap", json!({"mode": mode, "watts": null, "confirmed": false}), "", ""));
                };
                let task = run(
                    "set_power_cap", json!({"mode": mode, "watts": watts, "confirmed": true}),
                    format!("Applying the {watts} W limit\u{2026}"), "",
                );
                ask(
                    format!("Limit power to {watts} W in {name}?"),
                    "Long heavy work like games and exports runs slower, and the laptop stays cooler and quieter. This only ever \
                     lowers the limit. Choose Off to return to the laptop's own.",
                    "Limit power", task,
                )
            };
            let note = format!("For long heavy work in {name}.");
            all.push(pick("Power limit", &note, &["Off", "45 W", "35 W", "25 W"], Some(now), does).wait(self.waits("set_power_cap")));
        }
        if !s.curves_supported {
            return all;
        }
        all.push(head(&format!("Fans in {name}")));
        match &self.curves {
            Got::Here(c) => {
                let does = |i| Plan::Edit(Edit::Fans(i));
                all.push(pick("", "", &["Both fans", "Processor", "Graphics"], Some(self.fans), does));
                let chart = Chart::new(c.clone(), self.speeds, self.active(), s.cpu_temp);
                all.push(list::chart(chart, |i, to, _| Plan::Edit(Edit::Point(i, to))));
                all.push(self.apply_fans(mode, c.cpu.custom.is_some() || c.gpu.custom.is_some()));
                all.push(text(
                    "Drag a point. Orange is the processor fan, blue the graphics fan, and the dashed line is how they \
                     came. The grey area would let the laptop get too hot, so points stop there.",
                ));
            }
            Got::Failed(why) => all.push(text(why).trouble()),
            _ => all.push(text("Reading the fan curves\u{2026}")),
        }
        all
    }

    fn apply_fans(&self, mode: u32, custom: bool) -> Item {
        let name = mode_name(mode);
        let edited = self.edited();
        let (mut undo, mut apply) = (button(if edited { "Discard" } else { "Reset" }), button("Apply"));
        undo.off = !edited && !custom;
        apply.off = !edited;
        apply.on = edited;
        let [cpu, gpu] = self.speeds;
        let does = move |i| match (i, edited) {
            (0, true) => Plan::Edit(Edit::Discard),
            (0, false) => Plan::Run(run("reset_fan_curve", json!({"mode": mode}), "", format!("{name} uses its own fan curve again."))),
            _ => ask(
                format!("Use this fan curve in {name}?"),
                "The fans follow it in this mode until you reset it. A quieter curve lets the laptop run hotter. The \
                 processor slows itself down before it overheats.",
                "Apply",
                run(
                    "set_fan_curve", json!({"mode": mode, "cpu": cpu, "gpu": gpu, "confirmed": true}),
                    "Applying the fan curve\u{2026}", format!("Your fan curve is on in {name}."),
                ),
            ),
        };
        let what = if edited { "Not applied yet" } else if custom { "Your own curve" } else { "Original curve" };
        buttons(what, "", vec![undo, apply], does).wait(self.waits("set_fan_curve"))
    }

    fn system(&self) -> Vec<Item> {
        let s = &self.state;
        let mut all = vec![];
        if let Some(muted) = s.mic_muted {
            all.push(head("Sound"));
            all.push(switch("Microphone", if s.keyboard_supported { "The same as the M3 key, for every app." } else { "For every app." }, !muted, |on| {
                Plan::Run(run("set_mic_muted", json!({"on": !on}), "", ""))
            }));
        }
        if s.battery.is_some() {
            all.push(head("On battery and plugged in"));
        }
        if let Some(d) = s.display.as_ref().filter(|d| d.rates.len() > 1 && s.battery.is_some()) {
            let (low, high) = (d.rates[0], d.rates[d.rates.len() - 1]);
            let note = format!("{low} Hz on battery, {high} Hz plugged in.");
            all.push(switch("Refresh rate follows power", &note, s.auto_hz, |on| {
                let text = if on { "Changing refresh rate\u{2026} screen may blink" } else { "" };
                Plan::Run(run("set_auto_hz", json!({"on": on}), text, ""))
            }));
        }
        if let Some(gpu) = s.gpu.filter(|_| !s.gpu_lacks[Gpu::Eco as usize]) {
            let leaves = s.ac == Some(false) && gpu == Gpu::Standard;
            let note = "Offers Eco when you unplug, and asks each time. Comes back on when you plug in.";
            all.push(switch("Graphics card off on battery", note, s.auto_gpu, move |on| {
                if !on {
                    return Plan::Run(run("set_auto_gpu", json!({"on": false, "confirmed": false}), "", ""));
                }
                if gpu == Gpu::Ultimate {
                    return Plan::Refuse("Switch graphics to Standard and restart first.".into());
                }
                let text = if leaves { "Turning off the graphics card\u{2026} up to 20 s" } else { "" };
                ask(
                    "Turn the graphics card off on battery?",
                    "When you unplug, Skylight Control offers to switch to Eco and asks each time. When you plug in, it turns the \
                     graphics card back on. Apps using it may close when it turns off.",
                    "Turn on", run("set_auto_gpu", json!({"on": true, "confirmed": true}), text, ""),
                )
            }));
        }
        if s.mode_supported {
            all.push(text("The mode is remembered separately for battery and plugged in."));
        }
        self.services(&mut all);
        all
    }

    fn services(&self, all: &mut Vec<Item>) {
        let services = match &self.services {
            Got::Here(s) if s.is_empty() => return,
            Got::Here(s) => s,
            Got::Failed(why) => return all.extend([head("Background services"), text(why).trouble()]),
            _ => return all.extend([head("Background services"), text("Looking for them\u{2026}")]),
        };
        let deaf = matches!(&self.keys, Got::Here(k) if k.listener == "unavailable");
        let count = services.iter().filter(|s| s.state == "Running").count();
        all.push(head(&format!("Background services \u{b7} {count} running")));
        for s in services {
            let on = s.state == "Running";
            let waits = self.busy.iter().any(|b| b.name == "change_service" && b.args["id"] == json!(s.id));
            let (id, title) = (s.id.clone(), s.title.clone());
            let change = move |action: &str, text: &str, done: String| {
                run("change_service", json!({"id": id, "action": action, "confirmed": true}), text, done)
            };
            if s.replaces.is_some() {
                let note = if on { "ASUS answers them too" } else { "Only this app answers" };
                let mut b = button(if on { "Use this app" } else { "Restore ASUS" });
                b.off = on && deaf;
                all.push(buttons("Laptop keys and popups", note, vec![b], move |_| if on {
                    ask(
                        "Use only this app for the laptop keys?",
                        "Skylight Control shows the microphone, keyboard, fan and charger popups. Windows will ask to stop ASUS \
                         Optimization and set it to Manual. Keep Skylight Control running for these keys. Some ASUS shortcuts, like \
                         the touchpad switch, may stop working. You can restore ASUS here.",
                        "Use this app",
                        change("replace", "Approve the Windows question\u{2026}", "Skylight Control now handles your laptop keys.".into()),
                    )
                } else {
                    ask(
                        "Restore the ASUS keys and popups?",
                        "Windows will ask to start ASUS Optimization again and set it to Automatic. Its popups may appear next \
                         to those of Skylight Control.",
                        "Restore ASUS", change("restore", "Approve the Windows question\u{2026}", format!("{title} is back.")),
                    )
                }).wait(waits));
                continue;
            }
            let state = if on { "Running" } else { &s.state };
            if !s.manageable {
                all.push(fact(&s.title, format!("{state} \u{b7} protected")));
                continue;
            }
            let body = format!(
                "{} Windows will ask for administrator approval. The startup setting stays, so it is back after a restart.",
                s.consequence,
            );
            all.push(buttons(&s.title, state, vec![button(if on { "Stop" } else { "Start" })], move |_| {
                let (verb, text) = if on { ("stop", "Stopping it\u{2026}") } else { ("start", "Starting it\u{2026}") };
                let done = format!("{title} {}.", if on { "stopped" } else { "started" });
                ask(
                    format!("{} {title}?", if on { "Stop" } else { "Start" }), body.clone(), if on { "Stop" } else { "Start" },
                    change(verb, text, done),
                )
            }).wait(waits));
        }
    }

    fn info(&self) -> Vec<Item> {
        let s = &self.state;
        let mut all = vec![];
        if let Some(level) = s.battery {
            let how = match (s.power.as_ref().is_some_and(|p| p.charging), s.ac) {
                (true, _) => "charging",
                (_, Some(true)) => "plugged in",
                _ => "on battery",
            };
            all.extend([head("Battery"), fact("Level", format!("{level}% \u{b7} {how}"))]);
            if let Some(p) = &s.power {
                if let Some(health) = p.health {
                    let note = "How much it still holds compared with when it was new. Below about 80% it runs noticeably shorter.";
                    all.push(fact("Health", format!("{health}%")).note(note));
                }
                if let Some(full) = p.full_mwh {
                    let new = p.design_mwh.map_or(String::new(), |d| format!(" of {}", wh(d)));
                    all.push(fact("Capacity", wh(full) + &new));
                }
                if let Some(rate) = p.rate_mw.filter(|r| *r != 0) {
                    all.push(fact(if rate > 0 { "Charging at" } else { "Drawing" }, format!("{:.1} W", rate.abs() as f32 / 1000.0)));
                }
                if let Some(cycles) = p.cycles {
                    all.push(fact("Charge cycles", cycles.to_string()));
                }
            }
        }
        all.extend([head(if s.battery.is_some() { "This laptop" } else { "This computer" }), fact("Model", s.model.clone())]);
        if let Some(bios) = &s.bios {
            let from = s.bios_date.as_deref().and_then(month).map_or(String::new(), |m| format!(" \u{b7} {m}"));
            all.push(fact("BIOS", format!("{bios}{from}")));
        }
        if s.own || s.driver.is_some() {
            all.push(fact("Firmware", if s.own { "Connected" } else { "Not connected" }));
        }
        if s.offer.is_some() {
            let does = |_| Plan::Run(run("set_up_helper", json!({}), "Approve the Windows question\u{2026}", ""));
            let note = "Its firmware only listens to an administrator, so Windows asks for permission, once.";
            all.push(buttons("Laptop controls", note, vec![button("Set up")], does).wait(self.waits("set_up_helper")));
        }
        if let Some(gpu) = s.gpu {
            let later = if s.gpu_restart_pending { " after a restart" } else { "" };
            all.push(fact("Graphics", format!("{gpu:?}{later}")));
        }
        if let Some(d) = &s.display {
            let rates: Vec<_> = d.rates.iter().map(u32::to_string).collect();
            all.push(fact("Built-in screen", format!("{} Hz of {}", d.hz, rates.join(" / "))));
        }
        if let Some(code) = &s.model_code {
            let open = |i| {
                let page = if i == 0 { "bios" } else { "drivers" };
                Plan::Run(run("open_support", json!({"page": page}), "", ""))
            };
            let note = format!("The manufacturer's own pages for {code}.");
            all.push(buttons("Official downloads", &note, vec![button("BIOS"), button("Drivers")], open));
        }
        if let Some(maker) = &s.support {
            let open = |_| Plan::Run(run("open_support", json!({"page": "maker"}), "", ""));
            all.push(buttons("BIOS and drivers", &format!("The support page of {maker}."), vec![button("Open")], open));
        }
        let degrees = |t: Option<u32>, or: &str| t.map_or(or.to_string(), |t| format!("{t} \u{b0}C"));
        if !s.sensors {
            let known = [
                s.load.map(|l| fact("Processor", format!("{l}% busy"))), s.memory.map(|m| fact("Memory", format!("{m}% used"))),
                s.gpu_temp.map(|t| fact("Graphics card", degrees(Some(t), ""))), s.gpu_fan.map(|f| fact("Graphics fan", format!("{f} rpm"))),
            ];
            all.push(head("Right now"));
            all.extend(known.into_iter().flatten());
            return all;
        }
        let turns = |f: Option<u32>| f.map_or("\u{2014}".to_string(), |f| format!("{f} rpm"));
        let off = if s.gpu == Some(Gpu::Eco) { "Off" } else { "Idle" };
        all.extend([
            head("Sensors"), fact("Processor", degrees(s.cpu_temp, "\u{2014}")), fact("Graphics card", degrees(s.gpu_temp, off)),
            fact("Processor fan", turns(s.cpu_fan)), fact("Graphics fan", turns(s.gpu_fan)),
        ]);
        all
    }

    fn settings(&self) -> Vec<Item> {
        let look = self.look;
        let words = match (look.black * 100.0).round() as u32 {
            0 => "Clear glass".to_string(),
            100 => "Black".to_string(),
            v => format!("{v}% black"),
        };
        let mut all = vec![
            head("Look"),
            slide("Glass to black", look.black, &words, |v, end| Plan::Edit(Edit::Black(v, end))),
            switch(
                "Visible in screenshots", "The glass then stays as it was when it opened.",
                look.seen, |on| Plan::Edit(Edit::Seen(on)),
            ),
            head("General"),
        ];
        // Skylight does that for its plugins.
        if !control_core::skylight::guest() {
            all.push(switch("Run on startup", "Opens the panel when you sign in.", self.state.autostart, |on| {
                Plan::Run(run("set_autostart", json!({"on": on}), "", ""))
            }));
        }
        all.push(switch("Tell me when something connects", "With its name and battery.", self.state.greet, |on| {
            Plan::Run(run("set_greet", json!({"on": on}), "", ""))
        }));
        if let Some(on) = self.state.skylight {
            all.push(switch("Show in Skylight", "Then switch it on in Skylight\u{2019}s settings, under Plugins.", on, |on| {
                Plan::Run(run("set_skylight", json!({"on": on}), "", ""))
            }));
        }
        all.push(head("Keys"));
        match &self.keys {
            Got::Here(k) => {
                let state = match k.listener.as_str() {
                    "listening" => "Ready",
                    "working" => "Working",
                    "unavailable" => "Unavailable",
                    _ => "Starting\u{2026}",
                };
                let lost = k.listener == "unavailable";
                let what = if lost { &k.detail } else { "M4 shows or hides the panel. Fn+F5 goes through Balanced, Turbo and Silent." };
                let laptop = fact("Laptop keys", state).note(what);
                if k.listener != "none" {
                    all.push(if lost { laptop.trouble() } else { laptop });
                }
                all.extend(k.shortcuts.iter().map(|b| keys(&b.action, &b.keys, b.ok)));
            }
            Got::Failed(why) => all.push(text(why).trouble()),
            _ => all.push(text("Looking\u{2026}")),
        }
        all
    }

    fn lighting(&self) -> Vec<Item> {
        let l = self.light.or(self.state.lighting).unwrap_or(Lighting { effect: 0, color: [255; 3], speed: 1 });
        let effects = ["Static", "Breathe", "Cycle", "Rainbow"];
        debug_assert_eq!(effects.len(), EFFECTS.len());
        let what = ["One steady colour.", "The colour fades in and out.", "Goes through every colour.", "A rainbow moves across the keys."];
        let change = |l: Lighting, end| Plan::Edit(Edit::Light(l, end));
        let mut all = vec![
            head("Effect"),
            pick("", what[l.effect.min(3) as usize], &effects, Some(l.effect as usize), move |i| {
                change(Lighting { effect: i as u8, ..l }, true)
            }),
        ];
        if l.effect <= 1 {
            let chosen = COLOURS.iter().position(|c| *c == l.color);
            all.push(head("Colour"));
            all.push(dots("", &COLOURS, chosen, move |i| change(Lighting { color: COLOURS[i], ..l }, true)));
            let own = if chosen.is_some() { "" } else { "In use" };
            all.push(list::hue("Any colour", hue_of(l.color), own, move |v, end| {
                // Both ends are red. Stop before it starts again.
                change(Lighting { color: hue(v * 0.999), ..l }, end)
            }));
        }
        if l.effect != 0 {
            all.push(head("Speed"));
            all.push(pick("", "", &["Slow", "Medium", "Fast"], Some(l.speed as usize), move |i| {
                change(Lighting { speed: i as u8, ..l }, true)
            }));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use control_core::fans::{Fan, GRID};

    fn curves(mode: u32) -> Curves {
        let fan = |factory| Fan { factory, min: [0, 0, 0, 0, 15, 31, 31, 31], custom: None };
        Curves { mode, grid: GRID, cpu: fan([10, 13, 15, 18, 31, 54, 54, 54]), gpu: fan([10, 13, 15, 18, 31, 50, 50, 50]) }
    }
    fn desk() -> Desk {
        let mut d = Desk::new(Look { black: 0.5, seen: false });
        d.open(Subject::Details);
        d.set(State { mode: Some(0), mode_supported: true, curves_supported: true, own: true, sensors: true, power_cap_supported: true, ..Default::default() });
        d
    }

    #[test]
    fn a_curve_never_falls_and_never_gets_too_slow() {
        let mut s = [10, 13, 15, 18, 31, 54, 54, 54];
        let min = [0, 0, 0, 0, 15, 31, 31, 31];
        bend(&mut s, &min, 4, 70.4);
        assert_eq!(s, [10, 13, 15, 18, 70, 70, 70, 70]);
        bend(&mut s, &min, 6, 0.0);
        assert_eq!(s, [10, 13, 15, 18, 31, 31, 31, 70]);
        bend(&mut s, &min, 0, 300.0);
        assert_eq!(s, [100; 8]);
    }

    #[test]
    fn curves_are_read_once_for_each_mode_and_edits_wait() {
        let mut d = desk();
        assert_eq!(d.wants(), [("fan_curves", json!({"mode": 0}))]);
        assert!(d.wants().is_empty(), "already asked");
        d.got("fan_curves", &Value::Null, serde_json::to_value(curves(0)).map_err(|_| String::new()));
        assert!(!d.edited());
        d.edit(Edit::Fans(1));
        d.edit(Edit::Point(5, 80.0));
        assert!(d.edited());
        assert_eq!((d.speeds[0][5], d.speeds[1][5]), (80, 50));
        d.edit(Edit::Discard);
        assert!(!d.edited());
        // Another mode has other curves, and a late answer about the old one does not count.
        d.set(State { mode: Some(1), ..d.state.clone() });
        assert_eq!(d.wants().len(), 1);
        d.got("fan_curves", &Value::Null, serde_json::to_value(curves(0)).map_err(|_| String::new()));
        assert_eq!(d.wants(), [("fan_curves", json!({"mode": 1}))]);
    }

    #[test]
    fn a_computer_without_its_own_firmware_shows_only_what_works() {
        let mut d = desk();
        d.set(State { mode: Some(0), mode_supported: true, boost: Some(true), support: Some("Lenovo".into()), load: Some(3), ..Default::default() });
        assert!(d.wants().is_empty(), "it has no curves to ask for");
        for (tab, name) in TABS.iter().enumerate() {
            d.turn(tab);
            assert!(tab == 1 || !d.page().items.is_empty(), "{name}");
        }
    }

    #[test]
    fn every_page_can_be_shown_with_and_without_facts() {
        for full in [false, true] {
            let mut d = desk();
            if full {
                d.got("fan_curves", &Value::Null, serde_json::to_value(curves(0)).map_err(|_| String::new()));
                d.got("hotkey_status", &Value::Null, Ok(json!({"listener": "listening", "detail": "", "shortcuts": [{"keys": "Ctrl+Shift+F5", "action": "Next", "ok": true}]})));
                d.got("list_services", &Value::Null, Ok(json!([
                    {"id": "A", "title": "A", "state": "Running", "startMode": "Auto", "consequence": "c", "manageable": true, "replaces": null},
                    {"id": "B", "title": "B", "state": "Running", "startMode": "Auto", "consequence": "c", "manageable": false, "replaces": "M3"},
                ])));
            }
            for tab in 0..TABS.len() {
                d.turn(tab);
                assert!(!d.page().items.is_empty());
            }
            for other in [Subject::Lighting, Subject::Updates, Subject::Devices] {
                d.open(other);
                assert!(!d.page().items.is_empty());
            }
        }
    }

    #[test]
    fn colours_and_dates() {
        assert_eq!((hue(0.0), hue(1.0 / 3.0), hue(2.0 / 3.0)), ([255, 0, 0], [0, 255, 0], [0, 0, 255]));
        for at in [0.05, 0.3, 0.55, 0.9] {
            assert!((hue_of(hue(at)) - at).abs() < 0.01, "{at}");
        }
        assert_eq!(month("08/13/2024").as_deref(), Some("Aug 2024"));
        assert_eq!(month("2024"), None);
        assert_eq!(month("00/13/2024"), None);
    }
}
