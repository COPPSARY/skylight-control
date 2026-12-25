//! Accessories that do not exist, to look at their pages and to test them.
use serde_json::{json, Value};

pub fn devices() -> Value {
    let rules = json!({"sync": false, "dim": false, "notify": true, "profile": null});
    let one = |id: &str, model: &str, kind: &str, connection: &str, battery: u8, charging: bool, profiles: u8, capabilities: &[&str]| json!({
        "id": id, "model": model, "kind": kind, "connection": connection, "revision": "0100", "battery": battery,
        "charging": charging, "profiles": profiles, "capabilities": capabilities, "rules": rules, "error": null,
    });
    json!([
        one("ace", "ROG Harpe Ace Mini", "mouse", "Omni 2.4 GHz", 82, false, 5,
            &["sleep", "lighting", "profiles", "battery", "threshold", "mapping", "dpi", "sensor", "polling"]),
        one("azoth", "ROG Azoth", "keyboard", "USB", 65, true, 6,
            &["sleep", "lighting", "profiles", "battery", "threshold", "mapping", "perKey", "oled"]),
        one("viper", "Razer Viper Ultimate", "mouse", "2.4 GHz", 73, false, 1, &["razer", "dpi", "polling", "lighting", "battery"]),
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
