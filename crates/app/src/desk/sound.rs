//! Speakers, microphones and headphones. Levels apply at once. What is stored on a headset stays a draft until it is saved.
use super::{index, run, waits, Edit, Got};
use crate::control::{ask, Plan, Task};
use crate::view::list::{self, body, button, buttons, fact, go, head, pick, slide, switch, text, Item};
use crate::view::panel::Level;
use control_glass::icons::{self, Icon};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Hammerhead,
    Q45,
    /// Anything else that makes or takes sound.
    Audio,
}

#[derive(Clone, Debug, Deserialize)]
struct Headset {
    id: String,
    kind: Kind,
    model: String,
    connection: String,
    battery: Option<u8>,
    endpoints: Vec<Endpoint>,
}

#[derive(Clone, Debug, Deserialize)]
struct Endpoint {
    id: String,
    name: String,
    input: bool,
    volume: u8,
    muted: bool,
    stereo: Option<[u8; 2]>,
}

/// Everything that is stored on a Space Q45.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// Noise cancelling, transparency or neither.
    mode: u8,
    strength: u8,
    adaptive: bool,
    wind: bool,
    talk: bool,
    transparency: u8,
    bass: bool,
    /// The modes its button goes through, one bit each.
    cycle: u8,
    /// In half hours.
    sleep: u8,
    limit: bool,
    db: u8,
    refresh: u8,
    voice: bool,
    alert: bool,
    dual: bool,
    ldac: bool,
    /// Tenths of a decibel.
    eq: [i16; 8],
    preset: u16,
    hear_id: bool,
}

#[derive(Clone, Debug, Deserialize)]
struct Stored {
    firmware: String,
    /// Of the battery, up to 5.
    level: u8,
    config: Config,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Volume,
    Muted,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Open(String),
    Back,
    /// A level of one endpoint, and whether it was let go there.
    Level(String, Control, u8, bool),
    /// Shows both sides of an endpoint.
    Sides(String),
    Draft(Box<Config>),
    Cancel,
    Again,
}

const MODES: [&str; 3] = ["Noise cancelling", "Transparency", "Normal"];
const LOUD: [u8; 6] = [75, 80, 85, 90, 95, 100];
const SIGNATURE: u16 = 0;
const CUSTOM: u16 = 0xfefe;
const TOUCHES: [(&str, &str); 7] = [
    ("Tap", "Play or pause, answer or end a call"),
    ("Tap twice", "Next track, or switch calls"),
    ("Hold for 2 seconds", "Switch noise cancelling and Quick Attention, or reject a call"),
    ("Tap twice and hold", "Left is quieter, right is louder"),
    ("Tap three times", "Switch between Bluetooth and the USB-C dongle"),
    ("Tap three times and hold", "Gaming Mode on or off, over Bluetooth"),
    ("Hold for 4 seconds", "Pair over Bluetooth"),
];

#[derive(Default)]
pub struct Sound {
    all: Got<Vec<Headset>>,
    /// It was asked for and has not answered yet.
    asked: bool,
    /// That answer is from before a change.
    old: bool,
    /// Something is being dragged.
    held: bool,
    /// Looks again at what may have changed.
    stale: bool,
    at: Option<String>,
    sides: Option<String>,
    /// What the headset has now, and what the user made of it.
    base: Got<Stored>,
    draft: Option<Config>,
    /// A draft that was left, and whose it is.
    kept: Option<(String, Config)>,
}

fn step(s: Step) -> Plan {
    Plan::Edit(Edit::Device(super::devices::Step::Sound(s)))
}

/// Changes a copy of the draft.
#[derive(Clone)]
struct Draft(Config);
impl Draft {
    fn to<T: 'static>(&self, change: fn(&mut Config, T)) -> impl Fn(T) -> Plan + 'static {
        let me = self.0.clone();
        move |v| {
            let mut new = me.clone();
            change(&mut new, v);
            step(Step::Draft(Box::new(new)))
        }
    }
}

impl Sound {
    pub fn open(&mut self) {
        if let (true, Some(id), Some(draft)) = (self.edited(), self.at.take(), self.draft.take()) {
            self.kept = Some((id, draft));
        }
        (self.at, self.sides, self.held, self.base, self.draft) = (None, None, false, Got::Nothing, None);
    }
    /// Has to be asked for again.
    pub fn look(&mut self) {
        self.stale = true;
    }

    fn list(&self) -> &[Headset] {
        match &self.all {
            Got::Here(all) => all,
            _ => &[],
        }
    }
    fn device(&self) -> Option<&Headset> {
        self.list().iter().find(|d| Some(&d.id) == self.at.as_ref())
    }
    /// Headsets, without what every computer has.
    pub fn count(&self) -> usize {
        self.list().iter().filter(|d| d.kind != Kind::Audio).count()
    }
    pub fn batteries(&self) -> impl Iterator<Item = Level> + '_ {
        self.list().iter().filter_map(|d| Some(Level {
            id: d.id.clone(), name: d.model.clone(), icon: if d.kind == Kind::Hammerhead { &icons::EARBUDS } else { &icons::HEADPHONES },
            level: d.battery?, charging: false,
        }))
    }
    fn saved(&self) -> Option<&Config> {
        match &self.base {
            Got::Here(b) => Some(&b.config),
            _ => None,
        }
    }
    fn edited(&self) -> bool {
        self.draft.is_some() && self.draft.as_ref() != self.saved()
    }

    pub fn wants(&mut self, tab: usize, all: &mut Vec<(&'static str, Value)>) {
        if (self.all.ask() || std::mem::take(&mut self.stale)) && !std::mem::replace(&mut self.asked, true) {
            all.push(("list_audio", Value::Null));
        }
        // Talking to it takes a moment, so not before its settings are looked at.
        if let Some(id) = self.device().filter(|d| d.kind == Kind::Q45 && tab > 0).map(|d| json!({"id": d.id})) {
            if self.base.ask() {
                all.push(("read_q45", id));
            }
        }
    }

    pub fn got(&mut self, name: &str, args: &Value, value: Result<Value, String>, busy: &[Task]) {
        let here = self.at.as_ref().is_some_and(|at| args["id"] == json!(at));
        match name {
            "list_audio" => {
                self.asked = false;
                if std::mem::take(&mut self.old) || self.held || waits(busy, "set_audio") {
                    return self.stale = true;
                }
                let before = self.device().is_some();
                self.all.take(value);
                // It is back, and may have been changed elsewhere.
                if !before && self.device().is_some() {
                    self.base = Got::Nothing;
                }
            }
            // A later change is on its way.
            "set_audio" if self.held || waits(busy, "set_audio") => {}
            "set_audio" => match value.and_then(|v| serde_json::from_value::<Endpoint>(v).map_err(|e| e.to_string())) {
                Ok(new) => self.endpoints(&new.id.clone(), |e| *e = new.clone()),
                Err(_) => self.stale = true,
            },
            "read_q45" if here => {
                let edited = self.edited();
                self.base.take(value);
                if !edited {
                    self.draft = self.saved().cloned();
                }
            }
            "apply_q45" if here => match value {
                Ok(new) => {
                    self.base.take(Ok(new));
                    self.draft = self.saved().cloned();
                }
                // Some of it may have arrived. The draft stays for another try.
                Err(_) => self.base = Got::Nothing,
            },
            _ => {}
        }
    }

    fn endpoints(&mut self, id: &str, change: impl Fn(&mut Endpoint)) {
        if let Got::Here(all) = &mut self.all {
            all.iter_mut().flat_map(|d| &mut d.endpoints).filter(|e| e.id == id).for_each(change);
        }
    }

    pub fn edit(&mut self, s: Step, busy: &[Task]) -> Plan {
        match s {
            Step::Open(id) => {
                self.open();
                self.draft = self.kept.take_if(|k| k.0 == id).map(|k| k.1);
                self.at = Some(id);
            }
            Step::Back => self.open(),
            Step::Level(id, what, to, end) => {
                self.held = !end;
                self.old = self.asked;
                self.endpoints(&id, |e| match what {
                    Control::Volume => e.volume = to,
                    Control::Muted => e.muted = to == 1,
                    Control::Left | Control::Right => {
                        if let Some(s) = &mut e.stereo {
                            s[(what == Control::Right) as usize] = to;
                            e.volume = s[0].max(s[1]);
                        }
                    }
                });
                // It can be heard while it is dragged, as fast as Windows takes it.
                if end || !waits(busy, "set_audio") {
                    let what = match what {
                        Control::Volume => "volume",
                        Control::Muted => "muted",
                        Control::Left => "left",
                        Control::Right => "right",
                    };
                    return Plan::Run(run("set_audio", json!({"id": id, "control": what, "value": to}), "", ""));
                }
            }
            Step::Sides(id) => self.sides = if self.sides.as_ref() == Some(&id) { None } else { Some(id) },
            Step::Draft(new) => {
                if let Some(b) = self.saved() {
                    let others = Config { ldac: b.ldac, ..(*new).clone() } != *b;
                    if new.dual && new.ldac {
                        return Plan::Refuse(if b.ldac { "Turn off LDAC and save first." } else { "Turn off two devices and save first." }.into());
                    }
                    // It restarts the headset, and anything sent with it could get lost.
                    if new.ldac != b.ldac && others {
                        return Plan::Refuse("LDAC has to be saved by itself. Save or cancel your other changes first.".into());
                    }
                }
                if !matches!(new.cycle, 3 | 5 | 6 | 7) {
                    return Plan::Refuse("The button needs at least two of them.".into());
                }
                self.draft = Some(*new);
            }
            Step::Cancel => self.draft = self.saved().cloned(),
            Step::Again => self.base = Got::Nothing,
        }
        Plan::Nothing
    }

    pub fn place(&self) -> Option<&String> {
        self.at.as_ref()
    }
    pub fn title(&self) -> String {
        self.device().map_or("My devices".into(), |d| d.model.clone())
    }
    pub fn tabs(&self) -> &'static [&'static str] {
        match self.device().map(|d| d.kind) {
            Some(Kind::Q45) => &["Sound", "Noise", "EQ", "Button", "More"],
            Some(Kind::Hammerhead) => &["Sound", "Touch", "Phone app"],
            _ => &[],
        }
    }

    /// Stays below the page while something is not saved yet.
    pub fn foot(&self, busy: &[Task]) -> Option<Item> {
        let (d, new, old) = (self.device()?, self.draft.as_ref()?, self.saved()?);
        let saving = waits(busy, "apply_q45");
        if !self.edited() && !saving {
            return None;
        }
        let task = run(
            "apply_q45", json!({"id": d.id, "config": new, "base": old, "confirmed": true}), format!("Saving to {}\u{2026}", d.model),
            format!("Saved to {}.", d.model),
        );
        let question = if new.ldac != old.ldac {
            Some(("Change LDAC?", "The headset may restart, and the sound stops until it is connected again."))
        } else if new.dual != old.dual {
            Some(("Change how many devices connect?", "Another device that is connected to the headset may be disconnected."))
        } else if old.hear_id && !new.hear_id {
            Some(("Turn off HearID?", "The equalizer replaces the sound that was fitted to your ears. Only the soundcore app can turn HearID on again."))
        } else {
            None
        };
        let does = move |i| match question {
            _ if i == 0 => step(Step::Cancel),
            Some((title, why)) => ask(title, why, "Save", task.clone()),
            None => Plan::Run(task.clone()),
        };
        let (mut cancel, mut save) = (button("Cancel"), button("Save"));
        (cancel.off, save.on) = (saving, !saving);
        Some(buttons(if saving { "Saving\u{2026}" } else { "Not saved yet" }, "", vec![cancel, save], does).wait(saving))
    }

    /// Rows for the page with all devices: headsets, and everything else.
    pub fn rows(&self) -> (Vec<Item>, Vec<Item>) {
        let (mut sets, mut others) = (vec![], vec![]);
        for d in self.list() {
            let id = d.id.clone();
            let input = d.endpoints.iter().all(|e| e.input);
            let icon: &'static Icon = match d.kind {
                Kind::Hammerhead => &icons::EARBUDS,
                Kind::Q45 => &icons::HEADPHONES,
                Kind::Audio if input => &icons::MIC,
                Kind::Audio => &icons::SPEAKER,
            };
            let kept = self.kept.as_ref().is_some_and(|k| k.0 == d.id);
            let level = d.endpoints.first().map_or(String::new(), |e| if e.muted { "Muted".into() } else { format!("{}%", e.volume) });
            let (note, value) = match d.kind {
                // Windows names them "Speakers (Realtek Audio)".
                Kind::Audio => (parts(&d.model).1, level),
                _ if kept => ("Has changes that are not saved yet", battery(d)),
                _ => (d.connection.as_str(), battery(d)),
            };
            let name = if d.kind == Kind::Audio { parts(&d.model).0 } else { &d.model };
            let row = go(name, note, &value, None, move || step(Step::Open(id.clone()))).icon(icon);
            if d.kind == Kind::Audio { others.push(row) } else { sets.push(row) }
        }
        (sets, others)
    }
    pub fn trouble(&self) -> Option<&str> {
        match &self.all {
            Got::Failed(why) => Some(why),
            _ => None,
        }
    }
    pub fn known(&self) -> bool {
        !matches!(self.all, Got::Nothing | Got::Asked)
    }

    pub fn items(&self, tab: usize) -> Vec<Item> {
        let Some(d) = self.device() else {
            return vec![text("Disconnected. It comes back here as soon as it is connected again.")];
        };
        match (d.kind, tab) {
            (_, 0) | (Kind::Audio, _) => self.levels(d),
            (Kind::Hammerhead, 1) => {
                let mut all = vec![head("On either earbud, over Bluetooth")];
                all.extend(TOUCHES.map(|(what, does)| fact(what, "").note(does)));
                all.push(text("This is how the PlayStation edition comes. The Razer Audio app on a phone can change it."));
                all
            }
            (Kind::Hammerhead, _) => vec![
                head("In Razer Audio, on your phone"),
                fact("Equalizer", ""), fact("Noise cancelling and Quick Attention", ""), fact("Light and touch controls", ""),
                fact("Do Not Disturb and Gaming Mode", ""),
                text("The earbuds do not let a computer change these."),
                head("Help"),
                buttons("Guide", "For the PlayStation edition.", vec![button("Open")], |_| {
                    Plan::Run(run("open_support", json!({"page": "razer"}), "", ""))
                }),
            ],
            (Kind::Q45, _) => self.stored(d, tab),
        }
    }

    fn levels(&self, d: &Headset) -> Vec<Item> {
        let mut all = vec![];
        for e in &d.endpoints {
            let alone = d.endpoints.iter().filter(|o| o.input == e.input).count() == 1;
            let what = if e.input { "Microphone" } else { "Playback" };
            all.push(head(if alone { what } else { &e.name }));
            let set = |what: Control| {
                let id = e.id.clone();
                move |v: f32, end: bool| step(Step::Level(id.clone(), what, (v * 100.0).round() as u8, end))
            };
            let level = |name: &str, what: Control, v: u8| slide(name, v as f32 / 100.0, &format!("{v}%"), set(what));
            all.push(level(if e.input { "Level" } else { "Volume" }, Control::Volume, e.volume));
            let mute = e.id.clone();
            all.push(switch(if e.input { "Mute microphone" } else { "Mute" }, "", e.muted, move |on| {
                step(Step::Level(mute.clone(), Control::Muted, on as u8, true))
            }));
            if let Some([left, right]) = e.stereo {
                let open = self.sides.as_ref() == Some(&e.id);
                let id = e.id.clone();
                let value = if left == right { "Even".into() } else { format!("{left} \u{b7} {right}") };
                all.push(go("Left and right", "", &value, Some(open), move || step(Step::Sides(id.clone()))));
                if open {
                    all.extend([level("Left", Control::Left, left), level("Right", Control::Right, right)]);
                }
            }
        }
        if d.kind != Kind::Audio {
            if let Some(b) = d.battery {
                all.extend([head("Battery"), fact("Level", format!("{b}%"))]);
            }
        }
        all
    }

    fn stored(&self, d: &Headset, tab: usize) -> Vec<Item> {
        let again = || buttons("", "", vec![button("Try again")], |_| step(Step::Again));
        let Some(c) = &self.draft else {
            return match &self.base {
                Got::Failed(why) => vec![text(why).trouble(), again()],
                _ => vec![text("Reading the headset\u{2026}")],
            };
        };
        let mut all = vec![];
        if let Got::Failed(why) = &self.base {
            all.extend([text(why).trouble(), again()]);
        }
        let me = Draft(c.clone());
        match self.tabs().get(tab).copied().unwrap_or("") {
            "Noise" => self.noise(c, &me, &mut all),
            "EQ" => self.equalizer(c, &me, &mut all),
            "Button" => {
                all.push(head("The NC button goes through"));
                for (i, name) in MODES.iter().enumerate() {
                    let me = me.0.clone();
                    all.push(switch(name, "", c.cycle & 1 << i != 0, move |_| {
                        step(Step::Draft(Box::new(Config { cycle: me.cycle ^ 1 << i, ..me.clone() })))
                    }));
                }
                all.push(head("Pressed twice"));
                all.push(switch("BassUp", "Turns more bass on or off.", c.bass, me.to(|c, on| c.bass = on)));
            }
            _ => self.more(d, c, &me, &mut all),
        }
        all
    }

    fn noise(&self, c: &Config, me: &Draft, all: &mut Vec<Item>) {
        all.push(pick("", "", &["Cancelling", MODES[1], MODES[2]], Some(c.mode as usize), me.to(|c, i: usize| c.mode = i as u8)));
        match c.mode {
            0 => all.push(pick(
                "Strength", "Auto follows how loud it is around you.", &["Auto", "1", "2", "3", "4", "5"],
                Some(if c.adaptive { 0 } else { c.strength as usize }),
                me.to(|c, i: usize| {
                    c.adaptive = i == 0;
                    if i > 0 {
                        c.strength = i as u8;
                    }
                }),
            )),
            1 => all.push(pick(
                "Lets through", "Voices lets people through more than anything else.", &["Voices", "1", "2", "3", "4", "5"],
                Some(if c.talk { 0 } else { c.transparency as usize }),
                me.to(|c, i: usize| {
                    c.talk = i == 0;
                    if i > 0 {
                        c.transparency = i as u8;
                    }
                }),
            )),
            _ => {}
        }
        all.push(switch("Less wind noise", "", c.wind, me.to(|c, on| c.wind = on)));
    }

    fn equalizer(&self, c: &Config, me: &Draft, all: &mut Vec<Item>) {
        let flat = c.eq == [0; 8];
        let name = match c.preset {
            _ if c.hear_id => "HearID".into(),
            SIGNATURE => "Signature".into(),
            CUSTOM if flat => "Flat".into(),
            CUSTOM => "Your own".into(),
            n => format!("Preset {n}"),
        };
        let (mut signature, mut even) = (button("Signature"), button("Flat"));
        signature.on = !c.hear_id && c.preset == SIGNATURE;
        even.on = !c.hear_id && c.preset == CUSTOM && flat;
        all.push(buttons(&name, "", vec![signature, even], me.to(|c, i: usize| {
            (c.preset, c.eq, c.hear_id) = ([SIGNATURE, CUSTOM][i], [0; 8], false);
        })));
        let set = me.0.clone();
        all.push(list::bands(c.eq, move |i, v| {
            let mut new = Config { preset: CUSTOM, hear_id: false, ..set.clone() };
            new.eq[i] = v;
            step(Step::Draft(Box::new(new)))
        }));
        all.push(body("In decibels, from low to high notes."));
        if self.saved().is_some_and(|b| b.hear_id) {
            all.push(text("HearID is fitted to your ears. Any change here replaces it, and only the soundcore app can turn it on again."));
        }
    }

    fn more(&self, d: &Headset, c: &Config, me: &Draft, all: &mut Vec<Item>) {
        all.push(pick(
            "Turns off when idle", "", &["Never", "30 min", "1 h", "1.5 h", "2 h"], Some(c.sleep as usize),
            me.to(|c, i: usize| c.sleep = i as u8),
        ));
        all.push(switch("Voice prompts", "", c.voice, me.to(|c, on| c.voice = on)));
        all.push(switch("Say when the battery is low", "", c.alert, me.to(|c, on| c.alert = on)));
        all.push(head("Your hearing"));
        all.push(switch("Limit how loud it gets", "", c.limit, me.to(|c, on| c.limit = on)));
        if c.limit {
            let names = LOUD.map(|l| l.to_string());
            all.push(pick("At most, in decibels", "", &names.each_ref().map(String::as_str), index(&LOUD, &c.db), me.to(|c, i: usize| c.db = LOUD[i])));
        }
        all.push(pick("Measures how loud it is", "", &["All the time", "Every 10 s", "Every minute"], Some(c.refresh as usize), me.to(|c, i: usize| c.refresh = i as u8)));
        all.push(head("Connection"));
        all.push(switch("Two devices at once", "", c.dual, me.to(|c, on| c.dual = on)));
        all.push(switch("LDAC", "Finer sound, when what plays it can send it.", c.ldac, me.to(|c, on| c.ldac = on)));
        all.push(head("Headset"));
        let level = match &self.base {
            Got::Here(b) => Some(format!("{} of 5", b.level)),
            _ => None,
        };
        all.extend(d.battery.map(|b| format!("{b}%")).or(level).map(|b| fact("Battery", b)));
        if let Got::Here(b) = &self.base {
            all.push(fact("Firmware", b.firmware.as_str()));
        }
    }
}

fn battery(d: &Headset) -> String {
    d.battery.map_or(String::new(), |b| format!("{b}%"))
}

/// "Speakers (Realtek Audio)" as what it is and whose it is.
fn parts(name: &str) -> (&str, &str) {
    match name.strip_suffix(')').and_then(|n| n.split_once(" (")) {
        Some((what, whose)) => (what, whose),
        None => (name, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend;
    use crate::view::list::Answer;

    fn opened(id: &str) -> Sound {
        let mut s = Sound::default();
        let mut asked = vec![];
        s.wants(0, &mut asked);
        assert_eq!(asked, [("list_audio", Value::Null)]);
        s.got("list_audio", &Value::Null, Ok(pretend::sound()), &[]);
        s.edit(Step::Open(id.into()), &[]);
        s
    }
    fn read() -> Sound {
        let mut s = opened("q45");
        let mut asked = vec![];
        s.wants(0, &mut asked);
        assert!(asked.is_empty(), "the volume needs no talk with the headset");
        s.wants(1, &mut asked);
        assert_eq!(asked, [("read_q45", json!({"id": "q45"}))]);
        s.got("read_q45", &json!({"id": "q45"}), Ok(pretend::q45()), &[]);
        s
    }
    fn touch(s: &mut Sound, tab: usize, label: &str, a: Answer, busy: &[Task]) -> Plan {
        let plan = s.items(tab).iter().find(|i| i.label == label).unwrap_or_else(|| panic!("{label}")).does(a);
        match plan {
            Some(Plan::Edit(Edit::Device(super::super::devices::Step::Sound(step)))) => s.edit(step, busy),
            p => panic!("{p:?}"),
        }
    }
    fn saves(s: &Sound) -> Plan {
        s.foot(&[]).unwrap().does(Answer::Pick(1)).unwrap()
    }
    fn volume(s: &Sound) -> u8 {
        s.device().unwrap().endpoints[0].volume
    }

    #[test]
    fn volume_is_heard_while_it_is_dragged_and_ends_where_it_was_let_go() {
        let mut s = opened("q45");
        let Plan::Run(first) = touch(&mut s, 0, "Volume", Answer::Slide(0.5, false), &[]) else { panic!() };
        assert_eq!(first.args, json!({"id": "q45-out", "control": "volume", "value": 50}));
        let busy = [first];
        assert_eq!(touch(&mut s, 0, "Volume", Answer::Slide(0.6, false), &busy), Plan::Nothing, "one at a time");
        let Plan::Run(last) = touch(&mut s, 0, "Volume", Answer::Slide(0.7, true), &busy) else { panic!() };
        assert_eq!(last.args["value"], 70);
        // The answer to the first one is old by now.
        let mut old = pretend::sound()[1]["endpoints"][0].clone();
        old["volume"] = json!(50);
        s.got("set_audio", &Value::Null, Ok(old.clone()), &[last]);
        assert_eq!(volume(&s), 70);
        old["volume"] = json!(69);
        s.got("set_audio", &Value::Null, Ok(old), &[]);
        assert_eq!(volume(&s), 69, "what Windows made of it");
    }

    #[test]
    fn a_list_from_before_a_change_is_not_shown() {
        let mut s = opened("q45");
        let mut asked = vec![];
        s.look();
        s.wants(0, &mut asked);
        s.look();
        s.wants(0, &mut asked);
        assert_eq!(asked.len(), 1, "not twice at once");
        touch(&mut s, 0, "Volume", Answer::Slide(0.9, true), &[]);
        s.got("list_audio", &Value::Null, Ok(pretend::sound()), &[]);
        assert_eq!(volume(&s), 90);
        s.wants(0, &mut asked);
        assert_eq!(asked.len(), 2, "asks again");
        s.got("list_audio", &Value::Null, Ok(pretend::sound()), &[]);
        assert_eq!(volume(&s), 46);
    }

    #[test]
    fn a_headset_changes_only_when_it_is_saved() {
        let mut s = read();
        assert!(s.foot(&[]).is_none());
        assert_eq!(touch(&mut s, 1, "Strength", Answer::Pick(3), &[]), Plan::Nothing);
        let Plan::Run(t) = saves(&s) else { panic!() };
        assert_eq!((&t.args["config"]["strength"], &t.args["config"]["adaptive"]), (&json!(3), &json!(false)));
        assert_eq!((&t.args["base"]["adaptive"], &t.args["confirmed"]), (&json!(true), &json!(true)));
        // Leaving keeps it, a failed save too.
        s.edit(Step::Back, &[]);
        s.edit(Step::Open("q45".into()), &[]);
        s.got("read_q45", &json!({"id": "q45"}), Ok(pretend::q45()), &[]);
        assert!(s.foot(&[]).is_some());
        s.got("apply_q45", &json!({"id": "q45"}), Err("lost".into()), &[]);
        let mut asked = vec![];
        s.wants(1, &mut asked);
        assert_eq!(asked[0].0, "read_q45");
        let mut new = pretend::q45();
        (new["config"]["strength"], new["config"]["adaptive"]) = (json!(3), json!(false));
        s.got("read_q45", &json!({"id": "q45"}), Ok(new), &[]);
        assert!(s.foot(&[]).is_none(), "it had arrived after all");
    }

    #[test]
    fn what_can_disturb_asks_first_and_goes_alone() {
        let mut s = read();
        touch(&mut s, 4, "LDAC", Answer::On(true), &[]);
        assert!(matches!(saves(&s), Plan::Ask(q) if q.title.contains("LDAC")));
        assert!(matches!(touch(&mut s, 4, "Voice prompts", Answer::On(false), &[]), Plan::Refuse(_)));
        assert!(matches!(touch(&mut s, 4, "Two devices at once", Answer::On(true), &[]), Plan::Refuse(_)));
        s.edit(Step::Cancel, &[]);
        touch(&mut s, 4, "Two devices at once", Answer::On(true), &[]);
        assert!(matches!(saves(&s), Plan::Ask(q) if q.body.contains("Another device")));
        s.edit(Step::Cancel, &[]);
        touch(&mut s, 2, "HearID", Answer::Pick(1), &[]);
        assert!(matches!(saves(&s), Plan::Ask(q) if q.title.contains("HearID")));
        let c = s.draft.as_ref().unwrap();
        assert_eq!((c.preset, c.eq, c.hear_id), (CUSTOM, [0; 8], false));
    }

    #[test]
    fn the_button_keeps_two_modes() {
        let mut s = read();
        assert_eq!(touch(&mut s, 3, "Normal", Answer::On(false), &[]), Plan::Nothing);
        assert!(matches!(touch(&mut s, 3, "Transparency", Answer::On(false), &[]), Plan::Refuse(_)));
        assert_eq!(s.draft.as_ref().unwrap().cycle, 3);
    }

    #[test]
    fn names_of_windows_are_taken_apart() {
        assert_eq!(parts("Speakers (Realtek(R) Audio)"), ("Speakers", "Realtek(R) Audio"));
        assert_eq!(parts("Line in"), ("Line in", ""));
    }
}
