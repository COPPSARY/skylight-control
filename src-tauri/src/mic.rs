//! Microphone mute for the M3 key. Works on every active microphone together,
//! so apps never disagree about whether you are muted.
use windows::Win32::Media::Audio::{Endpoints::IAudioEndpointVolume, eCapture, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

fn endpoints() -> Result<Vec<IAudioEndpointVolume>, String> {
    unsafe {
        // Already initialised on this thread is fine.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let list = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE).map_err(|e| e.to_string())?;
        let n = list.GetCount().map_err(|e| e.to_string())?;
        let mut v = Vec::new();
        for i in 0..n {
            if let Ok(dev) = list.Item(i) {
                if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    v.push(vol);
                }
            }
        }
        if v.is_empty() { Err("No microphone found.".into()) } else { Ok(v) }
    }
}

/// Muted only when every active microphone is muted.
pub fn muted() -> Option<bool> {
    let v = endpoints().ok()?;
    Some(v.iter().all(|e| unsafe { e.GetMute() }.is_ok_and(|b| b.as_bool())))
}

pub fn set_muted(on: bool) -> Result<(), String> {
    for e in endpoints()? {
        unsafe { e.SetMute(on, std::ptr::null()) }.map_err(|e| e.to_string())?;
    }
    Ok(())
}
