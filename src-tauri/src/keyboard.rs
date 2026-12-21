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
    let _guard = BACKLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    write_brightness(level)
}

static BACKLIGHT: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn next_level(level: u32, up: bool) -> u32 {
    if up { (level.min(3) + 1).min(3) } else { level.min(3).saturating_sub(1) }
}

pub fn step_brightness(presses: &[bool]) -> Result<u32, String> {
    let _guard = BACKLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    let current = crate::settings::load().keyboard.unwrap_or(2);
    let target = presses.iter().copied().fold(current, next_level);
    write_brightness(target)?;
    Ok(target)
}

fn write_brightness(level: u32) -> Result<(), String> {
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

// ---------- lighting effects (Aura report 0x5D) ----------

const AURA: u8 = 0x5D;

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Lighting {
    /// 0 Static, 1 Breathe, 2 Color cycle, 3 Rainbow
    pub effect: u8,
    pub color: [u8; 3],
    /// 0 slow, 1 medium, 2 fast
    pub speed: u8,
}

fn aura_message(l: &Lighting) -> [u8; 17] {
    let mut m = [0u8; 17];
    m[0] = AURA;
    m[1] = 0xB3;
    m[2] = 0x00; // all zones
    m[3] = l.effect;
    m[4..7].copy_from_slice(&l.color);
    m[7] = [0xE1, 0xEB, 0xF5][l.speed.min(2) as usize];
    m[8] = 0x00; // direction
    m[9] = (l.effect == 1) as u8; // breathe uses a second colour slot
    m[10..13].copy_from_slice(&l.color);
    m
}

pub fn set_lighting(l: Lighting) -> Result<(), String> {
    if l.effect > 3 || l.speed > 2 {
        return Err("Unknown lighting effect.".into());
    }
    // Wake-up sequence the lighting controller expects before effect commands.
    let mut hello = vec![AURA];
    hello.extend_from_slice(b"ASUS Tech.Inc.");
    send_all(&[AURA, 0xB9])?;
    send_all(&hello)?;
    send_all(&[AURA, 0x05, 0x20, 0x31, 0x00, 0x1A])?;
    if send_all(&aura_message(&l))? == 0 {
        return Err("Keyboard lighting device did not respond.".into());
    }
    send_all(&[AURA, 0xB5, 0, 0, 0])?; // set
    send_all(&[AURA, 0xB4])?; // apply
    crate::settings::update(|s| s.lighting = Some(l));
    Ok(())
}

/// Fn+F4: Static -> Breathe -> Cycle -> Rainbow.
pub fn next_effect() -> Result<Lighting, String> {
    let mut l = crate::settings::load().lighting.unwrap_or(Lighting { effect: 0, color: [255, 255, 255], speed: 1 });
    l.effect = (l.effect + 1) % 4;
    set_lighting(l)?;
    Ok(l)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backlight_steps_clamp_each_press_in_order() {
        assert_eq!(next_level(3, true), 3);
        assert_eq!(next_level(0, false), 0);
        assert_eq!([false, false, true].into_iter().fold(1, next_level), 1);
        assert_eq!([true, true].into_iter().fold(1, next_level), 3);
    }
    #[test]
    fn aura_message_layout() {
        let m = aura_message(&Lighting { effect: 1, color: [10, 20, 30], speed: 2 });
        assert_eq!(&m[..10], &[0x5D, 0xB3, 0, 1, 10, 20, 30, 0xF5, 0, 1]);
        assert_eq!(&m[10..13], &[10, 20, 30]);
    }
}
