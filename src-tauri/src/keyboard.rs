//! Keyboard backlight through the ASUS lighting HID interface (vendor page 0xFF31).
use hidapi::HidApi;
use std::sync::OnceLock;

const VENDOR: u16 = 0x0B05;
const USAGE_PAGE: u16 = 0xFF31;
const REPORT: u8 = 0x5A;

// ASUS internal Aura controllers only. Never send laptop commands to a
// mouse, receiver or external keyboard even if it uses the same usage page.
fn internal(vid: u16, pid: u16, page: u16) -> bool {
    vid == VENDOR
        && page == USAGE_PAGE
        && matches!(
            pid,
            0x1a30
                | 0x1854
                | 0x1869
                | 0x1866
                | 0x19b6
                | 0x1822
                | 0x1837
                | 0x184a
                | 0x183d
                | 0x8502
                | 0x1807
                | 0x17e0
                | 0x1abe
                | 0x1b4c
                | 0x1b6e
                | 0x1b2c
                | 0x8854
                | 0x1ce7
                | 0x1ce6
                | 0x1bf2
                | 0x1bf3
                | 0x1cd7
                | 0x1cd8
                | 0x4b42
        )
}
fn laptop(d: &hidapi::DeviceInfo) -> bool {
    internal(d.vendor_id(), d.product_id(), d.usage_page())
}

#[cfg(test)]
#[test]
#[ignore = "requires local HID access"]
fn inspect_interfaces() {
    let api = HidApi::new().unwrap();
    for d in api.device_list().filter(|d| d.vendor_id() == VENDOR) {
        let mut buf = [0; 4096];
        let desc = d
            .open_device(&api)
            .and_then(|dev| dev.get_report_descriptor(&mut buf));
        if laptop(d) {
            let n = desc.unwrap();
            println!(
                "{:04x} {:04x} {:04x} {:?}",
                d.product_id(),
                d.usage_page(),
                d.usage(),
                &buf[..n]
            );
            assert!(buf[..n]
                .windows(2)
                .any(|w| w == [0x85, REPORT] || w == [0x85, AURA]));
        }
    }
}

fn has_feature(mut descriptor: &[u8], report: u8) -> bool {
    let mut current = 0;
    while let Some((&item, rest)) = descriptor.split_first() {
        if item == 0xfe {
            return false;
        }
        let n = [0, 1, 2, 4][(item & 3) as usize];
        if rest.len() < n {
            return false;
        }
        if item == 0x85 {
            current = rest[0]
        }
        if item & 0xfc == 0xb0 && current == report {
            return true;
        }
        descriptor = &rest[n..];
    }
    false
}
fn controller(report: u8) -> Result<hidapi::HidDevice, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    for d in api.device_list().filter(|d| laptop(d)) {
        if let Ok(dev) = d.open_device(&api) {
            let mut desc = [0; 4096];
            if let Ok(n) = dev.get_report_descriptor(&mut desc) {
                if has_feature(&desc[..n], report) {
                    return Ok(dev);
                }
            }
        }
    }
    Err("Internal keyboard controller unavailable.".into())
}
fn send(dev: &hidapi::HidDevice, payload: &[u8]) -> Result<(), String> {
    let mut buf = [0; 64];
    buf[..payload.len()].copy_from_slice(payload);
    dev.send_feature_report(&buf).map_err(|e| e.to_string())
}

pub fn available() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        HidApi::new()
            .map(|api| api.device_list().any(laptop))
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
    if up {
        (level.min(3) + 1).min(3)
    } else {
        level.min(3).saturating_sub(1)
    }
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
    let dev = controller(REPORT)?;
    send(&dev, &init)?;
    send(&dev, &[REPORT, 0xBA, 0xC5, 0xC4, level as u8])?;
    crate::settings::update(|s| s.keyboard = Some(level));
    Ok(())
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
    let _guard = BACKLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    if l.effect > 3 || l.speed > 2 {
        return Err("Unknown lighting effect.".into());
    }
    // Wake-up sequence the lighting controller expects before effect commands.
    let mut hello = vec![AURA];
    hello.extend_from_slice(b"ASUS Tech.Inc.");
    let dev = controller(AURA)?;
    send(&dev, &[AURA, 0xB9])?;
    send(&dev, &hello)?;
    send(&dev, &[AURA, 0x05, 0x20, 0x31, 0x00, 0x1A])?;
    send(&dev, &aura_message(&l))?;
    send(&dev, &[AURA, 0xB5, 0, 0, 0])?;
    send(&dev, &[AURA, 0xB4])?;
    crate::settings::update(|s| s.lighting = Some(l));
    crate::accessories::wake();
    Ok(())
}

/// Fn+F4: Static -> Breathe -> Cycle -> Rainbow.
pub fn next_effect() -> Result<Lighting, String> {
    let mut l = crate::settings::load().lighting.unwrap_or(Lighting {
        effect: 0,
        color: [255, 255, 255],
        speed: 1,
    });
    l.effect = (l.effect + 1) % 4;
    set_lighting(l)?;
    Ok(l)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recorded_internal_interfaces() {
        let map: std::collections::HashMap<String, Vec<u8>> =
            serde_json::from_str(include_str!("../fixtures/gu604vi-hid.json")).unwrap();
        for (name, expected, other) in [("brightness", REPORT, AURA), ("aura", AURA, REPORT)] {
            assert!(has_feature(&map[name], expected));
            assert!(!has_feature(&map[name], other));
        }
        assert!(!has_feature(&[0x85, AURA, 0x81, 0], AURA));
    }
    #[test]
    fn external_ids_cannot_receive_laptop_reports() {
        assert!(internal(VENDOR, 0x19b6, USAGE_PAGE));
        for pid in [0x1ace, 0x1b63, 0x1a83, 0x1a85, 0xffff] {
            assert!(!internal(VENDOR, pid, USAGE_PAGE));
        }
    }
    #[test]
    fn backlight_steps_clamp_each_press_in_order() {
        assert_eq!(next_level(3, true), 3);
        assert_eq!(next_level(0, false), 0);
        assert_eq!([false, false, true].into_iter().fold(1, next_level), 1);
        assert_eq!([true, true].into_iter().fold(1, next_level), 3);
    }
    #[test]
    fn aura_message_layout() {
        let m = aura_message(&Lighting {
            effect: 1,
            color: [10, 20, 30],
            speed: 2,
        });
        assert_eq!(&m[..10], &[0x5D, 0xB3, 0, 1, 10, 20, 30, 0xF5, 0, 1]);
        assert_eq!(&m[10..13], &[10, 20, 30]);
    }
}
