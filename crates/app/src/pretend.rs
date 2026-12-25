//! Accessories that do not exist, to look at their pages and to test them.
use serde_json::{json, Value};

pub fn devices() -> Value {
    let rules = json!({"sync": false, "dim": false, "notify": true, "profile": null});
    let one = |id: &str, model: &str, kind: &str, connection: &str, battery: Option<u8>, profiles: u8, limits: Value, capabilities: &[&str]| json!({
        "id": id, "model": model, "kind": kind, "connection": connection, "revision": "0100", "battery": battery,
        "charging": id == "azoth", "profiles": profiles, "limits": limits, "capabilities": capabilities, "rules": rules, "error": null,
    });
    let limits = |dpi: u32, stages: &[u8], rates: &[u16], effects: &[&str], tool: Option<[&str; 2]>| json!({
        "dpi": [100, dpi, 50], "stages": stages, "rates": rates, "effects": effects, "tool": tool, "layers": 0, "keys": [], "actions": [], "buttons": [], "more": [],
    });
    let mut ace = limits(42_000, &[2, 3, 4], &[125, 250, 500, 1000], &["Static", "Breathing", "Cycle", "Reactive", "Battery", "Off"], None);
    ace["buttons"] = json!(["Right click", "Middle click", "Back", "Forward", "DPI switch", "Scroll up", "Scroll down"]);
    let mut memory = limits(25_600, &[1, 2, 3, 4, 5], &[125, 250, 500, 1000], &["Off", "Static", "Cycle", "Breathing"], Some(["ghub", "Logitech G HUB"]));
    memory["buttons"] = json!((1..=8).map(|n| format!("Button {n}")).collect::<Vec<_>>());
    memory["actions"] = json!([
        ["", ["Nothing"]], ["Mouse", ["Left click", "Right click", "Middle click", "Back", "Forward", "DPI up", "DPI down", "DPI switch"]],
        ["Media", ["Play / pause", "Mute", "Volume up", "Volume down"]], ["Shortcuts", ["Ctrl+C", "Ctrl+V"]], ["Letters", ('A'..='Z').collect::<Vec<_>>()],
    ]);
    let choice = |id: &str, name: &str, note: &str, names: &[&str]| json!({
        "id": id, "name": name, "note": note, "names": names, "range": if names.is_empty() { [0, 100, 5] } else { [0; 3] }, "unit": "%",
    });
    let mut office = limits(8000, &[], &[], &[], Some(["options", "Logi Options+"]));
    office["more"] = json!([
        choice("wheel", "Scroll wheel", "Both: in steps, and free as soon as it is turned fast.", &["Free", "In steps", "Both"]),
        choice("reverse", "Scroll the other way round", "", &["Off", "On"]),
        choice("thumb", "Turn the thumb wheel the other way round", "", &["Off", "On"]),
    ]);
    let mut headset = limits(0, &[], &[], &[], Some(["ghub", "Logitech G HUB"]));
    headset["more"] = json!([choice("sidetone", "Hear your own voice", "", &[])]);
    let mut keymap = limits(0, &[], &[], &VIA, Some(["via", "VIA"]));
    keymap["layers"] = json!(4);
    keymap["keys"] = json!(full().iter().map(|k| k.0).collect::<Vec<_>>());
    keymap["actions"] = json!([
        ["", ["Nothing", "Same as the layer below"]], ["Letters", ('A'..='Z').collect::<Vec<_>>()], ["Media", ["Mute", "Volume up", "Volume down"]],
        ["Shortcuts", ["Ctrl+C", "Ctrl+V"]], ["Layers", ["Hold for layer 2", "Hold for layer 3"]],
    ]);
    let synapse = Some(["synapse", "Razer Synapse"]);
    let light = ["Static", "Cycle", "Off", "Wave", "Breathing"];
    json!([
        one("ace", "ROG Harpe Ace Mini", "mouse", "Omni 2.4 GHz", Some(82), 5,
            ace,
            &["sleep", "lighting", "brightness", "sync", "profiles", "battery", "threshold", "mapping", "dpi", "sensor", "polling"]),
        one("azoth", "ROG Azoth", "keyboard", "USB", Some(65), 6,
            limits(0, &[], &[], &["Static", "Breathing", "Cycle", "Reactive", "Wave"], None),
            &["sleep", "lighting", "brightness", "sync", "speed", "profiles", "battery", "threshold", "mapping", "perKey", "oled"]),
        one("viper", "Razer Viper Ultimate", "mouse", "2.4 GHz", Some(73), 1,
            limits(20_000, &[], &[125, 500, 1000], &light[..3], synapse),
            &["dpi", "axes", "polling", "lighting", "brightness", "sync", "recalled", "battery"]),
        one("huntsman", "Razer Huntsman Mini", "keyboard", "USB", None, 1,
            limits(0, &[], &[], &light, synapse), &["lighting", "brightness", "sync", "recalled"]),
        one("via", "Full-size keyboard", "keyboard", "USB", None, 1, keymap,
            &["lighting", "sync", "brightness", "speed", "keymap"]),
        one("g502", "Logitech G502 X PLUS", "mouse", "2.4 GHz", Some(77), 3, memory,
            &["dpi", "polling", "lighting", "sync", "speed", "profiles", "buttons", "battery"]),
        one("mx", "Logitech MX Master 3S", "mouse", "Bluetooth", Some(50), 1, office, &["dpi", "more", "battery"]),
        one("headset", "Logitech PRO X Wireless", "headset", "2.4 GHz", Some(64), 1, headset, &["more", "battery"]),
        one("mat", "Razer Goliathus", "light", "USB", None, 1, limits(0, &[], &[], &light[..3], synapse), &["lighting", "sync", "recalled"]),
    ])
}

const VIA: [&str; 14] = [
    "Off", "Static", "Alphas mods", "Gradient up/down", "Gradient left/right", "Breathing", "Cycle all", "Rainbow moving chevron", "Raindrops",
    "Hue wave", "Pixel rain", "Typing heatmap", "Solid reactive", "Splash",
];
/// A keyboard with numbers: where each key is, and what it does.
fn full() -> Vec<([u16; 4], String)> {
    let rows = [
        "0:Esc 16:F1 24:F2 32:F3 40:F4 52:F5 60:F6 68:F7 76:F8 88:F9 96:F10 104:F11 112:F12 122:PrtSc 130:ScrLk 138:Pause",
        "0:` 8:1 16:2 24:3 32:4 40:5 48:6 56:7 64:8 72:9 80:0 88:- 96:= 104:Bksp:16 122:Ins 130:Home 138:PgUp 148:NumLk 156:Num_/ 164:Num_* 172:Num_-",
        "0:Tab:12 12:Q 20:W 28:E 36:R 44:T 52:Y 60:U 68:I 76:O 84:P 92:[ 100:] 108:\\:12 122:Del 130:End 138:PgDn 148:Num_7 156:Num_8 164:Num_9 172:Num_+:8:16",
        "0:Caps:14 14:A 22:S 30:D 38:F 46:G 54:H 62:J 70:K 78:L 86:; 94:' 102:Enter:18 148:Num_4 156:Num_5 164:Num_6",
        "0:Shift:18 18:Z 26:X 34:C 42:V 50:B 58:N 66:M 74:, 82:. 90:/ 98:RShift:22 130:\u{2191} 148:Num_1 156:Num_2 164:Num_3 172:Num_Enter:8:16",
        "0:Ctrl:10 10:Win:10 20:Alt:10 30:Space:50 80:RAlt:10 90:RWin:10 100:Hold_for_layer_2:10 110:RCtrl:10 122:\u{2190} 130:\u{2193} 138:\u{2192} 148:Num_0:16 164:Num_.",
    ];
    let mut all = vec![];
    for (n, row) in rows.iter().enumerate() {
        for key in row.split(' ') {
            let mut part = key.split(':');
            let x = part.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            let name = part.next().unwrap_or("").replace('_', " ");
            let [w, h] = [part.next(), part.next()].map(|v| v.and_then(|v| v.parse().ok()).unwrap_or(8));
            all.push(([x, n as u16 * 8 + if n > 0 { 2 } else { 0 }, w, h], name));
        }
    }
    all
}

pub fn profile(id: &str) -> Value {
    if id == "via" {
        let keys = |l: usize| full().into_iter().enumerate().map(move |(i, k)| {
            (format!("{l}.{i}"), json!(if l == 0 { k.1.as_str() } else if i == 1 { "Volume up" } else { "Same as the layer below" }))
        });
        let bindings: serde_json::Map<_, _> = (0..4).flat_map(keys).collect();
        return json!({
            "profile": 0, "sleep": 0, "low": null, "mouse": null, "oled": null, "oledBrightness": null, "animation": null, "bindings": bindings,
            "light": {"effect": "Static", "color": [0, 113, 227], "speed": 1, "brightness": 80, "keys": []},
        });
    }
    let none = json!({
        "profile": 0, "sleep": 0, "low": null, "light": null, "mouse": null, "oled": null, "oledBrightness": null, "animation": null, "bindings": {},
    });
    let with = |more: Value| {
        let mut all = none.clone();
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        all
    };
    match id {
        "g502" => return with(json!({
            "mouse": {"dpi": [800, 1200, 1600, 2400, 3200], "active": 2, "polling": 1000, "lift": 0, "snapping": false},
            "light": {"effect": "Breathing", "color": [0, 113, 227], "speed": 1, "brightness": 100, "keys": []},
            "bindings": {
                "Button 1": "Left click", "Button 2": "Right click", "Button 3": "Middle click", "Button 4": "Back", "Button 5": "Forward",
                "Button 6": "DPI switch", "Button 7": "Macro 0308", "Button 8": "Mute",
            },
        })),
        "mx" => return with(json!({
            "mouse": {"dpi": [1000], "active": 0, "polling": 0, "lift": 0, "snapping": false}, "more": {"wheel": 1, "reverse": 0, "thumb": 0},
        })),
        "headset" => return with(json!({"more": {"sidetone": 30}})),
        _ => {}
    }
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
