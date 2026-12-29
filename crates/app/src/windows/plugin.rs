//! As a plugin that comes with Skylight: Skylight starts this program, talks with it over its
//! input and output, and ends it. No other program can listen or speak there. Both sides talk
//! in lines of JSON, and only about what is new.
use super::{link, Ask};
use control_core::event::{self, Event};
use control_core::settings;
use serde_json::{json, Map, Value};
use std::io::{BufRead, Read, Write};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The option that Skylight starts it with.
pub const OPTION: &str = "--plugin";
/// A longer line is not read.
const LONG: u64 = 65536;
/// Temperatures change without telling, so they are read this often.
const EVERY: Duration = Duration::from_secs(10);
/// Changes come in groups.
const GROUP: Duration = Duration::from_millis(80);
/// How long Skylight may take to write down what was chosen here before.
const SETTLE: Duration = Duration::from_secs(3);

type Values = Map<String, Value>;

#[derive(Debug, PartialEq)]
enum Word {
    /// The settings on its page in Skylight.
    Told(Values),
    /// A button there or on the card.
    Do(String),
    /// Something here is different now.
    Look,
}

impl Word {
    fn read(line: &[u8]) -> Option<Self> {
        let mut v: Value = serde_json::from_slice(line).ok()?;
        if let Some(what) = v["do"].as_str() {
            return Some(Self::Do(what.into()));
        }
        if v["tell"] != "settings" {
            return None;
        }
        match v["is"].take() {
            Value::Object(all) => Some(Self::Told(all)),
            _ => None,
        }
    }
}

/// Where the settings are. They stay the same ones as without Skylight.
trait Home {
    fn load(&self) -> Values;
    fn put(&mut self, name: &str, value: &Value) -> Result<(), String>;
}

struct Real(Ask);

impl Home for Real {
    fn load(&self) -> Values {
        let s = settings::load();
        let black = s.black.unwrap_or(control_glass::theme::Theme::default().black).clamp(0.0, 1.0);
        let all = json!({"black": (black * 100.0).round() as u32, "seen": s.seen, "hz": s.auto_hz, "greet": !s.quiet});
        all.as_object().cloned().unwrap_or_default()
    }

    fn put(&mut self, name: &str, value: &Value) -> Result<(), String> {
        let on = value == true;
        match name {
            "black" => {
                let black = value.as_u64().ok_or("Not a number.")?.min(100) as f32 / 100.0;
                settings::try_update(|s| s.black = Some(black))?;
            }
            "seen" => settings::try_update(|s| s.seen = on)?,
            "hz" => (self.0)("set_auto_hz", json!({"on": on})).map(|_| ())?,
            "greet" => (self.0)("set_greet", json!({"on": on})).map(|_| ())?,
            _ => {}
        }
        Ok(())
    }
}

/// What one end of the line knows.
struct Talk<H, W> {
    home: H,
    to: W,
    ask: Ask,
    since: Instant,
    /// Skylight knows what was chosen here. Until then what it tells is older.
    settled: bool,
    said: Values,
    card: String,
}

impl<H: Home, W: Write> Talk<H, W> {
    fn new(home: H, to: W, ask: Ask) -> Self {
        Self { home, to, ask, since: Instant::now(), settled: false, said: Values::new(), card: String::new() }
    }

    fn say(&mut self, what: &Value) -> std::io::Result<()> {
        writeln!(self.to, "{what}")?;
        self.to.flush()
    }

    fn hear(&mut self, word: Word) {
        match word {
            Word::Do(what) => {
                let answer = link::answer(self.ask, &what);
                if let Some(why) = answer["error"].as_str() {
                    eprintln!("{why}");
                }
            }
            Word::Told(all) => self.told(all),
            Word::Look => {}
        }
    }

    fn told(&mut self, all: Values) {
        let mine = self.home.load();
        let new: Vec<_> = all.into_iter().filter(|(name, value)| mine.get(name).is_some_and(|m| m != value)).collect();
        if !self.settled && !new.is_empty() && self.since.elapsed() < SETTLE {
            return;
        }
        self.settled = true;
        for (name, value) in &new {
            // What did not work is told back below, so the page shows what is true.
            if let Err(why) = self.home.put(name, value) {
                event::failed(why);
            }
            self.said.insert(name.clone(), value.clone());
        }
        if new.iter().any(|(name, _)| name == "black" || name == "seen") {
            event::post(Event::News("look", Value::Null));
        }
        if !new.is_empty() {
            event::post(Event::Changed);
        }
    }

    /// Tells what is different since the last time.
    fn look(&mut self) -> std::io::Result<()> {
        let mine = self.home.load();
        if mine != self.said {
            self.say(&json!({"ask": "set", "is": mine}))?;
            self.said = mine;
        }
        let card = link::answer(self.ask, "card");
        let text = card.to_string();
        if text != self.card {
            self.say(&json!({"ask": "card", "card": card}))?;
            self.card = text;
        }
        Ok(())
    }

    /// Until either side hangs up.
    fn run(mut self, words: &Receiver<Word>) {
        while self.look().is_ok() {
            match words.recv_timeout(EVERY) {
                Ok(word) => self.hear(word),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            std::thread::sleep(GROUP);
            while let Ok(word) = words.try_recv() {
                self.hear(word);
            }
        }
    }
}

/// Reads what Skylight says, until it hangs up. What makes no sense is left out.
fn read(mut from: impl BufRead, hear: impl Fn(Word)) {
    let mut line = vec![];
    loop {
        line.clear();
        match from.by_ref().take(LONG).read_until(b'\n', &mut line) {
            Ok(1..) if line.ends_with(b"\n") => {}
            _ => return,
        }
        if let Some(word) = Word::read(&line) {
            hear(word);
        }
    }
}

static WORDS: OnceLock<Sender<Word>> = OnceLock::new();

/// Something changed, so Skylight should hear of it. Without Skylight this does nothing.
pub fn look() {
    if let Some(words) = WORDS.get() {
        let _ = words.send(Word::Look);
    }
}

/// Talks with Skylight for as long as it is there, and quits with it.
pub fn start(ask: Ask) {
    let (send, words) = channel();
    let _ = WORDS.set(send.clone());
    std::thread::spawn(move || Talk::new(Real(ask), std::io::stdout(), ask).run(&words));
    std::thread::spawn(move || {
        read(std::io::stdin().lock(), |word| drop(send.send(word)));
        event::post(Event::Quit);
        // In case a window is busy. Skylight waits a little longer than this.
        std::thread::sleep(Duration::from_secs(1));
        std::process::exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Told(Arc<Mutex<Vec<u8>>>);

    impl Told {
        fn take(&self) -> Vec<Value> {
            let all = std::mem::take(&mut *self.0.lock().unwrap());
            String::from_utf8(all).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
        }
    }

    impl Write for Told {
        fn write(&mut self, all: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(all);
            Ok(all.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Settings in memory. The refresh rate cannot be changed here.
    struct Drawer(Values);

    impl Home for Drawer {
        fn load(&self) -> Values {
            self.0.clone()
        }
        fn put(&mut self, name: &str, value: &Value) -> Result<(), String> {
            if name == "hz" {
                return Err("No screen.".into());
            }
            self.0.insert(name.into(), value.clone());
            Ok(())
        }
    }

    fn values(black: u32, hz: bool) -> Values {
        json!({"black": black, "seen": false, "hz": hz, "greet": true}).as_object().unwrap().clone()
    }

    fn talk(told: &Told) -> Talk<Drawer, Told> {
        Talk::new(Drawer(values(60, false)), told.clone(), |_, _| Ok(json!({"cpuTemp": 60})))
    }

    #[test]
    fn what_was_chosen_here_comes_first() {
        let told = Told::default();
        let mut t = talk(&told);
        t.look().unwrap();
        let first = told.take();
        assert_eq!((&first[0], &first[1]["ask"]), (&json!({"ask": "set", "is": values(60, false)}), &json!("card")));
        // Skylight had something older, and learns.
        t.hear(Word::Told(values(0, true)));
        assert_eq!(t.home.0, values(60, false));
        t.hear(Word::Told(values(60, false)));
        // From now on it counts.
        t.hear(Word::Told(values(30, false)));
        assert_eq!(t.home.0, values(30, false));
        t.look().unwrap();
        assert!(told.take().is_empty(), "Skylight knows that already");
    }

    #[test]
    fn a_skylight_that_never_agrees_counts_after_a_while() {
        let mut t = talk(&Told::default());
        t.since -= SETTLE;
        t.hear(Word::Told(values(0, false)));
        assert_eq!(t.home.0, values(0, false));
    }

    #[test]
    fn what_did_not_work_is_told_back() {
        let told = Told::default();
        let mut t = talk(&told);
        t.look().unwrap();
        t.hear(Word::Told(values(60, false)));
        told.take();
        t.hear(Word::Told(values(60, true)));
        t.look().unwrap();
        assert_eq!(told.take(), [json!({"ask": "set", "is": values(60, false)})]);
    }

    #[test]
    fn odd_lines_are_left_out() {
        let text = "{\"do\":\"show\"}\nnonsense\n[]\n{\"tell\":\"theme\",\"is\":{}}\n{\"tell\":\"settings\",\"is\":4}\n\
            {\"tell\":\"settings\",\"is\":{\"black\":5}}\n{\"do\":\"show\"}";
        let all = Mutex::new(vec![]);
        read(text.as_bytes(), |w| all.lock().unwrap().push(w));
        let black = json!({"black": 5}).as_object().unwrap().clone();
        // The last line has no end, so it is only a part of one.
        assert_eq!(all.into_inner().unwrap(), [Word::Do("show".into()), Word::Told(black)]);
    }

    /// The page in Skylight, and what is told about it, have to be the same.
    #[test]
    fn its_page_has_what_it_understands() {
        let page: Value = serde_json::from_str(include_str!("../../../../packaging/plugin/plugin.json")).unwrap();
        assert_eq!(page["command"], json!(["skylight-control.exe", OPTION]));
        let here = Real(|_, _| Err(String::new())).load();
        let mut names: Vec<&str> = here.keys().map(String::as_str).collect();
        for s in page["settings"].as_array().unwrap() {
            let id = s["id"].as_str().unwrap();
            if s["type"] == "button" {
                assert!(control_core::command::Command::read(&id.split(' ').collect::<Vec<_>>()).is_some(), "{id}");
                continue;
            }
            let at = names.iter().position(|n| *n == id).unwrap_or_else(|| panic!("{id} means nothing"));
            names.remove(at);
            assert_eq!(s["type"] == "number", here[id].is_number(), "{id}");
        }
        assert!(names.is_empty(), "not on the page: {names:?}");
    }
}
