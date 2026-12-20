//! Default microphone mute, for the M3 key.
use windows::Win32::Media::Audio::{Endpoints::IAudioEndpointVolume, eCapture, eConsole, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

fn endpoint() -> Result<IAudioEndpointVolume, String> {
    unsafe {
        // Already initialised on this thread is fine.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let dev = en.GetDefaultAudioEndpoint(eCapture, eConsole).map_err(|_| "No microphone found.".to_string())?;
        dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).map_err(|e| e.to_string())
    }
}

pub fn muted() -> Option<bool> {
    endpoint().ok().and_then(|v| unsafe { v.GetMute() }.ok()).map(|b| b.as_bool())
}

pub fn set_muted(on: bool) -> Result<(), String> {
    unsafe { endpoint()?.SetMute(on, std::ptr::null()) }.map_err(|e| e.to_string())
}
