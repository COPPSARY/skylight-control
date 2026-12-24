//! Where Armourless keeps its files. Both folders are as in earlier versions.
use std::path::PathBuf;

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
    return base("APPDATA", "").map(|d| d.join("Armourless"));
    #[cfg(not(windows))]
    base("XDG_CONFIG_HOME", ".config").map(|d| d.join("armourless"))
}

/// Caches and accessory profiles of this computer.
pub fn local() -> Option<PathBuf> {
    #[cfg(windows)]
    return base("LOCALAPPDATA", "").map(|d| d.join("com.nithkidd.armourless"));
    #[cfg(not(windows))]
    base("XDG_DATA_HOME", ".local/share").map(|d| d.join("armourless"))
}
