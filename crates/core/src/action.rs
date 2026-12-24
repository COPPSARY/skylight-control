//! Keyboard shortcuts and laptop keys, mapped to one set of actions.
use crate::state::{Gpu, BALANCED, SILENT, TURBO};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    TogglePanel,
    NextMode,
    PrevMode,
    Mode(u32),
    ToggleRefresh,
    Gpu(Gpu),
    KeyboardUp,
    KeyboardDown,
    NextLighting,
    MicMute,
    Brightness(bool),
}

/// Shown in the details pane in this order.
pub const SHORTCUTS: &[(&str, Action, &str)] = &[
    ("Ctrl+Shift+F12", Action::TogglePanel, "Show or hide the panel"),
    ("Ctrl+Shift+F5", Action::NextMode, "Next fan mode"),
    ("Ctrl+Shift+Alt+F5", Action::PrevMode, "Previous fan mode"),
    ("Ctrl+Shift+Alt+F13", Action::ToggleRefresh, "Switch refresh rate"),
    ("Ctrl+Shift+Alt+F14", Action::Gpu(Gpu::Eco), "GPU Eco (asks first)"),
    ("Ctrl+Shift+Alt+F15", Action::Gpu(Gpu::Standard), "GPU Standard"),
    ("Ctrl+Shift+Alt+F16", Action::Mode(SILENT), "Silent"),
    ("Ctrl+Shift+Alt+F17", Action::Mode(BALANCED), "Balanced"),
    ("Ctrl+Shift+Alt+F18", Action::Mode(TURBO), "Turbo"),
];

const ORDER: [u32; 3] = [BALANCED, TURBO, SILENT];

/// Mode an action leads to from the current one.
pub fn next_mode(action: Action, now: u32) -> Option<u32> {
    let i = ORDER.iter().position(|m| *m == now).unwrap_or(0);
    match action {
        Action::Mode(m) => Some(m),
        Action::NextMode => Some(ORDER[(i + 1) % 3]),
        Action::PrevMode => Some(ORDER[(i + 2) % 3]),
        _ => None,
    }
}

/// ASUS hotkey event IDs (AsusAtkWmiEvent.EventID).
pub fn asus_key(model: &str, id: u32) -> Option<Action> {
    let m = model.to_lowercase();
    match id {
        56 => Some(Action::TogglePanel),                          // M4 / ROG key
        95 if m.contains("z13") => Some(Action::TogglePanel),     // Flow Z13 control key
        139 if m.contains("proart") => Some(Action::TogglePanel), // ProArt dial key
        174 => Some(Action::NextMode),                            // Fn+F5
        179 => Some(Action::NextLighting),                        // Fn+F4
        124 => Some(Action::MicMute),                             // M3
        16 => Some(Action::Brightness(false)),                    // Fn+F7
        32 => Some(Action::Brightness(true)),                     // Fn+F8
        196 => Some(Action::KeyboardUp),                          // Fn+F3
        197 => Some(Action::KeyboardDown),                        // Fn+F2
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_are_scoped_to_models() {
        assert_eq!(asus_key("ROG Zephyrus M16 GU604VI", 197), Some(Action::KeyboardDown));
        assert_eq!(asus_key("ROG Zephyrus M16 GU604VI", 196), Some(Action::KeyboardUp));
        assert_eq!(asus_key("ROG Zephyrus M16 GU604VI", 56), Some(Action::TogglePanel));
        assert_eq!(asus_key("ROG Zephyrus M16 GU604VI", 174), Some(Action::NextMode));
        assert_eq!(asus_key("ROG Zephyrus M16 GU604VI", 95), None);
        assert_eq!(asus_key("ROG Flow Z13", 95), Some(Action::TogglePanel));
    }
    #[test]
    fn modes_go_round_both_ways() {
        let go = |action| ORDER.map(|m| next_mode(action, m).unwrap());
        assert_eq!(go(Action::NextMode), [TURBO, SILENT, BALANCED]);
        assert_eq!(go(Action::PrevMode), [SILENT, BALANCED, TURBO]);
        assert_eq!(go(Action::Mode(TURBO)), [TURBO; 3]);
        assert_eq!(next_mode(Action::MicMute, 0), None);
    }
}
