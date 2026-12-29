//! New versions of Skylight Control, downloads from the maker of the laptop, and devices Windows has no driver for.
use super::{run, waits, Edit, Got};
use crate::control::{ask, Plan, Task};
use crate::view::list::{body, button, buttons, fact, go, head, switch, text, Item};
use control_glass::icons;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::SystemTime;

pub const TABS: &[&str] = &["Available", "Installed", "All"];

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Package {
    id: String,
    category: String,
    title: String,
    version: String,
    date: String,
    size: String,
    description: String,
    severity: String,
    installed: Option<String>,
    device: Option<String>,
    status: String,
    firmware: bool,
    download: bool,
    recommended: bool,
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Preferences {
    automatic: bool,
    notify: bool,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Report {
    checked: Option<u64>,
    checking: bool,
    nowhere: bool,
    maker: Option<String>,
    error: Option<String>,
    preferences: Preferences,
    packages: Vec<Package>,
}
/// Skylight Control itself.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct App {
    version: String,
    new: Option<String>,
    checked: bool,
}
/// A device without a driver.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Missing {
    name: Option<String>,
    hardware: Option<Vec<String>>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Driver {
    id: String,
    revision: u32,
    title: String,
    hardware: String,
    size: u64,
    licensed: bool,
}

#[derive(Default)]
pub struct Updates {
    app: Got<App>,
    report: Got<Report>,
    missing: Got<Vec<Missing>>,
    /// What Windows Update has for them.
    found: Got<Vec<Driver>>,
    /// The download whose notes are shown.
    unfolded: Option<String>,
    restart: bool,
}

/// "5 min ago"
fn ago(checked: u64, now: u64) -> String {
    match now.saturating_sub(checked) / 60 {
        0 => "just now".into(),
        m @ 1..=59 => format!("{m} min ago"),
        m @ 60..=1439 => format!("{} h ago", m / 60),
        m if m < 2880 => "yesterday".into(),
        m => format!("{} days ago", m / 1440),
    }
}

impl Updates {
    /// It may be different since it was last looked at.
    pub fn open(&mut self) {
        (self.app, self.report, self.unfolded) = (Got::Nothing, Got::Nothing, None);
        // Searching for a driver took a while, so what was found stays.
        if !matches!(self.found, Got::Here(_)) {
            self.missing = Got::Nothing;
        }
    }
    pub fn wants(&mut self, all: &mut Vec<(&'static str, Value)>) {
        if self.report.ask() {
            all.push(("hardware_updates", Value::Null));
        }
        if self.app.ask() {
            all.push(("app_update", Value::Null));
        }
        // Takes seconds, so not before someone looks.
        if self.missing.ask() {
            all.push(("missing_drivers", Value::Null));
        }
    }
    pub fn got(&mut self, name: &str, value: Result<Value, String>) {
        match name {
            "app_update" | "check_app_update" => self.app.take(value),
            "missing_drivers" => self.missing.take(value),
            "search_drivers" => self.found.take(value),
            "install_driver" => {
                self.restart |= value == Ok(json!(true));
                if value.is_ok() {
                    (self.missing, self.found) = (Got::Nothing, Got::Nothing);
                }
            }
            // One that failed says nothing new about what is known.
            _ if value.is_err() && matches!(self.report, Got::Here(_)) => {}
            _ => self.report.take(value),
        }
    }
    pub fn unfold(&mut self, id: String) {
        self.unfolded = (self.unfolded.as_ref() != Some(&id)).then_some(id);
    }
    pub fn count(&self) -> usize {
        let own = matches!(&self.app, Got::Here(App { new: Some(_), .. })) as usize;
        own + self.recommended()
    }
    fn recommended(&self) -> usize {
        match &self.report {
            Got::Here(r) => r.packages.iter().filter(|p| p.recommended).count(),
            _ => 0,
        }
    }

    pub fn items(&self, tab: usize, busy: &[Task]) -> Vec<Item> {
        let mut all = vec![];
        if tab == 0 {
            self.own(busy, &mut all);
        }
        let report = match &self.report {
            Got::Here(r) => r,
            Got::Failed(why) => {
                all.push(text(why).trouble());
                return all;
            }
            _ => {
                all.push(text("Looking\u{2026}"));
                return all;
            }
        };
        if report.nowhere {
            if let Some(maker) = &report.maker {
                let open = |_| Plan::Run(run("open_support", json!({"page": "maker"}), "", ""));
                all.push(head("Your computer"));
                all.push(buttons("BIOS and drivers", &format!("The support page of {maker} has them."), vec![button("Open")], open));
            }
            self.drivers(busy, &mut all);
            return all;
        }
        if tab == 0 {
            all.push(head("Your laptop"));
        }
        self.summary(report, busy, &mut all);
        let mut seen: Vec<&str> = vec![];
        let shown: Vec<&Package> = report.packages.iter().filter(|p| match tab {
            0 => p.recommended,
            1 => match (&p.installed, &p.device) {
                (Some(_), Some(d)) if !seen.contains(&d.as_str()) => {
                    seen.push(d);
                    true
                }
                _ => false,
            },
            _ => true,
        }).collect();
        for (firmware, title) in [(true, "BIOS and firmware"), (false, "Drivers and tools")] {
            let rows: Vec<_> = shown.iter().filter(|p| p.firmware == firmware).collect();
            if rows.is_empty() {
                continue;
            }
            all.push(head(title));
            for p in rows {
                if tab == 1 {
                    let name = p.device.as_deref().unwrap_or(&p.title);
                    all.push(fact(name, "").note(p.installed.as_deref().unwrap_or("")));
                } else {
                    self.package(p, tab == 2, busy, &mut all);
                }
            }
        }
        if tab > 0 && shown.is_empty() {
            let never = report.checked.is_none();
            all.push(text(if never { "Check now to get the list from ASUS." } else { "ASUS has nothing for this laptop here." }));
        }
        if tab == 0 {
            self.drivers(busy, &mut all);
            let set = |change: fn(&mut Preferences, bool), now: Preferences| move |on| {
                let mut new = now;
                change(&mut new, on);
                Plan::Run(run("set_hardware_preferences", json!({"preferences": new}), "", ""))
            };
            let now = report.preferences;
            all.extend([
                head("Checking"),
                switch("Check every day", "", now.automatic, set(|p, on| p.automatic = on, now)),
                switch("Tell me about new updates", "", now.notify, set(|p, on| p.notify = on, now)),
                text("Only your model and Windows version are sent to ASUS. Downloads are saved and never installed by themselves."),
            ]);
        }
        all
    }

    pub fn tabs(&self) -> Vec<&'static str> {
        if matches!(&self.report, Got::Here(r) if r.nowhere) { vec![] } else { TABS.to_vec() }
    }

    fn own(&self, busy: &[Task], all: &mut Vec<Item>) {
        all.push(head("Skylight Control"));
        let check = |_| Plan::Run(run("check_app_update", Value::Null, "", ""));
        let again = |label: &str, note: &str| buttons(label, note, vec![button("Check now")], check).wait(waits(busy, "check_app_update"));
        all.push(match &self.app {
            Got::Here(a) if control_core::skylight::guest() => fact(&format!("Version {}", a.version), "Updates with Skylight"),
            Got::Here(App { version, new: Some(new), .. }) => {
                let to = new.clone();
                let mut get = button("Update");
                get.icon = Some(&icons::DOWNLOAD);
                buttons(&format!("Version {new}"), &format!("You have {version}. Skylight Control closes and opens again."), vec![get], move |_| {
                    Plan::Run(run("install_app_update", json!({"version": to}), "Downloading the update\u{2026}", ""))
                }).wait(waits(busy, "install_app_update"))
            }
            Got::Here(a) => again(&format!("Version {}", a.version), if a.checked { "Up to date" } else { "" }),
            Got::Failed(why) => again("Not checked", why),
            _ => again("Checking\u{2026}", ""),
        });
    }

    fn summary(&self, r: &Report, busy: &[Task], all: &mut Vec<Item>) {
        let checking = r.checking || waits(busy, "check_hardware_updates");
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
        let what = match (checking, r.checked, self.recommended()) {
            (true, ..) => "Asking ASUS\u{2026}".to_string(),
            (_, None, _) => "Not checked yet".into(),
            (.., 0) => "Up to date".into(),
            (.., 1) => "1 update".into(),
            (.., n) => format!("{n} updates"),
        };
        let note = r.checked.map_or(String::new(), |t| format!("Checked {}", ago(t, now)));
        let check = |_| Plan::Run(run("check_hardware_updates", Value::Null, "", ""));
        all.push(buttons(&what, &note, vec![button("Check now")], check).wait(checking));
        if let Some(why) = &r.error {
            let old = if r.checked.is_some() { " This is what the last check found." } else { "" };
            all.push(text(&format!("{why}{old}")).trouble());
        }
    }

    fn package(&self, p: &Package, everything: bool, busy: &[Task], all: &mut Vec<Item>) {
        let mut facts = vec![format!("Version {}", p.version)];
        facts.extend(p.installed.as_ref().filter(|i| **i != p.version).map(|i| format!("you have {i}")));
        if everything {
            facts.extend(match p.status.as_str() {
                "available" if p.installed.is_none() => Some("newer than yours"),
                "current" => Some("up to date"),
                "new" => Some("new"),
                "incompatible" => Some("not for this laptop"),
                _ => None,
            }.map(String::from));
        }
        let open = self.unfolded.as_ref() == Some(&p.id);
        let id = p.id.clone();
        all.push(go(&p.title, &facts.join(" \u{b7} "), "", Some(open), move || Plan::Edit(Edit::Unfold(id.clone()))));
        if !open {
            return;
        }
        let about = [&p.category, &p.date, &p.size, &p.severity].into_iter().filter(|s| !s.is_empty());
        let about = about.map(String::as_str).collect::<Vec<_>>().join(" \u{b7} ");
        all.push(body([about.as_str(), p.description.trim()].join("\n").trim()));
        if p.download {
            let (id, title) = (p.id.clone(), p.title.clone());
            let mut get = button("Download");
            get.icon = Some(&icons::DOWNLOAD);
            let does = move |_| {
                Plan::Run(run("download_hardware_update", json!({"id": id}), format!("Downloading {title}\u{2026}"), ""))
            };
            // One at a time.
            let wait = busy.iter().find(|t| t.name == "download_hardware_update");
            get.off = wait.is_some_and(|t| t.args["id"] != json!(p.id));
            all.push(buttons("", "", vec![get], does).wait(wait.is_some_and(|t| t.args["id"] == json!(p.id))));
        }
    }

    fn drivers(&self, busy: &[Task], all: &mut Vec<Item>) {
        all.push(head("Windows drivers"));
        if self.restart {
            all.push(buttons("Restart to finish", "A driver was installed.", vec![button("Restart")], |_| ask(
                "Restart now?", "Save your work first. The computer restarts immediately.", "Restart",
                run("restart_pc", json!({"confirmed": true}), "Restarting\u{2026}", ""),
            )));
        }
        let missing = match &self.missing {
            Got::Here(m) => m,
            Got::Failed(why) => return all.push(text(why).trouble()),
            _ => return all.push(text("Looking for devices without a driver\u{2026}")),
        };
        if missing.is_empty() {
            return all.push(fact("Every device has its driver", ""));
        }
        for m in missing {
            let id = m.hardware.as_ref().and_then(|h| h.first()).map_or("No driver", String::as_str);
            all.push(fact(m.name.as_deref().unwrap_or("Unknown device"), "").note(id));
        }
        let (find, open) = (button("Windows Update"), button("Find drivers"));
        all.push(buttons("", "", vec![find, open], |i| Plan::Run(if i == 0 {
            run("open_support", json!({"page": "windows-update"}), "", "")
        } else {
            run("search_drivers", Value::Null, "Searching Windows Update\u{2026}", "")
        })).wait(waits(busy, "search_drivers")));
        let found = match &self.found {
            Got::Here(f) => f,
            _ => return,
        };
        if found.is_empty() {
            all.push(text("Windows Update has no matching driver. Try the support page of the maker."));
            return;
        }
        all.push(head("From Windows Update"));
        for d in found {
            if !d.licensed {
                all.push(fact(&d.title, "").note("It has terms to accept first. You find it in Windows Update."));
                continue;
            }
            let (id, revision, title) = (d.id.clone(), d.revision, d.title.clone());
            let note = format!("{:.1} MB", d.size as f32 / 1_048_576.0);
            let wait = busy.iter().any(|t| t.name == "install_driver" && t.args["id"] == json!(d.id));
            all.push(buttons(&title.clone(), &note, vec![button("Install")], move |_| ask(
                "Install this driver?",
                format!("{title} comes from Windows Update. Windows may ask for administrator approval. You choose when to restart."),
                "Install",
                run(
                    "install_driver", json!({"id": id, "revision": revision, "confirmed": true}),
                    "Downloading and installing\u{2026}", "",
                ),
            )).wait(wait));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Value {
        json!({"system": null, "checked": 100, "checking": false, "error": null, "preferences": {"automatic": true, "notify": false}, "packages": [
            {"id": "bios", "title": "BIOS", "version": "314", "installed": "313", "device": "BIOS", "status": "available", "firmware": true, "download": true, "recommended": true},
            {"id": "a", "title": "Audio", "version": "2", "installed": "1", "device": "Sound", "status": "unknown", "download": true},
            {"id": "b", "title": "Audio, older", "version": "1", "installed": "1", "device": "Sound", "status": "current", "download": true},
        ]})
    }

    #[test]
    fn every_tab_shows_its_part() {
        let mut u = Updates::default();
        let mut asked = vec![];
        u.wants(&mut asked);
        u.wants(&mut asked);
        assert_eq!(asked.len(), 3, "each of them once");
        u.got("hardware_updates", Ok(report()));
        assert_eq!(u.count(), 1);
        let has = |u: &Updates, tab, label: &str| u.items(tab, &[]).iter().filter(|i| i.label == label).count();
        assert_eq!((has(&u, 0, "BIOS"), has(&u, 0, "Audio")), (1, 0));
        // One device is installed only once, whatever there is to download for it.
        assert_eq!((has(&u, 1, "BIOS"), has(&u, 1, "Sound")), (1, 1));
        assert_eq!((has(&u, 2, "Audio"), has(&u, 2, "Audio, older")), (1, 1));
        let before = u.items(0, &[]).len();
        u.unfold("bios".into());
        assert_eq!(u.items(0, &[]).len(), before + 2);
        u.unfold("bios".into());
        assert_eq!(u.items(0, &[]).len(), before);
        // Being offline does not forget what is known.
        u.got("check_hardware_updates", Err("offline".into()));
        assert_eq!(u.count(), 1);
    }

    #[test]
    fn other_makers_get_their_page_and_no_trouble() {
        let mut u = Updates::default();
        u.got("hardware_updates", Ok(json!({"nowhere": true, "maker": "Lenovo", "error": null, "packages": []})));
        assert!(u.tabs().is_empty());
        let items = u.items(0, &[]);
        assert!(items.iter().any(|i| i.label == "BIOS and drivers") && !items.iter().any(|i| i.label.contains("ASUS")));
    }

    #[test]
    fn a_new_version_is_counted_and_installed_as_offered() {
        use crate::view::list::Answer;
        let mut u = Updates::default();
        u.got("app_update", Ok(json!({"version": "0.2.0", "new": null, "checked": true})));
        assert_eq!(u.count(), 0);
        u.got("check_app_update", Ok(json!({"version": "0.2.0", "new": "0.3.0", "checked": true})));
        assert_eq!(u.count(), 1);
        // Also while nothing is known about the laptop.
        let items = u.items(0, &[]);
        let Some(Plan::Run(t)) = items.iter().find(|i| i.label == "Version 0.3.0").unwrap().does(Answer::Pick(0)) else { panic!() };
        assert_eq!((t.name, t.args), ("install_app_update", json!({"version": "0.3.0"})));
    }

    #[test]
    fn a_driver_is_only_installed_after_a_question() {
        use crate::view::list::Answer;
        let mut u = Updates::default();
        u.got("hardware_updates", Ok(report()));
        u.got("missing_drivers", Ok(json!([{"name": null, "hardware": ["USB\\VID_1"]}])));
        u.got("search_drivers", Ok(json!([
            {"id": "x", "revision": 3, "title": "Free", "hardware": "", "size": 1_048_576, "licensed": true},
            {"id": "y", "revision": 1, "title": "Terms", "hardware": "", "size": 1, "licensed": false},
        ])));
        let items = u.items(0, &[]);
        let free = items.iter().find(|i| i.label == "Free").unwrap();
        let Some(Plan::Ask(q)) = free.does(Answer::Pick(0)) else { panic!() };
        assert_eq!(q.task.args, json!({"id": "x", "revision": 3, "confirmed": true}));
        assert!(items.iter().find(|i| i.label == "Terms").unwrap().does(Answer::Pick(0)).is_none());
        u.got("install_driver", Ok(json!(true)));
        assert!(u.items(0, &[]).iter().any(|i| i.label == "Restart to finish"));
    }

    #[test]
    fn times_are_short() {
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(100, 100 + 7 * 60), "7 min ago");
        assert_eq!(ago(100, 100 + 5 * 3600), "5 h ago");
        assert_eq!(ago(100, 100 + 30 * 3600), "yesterday");
        assert_eq!(ago(100, 100 + 80 * 3600), "3 days ago");
        assert_eq!(ago(200, 100), "just now", "the clock was changed");
    }
}
