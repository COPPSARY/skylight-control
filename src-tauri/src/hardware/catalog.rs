use crate::support;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct System {
    pub model: String,
    pub bios: Option<String>,
    pub build: u32,
}

impl System {
    pub fn detect() -> Result<Self, String> {
        if !support::is_asus() || !cfg!(target_arch = "x86_64") {
            return Err("ASUS downloads require a supported ASUS x64 computer.".into());
        }
        use windows::{core::w, Win32::System::Registry::*};
        let mut buf = [0u16; 32];
        let mut bytes = 64;
        unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
                w!("CurrentBuildNumber"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        }
        .ok()
        .map_err(|_| "Windows version unavailable.")?;
        let build = String::from_utf16_lossy(&buf)
            .trim_end_matches('\0')
            .parse()
            .map_err(|_| "Unknown Windows build.")?;
        if build < 10240 {
            return Err("Windows 10 or later required.".into());
        }
        Ok(Self {
            model: support::code().ok_or("Model code unavailable.")?,
            bios: support::bios(),
            build,
        })
    }

    pub fn os_id(&self) -> u8 {
        if self.build >= 22000 {
            52
        } else {
            45
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Pnp {
    #[serde(rename = "DeviceID")]
    id: String,
    #[serde(rename = "HardwareID")]
    hardware: Option<Vec<String>>,
    #[serde(rename = "CompatibleID")]
    compatible: Option<Vec<String>>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct Driver {
    #[serde(rename = "DeviceID")]
    id: Option<String>,
    #[serde(rename = "DriverVersion")]
    version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Installed {
    name: String,
    version: Option<String>,
}
pub type Inventory = HashMap<String, HashSet<Installed>>;

pub fn inventory() -> Result<Inventory, String> {
    let c = wmi::WMIConnection::new().map_err(|_| "Cannot access Windows device information.")?;
    let drivers: Vec<Driver> = c
        .raw_query("SELECT DeviceID,DriverVersion FROM Win32_PnPSignedDriver")
        .map_err(|_| "Windows driver inventory unavailable.")?;
    let versions: HashMap<_, _> = drivers
        .into_iter()
        .filter_map(|d| Some((d.id?.to_ascii_uppercase(), d.version?)))
        .collect();
    let devices: Vec<Pnp> = c
        .raw_query(
            "SELECT DeviceID,Name,HardwareID,CompatibleID FROM Win32_PnPEntity WHERE Present=TRUE",
        )
        .map_err(|_| "Windows device inventory unavailable.")?;
    let mut ids = Inventory::new();
    for d in devices {
        let installed = Installed {
            name: d.name.unwrap_or_default(),
            version: versions.get(&d.id.to_ascii_uppercase()).cloned(),
        };
        for id in d
            .hardware
            .into_iter()
            .flatten()
            .chain(d.compatible.into_iter().flatten())
        {
            ids.entry(id.to_ascii_uppercase())
                .or_default()
                .insert(installed.clone());
        }
    }
    if ids.is_empty() || versions.is_empty() {
        return Err("Windows returned an empty device inventory.".into());
    }
    Ok(ids)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Available,
    Current,
    New,
    Unknown,
    Incompatible,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub id: String,
    pub category: String,
    pub title: String,
    pub version: String,
    pub date: String,
    pub size: String,
    pub description: String,
    pub severity: String,
    pub checksum: String,
    pub installed: Option<String>,
    pub device: Option<String>,
    pub status: Status,
    pub firmware: bool,
    pub download: bool,
    pub recommended: bool,
    #[serde(skip)]
    pub rank: Option<Vec<u32>>,
}

// Persist the download URL separately. It never crosses the webview boundary.
#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub package: Package,
    pub url: String,
}

fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ')
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn version(s: &str, parts: usize) -> Option<Vec<u32>> {
    let v = s.trim().strip_prefix(['V', 'v']).unwrap_or(s.trim());
    let ns: Vec<u32> = v
        .split('.')
        .map(|n| {
            if n.bytes().all(|c| c.is_ascii_digit()) {
                n.parse().ok()
            } else {
                None
            }
        })
        .collect::<Option<_>>()?;
    (ns.len() == parts).then_some(ns)
}

fn os_compatible(desc: &str, build: u32) -> Option<bool> {
    let text = desc.to_ascii_lowercase();
    let Some((_, min)) = text.split_once("minimum os version") else {
        return Some(true);
    };
    let min = min.trim_start_matches([' ', ':']);
    if min.contains("arm64")
        || min.starts_with("windows 11 32-bit")
        || min.starts_with("windows 10 32-bit")
    {
        return Some(false);
    }
    if !min.starts_with("windows 11") && !min.starts_with("windows 10") {
        return None;
    }
    let release = min
        .split_whitespace()
        .find(|s| s.len() == 4 && s.as_bytes()[2] == b'h');
    if min.starts_with("windows 10") {
        let floor = match release {
            None => 10240,
            Some("20h2") => 19042,
            Some("21h1") => 19043,
            Some("21h2") => 19044,
            Some("22h2") => 19045,
            _ => return None,
        };
        return Some(build >= floor);
    }
    let floor = match release {
        Some("21h2") | None => 22000,
        Some("22h2") => 22621,
        Some("23h2") => 22631,
        Some("24h2") => 26100,
        Some("25h2") => 26200,
        _ => return None,
    };
    Some(build >= floor)
}

// An ASUS installer version can be unrelated to the included INF. Only use
// explicitly versioned hardware entries or recognized single-driver families.
fn direct_driver(title: &str, name: &str) -> bool {
    let t = title.to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    [
        ("intel wireless lan", "wi-fi"),
        ("intel bluetooth", "bluetooth"),
        (
            "asus system control interface",
            "asus system control interface",
        ),
        ("nvidia graphic driver", "nvidia"),
        ("intel graphic driver", "intel"),
        ("realtek audio", "realtek"),
        ("realtek card reader", "realtek"),
        ("asus precision touchpad", "touchpad"),
        ("cirrus smartamp", "cirrus"),
    ]
    .iter()
    .any(|(label, device)| t.starts_with(label) && n.contains(device))
}

fn compare(p: &mut Package, sys: &System, ids: &Inventory, info: &[Value]) {
    use Status::*;
    let os = os_compatible(&p.description, sys.build);
    if os == Some(false) {
        p.status = Incompatible;
        return;
    }
    let (local, remote) = if p.firmware
        && p.category.to_ascii_uppercase().starts_with("BIOS")
        && p.title.to_ascii_uppercase().contains("BIOS")
    {
        p.device = Some("System BIOS".into());
        p.installed = sys.bios.clone();
        let Some(bios) = &sys.bios else { return };
        let bios = bios.to_ascii_uppercase();
        let local = bios
            .strip_prefix(&format!("{}.", sys.model.to_ascii_uppercase()))
            .unwrap_or(&bios);
        (version(local, 1), version(&p.version, 1))
    } else {
        let mut matched = HashSet::new();
        let mut identified = false;
        for h in info {
            let Some(id) = h["hardwareid"].as_str().filter(|s| s.contains('\\')) else {
                continue;
            };
            identified = true;
            if let Some(devices) = ids.get(&id.trim().to_ascii_uppercase()) {
                for d in devices {
                    matched.insert((d, h["version"].as_str().filter(|s| !s.is_empty())));
                }
            }
        }
        if matched.is_empty() {
            p.status = if identified {
                Incompatible
            } else if info.is_empty() && !p.firmware {
                New
            } else {
                Unknown
            };
            return;
        }
        if matched.len() != 1 {
            return;
        }
        let (driver, specific) = matched.into_iter().next().unwrap();
        p.device = Some(driver.name.clone());
        p.installed = driver.version.clone();
        if p.firmware || (specific.is_none() && !direct_driver(&p.title, &driver.name)) {
            return;
        }
        let remote = version(&p.version, 4);
        if specific.is_some_and(|v| version(v, 4) != remote) {
            return;
        }
        (
            driver.version.as_deref().and_then(|s| version(s, 4)),
            remote,
        )
    };
    if let (Some(a), Some(b), Some(true)) = (local, remote, os) {
        if a[0] == 0 || b[0] == 0 || (!p.firmware && a[0].abs_diff(b[0]) > 2) {
            return;
        }
        p.status = if b > a { Available } else { Current };
        if b < a {
            p.download = false
        }
        p.rank = Some(b);
    }
}

pub fn parse(
    data: &[u8],
    firmware: bool,
    sys: &System,
    ids: &Inventory,
) -> Result<Vec<Entry>, String> {
    let response: Value =
        serde_json::from_slice(data).map_err(|_| "ASUS returned invalid catalog data.")?;
    let groups = response["Result"]["Obj"]
        .as_array()
        .filter(|_| response["Status"] == "SUCCESS")
        .ok_or("No ASUS catalog for this model or Windows version.")?;
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for group in groups {
        let category = group["Name"].as_str().ok_or("Missing ASUS category.")?;
        for f in group["Files"].as_array().ok_or("Missing ASUS files.")? {
            let field = |k: &str| f[k].as_str().unwrap_or_default().trim().to_owned();
            if f["IsRelease"] == "0" {
                continue;
            }
            let id = field("Id");
            if id.is_empty() || field("Title").is_empty() || !seen.insert(id.clone()) {
                continue;
            }
            let url = f["DownloadUrl"]["Global"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let mut package = Package {
                id,
                category: category.into(),
                title: field("Title"),
                version: field("Version"),
                date: field("ReleaseDate"),
                size: field("FileSize"),
                description: plain(&field("Description")),
                severity: f["severityContentWording"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| field("Severity")),
                checksum: field("sha256"),
                installed: None,
                device: None,
                status: Status::Unknown,
                firmware,
                download: super::network::allowed(&url, &sys.model).is_ok(),
                recommended: false,
                rank: None,
            };
            compare(
                &mut package,
                sys,
                ids,
                f["HardwareInfoList"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default(),
            );
            package.download &= package.status != Status::Incompatible;
            entries.push(Entry { package, url });
        }
    }
    if entries.is_empty() {
        return Err("ASUS returned an empty catalog.".into());
    }
    // Count a single best release per device, even with alternate BIOS formats.
    let mut best: HashMap<String, usize> = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        let p = &e.package;
        if p.status != Status::Available || !p.download {
            continue;
        }
        let key = p.device.clone().unwrap_or_else(|| p.title.clone());
        if best
            .get(&key)
            .is_none_or(|&j| entries[j].package.rank < p.rank)
        {
            best.insert(key, i);
        }
    }
    for i in best.into_values() {
        entries[i].package.recommended = true;
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    const BIOS: &[u8] = include_bytes!("../../fixtures/GetPDBIOS.json");
    const DRIVERS: &[u8] = include_bytes!("../../fixtures/GetPDDrivers.json");
    fn system() -> System {
        System {
            model: "GU604VI".into(),
            bios: Some("GU604VI.313".into()),
            build: 26100,
        }
    }
    fn wifi(v: &str) -> Inventory {
        HashMap::from([(
            r"PCI\VEN_8086&DEV_51F1&SUBSYS_00948086".into(),
            HashSet::from([Installed {
                name: "Intel(R) Wi-Fi 6E AX211 160MHz".into(),
                version: Some(v.into()),
            }]),
        )])
    }
    #[test]
    fn bios_formats_and_firmware() {
        let entries = parse(BIOS, true, &system(), &Inventory::new()).unwrap();
        assert_eq!(entries.iter().filter(|e| e.package.recommended).count(), 1);
        assert_eq!(entries[0].package.version, "314");
        assert_eq!(entries[1].package.status, Status::Current);
        assert_eq!(entries.last().unwrap().package.status, Status::Unknown);
        for v in ["GU604VI.315", "GU604VZ.308", "unknown"] {
            let sys = System {
                bios: Some(v.into()),
                ..system()
            };
            assert!(parse(BIOS, true, &sys, &Inventory::new())
                .unwrap()
                .iter()
                .all(|e| !e.package.recommended))
        }
    }
    #[test]
    fn exact_ids_and_comparable_versions_only() {
        for (v, status) in [
            ("24.50.0.4", Status::Current),
            ("24.9.0.10", Status::Available),
            ("24.60.1.0", Status::Current),
            ("23.2", Status::Unknown),
            ("1.2.3.4", Status::Unknown),
        ] {
            let list = parse(DRIVERS, false, &system(), &wifi(v)).unwrap();
            assert_eq!(list[0].package.status, status);
            assert!(!list[0].package.description.contains('<'));
        }
        for (sys, inv) in [
            (system(), Inventory::new()),
            (
                System {
                    build: 22000,
                    ..system()
                },
                wifi("24.9.0.10"),
            ),
        ] {
            let list = parse(DRIVERS, false, &sys, &inv).unwrap();
            assert_eq!(list[0].package.status, Status::Incompatible);
            assert!(!list[0].package.download);
        }
        assert!(parse(b"{}", false, &system(), &Inventory::new()).is_err());
    }
}
