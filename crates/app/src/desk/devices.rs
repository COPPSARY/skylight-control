//! Mice, keyboards and, on pages of their own, what makes sound. What is changed stays a draft until it is saved to the device.
use super::sound::{self, Sound};
use super::{hue, hue_of, index, run, waits, Edit, Got, COLOURS};
use crate::control::{Plan, Task};
use crate::view::board::{self, Face};
use crate::view::list::{self, button, buttons, chips, dots, fact, go, head, pick, slide, switch, text, Item};
use crate::view::panel::Level;
use control_core::settings::Rules;
use control_glass::icons::{self, Icon};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// What this very model can be set to.
#[derive(Clone, Debug, Deserialize)]
struct Limits {
    /// Lowest, highest and one step.
    dpi: [u32; 3],
    /// How many speeds it may hold to switch between.
    stages: Vec<u8>,
    rates: Vec<u16>,
    effects: Vec<String>,
    /// The maker's own program: its page and its name.
    tool: Option<(String, String)>,
    /// For one whose keys can all be changed: how many layers, where its keys are in eighths of
    /// one, and what they can do.
    layers: u8,
    keys: Vec<[u16; 4]>,
    actions: Vec<(String, Vec<String>)>,
    /// Those that can do something else.
    buttons: Vec<String>,
    more: Vec<Choice>,
}
/// One more thing that can be set: one of some names, or a number.
#[derive(Clone, Debug, Deserialize)]
struct Choice {
    id: String,
    name: String,
    note: String,
    names: Vec<String>,
    /// Lowest, highest and one step.
    range: [i32; 3],
    unit: String,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accessory {
    id: String,
    model: String,
    kind: String,
    connection: String,
    battery: Option<u8>,
    charging: bool,
    capabilities: Vec<String>,
    limits: Limits,
    profiles: u8,
    rules: Rules,
    error: Option<String>,
}
impl Accessory {
    fn has(&self, what: &str) -> bool {
        self.capabilities.iter().any(|c| c == what)
    }
    fn mouse(&self) -> bool {
        self.kind == "mouse"
    }
    fn icon(&self) -> &'static Icon {
        match self.kind.as_str() {
            "mouse" => &icons::MOUSE,
            "keyboard" => &icons::KEYBOARD,
            "headset" => &icons::HEADPHONES,
            "controller" => &icons::GAMEPAD,
            "other" => &icons::PLUG,
            _ => &icons::SUN,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Light {
    effect: String,
    color: [u8; 3],
    speed: u8,
    brightness: u8,
    keys: Vec<[u8; 3]>,
}
impl Default for Light {
    fn default() -> Self {
        Self { effect: "Static".into(), color: [74, 164, 255], speed: 1, brightness: 75, keys: vec![] }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Mouse {
    dpi: Vec<u32>,
    /// Counts from one.
    active: u8,
    polling: u16,
    lift: u8,
    snapping: bool,
}
/// Everything that is stored on the device.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    profile: u8,
    sleep: u8,
    low: Option<u8>,
    light: Option<Light>,
    mouse: Option<Mouse>,
    bindings: BTreeMap<String, String>,
    oled: Option<bool>,
    oled_brightness: Option<u8>,
    animation: Option<u8>,
    #[serde(default)]
    more: BTreeMap<String, i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Open(String),
    Back,
    Draft(Box<Profile>),
    Cancel,
    Again,
    /// Which of the two directions of a mouse.
    Axis(usize),
    /// The button to give something else to do.
    Button(String),
    Key(usize),
    /// What the keys do while another one is held.
    Layer(usize),
    Clear,
    Rules(String, Rules),
    Sound(sound::Step),
}

const DPI: [u32; 4] = [400, 800, 1600, 3200];
const MEDIA: [&str; 6] = ["Play / pause", "Mute", "Volume up", "Volume down", "Next track", "Previous track"];
/// Of a device that takes settings and never says which it has.
const FORGETFUL: &str = "It cannot tell how it is set. This is what was last saved here, or else how it came from the factory.";
const EXTRA: [&str; 4] = ["F13", "F14", "F15", "F16"];
const SHORT: [&str; 6] = ["Ctrl+C", "Ctrl+V", "Ctrl+Z", "Ctrl+A", "Ctrl+S", "Ctrl+X"];
const SLEEP: [u8; 6] = [1, 2, 3, 5, 10, 0];
const OLED: [u8; 5] = [0, 25, 50, 75, 100];
/// Not a key one can give something else to do.
const FN: &str = "Fn";

#[derive(Default)]
pub struct Devices {
    all: Got<Vec<Accessory>>,
    at: Option<String>,
    /// What the device has now, and what the user made of it.
    base: Got<Profile>,
    draft: Option<Profile>,
    edited: bool,
    /// Drafts of other devices, until someone comes back to them.
    kept: BTreeMap<String, Profile>,
    /// What is known about the devices may be wrong.
    stale: bool,
    axis: usize,
    button: Option<String>,
    keys: Vec<usize>,
    layer: usize,
    pub sound: Sound,
}

/// Changes a copy of the draft.
#[derive(Clone)]
struct Draft(Profile);
impl Draft {
    fn with(&self, change: impl FnOnce(&mut Profile)) -> Plan {
        let mut new = self.0.clone();
        change(&mut new);
        Plan::Edit(Edit::Device(Step::Draft(Box::new(new))))
    }
    fn to<T: 'static>(&self, change: fn(&mut Profile, T)) -> impl Fn(T) -> Plan + 'static {
        let me = self.clone();
        move |v| me.with(|c| change(c, v))
    }
    fn light(&self, change: impl FnOnce(&mut Light)) -> Plan {
        self.with(|c| change(c.light.get_or_insert_with(Light::default)))
    }
    fn mouse(&self, change: impl FnOnce(&mut Mouse)) -> Plan {
        self.with(|c| if let Some(m) = &mut c.mouse { change(m) })
    }
}

/// Closer together where it is slow.
fn dpi_at(part: f32, [least, most, step]: [u32; 3]) -> u32 {
    let v = least as f32 * (most as f32 / least as f32).powf(part.clamp(0.0, 1.0));
    ((v / step as f32).round() as u32 * step).clamp(least, most)
}
fn part_of(dpi: u32, [least, most, _]: [u32; 3]) -> f32 {
    ((dpi.max(least) as f32 / least as f32).ln() / (most as f32 / least as f32).ln()).clamp(0.0, 1.0)
}

fn colour(now: [u8; 3], set: impl Fn([u8; 3], bool) -> Plan + Clone + 'static) -> [Item; 2] {
    let chosen = COLOURS.iter().position(|c| *c == now);
    let own = if chosen.is_some() { "" } else { "In use" };
    let any = set.clone();
    [
        dots("", &COLOURS, chosen, move |i| set(COLOURS[i], true)),
        // Both ends are red. Stop before it starts again.
        list::hue("Any colour", hue_of(now), own, move |v, end| any(hue(v * 0.999), end)),
    ]
}

impl Devices {
    pub fn open(&mut self) {
        if let (true, Some(id), Some(draft)) = (self.edited, self.at.take(), self.draft.take()) {
            self.kept.insert(id, draft);
        }
        self.sound.open();
        *self = Self {
            all: std::mem::take(&mut self.all), kept: std::mem::take(&mut self.kept), sound: std::mem::take(&mut self.sound),
            ..Default::default()
        };
    }
    fn device(&self) -> Option<&Accessory> {
        let id = self.at.as_ref()?;
        self.list().iter().find(|d| d.id == *id)
    }
    fn list(&self) -> &[Accessory] {
        match &self.all {
            Got::Here(all) => all,
            _ => &[],
        }
    }
    pub fn knows(&self, id: &str) -> bool {
        self.list().iter().any(|d| d.id == id)
    }
    pub fn batteries(&self) -> impl Iterator<Item = Level> + '_ {
        self.list().iter().filter_map(|d| Some(Level {
            id: d.id.clone(), name: d.model.clone(), icon: d.icon(), level: d.battery?, charging: d.charging,
        }))
    }
    pub fn count(&self) -> usize {
        self.list().len() + self.sound.count()
    }
    /// Compares the draft with what is on the device, as far as that is known.
    fn compare(&mut self) {
        self.edited = match &self.base {
            Got::Here(b) => self.draft.as_ref().is_some_and(|d| d != b),
            _ => self.draft.is_some(),
        };
    }
    fn reset(&mut self) {
        self.draft = match &self.base {
            Got::Here(b) => Some(b.clone()),
            _ => None,
        };
        self.edited = false;
    }

    pub fn wants(&mut self, all: &mut Vec<(&'static str, Value)>) {
        if self.all.ask() || std::mem::take(&mut self.stale) {
            all.push(("list_devices", Value::Null));
        }
        if let Some(d) = self.device().filter(|d| !d.capabilities.is_empty()) {
            let id = json!({"id": d.id});
            if self.base.ask() {
                all.push(("read_device", id));
            }
        }
    }

    pub fn got(&mut self, name: &str, args: &Value, value: Result<Value, String>) {
        let here = self.at.as_ref().is_some_and(|at| args["id"] == json!(at));
        match name {
            "list_devices" => {
                let before = self.device().is_some_and(|d| !d.capabilities.is_empty());
                self.all.take(value);
                // It is back, and may have been changed elsewhere.
                if !before && self.device().is_some() {
                    self.base = Got::Nothing;
                }
            }
            "read_device" if here => {
                self.base.take(value);
                match (&self.base, self.edited) {
                    (Got::Here(_), true) => self.compare(),
                    (Got::Here(_), false) => self.reset(),
                    _ => {}
                }
            }
            "apply_device" if here => match value {
                Ok(new) => {
                    self.base.take(Ok(new));
                    self.reset();
                    self.keys.clear();
                }
                // Some of it may have arrived. The draft stays for another try.
                Err(_) => self.base = Got::Nothing,
            },
            "load_profile" if here => {
                if let Some(p) = value.ok().and_then(|v| serde_json::from_value(v).ok()) {
                    self.draft = Some(p);
                    self.compare();
                }
            }
            // They are shown already.
            "set_device_rules" => self.stale |= value.is_err(),
            _ => {}
        }
    }

    /// Something else changed what is on it.
    pub fn changed(&mut self, id: &Value, busy: &[Task]) {
        let here = self.at.as_ref().is_some_and(|at| *id == json!(at));
        if here && !self.edited && !waits(busy, "apply_device") {
            self.base = Got::Nothing;
        }
    }

    pub fn edit(&mut self, s: Step, busy: &[Task]) -> Plan {
        match s {
            Step::Sound(s) => return self.sound.edit(s, busy),
            Step::Back if self.sound.place().is_some() => return self.sound.edit(sound::Step::Back, busy),
            Step::Open(id) => {
                self.open();
                self.draft = self.kept.remove(&id);
                self.edited = self.draft.is_some();
                self.at = Some(id);
            }
            Step::Rules(id, rules) => {
                if let Got::Here(all) = &mut self.all {
                    all.iter_mut().filter(|d| d.id == id).for_each(|d| d.rules = rules.clone());
                }
                return Plan::Run(run("set_device_rules", json!({"id": id, "rules": rules}), "", ""));
            }
            Step::Back if self.button.is_some() => self.button = None,
            Step::Back => self.open(),
            Step::Draft(p) => {
                self.draft = Some(*p);
                self.compare();
            }
            Step::Cancel => {
                self.reset();
                self.keys.clear();
            }
            Step::Again => self.base = Got::Nothing,
            Step::Axis(i) => self.axis = i,
            Step::Button(b) => self.button = Some(b),
            Step::Key(i) => match index(&self.keys, &i) {
                Some(at) => drop(self.keys.remove(at)),
                None => self.keys.push(i),
            },
            Step::Layer(i) => self.layer = i,
            Step::Clear => self.keys.clear(),
        }
        Plan::Nothing
    }

    pub fn deep(&self) -> bool {
        self.at.is_some() || self.sound.place().is_some()
    }
    /// Tells this page from the others.
    pub fn place(&self) -> (Option<String>, Option<String>) {
        (self.at.as_ref().or(self.sound.place()).cloned(), self.button.clone())
    }
    pub fn title(&self) -> String {
        match (&self.button, self.device()) {
            (Some(b), _) => b.clone(),
            (_, Some(d)) => d.model.clone(),
            _ => self.sound.title(),
        }
    }
    pub fn tabs(&self) -> Vec<&'static str> {
        if self.at.is_none() {
            return self.sound.tabs().to_vec();
        }
        let Some(d) = self.device().filter(|d| self.button.is_none() && self.draft.is_some() && !d.capabilities.is_empty()) else {
            return vec![];
        };
        [
            ("Speed", d.has("dpi") || d.has("polling")),
            ("Light", d.has("lighting")),
            ("Power", d.has("sleep")),
            ("Profile", d.has("profiles")),
            ("Buttons", !d.limits.buttons.is_empty()),
            ("Keys", (d.has("mapping") && !d.mouse()) || d.has("keymap")),
            ("Options", !d.limits.more.is_empty()),
            ("More", !d.has("sleep") || !d.has("profiles")),
        ]
        .into_iter()
        .filter_map(|(name, has)| has.then_some(name))
        .collect()
    }

    /// Stays below the page while something is not saved yet.
    pub fn foot(&self, busy: &[Task]) -> Option<Item> {
        if self.at.is_none() {
            return self.sound.foot(busy);
        }
        let (d, draft) = (self.device()?, self.draft.as_ref()?);
        let saving = waits(busy, "apply_device");
        if !self.edited && !saving {
            return None;
        }
        let Got::Here(base) = &self.base else { return None };
        let mut save = button("Save");
        save.on = !saving;
        let task = run(
            "apply_device", json!({"id": d.id, "config": draft, "base": base}), format!("Saving to {}\u{2026}", d.model),
            format!("Saved to {}.", d.model),
        );
        let mut cancel = button("Cancel");
        cancel.off = saving;
        let does = move |i| if i == 0 { Plan::Edit(Edit::Device(Step::Cancel)) } else { Plan::Run(task.clone()) };
        Some(buttons(if saving { "Saving\u{2026}" } else { "Not saved yet" }, "", vec![cancel, save], does).wait(saving))
    }

    pub fn items(&self, tab: usize, busy: &[Task]) -> Vec<Item> {
        if self.sound.place().is_some() {
            return self.sound.items(tab);
        }
        if self.at.is_none() {
            return self.front();
        }
        let Some(d) = self.device() else {
            return vec![text("Disconnected. It comes back here as soon as it is connected again.")];
        };
        if d.capabilities.is_empty() {
            return vec![text(d.error.as_deref().unwrap_or("It cannot be set up over this connection. Try its cable."))];
        }
        let again = || buttons("", "", vec![button("Try again")], |_| Plan::Edit(Edit::Device(Step::Again)));
        let Some(c) = &self.draft else {
            return match &self.base {
                Got::Failed(why) => vec![text(why).trouble(), again()],
                _ => vec![text("Reading the device\u{2026}")],
            };
        };
        let me = Draft(c.clone());
        if let Some(b) = &self.button {
            return self.button(d, b, c, &me);
        }
        let mut all = vec![];
        if let Got::Failed(why) = &self.base {
            all.extend([text(why).trouble(), again()]);
        }
        all.extend(d.error.as_ref().map(|why| text(why).trouble()));
        match self.tabs().get(tab).copied().unwrap_or("") {
            "Speed" => self.speed(d, c, &me, &mut all),
            "Light" => self.light(d, c, &me, busy, &mut all),
            "Power" => self.power(d, c, &me, busy, &mut all),
            "Profile" => self.profile(d, c, busy, &mut all),
            "Buttons" => {
                if d.has("remembered") {
                    all.push(text(FORGETFUL));
                }
                all.push(head("What the buttons do"));
                for b in &d.limits.buttons {
                    let does = c.bindings.get(b).map_or("Default", String::as_str);
                    // What only the maker's program can tell.
                    let does = does.split(' ').next().filter(|w| *w == "Other" || *w == "Macro").unwrap_or(does);
                    let to = b.clone();
                    all.push(go(b, "", does, None, move || Plan::Edit(Edit::Device(Step::Button(to.clone())))));
                }
                all.push(text("One button always stays the left click."));
            }
            "Options" => {
                if d.has("remembered") {
                    all.push(text("It cannot tell how it is set. Only what was chosen here is marked."));
                }
                Self::options(d, c, &me, &mut all);
            }
            "Keys" if d.has("keymap") => self.keymap(d, c, &me, &mut all),
            "Keys" => self.keys(c, &me, &mut all),
            _ => self.more(d, busy, &mut all),
        }
        all
    }

    fn front(&self) -> Vec<Item> {
        let open = |i: usize| {
            let page = ["bluetooth", "sound"][i];
            Plan::Run(run("open_support", json!({"page": page}), "", ""))
        };
        let mut all = vec![];
        let (sets, others) = self.sound.rows();
        match &self.all {
            Got::Here(d) if d.is_empty() && sets.is_empty() && self.sound.known() => {
                all.push(text("Connect a mouse, a keyboard or a headset and it shows up here by itself."));
            }
            Got::Here(devices) => {
                for d in devices {
                    let level = d.battery.map_or(String::new(), |b| format!("{b}%"));
                    let kept = self.kept.contains_key(&d.id);
                    let how = if kept {
                        "Has changes that are not saved yet".into()
                    } else if d.charging { format!("{} \u{b7} charging", d.connection) } else { d.connection.clone() };
                    let id = d.id.clone();
                    all.push(go(&d.model, &how, &level, None, move || Plan::Edit(Edit::Device(Step::Open(id.clone())))).icon(d.icon()));
                }
            }
            Got::Failed(why) => all.push(text(why).trouble()),
            _ => all.push(text("Looking\u{2026}")),
        }
        all.extend(sets);
        all.extend(self.sound.trouble().map(|why| text(why).trouble()));
        if !others.is_empty() {
            all.push(head("Sound"));
            all.extend(others);
        }
        all.extend([head("Windows settings"), buttons("", "", vec![button("Bluetooth"), button("Sound")], open)]);
        all
    }

    fn sensitivity(&self, d: &Accessory, m: &Mouse, me: &Draft, all: &mut Vec<Item>) {
        let (range, axes) = (d.limits.dpi, d.has("axes"));
        let [least, most, step] = range;
        // Which of the numbers the slider moves.
        let which: Vec<usize> = match (axes, self.axis) {
            (true, 0) => vec![0, 1],
            (true, i) => vec![i - 1],
            _ => vec![(m.active.max(1) as usize - 1).min(m.dpi.len().saturating_sub(1))],
        };
        if axes {
            all.push(pick("", "", &["Both ways", "Sideways", "Up and down"], Some(self.axis), |i| {
                Plan::Edit(Edit::Device(Step::Axis(i)))
            }));
        } else if m.dpi.len() > 1 {
            let labels: Vec<_> = m.dpi.iter().map(u32::to_string).collect();
            let labels: Vec<_> = labels.iter().map(String::as_str).collect();
            let set = me.clone();
            let (title, note) = if d.has("switched") { ("Stage", "The button on the mouse switches between them.") } else { ("Stage in use", "") };
            all.push(pick(title, note, &labels, Some(which[0]), move |i| set.mouse(|m| m.active = i as u8 + 1)));
        }
        let now = m.dpi.get(which[0]).copied().unwrap_or(least);
        let words = if which.iter().any(|i| m.dpi.get(*i) != Some(&now)) { "different".into() } else { format!("{now} DPI") };
        let set = {
            let (me, which) = (me.clone(), which.clone());
            move |to: u32| me.mouse(|m| which.iter().for_each(|i| m.dpi[*i] = to.clamp(least, most)))
        };
        let slow = set.clone();
        all.push(slide("Sensitivity", part_of(now, range), &words, move |v, _| slow(dpi_at(v, range))));
        all.push(buttons("One step", &format!("{step} DPI at a time."), vec![button("\u{2212}"), button("+")], move |i| {
            set(if i == 0 { now.saturating_sub(step) } else { now + step })
        }));
        if d.limits.stages.len() > 1 {
            let set = me.clone();
            let counts: Vec<usize> = d.limits.stages.iter().map(|n| *n as usize).collect();
            let names: Vec<_> = counts.iter().map(usize::to_string).collect();
            let names: Vec<_> = names.iter().map(String::as_str).collect();
            all.push(pick("Stages", "", &names, index(&counts, &m.dpi.len()), move |i| set.mouse(|m| {
                let n = counts[i];
                m.dpi = (0..n).map(|k| m.dpi.get(k).copied().unwrap_or(DPI[k.min(3)])).collect();
                m.active = m.active.min(n as u8);
            })));
        }
    }

    fn speed(&self, d: &Accessory, c: &Profile, me: &Draft, all: &mut Vec<Item>) {
        let Some(m) = &c.mouse else { return all.push(text("Its speed could not be read.")) };
        if d.has("remembered") {
            all.push(text(FORGETFUL));
        }
        if d.has("dpi") {
            self.sensitivity(d, m, me, all);
        }
        if d.has("polling") {
            all.push(head("Sensor"));
            let rates = d.limits.rates.clone();
            let labels: Vec<_> = rates.iter().map(|r| if *r < 1000 { format!("{r} Hz") } else { format!("{} kHz", r / 1000) }).collect();
            let labels: Vec<_> = labels.iter().map(String::as_str).collect();
            let (set, now) = (me.clone(), index(&rates, &m.polling));
            all.push(pick("Polling rate", "", &labels, now, move |i| set.mouse(|m| m.polling = rates[i])));
        }
        if d.has("sensor") {
            let set = me.clone();
            all.push(pick("Lift-off distance", "How high it can be lifted and still move the pointer.", &["Low", "High"], Some(m.lift as usize), move |i| {
                set.mouse(|m| m.lift = i as u8)
            }));
            let set = me.clone();
            all.push(switch("Angle snapping", "Straightens lines that are almost straight.", m.snapping, move |on| {
                set.mouse(|m| m.snapping = on)
            }));
        }
    }

    fn light(&self, d: &Accessory, c: &Profile, me: &Draft, busy: &[Task], all: &mut Vec<Item>) {
        let l = c.light.clone().unwrap_or_default();
        if c.light.is_none() {
            all.push(text("Its colours cannot be read. What you choose here replaces them."));
        }
        // It is only known until something else is chosen.
        let unknown = match &self.base {
            Got::Here(b) => b.light.as_ref().filter(|l| l.effect == "Unchanged").map(|l| l.color),
            _ => None,
        };
        let per_key = !d.mouse() && d.has("perKey");
        if per_key {
            let faces = board::keys().enumerate().map(|(i, key)| Face {
                label: key.into(), chosen: self.keys.contains(&i), changed: false, colour: Some(l.keys.get(i).copied().unwrap_or(l.color)),
            });
            all.push(head("Keys"));
            all.push(list::board(faces.collect(), board::usual(), |i| Plan::Edit(Edit::Device(Step::Key(i)))));
            all.push(self.chosen("Choose keys to colour only those."));
        }
        let mut effects: Vec<&str> = d.limits.effects.iter().map(String::as_str).collect();
        if !l.keys.is_empty() {
            effects.push("Per key");
        }
        effects.extend(unknown.map(|_| "Unchanged"));
        let chosen = effects.iter().position(|e| *e == l.effect);
        let set = me.clone();
        if !d.has("plain") {
            all.push(head("Colour"));
        }
        let (keys, first) = (self.keys.clone(), self.keys.first().and_then(|i| l.keys.get(*i)).copied());
        let some = per_key && !keys.is_empty();
        let dots = colour(first.filter(|_| some).unwrap_or(l.color), {
            let set = me.clone();
            move |to, _| set.light(|l| {
                if !some {
                    l.color = to;
                    // These have no colour of their own.
                    if ["Per key", "Unchanged", "Off", "Cycle", "Wave", "Rainbow", "Tail"].contains(&l.effect.as_str()) {
                        l.effect = "Static".into();
                    }
                    l.keys.clear();
                    return;
                }
                l.effect = "Per key".into();
                l.keys = (0..board::keys().count())
                    .map(|i| if keys.contains(&i) { to } else { l.keys.get(i).copied().unwrap_or(l.color) })
                    .collect();
            })
        });
        all.extend(dots.into_iter().filter(|_| !d.has("plain")));
        let many = effects.len() > 10;
        let mut sliders = vec![];
        // With many effects it would be hard to find below them.
        if d.has("brightness") {
            let set = me.clone();
            sliders.push(slide("Brightness", l.brightness as f32 / 100.0, &format!("{}%", l.brightness), move |v, _| {
                set.light(|l| l.brightness = (v * 100.0).round() as u8)
            }));
        }
        if d.has("speed") {
            let set = me.clone();
            sliders.push(pick("Speed", "", &["Slow", "Medium", "Fast"], Some(l.speed as usize), move |i| set.light(|l| l.speed = i as u8)));
        }
        if many {
            all.push(head("Strength"));
            all.append(&mut sliders);
        }
        let names: Vec<String> = effects.iter().map(|e| e.to_string()).collect();
        // Some only have their brightness here.
        if !d.limits.effects.is_empty() {
            all.push(head("Effect"));
            all.push(chips(&effects, chosen, move |i| set.light(|l| {
                if names[i] != "Per key" {
                    l.keys.clear();
                }
                l.effect = names[i].clone();
                if let (Some(c), "Unchanged") = (unknown, names[i].as_str()) {
                    l.color = c;
                }
            })));
        }
        all.append(&mut sliders);
        if !l.keys.is_empty() {
            all.push(text("Colours of single keys need Skylight Control running. It sets them again whenever the keyboard connects."));
        }
        if d.has("recalled") {
            all.push(text("It does not tell its colour and effect. They are the ones last saved here."));
        }
        if d.has("sync") {
            all.push(head("By itself"));
            all.push(self.rule(d, busy, "Follow the laptop's lighting", "", d.rules.sync, |r, on| r.sync = on));
            if d.has("brightness") {
                all.push(self.rule(d, busy, "Dim while the laptop is on battery", "", d.rules.dim, |r, on| r.dim = on));
            }
        }
    }

    /// How many keys are chosen, and a way to let go of them.
    fn chosen(&self, hint: &str) -> Item {
        let what = match self.keys.len() {
            0 => return list::body(hint),
            1 => "1 key chosen".to_string(),
            n => format!("{n} keys chosen"),
        };
        buttons(&what, "", vec![button("Clear")], |_| Plan::Edit(Edit::Device(Step::Clear)))
    }

    /// Kept by Skylight Control and not on the device, so it applies at once.
    fn rule(&self, d: &Accessory, busy: &[Task], label: &str, note: &str, on: bool, set: fn(&mut Rules, bool)) -> Item {
        let (id, rules) = (d.id.clone(), d.rules.clone());
        let blocked = self.edited || waits(busy, "apply_device");
        switch(label, note, on, move |on| {
            if blocked {
                return Plan::Refuse("Save or cancel your other changes first.".into());
            }
            let mut rules = rules.clone();
            set(&mut rules, on);
            Plan::Edit(Edit::Device(Step::Rules(id.clone(), rules)))
        })
    }

    fn power(&self, d: &Accessory, c: &Profile, me: &Draft, busy: &[Task], all: &mut Vec<Item>) {
        if d.has("battery") {
            all.extend(d.battery.map(|b| fact("Battery", if d.charging { format!("{b}% \u{b7} charging") } else { format!("{b}%") })));
        }
        all.push(pick("Sleeps after minutes", "", &["1", "2", "3", "5", "10", "Never"], index(&SLEEP, &c.sleep), me.to(|c, i: usize| c.sleep = SLEEP[i])));
        if d.has("threshold") {
            let now = c.low.map(|l| l as usize / 10);
            all.push(pick("Its light warns below", "", &["Off", "10%", "20%", "30%", "40%", "50%"], now, me.to(|c, i: usize| c.low = Some(i as u8 * 10))));
        }
        all.push(self.rule(d, busy, "Tell me at 20%", "Shows a message on the laptop.", d.rules.notify, |r, on| r.notify = on));
        if d.has("oled") {
            all.push(head("Small screen"));
            all.push(switch("On", "", c.oled.unwrap_or(false), me.to(|c, on| c.oled = Some(on))));
            let now = c.oled_brightness.and_then(|b| index(&OLED, &b));
            all.push(pick("Brightness", "", &["0%", "25%", "50%", "75%", "100%"], now, me.to(|c, i: usize| c.oled_brightness = Some(OLED[i]))));
            let now = c.animation.map(|a| a as usize);
            all.push(pick("Animation", "", &["1", "2", "3", "4", "5", "6"], now, me.to(|c, i: usize| c.animation = Some(i as u8))));
        }
    }

    fn profile(&self, d: &Accessory, c: &Profile, busy: &[Task], all: &mut Vec<Item>) {
        // The next change needs to know what the last one led to.
        let edited = self.edited || waits(busy, "apply_device");
        let numbers: Vec<_> = (1..=d.profiles).map(|n| n.to_string()).collect();
        let mut names: Vec<_> = numbers.iter().map(String::as_str).collect();
        let (id, base) = (d.id.clone(), c.clone());
        let turn = pick("In use now", "", &names, Some(c.profile as usize), move |i| {
            if edited {
                return Plan::Refuse("Save or cancel your changes first.".into());
            }
            let config = Profile { profile: i as u8, ..base.clone() };
            Plan::Run(run("apply_device", json!({"id": id, "config": config, "base": base}), format!("Changing to profile {}\u{2026}", i + 1), ""))
        });
        all.push(turn.wait(waits(busy, "apply_device")));
        names.insert(0, "Stay");
        let (id, rules) = (d.id.clone(), d.rules.clone());
        let now = d.rules.profile.map_or(0, |p| p as usize + 1);
        all.push(pick("When it connects", "Changes to this profile by itself.", &names, Some(now), move |i| {
            if edited {
                return Plan::Refuse("Save or cancel your changes first.".into());
            }
            let rules = Rules { profile: i.checked_sub(1).map(|p| p as u8), ..rules.clone() };
            Plan::Edit(Edit::Device(Step::Rules(id.clone(), rules)))
        }));
        self.copies(d, c, all);
        let (me, has) = (Draft(c.clone()), |what| d.has(what));
        let (low, sensor, mapping, oled) = (has("threshold"), has("sensor"), has("mapping"), has("oled"));
        let (sleep, lit, bright, rates) = (has("sleep"), has("lighting"), has("brightness"), has("polling"));
        all.push(buttons("Start over", "Fills in good values. Nothing changes until you save.", vec![button("Reset")], move |_| me.with(|c| {
            if sleep {
                c.sleep = 5;
            }
            if lit {
                c.light = Some(Light { brightness: if bright { 75 } else { 100 }, ..Light::default() });
            }
            if low {
                c.low = Some(20);
            }
            if mapping {
                c.bindings.clear();
            }
            if let Some(m) = &mut c.mouse {
                (m.dpi, m.active) = (DPI.to_vec(), 2);
                if rates {
                    m.polling = 1000;
                }
                if sensor {
                    (m.lift, m.snapping) = (0, false);
                }
            }
            if oled {
                (c.oled, c.oled_brightness, c.animation) = (Some(true), Some(75), Some(0));
            }
        })));
        if !d.mouse() && mapping {
            all.push(text("This keyboard does not tell its colours and keys, so a copy holds what was saved here before."));
        }
    }

    fn copies(&self, d: &Accessory, c: &Profile, all: &mut Vec<Item>) {
        let (id, slot, edited) = (d.id.clone(), c.profile, self.edited);
        all.push(head("Copy on this computer"));
        all.push(buttons("", "", vec![button("Make a copy"), button("Load the copy")], move |i| {
            if edited {
                return Plan::Refuse("Save or cancel your changes first.".into());
            }
            Plan::Run(if i == 0 {
                run("backup_profile", json!({"id": id}), "", "Copy made.")
            } else {
                run("load_profile", json!({"id": id, "slot": slot}), "", "Loaded. Save to put it on the device.")
            })
        }));
        all.push(text("How it was before the first change here is copied by itself."));
    }

    /// Everything a button or some keys could do instead.
    fn actions(own: Option<&str>, now: Option<&str>, more: &[&str], set: impl Fn(Option<&str>) -> Plan + Clone + 'static) -> Vec<Item> {
        let letters: Vec<String> = ('A'..='Z').map(String::from).collect();
        let letters: Vec<&str> = letters.iter().map(String::as_str).collect();
        let groups: [(&str, Vec<&str>); 4] = [
            ("", vec!["Default"]),
            ("Media", MEDIA.to_vec()),
            (if own.is_some() { "Mouse and extra keys" } else { "Shortcuts" }, more.iter().copied().filter(|b| Some(*b) != own).collect()),
            ("Letters", letters),
        ];
        let mut all = vec![];
        for (title, names) in groups {
            if !title.is_empty() {
                all.push(head(title));
            }
            let chosen = names.iter().position(|n| now.map_or(*n == "Default", |now| *n == now));
            let (set, own): (_, Vec<String>) = (set.clone(), names.iter().map(|n| n.to_string()).collect());
            all.push(chips(&names, chosen, move |i| set(Some(own[i].as_str()).filter(|n| *n != "Default"))));
        }
        all
    }

    /// What belongs to this kind alone.
    fn options(d: &Accessory, c: &Profile, me: &Draft, all: &mut Vec<Item>) {
        for o in &d.limits.more {
            let Some(now) = c.more.get(&o.id).copied() else { continue };
            let (me, id) = (me.clone(), o.id.clone());
            let set = move |to: i32| me.with(|c| {
                c.more.insert(id.clone(), to);
            });
            let names: Vec<_> = o.names.iter().map(String::as_str).collect();
            all.push(match names[..] {
                ["Off", "On"] => switch(&o.name, &o.note, now == 1, move |on| set(on as i32)),
                [] => {
                    let [least, most, step] = o.range;
                    let part = (now - least) as f32 / (most - least).max(1) as f32;
                    slide(&o.name, part.clamp(0.0, 1.0), &amount(now, &o.unit), move |v, _| {
                        set((least + (v * (most - least) as f32 / step as f32).round() as i32 * step).clamp(least, most))
                    })
                }
                _ => pick(&o.name, &o.note, &names, usize::try_from(now).ok(), move |i| set(i as i32)),
            });
        }
    }

    fn button(&self, d: &Accessory, b: &str, c: &Profile, me: &Draft) -> Vec<Item> {
        let now = c.bindings.get(b).map(String::as_str);
        let (set, b) = (me.clone(), b.to_string());
        if !d.limits.actions.is_empty() {
            let mut all = vec![];
            for (title, names) in &d.limits.actions {
                if !title.is_empty() {
                    all.push(head(title));
                }
                let labels: Vec<_> = names.iter().map(String::as_str).collect();
                let (set, b, names) = (set.clone(), b.clone(), names.clone());
                all.push(chips(&labels, labels.iter().position(|n| Some(*n) == now), move |i| {
                    set.with(|c| drop(c.bindings.insert(b.clone(), names[i].clone())))
                }));
            }
            return all;
        }
        let more: Vec<&str> = d.limits.buttons.iter().map(String::as_str).chain(EXTRA).collect();
        Self::actions(Some(&b.clone()), now, &more, move |to| set.with(|c| {
            match to {
                Some(to) => c.bindings.insert(b.clone(), to.into()),
                None => c.bindings.remove(&b),
            };
        }))
    }

    fn keys(&self, c: &Profile, me: &Draft, all: &mut Vec<Item>) {
        let faces = board::keys().enumerate().map(|(i, key)| Face {
            label: key.into(), chosen: self.keys.contains(&i), changed: c.bindings.contains_key(&i.to_string()), colour: None,
        });
        all.push(head("Keys"));
        all.push(list::board(faces.collect(), board::usual(), |i| {
            if board::keys().nth(i) == Some(FN) {
                return Plan::Refuse("Fn always stays Fn.".into());
            }
            Plan::Edit(Edit::Device(Step::Key(i)))
        }));
        all.push(self.chosen("Choose keys to give them something else to do."));
        let keys: Vec<_> = self.keys.iter().filter(|i| board::keys().nth(**i) != Some(FN)).map(usize::to_string).collect();
        if let Some(first) = keys.first() {
            let (set, now) = (me.clone(), c.bindings.get(first).cloned());
            all.extend(Self::actions(None, now.as_deref(), &SHORT, move |to| set.with(|c| {
                for k in &keys {
                    match to {
                        Some(to) => c.bindings.insert(k.clone(), to.into()),
                        None => c.bindings.remove(k),
                    };
                }
            })));
        } else if !c.bindings.is_empty() {
            all.push(head("Changed"));
            for (key, to) in &c.bindings {
                let name = key.parse().ok().and_then(|i| board::keys().nth(i)).unwrap_or(key);
                all.push(fact(name, to.as_str()));
            }
        }
    }

    /// One that tells what each key does, on every layer.
    fn keymap(&self, d: &Accessory, c: &Profile, me: &Draft, all: &mut Vec<Item>) {
        let base = match &self.base {
            Got::Here(b) => Some(&b.bindings),
            _ => None,
        };
        let id = |key: usize| format!("{}.{key}", self.layer);
        if d.limits.layers > 1 {
            let names: Vec<_> = (1..=d.limits.layers).map(|n| n.to_string()).collect();
            let names: Vec<_> = names.iter().map(String::as_str).collect();
            let does = |i| Plan::Edit(Edit::Device(Step::Layer(i)));
            all.push(head("Layer"));
            all.push(if names.len() > 8 { chips(&names, Some(self.layer), does) } else { pick("", "", &names, Some(self.layer), does) });
        }
        let faces = (0..d.limits.keys.len()).map(|i| {
            let now = c.bindings.get(&id(i));
            Face { label: now.cloned().unwrap_or_default(), chosen: self.keys.contains(&i), changed: now != base.and_then(|b| b.get(&id(i))), colour: None }
        });
        all.push(head("Keys"));
        all.push(list::board(faces.collect(), board::placed(&d.limits.keys), |i| Plan::Edit(Edit::Device(Step::Key(i)))));
        all.push(self.chosen("Choose keys to give them something else to do. Layer 1 is always on, the others while their key is held."));
        let Some(first) = self.keys.first() else { return };
        let now = c.bindings.get(&id(*first));
        let keys: Vec<_> = self.keys.iter().map(|i| id(*i)).collect();
        for (title, names) in &d.limits.actions {
            if !title.is_empty() {
                all.push(head(title));
            }
            let labels: Vec<_> = names.iter().map(String::as_str).collect();
            let (me, keys, names) = (me.clone(), keys.clone(), names.clone());
            all.push(chips(&labels, now.and_then(|n| labels.iter().position(|l| l == n)), move |i| me.with(|c| {
                keys.iter().for_each(|k| drop(c.bindings.insert(k.clone(), names[i].clone())));
            })));
        }
    }

    fn more(&self, d: &Accessory, busy: &[Task], all: &mut Vec<Item>) {
        if d.has("battery") && !d.has("sleep") {
            all.push(head("Battery"));
            all.extend(d.battery.map(|b| fact("Level", if d.charging { format!("{b}% \u{b7} charging") } else { format!("{b}%") })));
            all.push(self.rule(d, busy, "Tell me at 20%", "Shows a message on the laptop.", d.rules.notify, |r, on| r.notify = on));
        }
        if let Some(c) = self.draft.as_ref().filter(|_| !d.has("profiles")) {
            self.copies(d, c, all);
        }
        if let Some((page, name)) = d.limits.tool.clone() {
            all.push(head("Everything else"));
            all.push(buttons(&name, "The maker's program. Close it before you change something here.", vec![button("Get it")], move |_| {
                Plan::Run(run("open_support", json!({"page": page}), "", ""))
            }));
        }
    }
}

/// A number as it is shown. Some come in hundredths, and less than zero is not one number.
fn amount(now: i32, unit: &str) -> String {
    match unit.strip_prefix("/100") {
        Some(_) if now < 0 => "Not the same for all".into(),
        Some(unit) => format!("{:.2}{unit}", now as f32 / 100.0),
        None => format!("{now}{unit}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend;
    use crate::view::list::Answer;

    fn opened(id: &str) -> Devices {
        let mut d = Devices::default();
        d.got("list_devices", &Value::Null, Ok(pretend::devices()));
        d.edit(Step::Open(id.into()), &[]);
        let mut asked = vec![];
        d.wants(&mut asked);
        assert_eq!(asked, [("read_device", json!({"id": id}))]);
        d.got("read_device", &json!({"id": id}), Ok(pretend::profile(id)));
        d
    }
    fn draft(d: &mut Devices, p: Option<Plan>) {
        match p {
            Some(Plan::Edit(Edit::Device(s))) => assert_eq!(d.edit(s, &[]), Plan::Nothing),
            p => panic!("{p:?}"),
        }
    }
    fn row(d: &Devices, tab: &str, label: &str, a: Answer) -> Option<Plan> {
        let tab = d.tabs().iter().position(|t| *t == tab).unwrap();
        d.items(tab, &[]).iter().find(|i| i.label == label).unwrap().does(a)
    }

    #[test]
    fn every_page_of_every_device_works() {
        for id in ["ace", "azoth", "viper", "huntsman", "mat", "via", "g502", "mx", "headset"] {
            let d = opened(id);
            assert!(!d.tabs().is_empty() && d.foot(&[]).is_none());
            for tab in 0..d.tabs().len() {
                assert!(!d.items(tab, &[]).is_empty(), "{id} {tab}");
            }
        }
    }

    #[test]
    fn numbers_are_shown_with_their_unit() {
        assert_eq!([amount(8, " ms"), amount(130, "/100 mm"), amount(-1, "/100 mm"), amount(-1, "\u{b0}")], ["8 ms", "1.30 mm", "Not the same for all", "-1\u{b0}"]);
    }

    #[test]
    fn changes_wait_until_they_are_saved() {
        let mut d = opened("ace");
        let p = row(&d, "Power", "Sleeps after minutes", Answer::Pick(5));
        draft(&mut d, p);
        let Some(Plan::Run(save)) = d.foot(&[]).unwrap().does(Answer::Pick(1)) else { panic!() };
        assert_eq!((&save.args["config"]["sleep"], &save.args["base"]["sleep"]), (&json!(0), &json!(5)));
        // Other things would get lost now.
        assert!(matches!(row(&d, "Profile", "In use now", Answer::Pick(1)), Some(Plan::Refuse(_))));
        assert!(matches!(row(&d, "Light", "Follow the laptop's lighting", Answer::On(true)), Some(Plan::Refuse(_))));
        // It did not work: read it again, and keep the draft.
        d.got("apply_device", &save.args, Err("asleep".into()));
        let mut asked = vec![];
        d.wants(&mut asked);
        assert_eq!(asked.len(), 1);
        d.got("read_device", &save.args, Ok(pretend::profile("ace")));
        assert!(d.foot(&[]).is_some());
        d.got("apply_device", &save.args, Ok(save.args["config"].clone()));
        assert!(d.foot(&[]).is_none());
    }

    #[test]
    fn a_draft_is_kept_until_one_comes_back() {
        let mut d = opened("ace");
        let p = row(&d, "Power", "Sleeps after minutes", Answer::Pick(0));
        draft(&mut d, p);
        d.edit(Step::Back, &[]);
        assert!(!d.deep() && d.foot(&[]).is_none());
        d.edit(Step::Open("azoth".into()), &[]);
        assert!(d.draft.is_none(), "it belongs to the other one");
        d.edit(Step::Open("ace".into()), &[]);
        d.got("read_device", &json!({"id": "ace"}), Ok(pretend::profile("ace")));
        assert!(d.foot(&[]).is_some());
        assert_eq!(d.draft.as_ref().unwrap().sleep, 1);
        d.edit(Step::Cancel, &[]);
        assert!(d.foot(&[]).is_none());
    }

    #[test]
    fn what_changed_elsewhere_is_not_a_draft() {
        let mut d = opened("ace");
        d.changed(&json!("ace"), &[]);
        let mut new = pretend::profile("ace");
        new["sleep"] = json!(10);
        d.got("read_device", &json!({"id": "ace"}), Ok(new));
        assert_eq!((d.draft.as_ref().unwrap().sleep, d.edited), (10, false));
    }

    #[test]
    fn rules_apply_at_once_and_one_after_another() {
        let mut d = opened("ace");
        for (label, all) in [("Follow the laptop's lighting", [true, false]), ("Dim while the laptop is on battery", [true, true])] {
            let Some(Plan::Edit(Edit::Device(s))) = row(&d, "Light", label, Answer::On(true)) else { panic!() };
            let Plan::Run(t) = d.edit(s, &[]) else { panic!() };
            assert_eq!([&t.args["rules"]["sync"], &t.args["rules"]["dim"]], [&json!(all[0]), &json!(all[1])]);
        }
        let mut asked = vec![];
        d.got("set_device_rules", &Value::Null, Err("no".into()));
        d.wants(&mut asked);
        assert_eq!(asked[0].0, "list_devices", "looks up what is true");
    }

    #[test]
    fn a_late_answer_about_another_device_does_not_count() {
        let mut d = opened("ace");
        d.edit(Step::Back, &[]);
        d.edit(Step::Open("azoth".into()), &[]);
        d.got("read_device", &json!({"id": "ace"}), Ok(pretend::profile("ace")));
        assert!(d.draft.is_none());
    }

    #[test]
    fn buttons_and_keys_get_something_else_to_do() {
        let mut d = opened("ace");
        d.edit(Step::Button("Back".into()), &[]);
        assert_eq!(d.title(), "Back");
        // Default, then what is played.
        let p = d.items(0, &[])[2].does(Answer::Pick(1));
        draft(&mut d, p);
        assert_eq!(d.draft.as_ref().unwrap().bindings["Back"], "Mute");
        let p = d.items(0, &[])[0].does(Answer::Pick(0));
        draft(&mut d, p);
        assert!(d.draft.as_ref().unwrap().bindings.is_empty());
        d.edit(Step::Back, &[]);
        assert_eq!(d.title(), "ROG Harpe Ace Mini");

        let mut k = opened("azoth");
        let base = k.draft.clone().unwrap();
        k.edit(Step::Key(1), &[]);
        k.edit(Step::Key(2), &[]);
        let p = row(&k, "Light", "", Answer::Pick(1));
        assert!(matches!(p, Some(Plan::Edit(_))));
        let light = k.items(0, &[]);
        let p = light.iter().filter_map(|i| i.does(Answer::Slide(0.0, true))).find(|p| *p != Plan::Nothing);
        draft(&mut k, p);
        let l = k.draft.clone().unwrap().light.unwrap();
        let old = base.light.unwrap().color;
        assert_eq!((l.effect.as_str(), l.keys.len()), ("Per key", 81));
        assert_eq!((l.keys[0], l.keys[1], l.keys[2]), (old, [255, 0, 0], [255, 0, 0]));
    }

    #[test]
    fn what_only_one_kind_has_is_set_like_the_rest() {
        let mut d = opened("mx");
        for (label, a, id, v) in [
            ("Scroll the other way round", Answer::On(true), "reverse", 1), ("Scroll wheel", Answer::Pick(2), "wheel", 2),
        ] {
            let p = row(&d, "Options", label, a);
            draft(&mut d, p);
            assert_eq!(d.draft.as_ref().unwrap().more[id], v);
        }
        let mut d = opened("headset");
        let p = row(&d, "Options", "Hear your own voice", Answer::Slide(0.52, true));
        draft(&mut d, p);
        assert_eq!(d.draft.as_ref().unwrap().more["sidetone"], 50);
        // Its own names for what a button does.
        let mut d = opened("g502");
        let p = row(&d, "Profile", "Start over", Answer::Pick(0));
        draft(&mut d, p);
        let new = d.draft.as_ref().unwrap();
        assert_eq!((new.sleep, new.light.as_ref().unwrap().brightness), (0, 100), "only what it has");
        d.edit(Step::Button("Button 4".into()), &[]);
        let p = d.items(0, &[])[0].does(Answer::Pick(0));
        draft(&mut d, p);
        assert_eq!(d.draft.as_ref().unwrap().bindings["Button 4"], "Nothing");
    }

    #[test]
    fn every_layer_has_its_own_keys() {
        let mut d = opened("via");
        let tab = d.tabs().iter().position(|t| *t == "Keys").unwrap();
        d.edit(Step::Layer(1), &[]);
        d.edit(Step::Key(3), &[]);
        let new = d.items(tab, &[]).iter().find_map(|i| match i.does(Answer::Pick(1)) {
            Some(Plan::Edit(Edit::Device(Step::Draft(p)))) if Some(&*p) != d.draft.as_ref() => Some(p),
            _ => None,
        }).unwrap();
        let old = d.draft.clone().unwrap().bindings;
        let changed: Vec<_> = new.bindings.iter().filter(|(k, v)| old[*k] != **v).map(|(k, _)| k.as_str()).collect();
        assert_eq!(changed, ["1.3"]);
        d.edit(Step::Draft(new), &[]);
        assert!(d.foot(&[]).is_some());
    }

    #[test]
    fn speeds_are_in_steps_and_come_back() {
        for dpi in [100, 400, 1600, 26_000, 42_000] {
            let back = dpi_at(part_of(dpi, [100, 42_000, 50]), [100, 42_000, 50]);
            assert_eq!(back, dpi);
        }
        assert!((0..=100).all(|i| dpi_at(i as f32 / 100.0, [100, 42_000, 50]).is_multiple_of(50)));
        // Both directions move together until one is chosen.
        let mut d = opened("viper");
        let p = row(&d, "Speed", "One step", Answer::Pick(1));
        draft(&mut d, p);
        assert_eq!(d.draft.as_ref().unwrap().mouse.as_ref().unwrap().dpi, [850, 850]);
        d.edit(Step::Axis(2), &[]);
        let p = row(&d, "Speed", "One step", Answer::Pick(0));
        draft(&mut d, p);
        assert_eq!(d.draft.as_ref().unwrap().mouse.as_ref().unwrap().dpi, [850, 800]);
    }
}
