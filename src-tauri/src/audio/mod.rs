pub mod q45;
// Core Audio controls target one active endpoint. Never change default device routing
// or use the laptop's global mic toggle for a headset.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, ptr::null, sync::Mutex};
use windows::{
    core::{w, GUID, PCWSTR},
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, Properties::*},
        Foundation::{DEVPROPKEY, PROPERTYKEY},
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::Com::{StructuredStorage::*, *},
    },
};

static LOCK: Mutex<()> = Mutex::new(());
const CONTAINER: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c),
    pid: 2,
};
const NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
const POWER: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

#[derive(Serialize, Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Model {
    Hammerhead,
    Q45,
    Audio,
}

fn identify(name: &str) -> Model {
    let name = name.to_lowercase();
    if name.contains("hammerhead hyperspeed") {
        Model::Hammerhead
    } else if name.contains("space q45") {
        Model::Q45
    } else {
        Model::Audio
    }
}

#[derive(Serialize, Debug)]
pub struct Headset {
    id: String,
    kind: Model,
    model: String,
    connection: &'static str,
    battery: Option<u8>,
    endpoints: Vec<Endpoint>,
}
#[derive(Serialize, Debug)]
pub struct Endpoint {
    id: String,
    name: String,
    input: bool,
    volume: u8,
    muted: bool,
    stereo: Option<[u8; 2]>,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Control {
    Volume,
    Muted,
    Left,
    Right,
}

fn percent(v: f32) -> u8 {
    (v * 100.).round().clamp(0., 100.) as u8
}

fn snapshot(
    id: String,
    name: String,
    input: bool,
    v: &IAudioEndpointVolume,
) -> windows::core::Result<Endpoint> {
    unsafe {
        let stereo = if !input && v.GetChannelCount()? == 2 {
            v.GetChannelVolumeLevelScalar(0)
                .and_then(|l| Ok([percent(l), percent(v.GetChannelVolumeLevelScalar(1)?)]))
                .ok()
        } else {
            None
        };
        Ok(Endpoint {
            id,
            name,
            input,
            volume: percent(v.GetMasterVolumeLevelScalar()?),
            muted: v.GetMute()?.as_bool(),
            stereo,
        })
    }
}

// Bluetooth battery is optional. Match Windows' device container, never the
// friendly name, so two headsets with the same name cannot share a reading.
fn bluetooth() -> BTreeMap<u128, Option<u8>> {
    let mut out = BTreeMap::new();
    unsafe {
        let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        let mut len = 0;
        if CM_Get_Device_ID_List_SizeW(&mut len, w!("BTHENUM"), flags) != CR_SUCCESS {
            return out;
        }
        let mut ids = vec![0; len as usize];
        if CM_Get_Device_ID_ListW(w!("BTHENUM"), &mut ids, flags) != CR_SUCCESS {
            return out;
        }
        for id in ids.split(|c| *c == 0).filter(|s| !s.is_empty()) {
            let mut node = 0;
            if CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL)
                != CR_SUCCESS
            {
                continue;
            }
            let mut container = GUID::zeroed();
            let mut ty = DEVPROPTYPE::default();
            if CM_Get_DevNode_PropertyW(
                node,
                &DEVPKEY_Device_ContainerId,
                &mut ty,
                Some((&raw mut container).cast()),
                &mut 16,
                0,
            ) != CR_SUCCESS
                || ty != DEVPROP_TYPE_GUID
                || container == GUID::zeroed()
            {
                continue;
            }
            let battery = out.entry(container.to_u128()).or_insert(None);
            let mut value = 0u8;
            if CM_Get_DevNode_PropertyW(node, &POWER, &mut ty, Some(&mut value), &mut 1, 0)
                == CR_SUCCESS
                && ty == DEVPROP_TYPE_BYTE
                && value <= 100
            {
                *battery = Some(value);
            }
        }
    }
    out
}
fn describe(d: &IMMDevice) -> windows::core::Result<(String, String, Option<GUID>)> {
    unsafe {
        let store = d.OpenPropertyStore(STGM_READ)?;
        let mut prop = store.GetValue(&NAME)?;
        let mut text = [0; 512];
        let result = PropVariantToString(&prop, &mut text);
        let _ = PropVariantClear(&mut prop);
        result?;
        let name = String::from_utf16_lossy(
            &text[..text.iter().position(|&n| n == 0).unwrap_or(text.len())],
        );
        let container = store.GetValue(&CONTAINER).ok().and_then(|mut prop| {
            let id = PropVariantToGUID(&prop).ok();
            let _ = PropVariantClear(&mut prop);
            id.filter(|v| *v != GUID::zeroed())
        });
        let raw = d.GetId()?;
        let id = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        Ok((id?, name, container))
    }
}

struct Com(bool);
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
fn enumerate(change: Option<(&str, Control, u8)>) -> Result<Vec<Headset>, String> {
    let _lock = LOCK.lock().map_err(|_| "Audio is busy")?;
    let _com = Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() });
    let en: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|e| e.to_string())?;
    let bt = bluetooth();
    let mut devices = BTreeMap::new();
    let mut found = false;
    for (flow, input) in [(eRender, false), (eCapture, true)] {
        let list = unsafe { en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }
            .map_err(|e| e.to_string())?;
        for i in 0..unsafe { list.GetCount() }.map_err(|e| e.to_string())? {
            let Ok(d) = (unsafe { list.Item(i) }) else {
                continue;
            };
            let Ok((id, name, container)) = describe(&d) else {
                continue;
            };
            let Ok(vol) = (unsafe { d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }) else {
                continue;
            };
            if let Some((_, ref control, value)) = change.as_ref().filter(|(key, _, _)| *key == id)
            {
                let level = *value as f32 / 100.;
                unsafe {
                    match control {
                        Control::Muted if *value <= 1 => vol.SetMute(*value == 1, null()),
                        Control::Volume if *value <= 100 => {
                            vol.SetMasterVolumeLevelScalar(level, null())
                        }
                        Control::Left | Control::Right
                            if !input && *value <= 100 && vol.GetChannelCount().ok() == Some(2) =>
                        {
                            vol.SetChannelVolumeLevelScalar(
                                matches!(control, Control::Right) as u32,
                                level,
                                null(),
                            )
                        }
                        _ => return Err("Unsupported control or level".into()),
                    }
                }
                .map_err(|e| format!("Windows rejected the change. {e}"))?;
                found = true;
            }
            let Ok(ep) = snapshot(id, name, input, &vol) else {
                continue;
            };
            let kind = identify(&ep.name);
            let battery = container.and_then(|c| bt.get(&c.to_u128()));
            let wireless = battery.is_some() && kind != Model::Audio
                || battery.is_some_and(Option::is_some)
                || ep.name.to_lowercase().contains("(bt)")
                || kind == Model::Q45;
            let key = if kind == Model::Audio {
                ep.id.clone()
            } else {
                container
                    .map(|g| format!("{g:?}"))
                    .unwrap_or_else(|| ep.id.clone())
            };
            let device = devices
                .entry((kind, key.clone()))
                .or_insert_with(|| Headset {
                    id: format!("audio-{kind:?}-{key}"),
                    kind,
                    model: match kind {
                        Model::Hammerhead => "Hammerhead HyperSpeed".into(),
                        Model::Q45 => "soundcore Space Q45".into(),
                        Model::Audio => ep.name.clone(),
                    },
                    connection: if wireless {
                        "Bluetooth"
                    } else if input {
                        "Microphone"
                    } else {
                        "Windows audio"
                    },
                    battery: battery.copied().flatten(),
                    endpoints: Vec::new(),
                });
            device.endpoints.push(ep);
        }
    }
    if change.is_some() && !found {
        return Err("Audio endpoint disconnected. Reload devices.".into());
    }
    Ok(devices.into_values().collect())
}

#[tauri::command]
pub async fn list_audio() -> Result<Vec<Headset>, String> {
    crate::blocking(|| enumerate(None)).await
}
#[tauri::command]
pub async fn set_audio(id: String, control: Control, value: u8) -> Result<Endpoint, String> {
    crate::blocking(move || {
        enumerate(Some((&id, control, value)))?
            .into_iter()
            .flat_map(|d| d.endpoints)
            .find(|e| e.id == id)
            .ok_or("Could not read back this endpoint".into())
    })
    .await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn name_matching() {
        assert_eq!(
            identify("Headphones (Razer Hammerhead HyperSpeed (BT))"),
            Model::Hammerhead
        );
        assert_eq!(
            identify("Headset (soundcore Space Q45 Hands-Free)"),
            Model::Q45
        );
        assert_eq!(identify("Hammerhead TWS"), Model::Audio);
    }
    #[test]
    #[ignore = "Read-only Windows hardware check"]
    fn active_endpoints() {
        for d in enumerate(None).unwrap() {
            println!(
                "{:?} {} {:?} {:?}",
                d.kind,
                d.connection,
                d.battery,
                d.endpoints
                    .iter()
                    .map(|e| (e.input, e.stereo.is_some()))
                    .collect::<Vec<_>>()
            );
        }
    }
}
