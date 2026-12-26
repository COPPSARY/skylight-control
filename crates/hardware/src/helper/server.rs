//! The side with the rights. One request at a time, each with little time and little room.
use super::{answer, Answer, Ask, LONGEST};
use crate::laptop::Laptop;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{CloseHandle, LocalFree, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL};
use windows::Win32::Security::{Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    FlushFileBuffers, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::{Pipes::*, IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED}};

/// How long a program may take for its request once it is connected.
const PATIENCE: Duration = Duration::from_secs(2);

pub struct Pipe(HANDLE);
// Windows lets every thread use it, and only one has it at a time.
unsafe impl Send for Pipe {}
impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Pipe {
    /// Whoever sits at the computer may connect and write. Nobody over the network, no guest, no
    /// app in a sandbox, and nobody can offer a pipe with the same name while this one is there.
    pub fn new(name: &str) -> Result<Self, String> {
        unsafe {
            let mut rights = PSECURITY_DESCRIPTOR::default();
            let text = w!("D:P(A;;GA;;;SY)(A;;0x12019b;;;BA)(A;;0x12019b;;;IU)");
            ConvertStringSecurityDescriptorToSecurityDescriptorW(text, 1, &mut rights, None).map_err(|e| e.message())?;
            let security = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: rights.0, bInheritHandle: false.into(),
            };
            let pipe = CreateNamedPipeW(
                &HSTRING::from(name), PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, LONGEST as u32, LONGEST as u32, 0, Some(&security),
            );
            LocalFree(Some(HLOCAL(rights.0)));
            if pipe.is_invalid() { Err(windows::core::Error::from_thread().message()) } else { Ok(Self(pipe)) }
        }
    }

    /// Lets one thing happen, but not longer than this. None if it did not.
    fn wait(&self, start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>, limit: Duration) -> Option<u32> {
        let mut state = OVERLAPPED::default();
        let mut moved = 0;
        unsafe {
            match start(&mut state) {
                Ok(()) => {}
                Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => return Some(0),
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {}
                Err(_) => return None,
            }
            if GetOverlappedResultEx(self.0, &state, &mut moved, limit.as_millis() as u32, false).is_ok() {
                return Some(moved);
            }
            // The state has to stay until Windows let go of it.
            let _ = CancelIoEx(self.0, Some(&state));
            GetOverlappedResult(self.0, &state, &mut moved, true).is_ok().then_some(moved)
        }
    }

    fn read(&self) -> Option<Vec<u8>> {
        let (mut all, mut part) = (vec![], [0u8; 512]);
        let end = Instant::now() + PATIENCE;
        while !all.ends_with(b"\n") {
            let left = end.checked_duration_since(Instant::now())?;
            let got = self.wait(|s| unsafe { ReadFile(self.0, Some(&mut part), None, Some(s)) }, left)?;
            all.extend(&part[..got as usize]);
            if got == 0 || all.len() > LONGEST {
                return None;
            }
        }
        Some(all)
    }

    fn write(&self, all: &[u8]) {
        if self.wait(|s| unsafe { WriteFile(self.0, Some(all), None, Some(s)) }, PATIENCE).is_some_and(|n| n as usize == all.len()) {
            // Or closing it would take away what was not read yet. The answer is short, so it fits.
            unsafe {
                let _ = FlushFileBuffers(self.0);
            }
        }
    }

    /// Answers until nothing was asked for as long as `idle`, or `stop` says so.
    pub fn serve(&self, open: impl Fn() -> Result<Box<dyn Laptop>, String>, idle: Duration, stop: impl Fn() -> bool) {
        let mut laptop = None;
        let mut last = Instant::now();
        while !stop() && last.elapsed() < idle {
            let slice = Duration::from_millis(500).min(idle);
            if self.wait(|s| unsafe { ConnectNamedPipe(self.0, Some(s)) }, slice).is_none() {
                continue;
            }
            if let Some(ask) = self.read() {
                let gave = match serde_json::from_slice::<Ask>(&ask) {
                    Err(_) => Answer::Failed("Unknown request.".into()),
                    Ok(ask) => match laptop.get_or_insert_with(&open) {
                        Ok(laptop) => answer(&**laptop, ask),
                        Err(why) => Answer::Failed(why.clone()),
                    },
                };
                if matches!(laptop, Some(Err(_))) {
                    laptop = None;
                }
                let mut text = serde_json::to_vec(&gave).unwrap_or_default();
                text.push(b'\n');
                self.write(&text);
                last = Instant::now();
            }
            unsafe {
                let _ = DisconnectNamedPipe(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{client::talk, tests::Pretend, Look, VERSION};
    use super::*;
    use crate::laptop::Has;
    use std::{fs::OpenOptions, io::{Read, Write}, sync::{atomic::{AtomicBool, Ordering}, Arc}, thread};

    #[test]
    fn it_answers_and_ends_by_itself() {
        let name = format!(r"\\.\pipe\SkylightControlTest{}", std::process::id());
        let pipe = Pipe::new(&name).unwrap();
        assert!(Pipe::new(&name).is_err(), "nobody else may use the name");
        let stop = Arc::new(AtomicBool::new(false));
        let ended = stop.clone();
        let server = thread::spawn(move || {
            let has = Has { mode: true, ..Default::default() };
            pipe.serve(|| Ok(Box::new(Pretend { has, ..Default::default() })), Duration::from_secs(30), || ended.load(Ordering::Relaxed));
        });
        let raw = |text: &[u8]| {
            let mut f = (0..100).find_map(|_| {
                thread::sleep(Duration::from_millis(20));
                OpenOptions::new().read(true).write(true).open(&name).ok()
            }).unwrap();
            f.write_all(text).unwrap();
            let mut got = vec![];
            let _ = f.read_to_end(&mut got);
            String::from_utf8(got).unwrap()
        };
        assert!(raw(b"nonsense\n").contains("Unknown request"));
        assert_eq!(raw(&[b'x'; LONGEST + 600]), "", "too long");
        let start = Instant::now();
        assert_eq!(raw(b"\"look\""), "", "one that never finishes its request");
        assert!(start.elapsed() < Duration::from_secs(4));
        for _ in 0..50 {
            let Ok(Answer::Look(Look { version, mode, .. })) = talk(&name, &Ask::Look, None) else { panic!() };
            assert_eq!((version, mode), (VERSION, Some(2)));
        }
        assert_eq!(talk(&name, &Ask::Mode(1), None), Ok(Answer::Done));
        assert!(matches!(talk(&name, &Ask::Charge(80), None), Ok(Answer::Failed(_))));
        assert!(talk(&name, &Ask::Look, Some(1)).is_err(), "another process has the pipe");
        stop.store(true, Ordering::Relaxed);
        server.join().unwrap();
        assert!(talk(&name, &Ask::Look, None).is_err());
    }

    #[test]
    fn it_does_not_stay_without_reason() {
        let pipe = Pipe::new(&format!(r"\\.\pipe\SkylightControlIdle{}", std::process::id())).unwrap();
        let start = Instant::now();
        pipe.serve(|| Err("none".into()), Duration::from_millis(300), || false);
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
