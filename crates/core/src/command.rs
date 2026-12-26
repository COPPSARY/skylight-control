//! What others can ask of a running Skylight Control: `skylight-control set mode silent`, or a
//! button on its card in Skylight.
use crate::action::Action;
use crate::state::{mode_name, Gpu, State, BALANCED, SILENT, TURBO};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// What Skylight shows.
    Card,
    /// Everything the panel shows, as JSON.
    Status,
    Show,
    Do(Action),
}

pub const USAGE: &str = "skylight-control                                    opens the panel
skylight-control show                               the same, if it is running
skylight-control set mode silent|balanced|turbo
skylight-control set gpu eco|standard|ultimate      asks in the panel first
skylight-control status                             prints all readings as JSON
skylight-control card                               prints a card for Skylight";

impl Command {
    /// None if it is none of these.
    pub fn read(words: &[&str]) -> Option<Self> {
        Some(match words {
            ["card"] => Self::Card,
            ["status"] => Self::Status,
            ["show"] => Self::Show,
            ["set", "mode", mode] => Self::Do(Action::Mode(match *mode {
                "silent" => SILENT,
                "balanced" => BALANCED,
                "turbo" => TURBO,
                _ => return None,
            })),
            ["set", "gpu", gpu] => Self::Do(Action::Gpu(match *gpu {
                "eco" => Gpu::Eco,
                "standard" => Gpu::Standard,
                "ultimate" => Gpu::Ultimate,
                _ => return None,
            })),
            _ => return None,
        })
    }
}

/// A card as Skylight reads it.
pub fn card(s: &State) -> Value {
    let both = |a: Option<u32>, b: Option<u32>, unit: &str| match (a, b) {
        (Some(a), Some(b)) => Some(format!("{a}{unit} and {b}{unit}")),
        (Some(v), None) | (None, Some(v)) => Some(format!("{v}{unit}")),
        _ => None,
    };
    let part = |name: &str, v: Option<u32>| v.map(|v| format!("{name} {v}\u{b0}"));
    let heat: Vec<String> = [part("CPU", s.cpu_temp), part("GPU", s.gpu_temp)].into_iter().flatten().collect();
    let battery = s.battery.map(|b| {
        let charging = s.power.as_ref().is_some_and(|p| p.charging);
        let how = if charging { ", charging" } else if s.ac == Some(false) { ", not plugged in" } else { "" };
        format!("Battery {b}%{how}")
    });
    let fans = both(s.cpu_fan, s.gpu_fan, " rpm").map(|f| format!("Fans {f}"));
    let mode = s.mode.filter(|_| s.mode_supported);
    let title = mode.map_or("Skylight Control", mode_name);
    let icon = match mode {
        Some(SILENT) => "leaf",
        Some(TURBO) => "bolt",
        _ => "gauge",
    };
    let others = [SILENT, BALANCED, TURBO].into_iter().filter(|m| mode.is_some_and(|now| now != *m) && !s.mode_lacks[*m as usize]);
    let mut actions: Vec<Value> = others.map(|m| {
        json!({"id": format!("set mode {}", mode_name(m).to_lowercase()), "label": mode_name(m)})
    }).collect();
    actions.push(json!({"id": "show", "label": "Open"}));
    let bar = s.cpu_temp.map_or(title.into(), |t| format!("{title} {t}\u{b0}"));
    let lines: Vec<String> = [fans, battery].into_iter().flatten().collect();
    json!({"title": title, "text": heat.join("  "), "bar": bar, "lines": lines, "icon": icon, "actions": actions})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_words_do_something() {
        assert_eq!(Command::read(&["set", "mode", "turbo"]), Some(Command::Do(Action::Mode(TURBO))));
        assert_eq!(Command::read(&["set", "gpu", "eco"]), Some(Command::Do(Action::Gpu(Gpu::Eco))));
        for words in [&[][..], &["set"], &["set", "mode"], &["set", "mode", "3"], &["set", "mode", "turbo", "now"], &["--card"]] {
            assert_eq!(Command::read(words), None, "{words:?}");
        }
    }

    #[test]
    fn a_card_has_what_skylight_takes() {
        let s = State {
            mode: Some(BALANCED), mode_supported: true, cpu_temp: Some(62), gpu_temp: Some(48), cpu_fan: Some(2400),
            gpu_fan: Some(2600), battery: Some(80), ac: Some(false), ..Default::default()
        };
        let c = card(&s);
        assert_eq!((&c["title"], &c["text"]), (&"Balanced".into(), &"CPU 62\u{b0}  GPU 48\u{b0}".into()));
        assert_eq!(c["lines"], json!(["Fans 2400 rpm and 2600 rpm", "Battery 80%, not plugged in"]));
        let ids: Vec<&str> = c["actions"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["set mode silent", "set mode turbo", "show"]);
        // Every button is something Skylight Control understands.
        for id in ids {
            assert!(Command::read(&id.split(' ').collect::<Vec<_>>()).is_some(), "{id}");
        }
        // A laptop that tells nothing still has a card.
        let c = card(&State::default());
        assert_eq!((&c["title"], c["actions"].as_array().unwrap().len()), (&"Skylight Control".into(), 1));
    }
}
