//! Armourless as a plugin of Skylight: a folder with one file, which names the
//! command that prints the card. Skylight asks its user before it runs that.
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::{fs, io};

const NAME: &str = "armourless";
/// Seconds between two cards.
const EVERY: u32 = 10;
/// Skylight takes no command that does not fit in its settings.
const LONGEST: usize = 60;

/// Where Skylight keeps its settings, if it is there.
fn home() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.map(|b| b.join("Skylight")).filter(|p| p.is_dir())
}

/// Whether Armourless is one of the plugins. None without Skylight.
pub fn added() -> Option<bool> {
    home().map(|h| ours(&h.join("plugins").join(NAME)))
}

pub fn set(on: bool) -> Result<(), String> {
    let home = home().ok_or("Skylight is not installed.")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    change(&home.join("plugins").join(NAME), &exe, on)
}

/// Somebody else could have a plugin with the same name.
fn ours(folder: &Path) -> bool {
    let read = fs::read(folder.join("plugin.json")).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok());
    let command = read.as_ref().and_then(|v| v["command"].as_array());
    command.is_some_and(|c| {
        let program = c.first().and_then(Value::as_str).unwrap_or_default().to_lowercase();
        program.contains(NAME) && c.get(1).is_some_and(|w| w == "card")
    })
}

fn change(folder: &Path, exe: &Path, on: bool) -> Result<(), String> {
    let file = folder.join("plugin.json");
    if file.exists() && !ours(folder) {
        return Err("Skylight has another plugin with this name.".into());
    }
    let done = if on {
        let program = way(folder, exe).ok_or("Armourless is in a folder whose name is too long for Skylight.")?;
        let plugin = json!({"name": "Armourless", "command": [program, "card"], "interval": EVERY});
        fs::create_dir_all(folder).and_then(|_| fs::write(&file, serde_json::to_vec_pretty(&plugin)?))
    } else {
        // Anything the user put there as well stays.
        let gone = fs::remove_file(&file);
        let _ = fs::remove_dir(folder);
        gone.or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
    };
    done.map_err(|e| format!("Could not change the plugin: {e}"))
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
            let folder = data.join("Roaming/Skylight/plugins/armourless");
            let way = way(&folder, &data.join("Local/Armourless/armourless.exe"));
            assert_eq!(way.as_deref(), Some("../../../../Local/Armourless/armourless.exe"));
        }
        let folder = Path::new("/home/somebody/.config/Skylight/plugins/armourless");
        assert_eq!(way(folder, Path::new("/usr/bin/armourless")).as_deref(), Some("../../../../../../usr/bin/armourless"));
        let deep = format!("/{}/armourless", "long/".repeat(20));
        assert_eq!(way(folder, Path::new(&deep)), None);
    }

    #[test]
    fn it_comes_and_goes_and_leaves_others_alone() {
        let base = std::env::temp_dir().join(format!("armourless-skylight-{}", std::process::id()));
        let folder = base.join("plugins/armourless");
        let exe = base.join("armourless");
        change(&folder, &exe, true).unwrap();
        assert!(ours(&folder));
        let v: Value = serde_json::from_slice(&fs::read(folder.join("plugin.json")).unwrap()).unwrap();
        assert_eq!(v["command"], json!(["../../armourless", "card"]));
        change(&folder, &exe, false).unwrap();
        change(&folder, &exe, false).unwrap();
        assert!(!folder.exists());
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.json"), r#"{"command": ["python", "main.py"]}"#).unwrap();
        assert!(change(&folder, &exe, true).is_err() && change(&folder, &exe, false).is_err());
        assert!(folder.join("plugin.json").exists());
        fs::remove_dir_all(&base).unwrap();
    }
}
