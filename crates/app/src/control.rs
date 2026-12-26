//! What a touch leads to: do it, ask first, or say why not.
use crate::desk::Edit;
use crate::view::panel::{Act, What};
use control_core::state::{mode_name, Gpu, State};
use serde_json::{json, Value};

/// A request for the hardware, and what to show meanwhile.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub what: Option<What>,
    pub name: &'static str,
    pub args: Value,
    pub text: String,
    /// What to say when it worked.
    pub done: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub title: String,
    pub body: String,
    pub action: String,
    pub cancel: String,
    pub task: Task,
}

#[derive(Debug, PartialEq)]
pub enum Plan {
    Run(Task),
    Ask(Question),
    Refuse(String),
    /// Nothing for the laptop, only for what is shown.
    Edit(Edit),
    Nothing,
}

fn task(what: impl Into<Option<What>>, name: &'static str, args: Value, text: impl Into<String>) -> Task {
    Task { what: what.into(), name, args, text: text.into(), done: String::new() }
}

/// Asks before it does something.
pub fn ask(title: impl Into<String>, body: impl Into<String>, action: &str, task: Task) -> Plan {
    Plan::Ask(Question { title: title.into(), body: body.into(), action: action.into(), cancel: "Cancel".into(), task })
}

pub fn plan(act: &Act, s: &State) -> Plan {
    Plan::Run(match act {
        Act::Mode(m) => task(What::Mode, "set_mode", json!({"mode": m}), format!("Applying {}\u{2026}", mode_name(*m))),
        Act::Refresh(hz) => task(What::Screen, "set_refresh", json!({"hz": hz}), "Changing refresh rate\u{2026} screen may blink"),
        Act::Overdrive(on) => task(None, "set_overdrive", json!({"on": on}), ""),
        Act::Charge(l) => task(What::Charge, "set_charge_limit", json!({"limit": l}), ""),
        Act::Keys(l) => task(What::Keys, "set_keyboard", json!({"level": l}), ""),
        Act::Graphics(to) => return graphics(*to, s),
        Act::SetUp => task(None, "set_up_helper", json!({}), "Approve the Windows question\u{2026}"),
        Act::Restart => {
            let task = task(None, "restart_pc", json!({"confirmed": true}), "Restarting\u{2026}");
            return ask("Restart now?", "Save your work first. The computer restarts immediately.", "Restart", task);
        }
        Act::Lighting | Act::Details | Act::Devices | Act::Device(_) | Act::Updates | Act::Close | Act::Answer(_) => return Plan::Nothing,
    })
}

/// Can close apps or needs a restart, so it mostly asks.
fn graphics(to: Gpu, s: &State) -> Plan {
    let from = s.gpu;
    if to == Gpu::Eco && from == Some(Gpu::Ultimate) {
        return Plan::Refuse("Switch to Standard and restart first, then choose Eco.".into());
    }
    let text = match (from, to) {
        (_, Gpu::Eco) => "Turning off the graphics card\u{2026} up to 20 s",
        (Some(Gpu::Eco), _) => "Turning on the graphics card\u{2026} up to 20 s",
        _ => "Preparing the switch\u{2026}",
    };
    let task = task(What::Graphics, "set_gpu", json!({"mode": to, "confirmed": true}), text);
    let (title, body, action) = match (from, to) {
        (Some(Gpu::Eco), Gpu::Standard) => return Plan::Run(task),
        (_, Gpu::Eco) => (
            "Turn off the graphics card?",
            "Apps using it (games, editors, some browsers) may close or stop responding, so save your work first. \
             Displays connected through its ports will go blank.",
            "Switch to Eco",
        ),
        (_, Gpu::Ultimate) => (
            "Switch to Ultimate?",
            "The built-in screen will run directly on the graphics card after a restart. Battery life will be shorter, \
             and Eco is unavailable until you switch back. If BitLocker is on, Windows may ask for your recovery key \
             after the restart. Have it ready.",
            "Switch",
        ),
        (_, Gpu::Standard) => (
            "Leave Ultimate mode?",
            "The graphics card returns to Standard after a restart. If BitLocker is on, Windows may ask for your \
             recovery key. Have it ready.",
            "Switch",
        ),
    };
    ask(title, body, action, task)
}

/// Something that happened outside the panel but needs an answer there.
pub fn asked(name: &str, data: &Value, s: &State) -> Plan {
    match name {
        "gpu-request" => match serde_json::from_value(data.clone()) {
            Ok(to) if Some(to) != s.gpu => graphics(to, s),
            _ => Plan::Nothing,
        },
        "gpu-auto-eco" => Plan::Ask(Question {
            title: "On battery: turn off the graphics card?".into(),
            body: "Automatic graphics switches to Eco to save battery. Apps using the graphics card may close or stop \
                   responding, so save your work first.".into(),
            action: "Switch to Eco".into(),
            cancel: "Keep it on".into(),
            task: task(
                What::Graphics, "set_auto_gpu", json!({"on": true, "confirmed": true}),
                "Turning off the graphics card\u{2026} up to 20 s",
            ),
        }),
        _ => Plan::Nothing,
    }
}

/// Has nothing to do with the laptop itself and can take minutes, so nothing waits for it.
pub fn beside(name: &str) -> bool {
    matches!(
        name,
        "check_app_update" | "install_app_update" | "check_hardware_updates" | "set_hardware_preferences" | "download_hardware_update" | "search_drivers"
            | "install_driver" | "open_support" | "apply_device" | "set_device_rules" | "backup_profile" | "load_profile"
            | "set_audio" | "apply_q45"
    )
}

/// The same thing twice is not one too many when something else came in between.
pub fn in_order(name: &str) -> bool {
    matches!(name, "set_audio" | "set_device_rules")
}

/// What to say once it is done, and whether that is an error.
pub fn outcome(task: &Task, result: &Result<Value, String>) -> Option<(String, bool)> {
    match result {
        Err(why) => Some((why.clone(), true)),
        Ok(restart) if task.name == "set_gpu" => {
            let text = if restart == &json!(true) { "Restart to finish switching." } else { "Graphics changed." };
            Some((text.into(), false))
        }
        Ok(there) if task.name == "set_up_helper" => Some(if there == &json!(true) {
            ("Ready. Your laptop's controls are here now.".into(), false)
        } else {
            ("This model has no controls that are known yet.".into(), false)
        }),
        Ok(file) if task.name == "download_hardware_update" => {
            Some((format!("Saved to Downloads: {}", file.as_str().unwrap_or_default()), false))
        }
        Ok(restart) if task.name == "install_driver" => {
            let text = if restart == &json!(true) { "Installed. Restart Windows to finish." } else { "The driver is installed." };
            Some((text.into(), false))
        }
        Ok(_) if !task.done.is_empty() => Some((task.done.clone(), false)),
        Ok(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(gpu: Gpu) -> State {
        State { gpu: Some(gpu), ..Default::default() }
    }

    #[test]
    fn switching_graphics_asks_whenever_something_can_be_lost() {
        use Gpu::*;
        let kind = |from, to| match plan(&Act::Graphics(to), &at(from)) {
            Plan::Run(t) => ("run", t.args),
            Plan::Ask(q) => ("ask", q.task.args),
            Plan::Refuse(_) => ("no", Value::Null),
            Plan::Nothing | Plan::Edit(_) => ("", Value::Null),
        };
        assert_eq!(kind(Eco, Standard).0, "run");
        assert_eq!(kind(Ultimate, Eco).0, "no");
        for (from, to) in [(Standard, Eco), (Standard, Ultimate), (Eco, Ultimate), (Ultimate, Standard)] {
            assert_eq!(kind(from, to), ("ask", json!({"mode": to, "confirmed": true})), "{from:?} {to:?}");
        }
    }

    #[test]
    fn requests_from_keys_go_the_same_way() {
        let s = at(Gpu::Standard);
        assert_eq!(asked("gpu-request", &json!("eco"), &s), plan(&Act::Graphics(Gpu::Eco), &s));
        assert_eq!(asked("gpu-request", &json!("standard"), &s), Plan::Nothing, "already there");
        assert!(matches!(asked("gpu-auto-eco", &Value::Null, &s), Plan::Ask(q) if q.task.name == "set_auto_gpu"));
        assert_eq!(asked("something else", &Value::Null, &s), Plan::Nothing);
    }

    #[test]
    fn results_are_told() {
        let Plan::Ask(q) = plan(&Act::Graphics(Gpu::Eco), &at(Gpu::Standard)) else { panic!() };
        assert_eq!(outcome(&q.task, &Ok(json!(true))).unwrap().0, "Restart to finish switching.");
        assert_eq!(outcome(&q.task, &Err("busy".into())), Some(("busy".into(), true)));
        let Plan::Run(t) = plan(&Act::Mode(1), &State::default()) else { panic!() };
        assert_eq!((t.name, outcome(&t, &Ok(Value::Null))), ("set_mode", None));
    }
}
