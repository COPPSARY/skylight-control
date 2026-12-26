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

/// Mode an action leads to from the current one. `lacks` says which ones are missing, by number.
pub fn next_mode(action: Action, now: u32, lacks: [bool; 3]) -> Option<u32> {
    let i = ORDER.iter().position(|m| *m == now).unwrap_or(0);
    match action {
        Action::Mode(m) => Some(m),
        Action::NextMode => [1, 2, 3].map(|n| ORDER[(i + n) % 3]).into_iter().find(|m| !lacks[*m as usize]),
        Action::PrevMode => [2, 1, 0].map(|n| ORDER[(i + n) % 3]).into_iter().find(|m| !lacks[*m as usize]),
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
        assert_eq!(asus_key("ROG Strix G16", 197), Some(Action::KeyboardDown));
        assert_eq!(asus_key("ROG Strix G16", 196), Some(Action::KeyboardUp));
        assert_eq!(asus_key("ROG Strix G16", 56), Some(Action::TogglePanel));
        assert_eq!(asus_key("ROG Strix G16", 174), Some(Action::NextMode));
        assert_eq!(asus_key("ROG Strix G16", 95), None);
        assert_eq!(asus_key("ROG Flow Z13", 95), Some(Action::TogglePanel));
    }
    #[test]
    fn modes_go_round_both_ways() {
        let go = |action| ORDER.map(|m| next_mode(action, m, [false; 3]).unwrap());
        assert_eq!(go(Action::NextMode), [TURBO, SILENT, BALANCED]);
        assert_eq!(go(Action::PrevMode), [SILENT, BALANCED, TURBO]);
        assert_eq!(go(Action::Mode(TURBO)), [TURBO; 3]);
        assert_eq!(next_mode(Action::MicMute, 0, [false; 3]), None);
        let no_silent = [false, false, true];
        assert_eq!([BALANCED, TURBO].map(|m| next_mode(Action::NextMode, m, no_silent)), [Some(TURBO), Some(BALANCED)]);
        assert_eq!([BALANCED, TURBO].map(|m| next_mode(Action::PrevMode, m, no_silent)), [Some(TURBO), Some(BALANCED)]);
    }
}
