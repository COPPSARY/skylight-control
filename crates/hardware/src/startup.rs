//! "Run on startup" via the per-user Run key. Keep in sync with startup.nsh.
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::*;

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("SkylightControl");

pub fn enabled() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

/// Whether the Skylight that brought this program along opens when the user signs in.
pub fn with_skylight() -> bool {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Skylight"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) };
    let end = text.iter().position(|c| *c == 0).unwrap_or(0);
    read.is_ok() && std::env::current_exe().is_ok_and(|me| brings(&String::from_utf16_lossy(&text[..end]), &me))
}

/// Whether `command` starts a program that has `me` in a folder beside it.
fn brings(command: &str, me: &std::path::Path) -> bool {
    let command = command.trim();
    let program = command.strip_prefix('"').map_or(command, |c| c.split('"').next().unwrap_or(c));
    let real = |p: Option<&std::path::Path>| p.and_then(|p| std::fs::canonicalize(p).ok());
    let theirs = real(std::path::Path::new(program).parent());
    theirs.is_some() && theirs == real(me.parent().and_then(|p| p.parent()))
}

pub fn set(on: bool) -> Result<(), String> {
    let r = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain(Some(0)).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(cmd.as_ptr().cast()), (cmd.len() * 2) as u32) }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) }
    };
    if r.is_ok() || (!on && !enabled()) { Ok(()) } else { Err(format!("Could not update startup setting ({}).", r.0)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_skylight_it_came_with_counts() {
        let base = std::env::temp_dir().join(format!("skylight-control-start-{}", std::process::id()));
        for folder in ["one two/control", "other"] {
            std::fs::create_dir_all(base.join(folder)).unwrap();
        }
        let me = base.join("one two/control/skylight-control.exe");
        let start = |folder: &str| format!("\"{}\"", base.join(folder).join("skylight.exe").display());
        assert!(brings(&start("one two"), &me));
        assert!(brings(&format!("{} --quiet", start("ONE TWO")), &me));
        assert!(!brings(&start("other"), &me) && !brings(&start("gone"), &me) && !brings("", &me));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
