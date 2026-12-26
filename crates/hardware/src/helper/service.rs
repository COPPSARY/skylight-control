//! The service itself: how it is installed, started, run and removed.
use super::server::Pipe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Duration;
use windows::core::{w, Error, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    LocalFree, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST, ERROR_SERVICE_NOT_ACTIVE, HLOCAL, NO_ERROR,
};
use windows::Win32::Security::{Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};
use windows::Win32::System::{Com::CoTaskMemFree, Services::*};
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

pub const NAME: &str = "SkylightControlHelper";
pub const FILE: &str = "skylight-control-helper.exe";
const FOLDER: &str = "Skylight Control";
/// Long enough that an open panel does not start it again and again.
const IDLE: Duration = Duration::from_secs(60);
/// The system and administrators may do all, and whoever sits at the computer may only start it.
const RIGHTS: PCWSTR = w!("D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPLORC;;;IU)");

struct Handle(SC_HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}
fn manager(access: u32) -> Result<Handle, Error> {
    unsafe { OpenSCManagerW(None, None, access) }.map(Handle)
}
fn service(manager: &Handle, access: u32) -> Result<Handle, Error> {
    unsafe { OpenServiceW(manager.0, &HSTRING::from(NAME), access) }.map(Handle)
}
fn status(service: &Handle) -> Result<SERVICE_STATUS_PROCESS, Error> {
    let mut s = SERVICE_STATUS_PROCESS::default();
    let bytes = unsafe { std::slice::from_raw_parts_mut((&raw mut s).cast::<u8>(), size_of_val(&s)) };
    unsafe { QueryServiceStatusEx(service.0, SC_STATUS_PROCESS_INFO, Some(bytes), &mut 0) }?;
    Ok(s)
}

pub fn installed() -> bool {
    manager(SC_MANAGER_CONNECT).and_then(|m| service(&m, SERVICE_QUERY_STATUS)).is_ok()
}

/// Makes sure that it runs, and tells the number of its process.
pub fn start() -> Result<u32, String> {
    let why = |e: Error| format!("The helper with administrator rights can't start: {}", e.message());
    let service = service(&manager(SC_MANAGER_CONNECT).map_err(why)?, SERVICE_QUERY_STATUS | SERVICE_START).map_err(why)?;
    for _ in 0..200 {
        let now = status(&service).map_err(why)?;
        match now.dwCurrentState {
            SERVICE_RUNNING => return Ok(now.dwProcessId),
            SERVICE_STOPPED => match unsafe { StartServiceW(service.0, None) } {
                Err(e) if e.code() != ERROR_SERVICE_ALREADY_RUNNING.to_hresult() => return Err(why(e)),
                _ => {}
            },
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Err("The helper with administrator rights doesn't start.".into())
}

/// Waits until it ended, or its file could not be replaced.
fn stop(service: &Handle) -> Result<(), Error> {
    match unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut SERVICE_STATUS::default()) } {
        Err(e) if e.code() != ERROR_SERVICE_NOT_ACTIVE.to_hresult() => return Err(e),
        _ => {}
    }
    for _ in 0..200 {
        if status(service)?.dwCurrentState == SERVICE_STOPPED {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn folder() -> Result<PathBuf, String> {
    unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).map_err(|e| e.message())?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(PathBuf::from(path.map_err(|e| e.to_string())?).join(FOLDER))
    }
}

/// Only an administrator can write to where it goes. A service whose file every program of the
/// user could replace would give each of them these rights.
fn install() -> Result<(), String> {
    let text = |e: Error| e.message();
    let folder = folder()?;
    let file = folder.join(FILE);
    let manager = manager(SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE).map_err(text)?;
    let there = match service(&manager, SERVICE_ALL_ACCESS) {
        Ok(s) => Some(s),
        Err(e) if e.code() == ERROR_SERVICE_DOES_NOT_EXIST.to_hresult() => None,
        Err(e) => return Err(text(e)),
    };
    if let Some(s) = &there {
        stop(s).map_err(text)?;
    }
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let new = folder.join("new.part");
    std::fs::copy(std::env::current_exe().map_err(|e| e.to_string())?, &new).map_err(|e| e.to_string())?;
    replace(&new, &file)?;

    let command = HSTRING::from(format!("\"{}\"", file.display()));
    let shown = w!("Skylight Control helper");
    let service = unsafe {
        match there {
            Some(s) => {
                ChangeServiceConfigW(
                    s.0, SERVICE_WIN32_OWN_PROCESS, SERVICE_DEMAND_START, SERVICE_ERROR_NORMAL, &command, None, None, None, w!("LocalSystem"), None, shown,
                ).map_err(text)?;
                s
            }
            None => Handle(CreateServiceW(
                manager.0, &HSTRING::from(NAME), shown, SERVICE_ALL_ACCESS, SERVICE_WIN32_OWN_PROCESS, SERVICE_DEMAND_START, SERVICE_ERROR_NORMAL,
                &command, None, None, None, None, None,
            ).map_err(text)?),
        }
    };
    unsafe {
        let mut about: Vec<u16> = "Changes modes, graphics and charging in the laptop's firmware when Skylight Control asks for it.\0".encode_utf16().collect();
        let about = SERVICE_DESCRIPTIONW { lpDescription: PWSTR(about.as_mut_ptr()) };
        let _ = ChangeServiceConfig2W(service.0, SERVICE_CONFIG_DESCRIPTION, Some((&raw const about).cast()));
        let mut rights = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(RIGHTS, 1, &mut rights, None).map_err(text)?;
        let done = SetServiceObjectSecurity(service.0, DACL_SECURITY_INFORMATION, rights);
        LocalFree(Some(HLOCAL(rights.0)));
        done.map_err(text)
    }
}

/// The old one may need a moment to let go of its file.
fn replace(new: &Path, file: &Path) -> Result<(), String> {
    let mut why = String::new();
    for _ in 0..50 {
        match std::fs::rename(new, file) {
            Ok(()) => return Ok(()),
            Err(e) => why = e.to_string(),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = std::fs::remove_file(new);
    Err(why)
}

fn remove() -> Result<(), String> {
    let text = |e: Error| e.message();
    match service(&manager(SC_MANAGER_CONNECT).map_err(text)?, SERVICE_ALL_ACCESS) {
        Ok(s) => {
            stop(&s).map_err(text)?;
            unsafe { DeleteService(s.0) }.map_err(text)?;
        }
        Err(e) if e.code() == ERROR_SERVICE_DOES_NOT_EXIST.to_hresult() => {}
        Err(e) => return Err(text(e)),
    }
    let folder = folder()?;
    for _ in 0..50 {
        match std::fs::remove_file(folder.join(FILE)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(100)),
            _ => break,
        }
    }
    // Only if nothing else is in it.
    let _ = std::fs::remove_dir(folder);
    Ok(())
}

static STOP: AtomicBool = AtomicBool::new(false);
static STATUS: AtomicIsize = AtomicIsize::new(0);

fn report(state: SERVICE_STATUS_CURRENT_STATE) {
    let now = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS, dwCurrentState: state, dwWin32ExitCode: NO_ERROR.0, dwWaitHint: 3000,
        dwControlsAccepted: if state == SERVICE_RUNNING { SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN } else { 0 }, ..Default::default()
    };
    unsafe {
        let _ = SetServiceStatus(SERVICE_STATUS_HANDLE(STATUS.load(Ordering::Relaxed) as _), &now);
    }
}

unsafe extern "system" fn control(what: u32, _: u32, _: *mut core::ffi::c_void, _: *mut core::ffi::c_void) -> u32 {
    if matches!(what, SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN) {
        STOP.store(true, Ordering::Relaxed);
    }
    NO_ERROR.0
}

unsafe extern "system" fn run(_: u32, _: *mut PWSTR) {
    let Ok(handle) = (unsafe { RegisterServiceCtrlHandlerExW(&HSTRING::from(NAME), Some(control), None) }) else { return };
    STATUS.store(handle.0 as isize, Ordering::Relaxed);
    report(SERVICE_START_PENDING);
    // Only once the pipe is there does it say that it runs, so nobody comes too early.
    if let Ok(pipe) = Pipe::new(super::PIPE) {
        report(SERVICE_RUNNING);
        pipe.serve(crate::laptop::firmware_itself, IDLE, || STOP.load(Ordering::Relaxed));
    }
    report(SERVICE_STOPPED);
}

/// The code for a computer that has nothing the helper could do.
pub const NOTHING: u32 = 3;

/// What the program of the helper does. The number is its exit code.
pub fn main(what: Option<&str>) -> i32 {
    let done = match what {
        // Only an administrator can ask the firmware, so this is the first chance to find out.
        Some("--set-up") if !crate::laptop::firmware_itself().is_ok_and(|l| crate::laptop::useful(&*l)) => return NOTHING as i32,
        Some("--set-up") => install(),
        Some("--install") => install(),
        Some("--remove") => remove(),
        None => {
            let mut name: Vec<u16> = NAME.encode_utf16().chain(Some(0)).collect();
            let table = [SERVICE_TABLE_ENTRYW { lpServiceName: PWSTR(name.as_mut_ptr()), lpServiceProc: Some(run) }, Default::default()];
            unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) }.map_err(|_| "This belongs to Skylight Control and is started by it.".into())
        }
        Some(_) => Err("Unknown option.".into()),
    };
    match done {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("{why}");
            1
        }
    }
}
