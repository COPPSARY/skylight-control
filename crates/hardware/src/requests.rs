//! Every request the panel can make. Values are checked here or in what is called,
//! never trusted: the panel runs in a process of its own.
use crate::{accessories, audio, automation, device, display, downloads, fans, keyboard, keys, mic, services, startup, support};
use control_core::settings;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;

struct Args(Value);
impl Args {
    fn get<T: DeserializeOwned>(&mut self, name: &str) -> Result<T, String> {
        let value = self.0.get_mut(name).map(Value::take).unwrap_or_default();
        serde_json::from_value(value).map_err(|_| format!("Invalid value for {name}."))
    }
}

fn reply(value: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

/// May take seconds, so never call it from a thread that draws.
pub fn call(name: &str, args: Value) -> Result<Value, String> {
    let mut a = Args(args);
    match name {
        "get_state" => reply(device::state()),
        "set_mode" => reply(device::set_mode(a.get("mode")?)?),
        "set_up_helper" => reply(crate::helper::set_up()?),
        "set_boost" => reply(device::set_boost(a.get("on")?)?),
        "set_charge_limit" => reply(device::set_charge_limit(a.get("limit")?)?),
        "set_overdrive" => reply(device::set_overdrive(a.get("on")?)?),
        "set_autostart" => reply(startup::set(a.get("on")?)?),
        "set_skylight" => reply(control_core::skylight::choose(a.get("on")?)?),
        "set_greet" => {
            let on: bool = a.get("on")?;
            reply(settings::try_update(|s| s.quiet = !on)?)
        }
        "set_mic_muted" => reply(mic::set_muted(a.get("on")?)?),
        "set_gpu" => {
            let restart = device::set_gpu(a.get("mode")?, a.get("confirmed")?)?;
            // A fixed choice replaces the automatic rule.
            settings::update(|s| s.auto_gpu = false);
            reply(restart)
        }
        "set_refresh" => {
            display::set_hz(a.get("hz")?)?;
            settings::update(|s| s.auto_hz = false);
            reply(())
        }
        "set_auto_hz" => reply(automation::set_auto_hz(a.get("on")?)?),
        "set_auto_gpu" => reply(automation::set_auto_gpu(a.get("on")?, a.get("confirmed")?)?),

        "fan_curves" => reply(fans::curves(a.get("mode")?)?),
        "set_fan_curve" => reply(fans::set(a.get("mode")?, a.get("cpu")?, a.get("gpu")?, a.get("confirmed")?)?),
        "reset_fan_curve" => reply(fans::reset(a.get("mode")?)?),
        "set_power_cap" => reply(fans::set_power_cap(a.get("mode")?, a.get("watts")?, a.get("confirmed")?)?),

        "set_keyboard" => reply(keyboard::set_brightness(a.get("level")?)?),
        "set_lighting" => reply(keyboard::set_lighting(a.get("lighting")?)?),
        "hotkey_status" => reply(keys::status()),

        "list_services" => reply(services::list()?),
        "change_service" => {
            let (id, action): (String, String) = (a.get("id")?, a.get("action")?);
            reply(services::elevated_change(&id, &action, a.get("confirmed")?)?)
        }
        "open_support" => reply(support::open(&a.get::<String>("page")?)?),
        "restart_pc" => reply(support::restart(a.get("confirmed")?)?),

        "hardware_updates" => reply(downloads::hardware_updates()),
        "check_hardware_updates" => reply(downloads::check_hardware_updates()),
        "set_hardware_preferences" => reply(downloads::set_hardware_preferences(a.get("preferences")?)?),
        "download_hardware_update" => reply(downloads::download_hardware_update(a.get("id")?)?),
        "app_update" => reply(downloads::upgrade::check(false)?),
        "check_app_update" => reply(downloads::upgrade::check(true)?),
        "install_app_update" => reply(downloads::upgrade::install(a.get("version")?)?),
        "missing_drivers" => reply(downloads::drivers::missing_drivers()?),
        "search_drivers" => reply(downloads::drivers::search_drivers()?),
        "install_driver" => reply(downloads::drivers::install_driver(a.get("id")?, a.get("revision")?, a.get("confirmed")?)?),

        "list_devices" => reply(accessories::list_devices()),
        "read_device" => reply(accessories::read_device(a.get("id")?)?),
        "apply_device" => reply(accessories::apply_device(a.get("id")?, a.get("config")?, a.get("base")?)?),
        "set_device_rules" => reply(accessories::set_device_rules(a.get("id")?, a.get("rules")?)?),
        "backup_profile" => reply(accessories::backup_profile(a.get("id")?)?),
        "load_profile" => reply(accessories::load_profile(a.get("id")?, a.get("slot")?)?),

        "list_audio" => reply(audio::list_audio()?),
        "set_audio" => reply(audio::set_audio(a.get("id")?, a.get("control")?, a.get("value")?)?),
        "read_q45" => reply(audio::q45::read_q45(a.get("id")?)?),
        "apply_q45" => reply(audio::q45::apply_q45(a.get("id")?, a.get("base")?, a.get("config")?, a.get("confirmed")?)?),

        _ => Err("Unknown request.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn refuses_what_it_does_not_know() {
        assert!(call("format_disk", json!({})).is_err());
        // None of these reach the hardware.
        for (name, args) in [
            ("set_mode", json!({})),
            ("set_mode", json!({ "mode": "1" })),
            ("set_mode", json!({ "mode": 9 })),
            ("set_mode", json!({ "mode": -1 })),
            ("set_boost", json!({ "on": 1 })),
            ("set_charge_limit", json!({ "limit": 20 })),
            ("set_charge_limit", json!({ "limit": 101 })),
            ("set_gpu", json!({ "mode": "eco", "confirmed": false })),
            ("set_gpu", json!({ "mode": "off", "confirmed": true })),
            ("set_auto_gpu", json!({ "on": true, "confirmed": false })),
            ("set_fan_curve", json!({ "mode": 0, "cpu": [0,0,0,0,0,0,0,0], "gpu": [0,0,0,0,0,0,0,0], "confirmed": false })),
            ("set_fan_curve", json!({ "mode": 0, "cpu": [0,0,0], "gpu": [0,0,0,0,0,0,0,0], "confirmed": true })),
            ("set_power_cap", json!({ "mode": 0, "watts": 500, "confirmed": true })),
            ("change_service", json!({ "id": "WinDefend", "action": "stop", "confirmed": true })),
            ("open_support", json!({ "page": "https://example.com" })),
            ("restart_pc", json!({ "confirmed": false })),
        ] {
            assert!(call(name, args.clone()).is_err(), "{name} {args}");
        }
    }
    /// Asks a real laptop everything that only reads.
    #[test]
    #[ignore = "Reads this computer's hardware"]
    fn reading_works_here() {
        for (name, args) in [
            ("get_state", json!({})),
            ("fan_curves", json!({ "mode": 0 })),
            ("hotkey_status", json!({})),
            ("list_services", json!({})),
            ("hardware_updates", json!({})),
            ("missing_drivers", json!({})),
            ("list_devices", json!({})),
            ("list_audio", json!({})),
        ] {
            let start = std::time::Instant::now();
            let answer = call(name, args);
            println!("{name} {:?} {}", start.elapsed(), answer.as_ref().map_or_else(|e| format!("ERROR {e}"), |v| format!("{} bytes", v.to_string().len())));
            assert!(answer.is_ok());
        }
    }
}
