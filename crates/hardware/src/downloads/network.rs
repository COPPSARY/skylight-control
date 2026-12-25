use super::catalog::{self, Entry, System};
use reqwest::{blocking::Client, redirect::Policy, Url};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::Path,
    time::Duration,
};

const BLOCKED: &str = "Untrusted ASUS download destination.";
const OFFLINE: &str = "Could not reach ASUS. Check your connection and try again.";

pub fn allowed(raw: &str, model: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|_| BLOCKED)?;
    if url.scheme() != "https"
        || !matches!(
            url.host_str(),
            Some("dlcdnets.asus.com" | "dlcdnrog.asus.com" | "dlcdnet.asus.com")
        )
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
        || !url.path().starts_with("/pub/ASUS/")
        || raw.contains(['\\', '\r', '\n', '\t'])
        || url
            .query_pairs()
            .any(|(k, v)| k.eq_ignore_ascii_case("model") && !v.eq_ignore_ascii_case(model))
    {
        return Err(BLOCKED.into());
    }
    Ok(url)
}

pub fn client(timeout: u64) -> Result<Client, String> {
    // Share the updater's ring provider, including when running without Tauri in tests.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout))
        .user_agent(concat!("Skylight-Control/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "Cannot initialize secure connection.".into())
}

pub fn fetch(sys: &System) -> Result<Vec<Entry>, String> {
    let ids = catalog::inventory()?;
    let client = client(30)?;
    let mut items = vec![];
    for (endpoint, firmware) in [("GetPDBIOS", true), ("GetPDDrivers", false)] {
        let url=format!("https://rog.asus.com/support/webapi/product/{endpoint}?website=global&model={0}&cpu={0}&osid={1}&systemCode=rog",sys.model,sys.os_id());
        let r = client.get(url).send().map_err(|_| OFFLINE)?;
        if r.status() != 200 {
            return Err("ASUS catalog service unavailable.".into());
        }
        let mut data = Vec::new();
        r.take(16 * 1024 * 1024)
            .read_to_end(&mut data)
            .map_err(|_| OFFLINE)?;
        items.extend(catalog::parse(&data, firmware, sys, &ids)?);
    }
    Ok(items)
}

// Download with redirects disabled. Each next hop is validated before the GET.
// Never hand an unchecked redirect chain to the shell or launch an installer.
pub fn download(dir: &Path, sys: &System, e: Entry) -> Result<String, String> {
    let mut url = allowed(&e.url, &sys.model)?;
    let filename = url.path().rsplit('/').next().ok_or(BLOCKED)?.to_owned();
    if filename.len() > 180
        || !filename
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-()".contains(&c))
        || !matches!(
            filename.to_ascii_lowercase().rsplit('.').next(),
            Some("exe" | "zip" | "msi" | "cab")
        )
    {
        return Err(BLOCKED.into());
    }
    let client = client(900)?;
    for _ in 0..6 {
        let r = client.get(url.clone()).send().map_err(|_| OFFLINE)?;
        if matches!(r.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            let next = r
                .headers()
                .get("location")
                .and_then(|h| h.to_str().ok())
                .ok_or(BLOCKED)?;
            url = allowed(url.join(next).map_err(|_| BLOCKED)?.as_str(), &sys.model)?;
            continue;
        }
        if r.status() != 200 {
            return Err("ASUS download unavailable.".into());
        }
        return save_package(dir, &filename, r, &e.package.checksum);
    }
    Err("Too many ASUS download redirects.".into())
}

fn save_package(
    dir: &Path,
    filename: &str,
    source: impl Read,
    checksum: &str,
) -> Result<String, String> {
    let name = format!("ASUS-{filename}");
    let dest = dir.join(&name);
    let temp = dir.join(format!("{name}.part"));
    if dest.exists() {
        return Err(format!("{name} already exists in Downloads."));
    }
    let mut out = std::fs::File::create_new(&temp)
        .map_err(|_| "Cannot create download. Check Downloads for an existing partial file.")?;
    let result = (|| {
        write_verified(source, &mut out, checksum)?;
        out.sync_all().map_err(|e| e.to_string())?;
        drop(out);
        // Keep Windows' Internet zone protection on saved packages.
        let mut zone = temp.as_os_str().to_owned();
        zone.push(":Zone.Identifier");
        std::fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")
            .map_err(|_| "Cannot mark file as an Internet download.")?;
        std::fs::hard_link(&temp, &dest).map_err(|e| e.to_string())?;
        Ok(name)
    })();
    let _ = std::fs::remove_file(&temp);
    result
}

fn write_verified(mut input: impl Read, mut out: impl Write, expected: &str) -> Result<(), String> {
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    let mut size = 0u64;
    loop {
        let n = input.read(&mut buf).map_err(|_| OFFLINE)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        if size > 4 * 1024 * 1024 * 1024 {
            return Err("ASUS package exceeds size limit.".into());
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        hash.update(&buf[..n]);
    }
    let actual: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if size == 0 || !expected.is_empty() && !actual.eq_ignore_ascii_case(expected) {
        return Err("Download failed verification. File discarded.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_download_preserves_zone_and_existing_files() {
        let dir = std::env::temp_dir().join(format!(
            "skylight-control-save-{}-{}",
            std::process::id(),
            super::super::now()
        ));
        std::fs::create_dir(&dir).unwrap();
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let data = &b"abc"[..];
        assert!(save_package(&dir, "test.zip", data, "bad checksum").is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let name = save_package(&dir, "test.zip", data, expected).unwrap();
        let file = dir.join(&name);
        assert!(save_package(&dir, "test.zip", &b"replacement"[..], "").is_err());
        assert_eq!(std::fs::read(&file).unwrap(), data);
        assert!(
            std::fs::read_to_string(dir.join(format!("{name}:Zone.Identifier")))
                .unwrap()
                .contains("ZoneId=3")
        );
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn destinations_and_redirects_are_restricted() {
        let good = "https://dlcdnets.asus.com/pub/ASUS/file.zip?model=GU604VI";
        assert!(allowed(good, "GU604VI").is_ok());
        for bad in [
            good.replace("https", "http"),
            good.replace(".com", ".com.example"),
            good.replace(".com", ".com:444"),
            good.replace("dlcdnets", "me@dlcdnets"),
            good.replace("/pub", "/support"),
            good.replace("GU604VI", "OTHER"),
            "file:///pub/ASUS/file.zip".into(),
        ] {
            assert!(allowed(&bad, "GU604VI").is_err(), "{bad}");
        }
    }
    #[test]
    fn streaming_checksum() {
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(write_verified(&b"abc"[..], Vec::new(), expected).is_ok());
        assert!(write_verified(&b"bad"[..], Vec::new(), expected).is_err());
    }
}
