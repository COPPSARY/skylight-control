//! Built-in screen brightness, for the brightness keys once the vendor key service is replaced.
use serde::{Deserialize, Serialize};
use wmi::WMIConnection;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Current {
    instance_name: String,
    current_brightness: u8,
}
#[derive(Deserialize)]
#[serde(rename = "WmiMonitorBrightnessMethods")]
struct Methods;
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct SetArgs {
    timeout: u32,
    brightness: u8,
}

fn conn() -> Result<WMIConnection, String> {
    WMIConnection::with_namespace_path("ROOT\\WMI").map_err(|e| e.to_string())
}

fn current(c: &WMIConnection) -> Result<Current, String> {
    c.raw_query::<Current>("SELECT InstanceName,CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")
        .map_err(|e| e.to_string())?
        .into_iter()
        .next()
        .ok_or_else(|| "This screen's brightness can't be changed here.".into())
}

pub fn get() -> Option<u8> {
    conn().ok().and_then(|c| current(&c).ok()).map(|b| b.current_brightness)
}

pub fn set(level: u8) -> Result<u8, String> {
    let c = conn()?;
    let now = current(&c)?;
    let level = level.min(100);
    let path = format!("WmiMonitorBrightnessMethods.InstanceName=\"{}\"", now.instance_name.replace('\\', "\\\\"));
    c.exec_instance_method::<Methods, wmi::Variant>(path, "WmiSetBrightness", SetArgs { timeout: 0, brightness: level })
        .map_err(|e| e.to_string())?;
    Ok(level)
}

/// Steps of 10, like the vendor keys.
pub fn step(up: bool) -> Result<u8, String> {
    let now = get().ok_or("This screen's brightness can't be changed here.")?;
    set(if up { now.saturating_add(10).min(100) } else { now.saturating_sub(10) })
}
