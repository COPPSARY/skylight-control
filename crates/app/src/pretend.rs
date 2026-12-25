//! Accessories that do not exist, to look at their pages and to test them.
use serde_json::{json, Value};

pub fn devices() -> Value {
    let rules = json!({"sync": false, "dim": false, "notify": true, "profile": null});
    let one = |id: &str, model: &str, kind: &str, connection: &str, battery: Option<u8>, profiles: u8, limits: Value, capabilities: &[&str]| json!({
        "id": id, "model": model, "kind": kind, "connection": connection, "revision": "0100", "battery": battery,
        "charging": id == "azoth", "profiles": profiles, "limits": limits, "capabilities": capabilities, "rules": rules, "error": null,
    });
    let limits = |dpi: u32, stages: &[u8], rates: &[u16], effects: &[&str], tool: Option<[&str; 2]>| json!({
        "dpi": [100, dpi, 50], "stages": stages, "rates": rates, "effects": effects, "tool": tool,
    });
    let synapse = Some(["synapse", "Razer Synapse"]);
    let light = ["Static", "Cycle", "Off", "Wave", "Breathing"];
    json!([
        one("ace", "ROG Harpe Ace Mini", "mouse", "Omni 2.4 GHz", Some(82), 5,
            limits(42_000, &[2, 3, 4], &[125, 250, 500, 1000], &["Static", "Breathing", "Cycle", "Reactive", "Battery", "Off"], None),
            &["sleep", "lighting", "brightness", "sync", "profiles", "battery", "threshold", "mapping", "dpi", "sensor", "polling"]),
        one("azoth", "ROG Azoth", "keyboard", "USB", Some(65), 6,
            limits(0, &[], &[], &["Static", "Breathing", "Cycle", "Reactive", "Wave"], None),
            &["sleep", "lighting", "brightness", "sync", "speed", "profiles", "battery", "threshold", "mapping", "perKey", "oled"]),
        one("viper", "Razer Viper Ultimate", "mouse", "2.4 GHz", Some(73), 1,
            limits(20_000, &[], &[125, 500, 1000], &light[..3], synapse),
            &["dpi", "axes", "polling", "lighting", "brightness", "sync", "recalled", "battery"]),
        one("huntsman", "Razer Huntsman Mini", "keyboard", "USB", None, 1,
            limits(0, &[], &[], &light, synapse), &["lighting", "brightness", "sync", "recalled"]),
        one("mat", "Razer Goliathus", "light", "USB", None, 1, limits(0, &[], &[], &light[..3], synapse), &["lighting", "sync", "recalled"]),
    ])
}

pub fn profile(id: &str) -> Value {
    let light = json!({"effect": "Static", "color": [74, 164, 255], "speed": 1, "brightness": 75, "keys": []});
    let mouse = |dpi: Value, active: u8| json!({"dpi": dpi, "active": active, "polling": 1000, "lift": 0, "snapping": false});
    json!({
        "profile": 0, "sleep": 5, "low": 20, "light": light, "bindings": {},
        "mouse": match id { "ace" => mouse(json!([400, 800, 1600, 3200]), 2), "viper" => mouse(json!([800, 800]), 0), _ => Value::Null },
        "oled": (id == "azoth").then_some(true), "oledBrightness": (id == "azoth").then_some(75),
        "animation": (id == "azoth").then_some(0),
    })
}

pub fn sound() -> Value {
    let end = |id: &str, name: &str, input: bool, volume: u8| json!({
        "id": id, "name": name, "input": input, "volume": volume, "muted": false, "stereo": (!input).then_some([volume, volume]),
    });
    let one = |id: &str, kind: &str, model: &str, connection: &str, battery: Option<u8>, endpoints: Value| json!({
        "id": id, "kind": kind, "model": model, "connection": connection, "battery": battery, "endpoints": endpoints,
    });
    json!([
        one("hammerhead", "hammerhead", "Hammerhead HyperSpeed", "Bluetooth", Some(90),
            json!([end("hammer-out", "Headphones", false, 40), end("hammer-in", "Headset", true, 80)])),
        one("q45", "q45", "soundcore Space Q45", "Bluetooth", Some(60),
            json!([end("q45-out", "Headphones", false, 46), end("q45-in", "Headset", true, 72)])),
        one("speakers", "audio", "Speakers (Realtek(R) Audio)", "Windows audio", None, json!([end("speakers", "Speakers (Realtek(R) Audio)", false, 30)])),
        one("mic", "audio", "Microphone Array (Intel Smart Sound)", "Microphone", None, json!([end("mic", "Microphone Array (Intel Smart Sound)", true, 88)])),
    ])
}

pub fn q45() -> Value {
    json!({"firmware": "02.34", "level": 3, "config": {
        "mode": 0, "strength": 5, "adaptive": true, "wind": false, "talk": true, "transparency": 5, "bass": true, "cycle": 7, "sleep": 1,
        "limit": false, "db": 90, "refresh": 0, "voice": true, "alert": true, "dual": false, "ldac": false,
        "eq": [30, 20, -10, -10, 10, 30, 40, 50], "preset": 17, "hearId": true,
    }})
}

/// None when it is about something else.
#[cfg(feature = "preview")]
pub fn answer(name: &str, args: &Value) -> Option<Result<Value, String>> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static KNOWN: Mutex<Option<HashMap<String, Value>>> = Mutex::new(None);
    let mut known = KNOWN.lock().ok()?;
    let known = known.get_or_insert_default();
    let id = args["id"].as_str().unwrap_or_default().to_string();
    let copy = format!("{id} copy");
    let now = known.get(&id).cloned().unwrap_or_else(|| profile(&id));
    Some(Ok(match name {
        "list_devices" => {
            let mut all = devices();
            for d in all.as_array_mut().into_iter().flatten() {
                if let Some(rules) = known.get(&format!("{} rules", d["id"].as_str().unwrap_or_default())) {
                    d["rules"] = rules.clone();
                }
            }
            all
        }
        "list_audio" => known.get("sound").cloned().unwrap_or_else(sound),
        "set_audio" => {
            let all = known.entry("sound".into()).or_insert_with(sound);
            let ends = all.as_array_mut().into_iter().flatten().flat_map(|d| d["endpoints"].as_array_mut().into_iter().flatten());
            let end = ends.into_iter().find(|e| e["id"] == args["id"])?;
            match args["control"].as_str()? {
                "muted" => end["muted"] = json!(args["value"] == 1),
                "volume" => {
                    end["volume"] = args["value"].clone();
                    if end["stereo"].is_array() {
                        end["stereo"] = json!([args["value"], args["value"]]);
                    }
                }
                side => {
                    end["stereo"][(side == "right") as usize] = args["value"].clone();
                    end["volume"] = json!(end["stereo"][0].as_u64().max(end["stereo"][1].as_u64()));
                }
            }
            end.clone()
        }
        "read_q45" => known.get("q45 state").cloned().unwrap_or_else(q45),
        "apply_q45" => {
            let mut state = q45();
            state["config"] = args["config"].clone();
            known.insert("q45 state".into(), state.clone());
            state
        }
        "read_device" => now,
        "apply_device" => {
            known.insert(id, args["config"].clone());
            args["config"].clone()
        }
        "set_device_rules" => {
            known.insert(format!("{id} rules"), args["rules"].clone());
            args["rules"].clone()
        }
        "backup_profile" => {
            known.insert(copy, now);
            json!(0)
        }
        "load_profile" => return Some(known.get(&copy).cloned().ok_or("There is no copy of this profile yet.".into())),
        _ => return None,
    }))
}
