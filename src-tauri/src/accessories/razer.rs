//! Experimental USB mouse provider. Protocol reference: OpenRazer's
//! razermouse_driver.c and razerchromacommon.c. No kernel driver required.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};
use sha2::{Digest, Sha256};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use windows::Win32::{Devices::HumanInterfaceDevice::*, Foundation::HANDLE};

pub struct Razer;
fn model(pid: u16) -> Option<(&'static str, u8, u32)> {
    match pid {
        0x005c => Some(("DeathAdder Elite", 0x3f, 16000)),
        0x0084 => Some(("DeathAdder V2", 0x3f, 20000)),
        0x0078 => Some(("Viper", 0xff, 16000)),
        0x007a | 0x007b => Some(("Viper Ultimate", 0xff, 20000)),
        _ => None,
    }
}
// Do not probe the keyboard and mouse input collections with output packets.
fn control_collection(d: &DeviceInfo) -> bool {
    let Ok(file) = std::fs::OpenOptions::new()
        .access_mode(0)
        .open(d.path().to_string_lossy().as_ref())
    else {
        return false;
    };
    let mut data = PHIDP_PREPARSED_DATA::default();
    let mut caps = HIDP_CAPS::default();
    unsafe {
        if !HidD_GetPreparsedData(HANDLE(file.as_raw_handle()), &mut data) {
            return false;
        }
        let ok = HidP_GetCaps(data, &mut caps).is_ok();
        HidD_FreePreparsedData(data);
        ok && caps.FeatureReportByteLength == 91
    }
}
fn crc(data: &[u8]) -> u8 {
    data[3..89].iter().fold(0, |x, y| x ^ y)
}
fn report(tid: u8, class: u8, command: u8, args: &[u8]) -> [u8; 91] {
    let mut b = [0; 91];
    b[2] = tid;
    b[6] = args.len() as u8;
    b[7] = class;
    b[8] = command;
    b[9..9 + args.len()].copy_from_slice(args);
    b[89] = crc(&b);
    b
}
fn validate(request: &[u8; 91], response: &[u8; 91]) -> Result<()> {
    if response[0] != 0
        || response[1] != 2
        || response[2] != request[2]
        || response[3..6] != [0; 3]
        || response[6..9] != request[6..9]
        || response[89] != crc(response)
    {
        return Err("Razer mouse did not confirm the command. Close Synapse and reload.".into());
    }
    Ok(())
}
struct Link {
    dev: HidDevice,
    tid: u8,
    max: u32,
}
impl Link {
    fn open(t: &Target) -> Result<Self> {
        let api = HidApi::new().map_err(|_| OFFLINE)?;
        let d = api
            .device_list()
            .find(|d| d.vendor_id() == 0x1532 && d.path() == t.path.as_c_str())
            .ok_or(OFFLINE)?;
        let (_, tid, max) = model(d.product_id()).ok_or(OFFLINE)?;
        if !control_collection(d) {
            return Err(OFFLINE.into());
        }
        Ok(Self {
            dev: d
                .open_device(&api)
                .map_err(|_| "Razer HID interface in use. Close Synapse and retry.")?,
            tid,
            max,
        })
    }
    fn send(&self, class: u8, command: u8, args: &[u8]) -> Result<[u8; 80]> {
        let req = report(
            if class == 15 { 0x3f } else { self.tid },
            class,
            command,
            args,
        );
        self.dev
            .send_feature_report(&req)
            .map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(5));
        let mut buf = [0; 91];
        if self
            .dev
            .get_feature_report(&mut buf)
            .map_err(|e| e.to_string())?
            < 90
        {
            return Err(OFFLINE.into());
        }
        validate(&req, &buf)?;
        Ok(buf[9..89].try_into().unwrap())
    }
    fn mouse(&self) -> Result<Mouse> {
        let dpi = self.send(4, 0x85, &[0; 7])?;
        let x = u16::from_be_bytes([dpi[1], dpi[2]]) as u32;
        let y = u16::from_be_bytes([dpi[3], dpi[4]]) as u32;
        let polling = match self.send(0, 0x85, &[0])?[0] {
            1 => 1000,
            2 => 500,
            8 => 125,
            _ => return Err("Unexpected polling interval".into()),
        };
        if !(50..=self.max).contains(&x) || !(50..=self.max).contains(&y) {
            return Err("DPI readback unavailable".into());
        }
        Ok(Mouse {
            dpi: vec![x, y],
            active: 0,
            polling,
            lift: 0,
            snapping: false,
        })
    }
    fn brightness(&self) -> Result<u8> {
        let b = self.send(15, 0x84, &[1, 4, 0])?;
        if b[..2] != [1, 4] {
            return Err("Unknown lighting zone".into());
        }
        Ok(((u16::from(b[2]) * 100 + 127) / 255) as u8)
    }
}

impl Provider for Razer {
    fn discover(&'static self, _: &AppHandle, api: &HidApi) -> Vec<Target> {
        api.device_list()
            .filter(|d| d.vendor_id() == 0x1532)
            .filter_map(|d| {
                let (name, tid, _) = model(d.product_id())?;
                if !control_collection(d) {
                    return None;
                }
                let id = format!(
                    "razer-{}",
                    Sha256::digest(d.path().to_bytes())
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>()
                );
                let mut capabilities = vec!["razer", "dpi", "polling", "lighting"];
                let connection = if d.product_id() == 0x007b {
                    "2.4 GHz"
                } else {
                    "USB"
                };
                if matches!(d.product_id(), 0x007a | 0x007b) {
                    capabilities.push("battery")
                }
                Some(Target {
                    physical: id.clone(),
                    path: d.path().into(),
                    report: tid,
                    receiver: None,
                    provider: self,
                    device: Device {
                        id,
                        model: format!("Razer {name}"),
                        kind: "mouse",
                        connection,
                        revision: format!("{:04X}", d.release_number()),
                        battery: None,
                        charging: false,
                        capabilities,
                        profiles: 1,
                        rules: Rules::default(),
                        error: None,
                    },
                })
            })
            .collect()
    }
    fn battery(&self, t: &Target) -> Result<(u8, bool)> {
        let link = Link::open(t)?;
        let level = link.send(7, 128, &[0, 0])?[1];
        let charging = link.send(7, 132, &[0, 0])?[1];
        Ok((((u16::from(level) * 100 + 127) / 255) as u8, charging == 1))
    }
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        let link = Link::open(t)?;
        let mouse = link.mouse()?;
        let light = link.brightness().ok().map(|brightness| {
            let last = saved.get(&0).and_then(|c| c.light.as_ref());
            Light {
                effect: last.map(|v| v.effect.clone()).unwrap_or("Unchanged".into()),
                color: last.map(|v| v.color).unwrap_or([74, 164, 255]),
                brightness,
                speed: 1,
                keys: vec![],
            }
        });
        Ok(Config {
            mouse: Some(mouse),
            light,
            ..Default::default()
        })
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let link = Link::open(t)?;
        let m = new.mouse.as_ref().ok_or(OFFLINE)?;
        let before = old.mouse.as_ref().ok_or(OFFLINE)?;
        if new
            != &(Config {
                mouse: new.mouse.clone(),
                light: new.light.clone(),
                ..Default::default()
            })
            || m.dpi.len() != 2
            || m.dpi.iter().any(|d| !(50..=link.max).contains(d))
            || m.lift != 0
            || m.snapping
            || m.active != 0
            || !matches!(m.polling, 125 | 500 | 1000)
            || old.light.is_some() != new.light.is_some()
        {
            return Err("Unsupported Razer configuration".into());
        }
        if let Some(l) = &new.light {
            if !l.keys.is_empty()
                || l.brightness > 100
                || l.speed != 1
                || !matches!(l.effect.as_str(), "Unchanged" | "Static" | "Cycle" | "Off")
                || l.effect == "Unchanged"
                    && old
                        .light
                        .as_ref()
                        .is_none_or(|v| v.effect != "Unchanged" || v.color != l.color)
            {
                return Err("Invalid Razer logo settings".into());
            }
        }
        if m.dpi != before.dpi {
            let [a, b] = (m.dpi[0] as u16).to_be_bytes();
            let [c, d] = (m.dpi[1] as u16).to_be_bytes();
            link.send(4, 5, &[1, a, b, c, d, 0, 0])?;
        }
        if m.polling != before.polling {
            link.send(0, 5, &[(1000 / m.polling) as u8])?;
        }
        if let (Some(a), Some(b)) = (&old.light, &new.light) {
            if a.effect != b.effect || a.color != b.color {
                let [r, g, blue] = b.color;
                let args = match b.effect.as_str() {
                    "Static" => vec![1, 4, 1, 0, 0, 1, r, g, blue],
                    "Cycle" => vec![1, 4, 3, 0, 0, 0],
                    "Off" => vec![1, 4, 0, 0, 0, 0],
                    _ => return Err("Choose an effect first".into()),
                };
                link.send(15, 2, &args)?;
            }
            if a.brightness != b.brightness {
                link.send(
                    15,
                    4,
                    &[1, 4, ((u16::from(b.brightness) * 255 + 50) / 100) as u8],
                )?;
            }
        }
        Ok(())
    }
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        let link = Link::open(t)?;
        if Some(link.mouse()?) != new.mouse
            || new
                .light
                .as_ref()
                .is_some_and(|l| link.brightness() != Ok(l.brightness))
        {
            return Err("Razer readback differs. Reload the device.".into());
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model_and_report_boundaries() {
        assert!(model(0x1234).is_none());
        assert_eq!(model(0x007b).unwrap().1, 0xff);
        let request = report(0x3f, 4, 5, &[1, 3, 32, 3, 32, 0, 0]);
        assert_eq!(request[89], 7);
        let mut answer = request;
        answer[1] = 2;
        assert!(validate(&request, &answer).is_ok());
        answer[10] ^= 1;
        assert!(validate(&request, &answer).is_err());
        answer[89] = crc(&answer);
        answer[8] = 0;
        assert!(validate(&request, &answer).is_err());
    }
}
