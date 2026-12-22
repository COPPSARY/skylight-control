//! Missing drivers are distinct from newer OEM downloads. No URLs, installers,
//! device paths or scripts are supplied by the webview.
use serde::{Deserialize, Serialize};
use std::{
    os::windows::process::CommandExt,
    process::{Command, Output},
    sync::Mutex,
};

static BUSY: Mutex<()> = Mutex::new(());
#[derive(Deserialize, Serialize, Debug)]
pub struct Missing {
    #[serde(rename(deserialize = "Name"))]
    name: Option<String>,
    #[serde(rename(deserialize = "HardwareID"))]
    hardware: Option<Vec<String>>,
}
#[derive(Deserialize, Serialize)]
pub struct Candidate {
    id: String,
    revision: u32,
    title: String,
    hardware: String,
    size: u64,
    licensed: bool,
}
fn missing() -> Result<Vec<Missing>, String> {
    let wmi = wmi::WMIConnection::new().map_err(|e| e.to_string())?;
    wmi.raw_query("SELECT Name,HardwareID FROM Win32_PnPEntity WHERE Present=TRUE AND ConfigManagerErrorCode=28").map_err(|e|e.to_string())
}
#[tauri::command]
pub async fn missing_drivers() -> Result<Vec<Missing>, String> {
    crate::blocking(missing).await
}
fn valid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn agent(selection: Option<(&str, u32)>) -> Result<Output, String> {
    let prefix = match selection {
        None => "$install=$false".to_owned(),
        Some((id, revision)) if valid(id) => {
            format!("$install=$true; $wanted='{id}'; $revision={revision}")
        }
        _ => return Err("Invalid update identity.".into()),
    };
    let mut path = [0u16; 512];
    let n =
        unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut path)) }
            as usize;
    if n == 0 || n >= path.len() {
        return Err("System directory unavailable".into());
    }
    let system = std::path::PathBuf::from(String::from_utf16_lossy(&path[..n]));
    Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .current_dir(system)
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!("{prefix}\n{}", include_str!("drivers.ps1")))
        .creation_flags(0x08000000)
        .output()
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn search_drivers() -> Result<Vec<Candidate>, String> {
    crate::blocking(|| {
        let _lock = BUSY
            .try_lock()
            .map_err(|_| "Driver operation already running.")?;
        if missing()?.is_empty() {
            return Ok(Vec::new());
        }
        let result = agent(None)?;
        if !result.status.success() {
            return Err(
                "Could not search Windows Update. Check your connection or use Windows Settings."
                    .into(),
            );
        }
        let candidates: Vec<Candidate> = serde_json::from_slice(&result.stdout)
            .map_err(|_| "Unexpected reply from Windows Update.")?;
        Ok(candidates.into_iter().filter(|c| valid(&c.id)).collect())
    })
    .await
}
pub fn helper(args: &[String]) -> i32 {
    if args.len() != 5 || args[4] != "--confirmed" || !valid(&args[2]) {
        return 1;
    }
    let Ok(revision) = args[3].parse::<u32>() else {
        return 1;
    };
    agent(Some((&args[2], revision)))
        .ok()
        .and_then(|r| r.status.code())
        .unwrap_or(1)
}
#[tauri::command]
pub async fn install_driver(id: String, revision: u32, confirmed: bool) -> Result<bool, String> {
    crate::blocking(move || {
        if !confirmed || !valid(&id) {
            return Err("Confirm a specific Windows Update driver first.".into());
        }
        let _lock = BUSY
            .try_lock()
            .map_err(|_| "Driver operation already running.")?;
        if missing()?.is_empty() {
            return Err("No devices are missing a driver.".into());
        }
        let code = crate::services::run_elevated(
            &format!("--missing-driver {id} {revision} --confirmed"),
            900_000,
        )?;
        match code {
            0 => Ok(false),
            16 => Ok(true),
            10 => Err("The device or applicable driver changed. Search again.".into()),
            12 => Err("Open Windows Update to review the license agreement.".into()),
            13 => Err("Windows Update could not download the driver.".into()),
            14 => Err("Windows requires a restart before installation.".into()),
            15 => Err("The installer reported a failure. Check Windows Update history.".into()),
            _ => Err(
                "Windows Update did not complete this operation. Check Windows Settings.".into(),
            ),
        }
    })
    .await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_installer_arguments() {
        assert!(valid("cafe0000-1234-5678-aaaa-bbbbbbbbbbbb"));
        for id in [
            "",
            "cafe0000-1234-5678-aaaa-bbbbbbbbbb' ",
            "../setup.exe",
            "cafe0000-1234-5678-aaaa-bbbbbbbbbbbc --confirm",
        ] {
            assert!(!valid(id));
        }
        assert_eq!(helper(&[]), 1);
    }
    #[test]
    #[ignore = "Reads Windows PnP state"]
    fn local_missing() {
        println!("Devices missing a driver: {}", missing().unwrap().len());
    }
}
