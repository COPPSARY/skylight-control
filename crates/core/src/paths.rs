//! Where Skylight Control keeps its files.
#[cfg(any(windows, test))]
use std::{fs, path::Path};
use std::path::PathBuf;

#[cfg(windows)]
const NAME: &str = "SkylightControl";
#[cfg(not(windows))]
const NAME: &str = "skylight-control";

#[cfg(windows)]
fn base(var: &str, _: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}
#[cfg(not(windows))]
fn base(var: &str, home: &str) -> Option<PathBuf> {
    // Relative values are to be ignored, says the XDG specification.
    let set = std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute());
    set.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(home)))
}

/// Settings the user would want to keep.
pub fn config() -> Option<PathBuf> {
    #[cfg(windows)]
    return base("APPDATA", "").map(|d| d.join(NAME));
    #[cfg(not(windows))]
    base("XDG_CONFIG_HOME", ".config").map(|d| d.join(NAME))
}

/// Caches and accessory profiles of this computer.
pub fn local() -> Option<PathBuf> {
    #[cfg(windows)]
    return base("LOCALAPPDATA", "").map(|d| d.join(NAME).join("data"));
    #[cfg(not(windows))]
    base("XDG_DATA_HOME", ".local/share").map(|d| d.join(NAME))
}

/// Takes over what is known from when it was called Armourless. Those files stay, so
/// that going back to an old version loses nothing.
#[cfg(windows)]
pub fn adopt() {
    let old = |var, name| base(var, "").map(|d| d.join(name));
    for (from, to) in [(old("APPDATA", "Armourless"), config()), (old("LOCALAPPDATA", "com.nithkidd.armourless"), local())] {
        if let (Some(from), Some(to)) = (from, to) {
            let _ = copy(&from, &to);
        }
    }
}

/// Nothing if there is something already.
#[cfg(any(windows, test))]
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() || !from.is_dir() {
        return Ok(());
    }
    // Under another name until all of it is there.
    let part = to.with_extension("part");
    let _ = fs::remove_dir_all(&part);
    walk(from, &part)?;
    fs::rename(part, to)
}

#[cfg(any(windows, test))]
fn walk(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for one in fs::read_dir(from)?.flatten() {
        let (kind, new) = (one.file_type()?, to.join(one.file_name()));
        // What the browser of the old panel kept is of no use.
        if kind.is_dir() && one.file_name() != "EBWebView" {
            walk(&one.path(), &new)?;
        } else if kind.is_file() {
            fs::copy(one.path(), new)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_files_are_taken_over_once() {
        let base = std::env::temp_dir().join(format!("skylight-control-paths-{}", std::process::id()));
        let (old, new) = (base.join("old"), base.join("new/data"));
        copy(&old, &new).unwrap();
        assert!(!new.exists(), "there was nothing");
        for d in ["profiles", "EBWebView/Default"] {
            fs::create_dir_all(old.join(d)).unwrap();
        }
        fs::write(old.join("settings.json"), "1").unwrap();
        fs::write(old.join("profiles/mouse.json"), "2").unwrap();
        fs::write(old.join("EBWebView/Default/cache"), "3").unwrap();
        copy(&old, &new).unwrap();
        assert_eq!(fs::read(new.join("profiles/mouse.json")).unwrap(), b"2");
        assert!(!new.join("EBWebView").exists() && old.join("settings.json").exists());
        // Newer ones are never replaced.
        fs::write(new.join("settings.json"), "new").unwrap();
        copy(&old, &new).unwrap();
        assert_eq!(fs::read(new.join("settings.json")).unwrap(), b"new");
        fs::remove_dir_all(&base).unwrap();
    }
}
