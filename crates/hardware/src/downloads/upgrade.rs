//! New versions of Skylight Control itself. Only a setup signed with the project's own
//! key is ever started, wherever it came from.
use super::network;
use control_core::{event, settings, skylight};
use minisign_verify::{PublicKey, Signature};
use reqwest::{blocking::Response, Url};
use serde::Serialize;
use serde_json::Value;
use std::{
    io::Read,
    path::PathBuf,
    process::Command,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

const FEED: &str = "https://github.com/COPPSARY/skylight-control/releases/latest/download/latest.json";
/// Versions up to 0.1.2 take nothing from the new name, so the list keeps the old
/// one, which GitHub forwards.
const RELEASES: [&str; 2] = ["/COPPSARY/skylight-control/releases/download/", "/nithkidd/Armourless/releases/download/"];
/// The same one as in every version before.
const KEY: &str = "RWTe3DqzaAUjdrr0NeRWZGuLF00dP3mLiSUL5vxQv8XKpkuX7uuQLmHZ";
const HERE: &str = env!("CARGO_PKG_VERSION");
const OFFLINE: &str = "Could not reach GitHub. Check your connection and try again.";
const WRONG: &str = "The update did not pass its check, so it was not installed.";

#[derive(Clone, Debug, PartialEq)]
struct Offer {
    version: String,
    url: String,
    signature: String,
}
#[derive(Serialize)]
pub struct Report {
    version: &'static str,
    /// The version that can be installed.
    new: Option<String>,
    checked: bool,
}

type Known = Option<(Instant, Result<Option<Offer>, String>)>;
static KNOWN: Mutex<Known> = Mutex::new(None);
fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let all: Vec<u32> = version.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    all.try_into().ok()
}

/// What the list offers, if it is newer than `here`.
fn offer(list: &[u8], here: &str) -> Result<Option<Offer>, String> {
    let list: Value = serde_json::from_slice(list).map_err(|_| WRONG)?;
    let version = list["version"].as_str().unwrap_or_default();
    let (Some(new), Some(old)) = (numbers(version), numbers(here)) else { return Err(WRONG.into()) };
    if new <= old {
        return Ok(None);
    }
    let one = &list["platforms"]["windows-x86_64"];
    let (Some(url), Some(signature)) = (one["url"].as_str(), one["signature"].as_str()) else {
        // A release for other systems only.
        return Ok(None);
    };
    let parsed = Url::parse(url).map_err(|_| WRONG)?;
    if !trusted(&parsed) || parsed.host_str() != Some("github.com") || !RELEASES.iter().any(|r| parsed.path().starts_with(r)) {
        return Err(WRONG.into());
    }
    Ok(Some(Offer { version: version.into(), url: url.into(), signature: signature.into() }))
}

fn trusted(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    url.scheme() == "https" && url.port().is_none() && url.username().is_empty() && url.password().is_none()
        && (host == "github.com" || host.ends_with(".githubusercontent.com"))
}

fn get(url: &str, seconds: u64) -> Result<Response, String> {
    let client = network::client(seconds)?;
    let mut url = Url::parse(url).map_err(|_| WRONG)?;
    for _ in 0..6 {
        let r = client.get(url.clone()).send().map_err(|_| OFFLINE)?;
        if r.status().is_redirection() {
            let next = r.headers().get("location").and_then(|h| h.to_str().ok()).ok_or(WRONG)?;
            url = url.join(next).ok().filter(trusted).ok_or(WRONG)?;
            continue;
        }
        return if r.status() == 200 { Ok(r) } else { Err(OFFLINE.into()) };
    }
    Err(OFFLINE.into())
}

fn read(from: impl Read, most: u64) -> Result<Vec<u8>, String> {
    let mut data = vec![];
    from.take(most + 1).read_to_end(&mut data).map_err(|_| OFFLINE)?;
    if data.len() as u64 > most { Err(WRONG.into()) } else { Ok(data) }
}

/// The signature covers the version as well, so an old setup cannot pose as a new one.
fn genuine(key: &str, setup: &[u8], o: &Offer) -> bool {
    use base64::{prelude::BASE64_STANDARD, Engine};
    let text = BASE64_STANDARD.decode(&o.signature).ok().and_then(|t| String::from_utf8(t).ok());
    let (Some(text), Ok(key)) = (text, PublicKey::from_base64(key)) else { return false };
    let Ok(signature) = Signature::decode(&text) else { return false };
    key.verify(setup, &signature, false).is_ok()
        && signature.trusted_comment().split('\t').any(|part| part.strip_prefix("version:") == Some(&o.version))
}

fn folder() -> PathBuf {
    std::env::temp_dir().join("skylight-control-update")
}

/// By itself only now and then, and never when checking is switched off.
pub fn check(now: bool) -> Result<Report, String> {
    let mut known = known();
    let fresh = known.as_ref().is_some_and(|(at, r)| at.elapsed() < Duration::from_secs(if r.is_ok() { 6 * 3600 } else { 900 }));
    // What comes with Skylight is updated with it, so nobody is asked.
    if !skylight::guest() && (now || !fresh && settings::load().hardware_updates.automatic) {
        // From the last update.
        let _ = std::fs::remove_dir_all(folder());
        let found = get(FEED, 30).and_then(|r| read(r, 64 << 10)).and_then(|list| offer(&list, HERE));
        *known = Some((Instant::now(), found));
    }
    let new = match known.as_ref().map(|k| &k.1) {
        Some(Err(why)) => return Err(why.clone()),
        Some(Ok(o)) => o.as_ref().map(|o| o.version.clone()),
        None => None,
    };
    Ok(Report { version: HERE, new, checked: known.is_some() })
}

/// The setup closes this program, replaces it and opens it again.
pub fn install(version: String) -> Result<(), String> {
    if skylight::guest() {
        return Err("It updates with Skylight.".into());
    }
    let known = known();
    let Some((_, Ok(Some(o)))) = known.as_ref().filter(|k| matches!(&k.1, Ok(Some(o)) if o.version == version)) else {
        return Err("Check for updates again.".into());
    };
    let setup = read(get(&o.url, 900)?, 64 << 20)?;
    if !genuine(KEY, &setup, o) {
        return Err(WRONG.into());
    }
    let save = || {
        let _ = std::fs::remove_dir_all(folder());
        std::fs::create_dir(folder())?;
        let file = folder().join("SkylightControlSetup.exe");
        std::fs::write(&file, &setup)?;
        Command::new(file).args(["/S", "/UPDATE", "/R"]).spawn()
    };
    save().map_err(|e| format!("Could not start the update: {e}"))?;
    event::post(event::Event::Quit);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list(version: &str, url: &str) -> Vec<u8> {
        json!({"version": version, "platforms": {"windows-x86_64": {"url": url, "signature": "x"}}}).to_string().into_bytes()
    }

    #[test]
    fn only_newer_versions_from_the_project_are_offered() {
        let good = "https://github.com/COPPSARY/skylight-control/releases/download/v0.3.0/SkylightControlSetup.exe";
        assert!(offer(&list("0.3.0", &good.replace("COPPSARY/skylight-control", "nithkidd/Armourless")), "0.2.0").unwrap().is_some());
        assert_eq!(offer(&list("0.10.0", good), "0.9.9").unwrap().unwrap().version, "0.10.0");
        for same in ["0.2.0", "0.1.9", "0.0.99"] {
            assert_eq!(offer(&list(same, good), "0.2.0"), Ok(None));
        }
        assert_eq!(offer(br#"{"version": "9.0.0", "platforms": {}}"#, "0.2.0"), Ok(None));
        for bad in [
            good.replace("https", "http"), good.replace("COPPSARY", "someone"), good.replace("github.com", "github.com.example"),
            good.replace("github.com", "x@github.com"), good.replace("github.com", "github.com:444"), "file:///C:/a.exe".into(),
        ] {
            assert!(offer(&list("0.3.0", &bad), "0.2.0").is_err(), "{bad}");
        }
        for version in ["", "1", "1.2.3-beta", "1.2.3.4"] {
            assert!(offer(&list(version, good), "0.2.0").is_err(), "{version}");
        }
    }

    /// Signed with a key made for this test.
    #[test]
    fn only_what_was_signed_for_this_version_is_started() {
        const TEST_KEY: &str = "RWT4hSIpkQTV05x7QmduALaesizyOde3ZqONG00Ymk+jD/A3g7QOxsFO";
        const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUNGhTSXBrUVRWMDJTSFdwUVhheVdINDB3U0VsVGNtYVpDUEd1Y2xmbVNGOVFPcHZQNGRlR1hoenZENzl5Vk9lUlpzaGtNTmt5Q1Q2SU50eEl6c2tXbjBLNWlCZER6NXdrPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MTg1MDIxCWZpbGU6c2V0dXAuYmluCXZlcnNpb246MC4zLjAKdGRLM3dHbHBHYldYYW0yREVZbzZVYnczckUzL3hxLzZiSjRNQ3Z0UldSQzVmV1l6Q0NHOWZYN3FpbE9TN2I1QUZWTVJFYVN0WEk3T2hCTnZIUHM5QWc9PQo=";
        let o = |version: &str| Offer { version: version.into(), url: String::new(), signature: SIGNATURE.into() };
        assert!(genuine(TEST_KEY, b"a setup", &o("0.3.0")));
        assert!(!genuine(TEST_KEY, b"a setup", &o("0.4.0")), "an old one under a new name");
        assert!(!genuine(TEST_KEY, b"another", &o("0.3.0")));
        assert!(!genuine(KEY, b"a setup", &o("0.3.0")), "another key");
        assert!(!genuine(TEST_KEY, b"a setup", &Offer { signature: "nonsense".into(), ..o("0.3.0") }));
    }

    /// Downloads what is published now: cargo test published -- --ignored
    #[test]
    #[ignore = "needs the internet"]
    fn published_setups_pass() {
        let o = offer(&read(get(FEED, 30).unwrap(), 64 << 10).unwrap(), "0.0.1").unwrap().unwrap();
        assert!(genuine(KEY, &read(get(&o.url, 300).unwrap(), 64 << 20).unwrap(), &o), "{}", o.version);
    }
}
