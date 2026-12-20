//! Keyboard backlight through the ASUS lighting HID interface (vendor page 0xFF31).
use hidapi::HidApi;
use std::sync::OnceLock;

const VENDOR: u16 = 0x0B05;
const USAGE_PAGE: u16 = 0xFF31;
const REPORT: u8 = 0x5A;

fn send_all(payload: &[u8]) -> Result<usize, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let mut sent = 0;
    for info in api.device_list().filter(|d| d.vendor_id() == VENDOR && d.usage_page() == USAGE_PAGE) {
        if let Ok(dev) = info.open_device(&api) {
            let mut buf = [0u8; 64];
            buf[..payload.len()].copy_from_slice(payload);
            if dev.send_feature_report(&buf).is_ok() {
                sent += 1;
            }
        }
    }
    Ok(sent)
}

pub fn available() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        HidApi::new()
            .map(|api| api.device_list().any(|d| d.vendor_id() == VENDOR && d.usage_page() == USAGE_PAGE))
            .unwrap_or(false)
    })
}

/// Level 0 (off) to 3 (bright).
pub fn set_brightness(level: u32) -> Result<(), String> {
    if level > 3 {
        return Err("Brightness must be 0–3.".into());
    }
    // Handshake the lighting controller expects before commands.
    let mut init = vec![REPORT];
    init.extend_from_slice(b"ASUS Tech.Inc.");
    send_all(&init)?;
    match send_all(&[REPORT, 0xBA, 0xC5, 0xC4, level as u8])? {
        0 => Err("Keyboard lighting device did not respond.".into()),
        _ => {
            crate::settings::update(|s| s.keyboard = Some(level));
            Ok(())
        }
    }
}
