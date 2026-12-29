//! How `skylight-control set mode silent` or a card in Skylight reaches the Skylight Control that
//! runs. It waits on a pipe that only this user can write to, which costs nothing. The other way
//! round, alerts go to the island of Skylight if it takes them.
use super::Ask;
use control_core::action::Action;
use control_core::command::{card, Command, USAGE};
use control_core::event::{failed, post, Event, Notice};
use control_core::skylight::alert;
use control_core::state::State;
use control_hardware::keys;
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::Pipes::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

/// More than any command has.
const LONGEST: usize = 200;

/// Every signed-in user has one of their own.
fn name() -> String {
    let mut session = 0;
    let _ = unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
    format!(r"\\.\pipe\skylight-control-{session}")
}

fn open(name: &str, first: bool) -> windows::core::Result<File> {
    let mode = if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX };
    let kind = PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    // Without other wishes only this user, administrators and Windows itself can write to it.
    let pipe = unsafe { CreateNamedPipeW(&HSTRING::from(name), mode, kind, PIPE_UNLIMITED_INSTANCES, 8192, 512, 0, None) };
    if pipe.is_invalid() {
        return Err(windows::core::Error::from_thread());
    }
    // SAFETY: a new handle that nobody else has.
    Ok(unsafe { File::from_raw_handle(pipe.0) })
}

/// Answers on a thread of its own for as long as the program runs.
pub fn listen(ask: Ask) {
    serve(name(), move |text| answer(ask, text));
}

fn serve(name: String, answer: impl Fn(&str) -> Value + Clone + Send + 'static) {
    std::thread::spawn(move || {
        let mut next = open(&name, true);
        while let Ok(pipe) = next {
            let come = unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) };
            if come.is_err_and(|e| e.code() != ERROR_PIPE_CONNECTED.to_hresult()) {
                std::thread::sleep(Duration::from_millis(200));
            }
            next = open(&name, false);
            let answer = answer.clone();
            // One that says nothing keeps nobody else waiting.
            std::thread::spawn(move || {
                let (mut pipe, mut text) = (pipe, [0; LONGEST]);
                let Ok(n) = pipe.read(&mut text) else { return };
                let reply = answer(&String::from_utf8_lossy(&text[..n]));
                let _ = pipe.write_all(reply.to_string().as_bytes());
                // Until it was read.
                let _ = pipe.sync_all();
            });
        }
    });
}

fn state(ask: Ask) -> Result<State, String> {
    let state = ask("get_state", Value::Null)?;
    serde_json::from_value(state).map_err(|e| e.to_string())
}

pub fn answer(ask: Ask, text: &str) -> Value {
    let words: Vec<&str> = text.split_whitespace().collect();
    match Command::read(&words) {
        Some(Command::Card) => state(ask).map_or_else(|why| json!({"title": "Skylight Control", "text": why, "icon": "alert"}), |s| card(&s)),
        Some(Command::Status) => state(ask).map_or_else(|why| json!({"error": why}), |s| json!(s)),
        Some(Command::Show) => {
            post(Event::Show);
            Value::Null
        }
        Some(Command::Do(Action::Mode(mode))) => {
            // Whoever asked shows it, so the indicator does not have to.
            match ask("set_mode", json!({"mode": mode})) {
                Ok(_) => post(Event::Changed),
                Err(why) => {
                    failed(why.clone());
                    return json!({"error": why});
                }
            }
            Value::Null
        }
        // Anything that could close programs asks in the panel first.
        Some(Command::Do(action)) => {
            keys::perform(action);
            Value::Null
        }
        None => json!({"error": "Unknown command."}),
    }
}

/// None if Skylight Control does not run.
fn ask(name: &str, text: &str) -> Option<String> {
    let mut pipe = None;
    for _ in 0..20 {
        // It may know who asks, but not act as them.
        match File::options().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name) {
            Ok(p) => pipe = Some(p),
            // Between two that ask at the same time.
            Err(e) if e.raw_os_error() == Some(231) => {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            Err(_) => {}
        }
        break;
    }
    let mut pipe = pipe?;
    // Only the program the user is in may bring a window forward, or let another one do it.
    let mut other = 0;
    unsafe {
        if GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut other).is_ok() {
            let _ = AllowSetForegroundWindow(other);
        }
    }
    pipe.write_all(text.as_bytes()).ok()?;
    let mut reply = String::new();
    let _ = pipe.read_to_string(&mut reply);
    Some(reply)
}

/// Where Skylight listens.
pub const ISLAND: &str = r"\\.\pipe\skylight";
/// Skylight answers in a few milliseconds. Later than this the pill has to be there.
const PATIENCE: Duration = Duration::from_millis(40);
/// For what nobody pressed a key for. An island that is busy shows it a little later, and with
/// less patience the pill would show it as well.
const TIME: Duration = Duration::from_secs(1);

fn patience(n: &Notice) -> Duration {
    if matches!(n.kind.as_str(), "device" | "low" | "updates") { TIME } else { PATIENCE }
}

/// Tells the island on `name` one after the other. `rest` gets what it does not show.
pub fn island(name: String, rest: impl Fn(Notice) + Send + 'static) -> Sender<Notice> {
    let (send, get) = channel::<Notice>();
    std::thread::spawn(move || {
        for n in get {
            if !shown(&name, &alert(&n), patience(&n)) {
                rest(n);
            }
        }
    });
    send
}

/// Without Skylight this is over at once. One that is older, or where the plugin is
/// switched off, hangs up without a word.
fn shown(name: &str, alert: &Value, patience: Duration) -> bool {
    let end = Instant::now() + patience;
    let mut pipe = loop {
        match File::options().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name) {
            Ok(p) => break p,
            Err(e) if e.raw_os_error() == Some(231) && Instant::now() < end => std::thread::sleep(Duration::from_millis(1)),
            Err(_) => return false,
        }
    };
    if pipe.write_all(format!("{alert}\n").as_bytes()).is_err() {
        return false;
    }
    const YES: &[u8] = b"shown";
    loop {
        let mut there = 0;
        // Reading would wait for as long as the other side likes.
        if unsafe { PeekNamedPipe(HANDLE(pipe.as_raw_handle()), None, 0, None, Some(&mut there), None) }.is_err() {
            return false;
        }
        if there as usize >= YES.len() {
            let mut reply = [0; YES.len()];
            return pipe.read_exact(&mut reply).is_ok() && reply == YES;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// For whoever starts the program with a command. The code it ends with, None if it has none.
pub fn command(args: &[String]) -> Option<i32> {
    let first = args.first()?;
    if first.starts_with("--") && first != "--help" {
        return None;
    }
    // A program with windows has no console of its own, not even the one it was started from.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some(command) = Command::read(&words) else {
        println!("{USAGE}");
        return Some(if first == "--help" || first == "help" { 0 } else { 2 });
    };
    // Skylight starts the same command again for a button.
    let button = std::env::var("SKYLIGHT_ACTION").ok().filter(|b| command == Command::Card && !b.is_empty());
    let reply = ask(&name(), &button.clone().unwrap_or_else(|| words.join(" ")));
    let Some(reply) = reply else {
        if command == Command::Card {
            println!("{}", json!({"hidden": true}));
            return Some(0);
        }
        eprintln!("Skylight Control is not running.");
        return Some(1);
    };
    let read = serde_json::from_str::<Value>(&reply).unwrap_or_default();
    if let Some(why) = read["error"].as_str() {
        eprintln!("{why}");
        return Some(1);
    }
    // After a button Skylight asks for a new card by itself.
    if button.is_none() && !read.is_null() {
        println!("{reply}");
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_get_answers_one_and_many() {
        let name = format!(r"\\.\pipe\skylight-control-test-{}", std::process::id());
        assert_eq!(ask(&name, "card"), None, "nobody is there yet");
        serve(name.clone(), |text| json!({"heard": text, "long": "x".repeat(20_000)}));
        std::thread::sleep(Duration::from_millis(100));
        // One that connects and says nothing.
        let _mute = File::options().read(true).write(true).open(&name).unwrap();
        let all: Vec<_> = (0..12).map(|i| {
            let name = name.clone();
            std::thread::spawn(move || (i, ask(&name, &format!("set {i}")).unwrap()))
        }).collect();
        for (i, reply) in all.into_iter().map(|t| t.join().unwrap()) {
            let v: Value = serde_json::from_str(&reply).unwrap();
            assert_eq!((v["heard"].as_str().unwrap(), v["long"].as_str().unwrap().len()), (format!("set {i}").as_str(), 20_000));
        }
    }

    /// An island that does `then` with every line it gets.
    fn pretend(label: &str, then: impl Fn(File, String) + Send + 'static) -> String {
        let name = format!(r"\\.\pipe\skylight-control-island-{label}-{}", std::process::id());
        let kind = PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let open = move |name: &str| unsafe {
            let pipe = CreateNamedPipeW(&HSTRING::from(name), PIPE_ACCESS_DUPLEX, kind, PIPE_UNLIMITED_INSTANCES, 256, 4096, 0, None);
            File::from_raw_handle(pipe.0)
        };
        let (mut next, own) = (open(&name), name.clone());
        std::thread::spawn(move || loop {
            let _ = unsafe { ConnectNamedPipe(HANDLE(next.as_raw_handle()), None) };
            let mut pipe = std::mem::replace(&mut next, open(&own));
            let (mut text, mut one) = (vec![], [0]);
            while !text.ends_with(b"\n") && pipe.read(&mut one).is_ok_and(|n| n > 0) {
                text.push(one[0]);
            }
            then(pipe, String::from_utf8(text).unwrap());
        });
        name
    }

    fn notices(count: u32) -> Vec<Notice> {
        (0..count).map(|value| Notice { kind: "brightness".into(), label: format!("{value}%"), value }).collect()
    }

    #[test]
    fn the_island_shows_alerts_in_order() {
        let (heard, get) = channel();
        let name = pretend("yes", move |mut pipe, text| {
            let _ = pipe.write_all(b"shown");
            let _ = pipe.sync_all();
            let _ = heard.send(serde_json::from_str::<Value>(&text).unwrap()["level"].as_u64().unwrap());
        });
        let (rest, left) = channel();
        let send = island(name, move |n| rest.send(n).unwrap());
        for n in notices(30) {
            send.send(n).unwrap();
        }
        let all: Vec<u64> = (0..30).map(|_| get.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        assert_eq!(all, (0..30).collect::<Vec<_>>());
        assert!(left.try_recv().is_err(), "nothing is shown twice");
    }

    #[test]
    fn a_busy_island_gets_time_for_what_can_wait() {
        let name = pretend("busy", |mut pipe, _| {
            std::thread::sleep(Duration::from_millis(250));
            let _ = pipe.write_all(b"shown");
            let _ = pipe.sync_all();
        });
        let (rest, left) = channel();
        let send = island(name, move |n| rest.send(n).unwrap());
        for kind in ["device", "mode"] {
            send.send(Notice { kind: kind.into(), label: "x".into(), value: 1 }).unwrap();
        }
        assert_eq!(left.recv_timeout(Duration::from_secs(5)).unwrap().kind, "mode", "a key gets its answer at once");
        assert!(left.recv_timeout(Duration::from_millis(400)).is_err(), "the other one is on the island only");
    }

    /// To look at it: SKYLIGHT_PIPE names a Skylight that was started for this.
    #[test]
    #[ignore = "needs a Skylight that runs"]
    fn a_real_island_shows_them() {
        let name = std::env::var("SKYLIGHT_PIPE").expect("the name of the pipe");
        for (kind, label, value) in [
            ("mode", "Turbo", 1), ("mic", "Muted", 1), ("brightness", "60%", 60), ("power", "Silent · 60 Hz", 0),
            ("low", "Battery 20%", 20), ("display", "165 Hz", 165), ("error", "The fan did not answer.", 0),
        ] {
            let n = Notice { kind: kind.into(), label: label.into(), value };
            let start = Instant::now();
            assert!(shown(&name, &alert(&n), PATIENCE), "{kind}");
            println!("{kind} {:?}", start.elapsed());
            std::thread::sleep(Duration::from_millis(2600));
        }
    }

    #[test]
    fn the_pill_shows_what_the_island_does_not() {
        let quiet = std::sync::Mutex::new(vec![]);
        for (label, name, most) in [
            ("none", r"\\.\pipe\skylight-control-island-none".to_string(), 30),
            ("an old one", pretend("old", |pipe, _| drop(pipe)), 40),
            ("another answer", pretend("odd", |mut pipe, _| { let _ = pipe.write_all(b"never"); let _ = pipe.sync_all(); }), 40),
            ("one that hangs", pretend("mute", move |pipe, _| quiet.lock().unwrap().push(pipe)), 150),
        ] {
            let (rest, left) = channel();
            let send = island(name, move |n| rest.send(n).unwrap());
            let n = notices(3).pop().unwrap();
            let from = Instant::now();
            send.send(n.clone()).unwrap();
            assert_eq!(left.recv_timeout(Duration::from_secs(5)).unwrap(), n, "{label}");
            let took = from.elapsed().as_millis();
            println!("{label}: {took} ms");
            assert!(took < most * 4, "{label} took {took} ms");
        }
    }

    #[test]
    fn nonsense_does_nothing() {
        for text in ["", "set mode 9", "restart", "set gpu eco now", "card; restart"] {
            assert_eq!(answer(|_, _| panic!("it was asked for something"), text)["error"], "Unknown command.", "{text}");
        }
    }
}
