//! News from the backend. It does not know who shows them, or if anyone does.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;

/// Short message for the on-screen indicator.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Notice {
    /// "mode" | "display" | "keyboard" | "lighting" | "mic" | "brightness" | "power" | "low" | "updates" | "error"
    pub kind: String,
    pub label: String,
    pub value: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Notice(Notice),
    /// Something the panel shows is different now.
    Changed,
    Show,
    Toggle,
    /// An update takes over.
    Quit,
    /// The panel has to hear this one, so it opens if it has to.
    Ask(&'static str, Value),
    /// Only of interest while the panel is open.
    News(&'static str, Value),
}

type Listener = Box<dyn Fn(Event) + Send + Sync>;
static LISTENER: OnceLock<Listener> = OnceLock::new();

/// Set once by the app before it starts anything else.
pub fn listen(to: impl Fn(Event) + Send + Sync + 'static) {
    let _ = LISTENER.set(Box::new(to));
}

pub fn post(event: Event) {
    if let Some(listener) = LISTENER.get() {
        listener(event);
    }
}

pub fn notice(kind: &str, label: impl Into<String>, value: u32) {
    post(Event::Notice(Notice { kind: kind.into(), label: label.into(), value }));
}

/// A setting changed outside the panel: show it, and bring an open panel up to date.
pub fn feedback(kind: &str, label: impl Into<String>, value: u32) {
    post(Event::Changed);
    notice(kind, label, value);
}

pub fn failed(why: impl Into<String>) {
    notice("error", why, 0);
}

pub fn news(name: &'static str, data: impl Serialize) {
    post(Event::News(name, serde_json::to_value(data).unwrap_or_default()));
}
