//! Skylight Control as a plugin of Skylight: a folder with its logo, and a file that names
//! the command that prints the card. Skylight asks its user before it runs that.
use crate::event::Notice;
use crate::settings;
use crate::state::{SILENT, TURBO};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{fs, io};

const NAME: &str = "skylight-control";
/// What it was called before.
const OLD: &str = "armourless";
/// Seconds between two cards.
const EVERY: u32 = 10;
/// Skylight takes no command that does not fit in its settings.
const LONGEST: usize = 60;
const GREEN: &str = "#30d158";
const ORANGE: &str = "#ff9f0a";
const RED: &str = "#ff453a";
/// Skylight shows it beside the name.
const LOGO: &[u8] = include_bytes!("../assets/logo.png");

/// Where Skylight keeps its settings, if it is there.
fn home() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.map(|b| b.join("Skylight")).filter(|p| p.is_dir())
}

static GUEST: AtomicBool = AtomicBool::new(false);

/// Skylight started it, as the plugin that comes with it.
pub fn join() {
    GUEST.store(true, Ordering::Relaxed);
}

/// Whether Skylight starts, ends and updates it, so it does none of that by itself.
pub fn guest() -> bool {
    GUEST.load(Ordering::Relaxed)
}

/// Whether Skylight Control is one of the plugins. None without Skylight, and when it came with it.
pub fn added() -> Option<bool> {
    if guest() {
        return None;
    }
    home().map(|h| ours(&h.join("plugins").join(NAME)))
}

/// Whether Skylight itself says when a Bluetooth device connects, as long as it runs.
pub fn tells_bluetooth() -> bool {
    home().and_then(|h| fs::read_to_string(h.join("settings.txt")).ok()).is_some_and(|t| bluetooth(&t))
}

/// One that is too old for it has no such line.
fn bluetooth(settings: &str) -> bool {
    let last = settings.lines().filter_map(|l| l.split_once('=')).rfind(|(key, _)| key.trim() == "bluetooth_alerts");
    last.is_some_and(|(_, value)| matches!(value.trim(), "yes" | "true" | "on" | "1"))
}

/// What the user chose, which also counts from then on.
pub fn choose(on: bool) -> Result<(), String> {
    set(on)?;
    settings::try_update(|s| s.skylight = Some(on))
}

fn set(on: bool) -> Result<(), String> {
    let home = home().ok_or("Skylight is not installed.")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    change(&home.join("plugins").join(NAME), &exe, on)?;
    let old = home.join("plugins").join(OLD);
    if ours(&old) { change(&old, &exe, false) } else { Ok(()) }
}

/// At the start. Adds itself once, when Skylight is there and nobody decided yet. Later the
/// plugin may only be from an older version. The command stays the same, so it stays
/// switched on in Skylight. True if it was added now, as Skylight then waits for a yes.
pub fn renew() -> bool {
    // Skylight asks once more, as the command has another name now.
    if home().is_some_and(|h| ours(&h.join("plugins").join(OLD))) {
        let _ = set(true);
    }
    let Some(folder) = home().map(|h| h.join("plugins").join(NAME)) else { return false };
    let Ok(exe) = std::env::current_exe() else { return false };
    let decided = settings::load().skylight;
    match step(&folder, &exe, decided) {
        Step::Leave => false,
        Step::Renew => {
            let _ = change(&folder, &exe, true);
            false
        }
        // Decided first: a plugin the user takes out by hand must not come back.
        Step::Add => settings::try_update(|s| s.skylight = Some(true)).is_ok() && change(&folder, &exe, true).is_ok(),
    }
}

#[derive(Debug, PartialEq)]
enum Step {
    Leave,
    Renew,
    Add,
}

fn step(folder: &Path, exe: &Path, decided: Option<bool>) -> Step {
    if ours(folder) {
        // One that starts another copy stays, unless that copy is gone.
        let lost = !program(folder).is_some_and(|p| p.exists());
        return if starts(folder, exe) || (lost && decided != Some(false)) { Step::Renew } else { Step::Leave };
    }
    if decided.is_none() && !folder.join("plugin.json").exists() { Step::Add } else { Step::Leave }
}

/// Before this program is removed. A plugin that starts another copy stays.
pub fn leave() {
    let Some(folder) = home().map(|h| h.join("plugins").join(NAME)) else { return };
    let (Ok(exe), true) = (std::env::current_exe(), ours(&folder)) else { return };
    if starts(&folder, &exe) {
        let _ = change(&folder, &exe, false);
        // Installed once more, it adds itself again.
        if settings::load().skylight == Some(true) {
            settings::update(|s| s.skylight = None);
        }
    }
}

/// What a key just did, for the island to show. A click on it opens the panel.
pub fn alert(n: &Notice) -> Value {
    let (says, about) = n.words();
    let level = n.level().map(|l| (l.clamp(0.0, 1.0) * 100.0).round() as u32);
    let (title, text) = match n.kind.as_str() {
        // The level moves, so its name comes first.
        _ if level.is_some() => (about, says),
        // Only what was done because of the charger. The island tells of the charger itself.
        "power" if n.label == says => (says, ""),
        "error" => ("Skylight Control", n.label.as_str()),
        _ => (says, about),
    };
    let (icon, color) = match n.kind.as_str() {
        "mode" => (match n.value { SILENT => "moon", TURBO => "bolt", _ => "balance" }, None),
        "display" => ("screen", None),
        "keyboard" | "lighting" => ("keyboard", None),
        "brightness" => ("sun", None),
        "mic" if n.value != 0 => ("mic-off", Some(RED)),
        "mic" => ("mic", Some(GREEN)),
        "power" if n.value != 0 => ("plug", Some(GREEN)),
        "power" => ("battery", None),
        "low" => ("battery", Some(ORANGE)),
        "updates" => ("download", None),
        // Skylight has no pictures of the others.
        "device" => (if n.value == 2 { "keyboard" } else { "plug" }, None),
        _ => ("alert", Some(RED)),
    };
    json!({
        "kind": "alert", "from": NAME, "about": n.kind, "title": title, "text": text,
        "icon": icon, "color": color, "level": level, "action": "show",
    })
}

fn program(folder: &Path) -> Option<PathBuf> {
    let read = fs::read(folder.join("plugin.json")).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok());
    read.as_ref().and_then(|v| v["command"][0].as_str()).map(|p| folder.join(p))
}

fn starts(folder: &Path, exe: &Path) -> bool {
    program(folder).and_then(|p| p.canonicalize().ok()).is_some_and(|p| exe.canonicalize().is_ok_and(|e| e == p))
}

/// Somebody else could have a plugin with the same name.
fn ours(folder: &Path) -> bool {
    let read = fs::read(folder.join("plugin.json")).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok());
    let command = read.as_ref().and_then(|v| v["command"].as_array());
    command.is_some_and(|c| {
        let program = c.first().and_then(Value::as_str).unwrap_or_default().to_lowercase();
        (program.contains(NAME) || program.contains(OLD)) && c.get(1).is_some_and(|w| w == "card")
    })
}

fn change(folder: &Path, exe: &Path, on: bool) -> Result<(), String> {
    let (file, logo) = (folder.join("plugin.json"), folder.join("logo.png"));
    if file.exists() && !ours(folder) {
        return Err("Skylight has another plugin with this name.".into());
    }
    let done = if on {
        let program = way(folder, exe).ok_or("Skylight Control is in a folder whose name is too long for Skylight.")?;
        let plugin = json!({
            "name": "Skylight Control", "command": [program, "card"], "interval": EVERY, "author": "nithkidd",
            "description": "Fan modes, temperatures and battery of your laptop",
            "version": env!("CARGO_PKG_VERSION"), "website": "https://github.com/COPPSARY/skylight-control",
        });
        fs::create_dir_all(folder)
            .and_then(|_| put(&logo, LOGO))
            .and_then(|_| put(&file, &serde_json::to_vec_pretty(&plugin)?))
    } else {
        // Anything the user put there as well stays.
        let gone = fs::remove_file(&file);
        if fs::read(&logo).is_ok_and(|l| l == LOGO) {
            let _ = fs::remove_file(&logo);
        }
        let _ = fs::remove_dir(folder);
        gone.or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
    };
    done.map_err(|e| format!("Could not change the plugin: {e}"))
}

/// Writes only what is new.
fn put(file: &Path, what: &[u8]) -> io::Result<()> {
    if fs::read(file).is_ok_and(|old| old == what) { Ok(()) } else { fs::write(file, what) }
}

/// The program as seen from the folder, which is the same for every user, or else in full.
fn way(folder: &Path, exe: &Path) -> Option<String> {
    let (from, to): (Vec<Component>, Vec<Component>) = (folder.components().collect(), exe.components().collect());
    let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let plain = |all: &[Component]| -> Option<Vec<String>> {
        all.iter().map(|c| c.as_os_str().to_str().map(Into::into)).collect()
    };
    let full = exe.to_str()?.replace('\\', "/");
    let short = (same > 0).then(|| {
        let mut words = vec!["..".to_string(); from.len() - same];
        words.extend(plain(&to[same..])?);
        Some(words.join("/"))
    }).flatten();
    let fits = |p: &String| p.chars().count() + " card".len() + if p.contains(' ') { 2 } else { 0 } <= LONGEST;
    short.into_iter().chain([full]).find(fits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_fits_for_every_user() {
        #[cfg(windows)]
        for user in ["ASUS", "Somebody With A Very Long Name"] {
            let data = PathBuf::from(format!("C:/Users/{user}/AppData"));
            let folder = data.join("Roaming/Skylight/plugins/skylight-control");
            let way = way(&folder, &data.join("Local/SkylightControl/skylight-control.exe"));
            assert_eq!(way.as_deref(), Some("../../../../Local/SkylightControl/skylight-control.exe"));
        }
        let folder = Path::new("/home/somebody/.config/Skylight/plugins/skylight-control");
        assert_eq!(way(folder, Path::new("/usr/bin/skylight-control")).as_deref(), Some("../../../../../../usr/bin/skylight-control"));
        let deep = format!("/{}/skylight-control", "long/".repeat(20));
        assert_eq!(way(folder, Path::new(&deep)), None);
    }

    #[test]
    fn the_island_gets_the_same_words_as_the_pill() {
        let says = |kind: &str, label: &str, value| {
            let v = alert(&Notice { kind: kind.into(), label: label.into(), value });
            assert_eq!((&v["kind"], &v["from"], &v["about"]), (&json!("alert"), &json!(NAME), &json!(kind)));
            let word = |w: &str| v[w].as_str().unwrap_or("-").to_string();
            (word("title"), word("text"), word("icon"), v["level"].as_u64())
        };
        let is = |a: &str, b: &str, c: &str, level| (a.to_string(), b.to_string(), c.to_string(), level);
        assert_eq!(says("mode", "Silent", SILENT), is("Silent", "Mode", "moon", None));
        assert_eq!(says("brightness", "70%", 70), is("Brightness", "70%", "sun", Some(70)));
        assert_eq!(says("keyboard", "High", 3), is("Keyboard", "High", "keyboard", Some(100)));
        assert_eq!(says("power", "Plugged in \u{b7} Turbo \u{b7} 240 Hz", 1), is("Plugged in", "Turbo \u{b7} 240 Hz", "plug", None));
        assert_eq!(says("power", "On battery", 0), is("On battery", "", "battery", None));
        assert_eq!(says("error", "No microphone found.", 0), is("Skylight Control", "No microphone found.", "alert", None));
    }

    #[test]
    fn its_settings_say_who_tells_of_bluetooth() {
        assert!(bluetooth("wide = no\r\nbluetooth_alerts = yes\r\n"));
        assert!(!bluetooth("bluetooth_alerts = no\npower_alerts = yes"));
        assert!(!bluetooth("# bluetooth_alerts = yes\npower_alerts = yes"));
        assert!(!bluetooth(""));
    }

    #[test]
    fn it_adds_itself_once_and_takes_no_for_an_answer() {
        let base = std::env::temp_dir().join(format!("skylight-control-first-{}", std::process::id()));
        let folder = base.join("plugins/skylight-control");
        let (exe, other) = (base.join("skylight-control"), base.join("copy/skylight-control"));
        fs::create_dir_all(base.join("copy")).unwrap();
        fs::write(&exe, "").unwrap();
        fs::write(&other, "").unwrap();
        assert_eq!(step(&folder, &exe, None), Step::Add);
        // Switched off, or taken out by hand after it was added.
        assert_eq!(step(&folder, &exe, Some(false)), Step::Leave);
        assert_eq!(step(&folder, &exe, Some(true)), Step::Leave);
        change(&folder, &exe, true).unwrap();
        assert_eq!(step(&folder, &exe, Some(true)), Step::Renew);
        // Another copy keeps its place for as long as it exists.
        change(&folder, &other, true).unwrap();
        assert_eq!(step(&folder, &exe, None), Step::Leave);
        fs::remove_file(&other).unwrap();
        assert_eq!(step(&folder, &exe, None), Step::Renew);
        assert_eq!(step(&folder, &exe, Some(false)), Step::Leave);
        // Somebody else's plugin with this name is left alone.
        fs::write(folder.join("plugin.json"), r#"{"command": ["python", "main.py"]}"#).unwrap();
        assert_eq!(step(&folder, &exe, None), Step::Leave);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn it_comes_and_goes_and_leaves_others_alone() {
        let base = std::env::temp_dir().join(format!("skylight-control-skylight-{}", std::process::id()));
        let folder = base.join("plugins/skylight-control");
        let exe = base.join("skylight-control");
        change(&folder, &exe, true).unwrap();
        assert!(ours(&folder));
        let v: Value = serde_json::from_slice(&fs::read(folder.join("plugin.json")).unwrap()).unwrap();
        assert_eq!(v["command"], json!(["../../skylight-control", "card"]));
        assert_eq!((v["version"].as_str(), v["author"].as_str()), (Some(env!("CARGO_PKG_VERSION")), Some("nithkidd")));
        assert!(v["website"].as_str().unwrap().starts_with("https://"), "Skylight opens no other");
        assert_eq!(fs::read(folder.join("logo.png")).unwrap(), LOGO);
        assert!(!starts(&folder, &exe), "there is no such program");
        fs::write(&exe, "").unwrap();
        assert!(starts(&folder, &exe) && !starts(&folder, &folder.join("plugin.json")));
        change(&folder, &exe, false).unwrap();
        change(&folder, &exe, false).unwrap();
        assert!(!folder.exists());
        // A logo of the user's own stays.
        change(&folder, &exe, true).unwrap();
        fs::write(folder.join("logo.png"), "mine").unwrap();
        change(&folder, &exe, false).unwrap();
        assert_eq!(fs::read(folder.join("logo.png")).unwrap(), b"mine");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.json"), r#"{"command": ["python", "main.py"]}"#).unwrap();
        assert!(change(&folder, &exe, true).is_err() && change(&folder, &exe, false).is_err());
        assert!(folder.join("plugin.json").exists());
        fs::remove_dir_all(&base).unwrap();
    }
}
