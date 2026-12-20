use serde::{Deserialize, Serialize};
use wmi::WMIConnection;

// Only these independently described utility services may be changed. Input,
// optimization, certificate and driver services remain protected.
const CATALOG: &[(&str, &str, &str, bool)] = &[
    ("ASUSSystemAnalysis", "System analysis", "Stopping removes vendor usage and system-analysis reporting until restarted.", true),
    ("ASUSSystemDiagnosis", "System diagnostics", "Stopping can prevent vendor diagnostic checks until restarted.", true),
    ("ASUSSoftwareManager", "Software updates", "Stopping prevents vendor software update checks until restarted. Keep another way to check updates.", true),
    ("ASUSLiveUpdateAgent", "Live update agent", "Stopping prevents vendor update delivery until restarted.", true),
    ("ASUSLinkNear", "Nearby-device connection", "Stopping can break nearby-device linking and transfer features until restarted.", true),
    ("ASUSLinkRemote", "Remote-device connection", "Stopping can break remote-device linking features until restarted.", true),
    ("ASUSSwitch", "Device migration utility", "Stopping can interrupt the vendor's device migration feature. Finish transfers first.", true),
    ("ASUSOptimization", "Hotkeys and optimization", "Protected: may be needed for hotkeys, OLED care and device integration. Armourless does not replace all of these yet.", false),
    ("AsHidService", "Hardware input support", "Protected: input and keyboard integration may depend on this service.", false),
    ("AsusAppService", "Vendor app integration", "Protected: shared vendor app features may depend on this service.", false),
    ("AsusCertService", "Certificate support", "Protected: vendor certificate functionality is not replaced by Armourless.", false),
    ("ArmouryCrateControlInterface", "Existing control-app interface", "Protected until replacement controls and hotkeys are validated. No automatic removal.", false),
    ("ArmouryCrateService", "Existing control-app service", "Protected until replacement controls and hotkeys are validated. No automatic removal.", false),
];

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NativeService {
    name: String,
    state: String,
    start_mode: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    pub id: String,
    pub title: String,
    pub state: String,
    pub start_mode: String,
    pub consequence: String,
    pub manageable: bool,
}

pub fn list() -> Result<Vec<Service>, String> {
    let connection = WMIConnection::new().map_err(|e| e.to_string())?;
    let found: Vec<NativeService> = connection
        .raw_query("SELECT Name,State,StartMode FROM Win32_Service")
        .map_err(|e| e.to_string())?;
    Ok(CATALOG
        .iter()
        .filter_map(|(id, title, consequence, manageable)| {
            found
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(id))
                .map(|s| Service {
                    id: s.name.clone(),
                    title: (*title).into(),
                    state: s.state.clone(),
                    start_mode: s.start_mode.clone(),
                    consequence: (*consequence).into(),
                    manageable: *manageable,
                })
        })
        .collect())
}

pub fn validate(id: &str, action: &str, confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("A fresh confirmation is required.".into());
    }
    if !matches!(action, "start" | "stop") {
        return Err(
            "Only Start or Stop is permitted. Startup configuration is never changed.".into(),
        );
    }
    if !CATALOG
        .iter()
        .any(|(name, _, _, allowed)| *name == id && *allowed)
    {
        return Err("This service is protected or unknown. No change was made.".into());
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename = "Win32_Service")]
struct ServiceClass;
#[derive(Deserialize)]
struct ServiceResult {
    #[serde(rename = "ReturnValue")]
    code: u32,
}

pub fn change(id: &str, action: &str, confirmed: bool) -> Result<(), String> {
    validate(id, action, confirmed)?;
    let connection = WMIConnection::new().map_err(|e| e.to_string())?;
    let result: ServiceResult = connection
        .exec_instance_method::<ServiceClass, _>(
            &format!("Win32_Service.Name=\"{id}\""),
            if action == "stop" {
                "StopService"
            } else {
                "StartService"
            },
            (),
        )
        .map_err(|e| e.to_string())?;
    if result.code != 0 {
        return Err(format!("Windows rejected the service request (code {}). Access denied is code 2; disabled services cannot be started. Startup configuration was not changed.",result.code));
    }
    let expected = if action == "stop" {
        "Stopped"
    } else {
        "Running"
    };
    for _ in 0..30 {
        if list()?.iter().any(|s| s.id == id && s.state == expected) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    Err("Windows accepted the request but the final state was not confirmed. Refresh before retrying.".into())
}

pub fn elevated_change(id: &str, action: &str, confirmed: bool) -> Result<(), String> {
    validate(id, action, confirmed)?;
    use windows::{
        core::{w, PCWSTR},
        Win32::{
            Foundation::{CloseHandle, WAIT_OBJECT_0},
            System::Threading::{GetExitCodeProcess, WaitForSingleObject},
            UI::{
                Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
                WindowsAndMessaging::SW_HIDE,
            },
        },
    };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let path: Vec<u16> = exe
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let args: Vec<u16> = format!("--service-action {action} {id} --confirmed")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(path.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info)
            .map_err(|e| format!("Administrator approval cancelled or unavailable: {e}"))?;
        let wait = WaitForSingleObject(info.hProcess, 60000);
        let mut code = 1;
        let queried = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        if wait != WAIT_OBJECT_0 {
            return Err(
                "Administrator operation has not finished. Refresh the status before retrying."
                    .into(),
            );
        }
        queried.map_err(|e| e.to_string())?;
        if code != 0 {
            return Err("Windows could not complete the service request. No startup configuration was changed. Refresh for the current state.".into());
        }
    }
    let expected = if action == "stop" {
        "Stopped"
    } else {
        "Running"
    };
    if !list()?.iter().any(|s| s.id == id && s.state == expected) {
        return Err(
            "Service state did not match the requested change. Refresh before retrying.".into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protects_input_and_unknown_services() {
        assert!(validate("ASUSOptimization", "stop", true).is_err());
        assert!(validate("WinDefend", "stop", true).is_err());
    }
    #[test]
    fn rejects_commands_and_missing_consent() {
        assert!(validate("ASUSSystemAnalysis", "disable", true).is_err());
        assert!(validate("ASUSSystemAnalysis", "stop", false).is_err());
        assert!(validate("ASUSSystemAnalysis", "stop", true).is_ok());
    }
}
