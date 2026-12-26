//! ROG vendor protocol. See COMPATIBILITY.md for reference sources and test status.
//! Wire bytes and device paths are never accepted from a webview.
use super::*;
use hidapi::{BusType, DeviceInfo, HidApi, HidDevice};
use std::hash::{DefaultHasher, Hash, Hasher};

pub struct Asus;
const MOUSE: &str = "ROG Harpe Ace Mini";
const KEYBOARD: &str = "ROG Azoth";
pub(super) const OMNI: u16 = 0x1ace;
const ADVANCED: bool = cfg!(feature = "hardware-validation");
const INVALID: &str = "Unsupported device setting or value.";
const READBACK: &str = "The device did not confirm the change. Reload to check its settings.";
const SLEEP: [u8; 5] = [1, 2, 3, 5, 10];
const BUTTONS: [(&str, u16); 8] = [
    ("Left click", 0x1f0),
    ("Right click", 0x1f1),
    ("Middle click", 0x1f2),
    ("Back", 0x1e4),
    ("Forward", 0x1e5),
    ("DPI switch", 0x1e6),
    ("Scroll up", 0x1e8),
    ("Scroll down", 0x1e9),
];
const MEDIA: [(&str, u16, u16); 6] = [
    ("Play / pause", 0xf0, 0xb7),
    ("Mute", 0xf4, 0xb8),
    ("Volume up", 0xf6, 0xbb),
    ("Volume down", 0xf5, 0xbc),
    ("Next track", 0xf2, 0xb5),
    ("Previous track", 0xf3, 0xb4),
];
const POLLING: [u16; 4] = [125, 250, 500, 1000];

// Azoth ANSI, row-major. The key binding and LED protocols use different addresses.
const KEY_CODES: [u8; 81] = [
    110, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 123, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10,
    11, 12, 13, 15, 75, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 76, 30, 31, 32, 33,
    34, 35, 36, 37, 38, 39, 40, 41, 43, 85, 44, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 57, 83, 86,
    58, 59, 60, 61, 62, 0, 64, 79, 84, 89,
];
const LEDS: [u8; 81] = [
    0, 8, 16, 24, 32, 40, 48, 56, 64, 72, 80, 88, 96, 1, 9, 17, 25, 33, 41, 49, 57, 65, 73, 81, 89,
    97, 105, 121, 2, 10, 18, 26, 34, 42, 50, 58, 66, 74, 82, 90, 98, 106, 122, 3, 11, 19, 27, 35,
    43, 51, 59, 67, 75, 83, 91, 107, 123, 4, 20, 28, 36, 44, 52, 60, 68, 76, 84, 92, 100, 116, 124,
    5, 13, 21, 53, 85, 93, 101, 109, 117, 125,
];

pub(super) fn key(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}
pub(super) fn path(d: &DeviceInfo) -> String {
    d.path().to_string_lossy().to_ascii_lowercase()
}
pub(super) fn instance(s: &str) -> Option<&str> {
    Some(s.split('#').nth(2)?.rsplit_once('&')?.0)
}
fn model(pid: u16, path: &str, paired: &[u16]) -> Option<(&'static str, &'static str, u8)> {
    match pid {
        0x1b63 if path.contains("mi_00") => Some((MOUSE, "USB", 0)),
        0x1a83 if path.contains("mi_01") => Some((KEYBOARD, "USB", 0)),
        0x1a85 if path.contains("mi_01") => Some((KEYBOARD, "2.4 GHz", 0)),
        OMNI if path.contains("mi_02&col02") && paired.contains(&0x1a85) => {
            Some((KEYBOARD, "Omni 2.4 GHz", 2))
        }
        OMNI if path.contains("mi_02&col03") && paired.contains(&0x1b65) => {
            Some((MOUSE, "Omni 2.4 GHz", 3))
        }
        _ => None,
    }
}
struct Link {
    dev: HidDevice,
    report: u8,
    size: usize,
}
impl Link {
    fn open(t: &Target) -> Result<Self> {
        let api = HidApi::new().map_err(|_| OFFLINE)?;
        if let Some(rx) = &t.receiver {
            let paired = paired(&api, rx)?;
            let expected = if t.device.kind == "mouse" {
                0x1b65
            } else {
                0x1a85
            };
            if !paired.contains(&expected) {
                return Err(OFFLINE.into());
            }
        }
        let dev = api.open_path(&t.path).map_err(|_| OFFLINE)?;
        Ok(Self {
            dev,
            report: t.report,
            size: if t.device.kind == "mouse" { 64 } else { 65 },
        })
    }

    fn request(&self, cmd: &[u8]) -> Result<[u8; 65]> {
        let mut out = [0u8; 65];
        out[0] = self.report;
        out[1..=cmd.len()].copy_from_slice(cmd);
        let mut buf = [0; 65];
        for _ in 0..4 {
            if self.dev.read_timeout(&mut buf, 0).map_err(|_| OFFLINE)? == 0 {
                break;
            }
        }
        if self.dev.write(&out[..self.size]).map_err(|_| OFFLINE)? < self.size {
            return Err(OFFLINE.into());
        }
        for _ in 0..4 {
            let mut reply = [0; 65];
            // hidapi strips the leading zero on unnumbered Windows input reports.
            let offset = usize::from(self.report == 0);
            let n = self
                .dev
                .read_timeout(&mut reply[offset..], 400)
                .map_err(|_| OFFLINE)?;
            if n < 3 || reply[1..3] == [0xff, 0xaa] {
                return Err(OFFLINE.into());
            }
            let prefix = if cmd[0] == 0x12 { cmd.len() } else { 2 };
            if reply[0] == self.report && reply[1..=prefix] == cmd[..prefix] {
                if cmd[0] == 0x12 && n < 21 {
                    return Err("Truncated device response.".into());
                }
                return Ok(reply);
            }
        }
        Err(OFFLINE.into())
    }
}
pub(super) fn paired(api: &HidApi, path: &CString) -> Result<Vec<u16>> {
    let link = Link {
        dev: api.open_path(path).map_err(|_| OFFLINE)?,
        report: 1,
        size: 64,
    };
    let p = link.request(&[0xa0, 0, 0])?;
    Ok(p[5..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .collect())
}
fn power(link: &Link, mouse: bool) -> Result<(u8, bool, u8, Option<u8>)> {
    let p = link.request(&[0x12, if mouse { 7 } else { 1 }])?;
    let (battery, charging, sleep, low) = if mouse {
        (p[5], p[10] > 0, p[6], Some(p[7]))
    } else {
        (p[6], p[9] == 1, p[7], None)
    };
    if battery > 100 || (sleep > 4 && sleep != 255) {
        return Err(OFFLINE.into());
    }
    Ok((
        battery,
        charging,
        SLEEP.get(sleep as usize).copied().unwrap_or(0),
        low,
    ))
}

fn profile(raw: u8, mouse: bool) -> Result<u8> {
    match (mouse, raw) {
        (true, 0..=4) => Ok(raw),
        (false, 1..=5) => Ok(raw),
        (false, 6) => Ok(0),
        _ => Err("Unknown profile number.".into()),
    }
}
fn action(label: &str, mouse: bool) -> Option<u16> {
    if let Some((_, m, k)) = MEDIA.iter().find(|v| v.0 == label) {
        return Some(if mouse { *m } else { *k });
    }
    if label.len() == 1 && label.as_bytes()[0].is_ascii_uppercase() {
        let i = (label.as_bytes()[0] - b'A') as usize;
        return Some(if mouse {
            4 + i as u16
        } else {
            [
                31, 50, 48, 33, 19, 34, 35, 36, 24, 37, 38, 39, 52, 51, 25, 26, 17, 20, 32, 21, 23,
                49, 18, 47, 22, 46,
            ][i]
        });
    }
    if mouse {
        if let Some((_, code)) = BUTTONS.iter().find(|v| v.0 == label) {
            return Some(*code);
        }
        if let Some(n) = label
            .strip_prefix('F')
            .and_then(|n| n.parse::<u16>().ok())
            .filter(|&n| (13..=16).contains(&n))
        {
            return Some(0x68 + n - 13);
        }
    }
    None
}
fn mouse_settings(link: &Link, p: &[u8; 65], c: &mut Config) -> Result<()> {
    let count = p[19] as usize;
    if !(2..=4).contains(&count) {
        return Err(INVALID.into());
    }
    let dpi = link.request(&[0x12, 4, 2])?;
    let performance = link.request(&[0x12, 4, 0])?;
    let lift = link.request(&[0x12, 6])?;
    let light = link.request(&[0x12, 3, 0])?;
    let buttons = link.request(&[0x12, 5, 0])?;
    c.mouse = Some(Mouse {
        dpi: dpi[5..]
            .as_chunks::<4>()
            .0
            .iter()
            .take(count)
            .map(|d| (u16::from_le_bytes([d[0], d[1]]) as u32 + 1) * 50)
            .collect(),
        active: p[12],
        polling: *POLLING.get((performance[13] & 7) as usize).ok_or(INVALID)?,
        snapping: performance[17] == 1,
        lift: lift[8],
    });
    c.light = Some(Light {
        effect: match light[5] {
            0 => "Static",
            1 => "Breathing",
            2 => "Cycle",
            4 => "Reactive",
            6 => "Battery",
            240 => "Off",
            _ => return Err(INVALID.into()),
        }
        .into(),
        brightness: light[6],
        color: [light[7], light[8], light[9]],
        speed: 1,
        keys: vec![],
    });
    c.bindings.clear();
    for (i, (name, source)) in BUTTONS.iter().enumerate().skip(1) {
        let code = u16::from_le_bytes([buttons[5 + 2 * i], buttons[6 + 2 * i]]);
        if code == *source {
            continue;
        }
        let label = BUTTONS
            .iter()
            .map(|v| v.0.to_string())
            .chain(MEDIA.iter().map(|v| v.0.to_string()))
            .chain(('A'..='Z').map(|v| v.to_string()))
            .chain((13..=16).map(|v| format!("F{v}")))
            .find(|s| action(s, true) == Some(code));
        if let Some(label) = label {
            c.bindings.insert(name.to_string(), label);
        }
    }
    Ok(())
}
fn read(t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config> {
    let link = Link::open(t)?;
    let mouse = t.device.kind == "mouse";
    let p = link.request(&[0x12, 0, 0])?;
    let profile = profile(p[11], mouse)?;
    let mut c = saved.get(&profile).cloned().unwrap_or_default();
    c.profile = profile;
    let (_, _, sleep, low) = power(&link, mouse)?;
    c.sleep = sleep;
    if mouse {
        c.low = low;
        mouse_settings(&link, &p, &mut c)?;
    } else if ADVANCED {
        c.animation = link
            .request(&[0x21, 0])
            .ok()
            .map(|a| a[5])
            .filter(|&n| n < 6);
    }
    Ok(c)
}

impl Provider for Asus {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut list = vec![];
        let mut seen = HashSet::new();
        let mut receivers = HashMap::new();
        for d in api.device_list().filter(|d| d.vendor_id() == 0x0b05) {
            let p = path(d);
            let pid = d.product_id();
            let bt = matches!(d.bus_type(), BusType::Bluetooth);
            let mut receiver = None;
            let mut slots = vec![];
            if pid == OMNI && !bt {
                if !p.contains("mi_02&col0") || p.contains("col01") {
                    continue;
                }
                let Some(group) = instance(&p) else { continue };
                let Some(rx) = api.device_list().find(|r| {
                    r.vendor_id() == 0x0b05
                        && r.product_id() == OMNI
                        && path(r).contains("mi_02&col01")
                        && instance(&path(r)) == Some(group)
                }) else {
                    continue;
                };
                let lock = gate(&key(&path(rx)));
                let _guard = lock.lock().unwrap();
                slots = receivers
                    .entry(group.to_owned())
                    .or_insert_with(|| paired(api, &rx.path().to_owned()).unwrap_or_default())
                    .clone();
                receiver = Some(rx.path().to_owned());
            }
            let (name, connection, report) = if bt {
                let Some(name) = d.product_string().filter(|&s| s == MOUSE || s == KEYBOARD) else {
                    continue;
                };
                (name, "Bluetooth", 0)
            } else if let Some(triple) = model(pid, &p, &slots) {
                triple
            } else {
                continue;
            };
            let mouse = name == MOUSE;
            let physical = if let Some(rx) = &receiver {
                key(&rx.to_string_lossy().to_ascii_lowercase())
            } else {
                key(&format!("{pid}-{}", instance(&p).unwrap_or(&p)))
            };
            let id = key(&format!("{name}-{physical}"));
            if !seen.insert(id.clone()) {
                continue;
            }
            let mut capabilities = vec![];
            if !bt {
                capabilities.extend(["battery", "sleep", "lighting", "brightness", "sync", "profiles"]);
                if mouse {
                    capabilities.extend(["dpi", "polling", "threshold"])
                } else {
                    capabilities.push("speed")
                }
                if ADVANCED {
                    capabilities.push("mapping");
                    if mouse {
                        capabilities.push("sensor")
                    } else {
                        capabilities.extend(["oled", "perKey", "threshold"])
                    }
                }
            }
            let mut t = Target {
                device: Device {
                    id,
                    model: name.into(),
                    kind: if mouse { "mouse" } else { "keyboard" },
                    connection,
                    revision: format!("{:04X}", d.release_number()),
                    battery: None,
                    charging: false,
                    profiles: if mouse { 5 } else { 6 },
                    capabilities,
                    limits: Limits {
                        dpi: if mouse { [100, 42_000, 50] } else { [0; 3] },
                        stages: if mouse { vec![2, 3, 4] } else { vec![] },
                        rates: if mouse { POLLING.to_vec() } else { vec![] },
                        effects: if mouse {
                            ["Static", "Breathing", "Cycle", "Reactive", "Battery", "Off"].map(String::from).into()
                        } else {
                            ["Static", "Breathing", "Cycle", "Reactive", "Wave"].map(String::from).into()
                        },
                        buttons: if mouse { BUTTONS[1..].iter().map(|b| b.0.into()).collect() } else { vec![] },
                        ..Default::default()
                    },
                    rules: Rules::default(),
                    error: None,
                },
                path: d.path().to_owned(),
                physical,
                report,
                receiver,
                provider: self,
            };
            if ADVANCED && !mouse && !bt {
                let lock = gate(&t.physical);
                let _guard = lock.lock().unwrap();
                if !ansi(&t) {
                    t.device
                        .capabilities
                        .retain(|&c| !matches!(c, "mapping" | "perKey"));
                }
            }
            list.push(t)
        }
        list
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let (percent, charging, _, _) = power(&Link::open(t)?, t.device.kind == "mouse")?;
        Ok((Some(percent), charging))
    }
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        read(t, saved)
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let packets = commands(&t.device, old, new)?;
        if packets.is_empty() {
            return Ok(());
        }
        let link = Link::open(t)?;
        let mouse = t.device.kind == "mouse";
        let current = link.request(&[0x12, 0, 0])?;
        if profile(current[11], mouse)? != old.profile {
            return Err(READBACK.into());
        }
        let colors = if mouse && old.mouse != new.mouse {
            Some(link.request(&[0x12, 4, 3])?)
        } else {
            None
        };
        for mut cmd in packets {
            if let Some(colors) = &colors {
                if cmd.starts_with(&[0x51, 0x31]) && cmd[2] < 4 {
                    let offset = 5 + 3 * cmd[2] as usize;
                    cmd.extend_from_slice(&colors[offset..offset + 3]);
                }
            }
            link.request(&cmd)?;
        }
        Ok(())
    }
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let c = read(t, &BTreeMap::new())?;
        if c.profile != new.profile {
            return Err(READBACK.into());
        }
        if old.profile != new.profile {
            return Ok(());
        }
        if c.sleep != new.sleep
            || c.mouse != new.mouse
            || (c.mouse.is_some()
                && (c.low != new.low || c.bindings != new.bindings || c.light != new.light))
            || (new.animation != old.animation && c.animation != new.animation)
        {
            return Err(READBACK.into());
        }
        Ok(())
    }
}
fn ansi(t: &Target) -> bool {
    Link::open(t)
        .and_then(|l| l.request(&[0x12, 0x12]))
        .is_ok_and(|r| {
            matches!(r[6], 0..=25)
                && !matches!(
                    r[6],
                    3 | 4 | 5 | 7 | 8 | 11 | 12 | 15 | 18 | 19 | 20 | 23 | 25
                )
        })
}

mod commands;
use commands::commands;
