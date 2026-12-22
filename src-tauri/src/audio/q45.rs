//! soundcore Space Q45 (A3040). Protocol, DRC coefficients and anonymized
//! fixture adapted from Oppzippy/OpenSCQ30 (GPL-3.0), revision b9d2bab0.
//! See COMPATIBILITY.md. Never accept addresses or arbitrary frames from IPC.
use super::{enumerate, Model};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    net::TcpStream,
    os::windows::io::FromRawSocket,
    sync::{Mutex, OnceLock},
    time::Duration,
};
use windows::{
    core::GUID,
    Win32::{
        Devices::Bluetooth::*,
        Networking::WinSock::{
            connect, socket, WSAGetLastError, WSAStartup, SOCKADDR, SOCK_STREAM, WSADATA,
        },
    },
};

const SERVICE: GUID = GUID::from_u128(0x0cf12d31_fac3_4553_bd80_d6832e7b3040);
static LOCK: Mutex<()> = Mutex::new(());
const READ: [u8; 2] = [1, 1];
type Packet = ([u8; 2], Vec<u8>);

fn connect_q45(id: &str) -> Result<TcpStream, String> {
    let devices = enumerate(None)?;
    let mut candidates = devices.iter().filter(|d| d.kind == Model::Q45);
    if candidates.next().is_none_or(|d| d.id != id) || candidates.next().is_some() {
        return Err("Connect exactly one Space Q45 over Bluetooth.".into());
    }
    unsafe {
        let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnConnected: true.into(),
            ..Default::default()
        };
        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        let find =
            BluetoothFindFirstDevice(&params, &mut info).map_err(|_| "Bluetooth unavailable")?;
        let mut addresses = Vec::new();
        loop {
            let name = String::from_utf16_lossy(&info.szName);
            if info.fConnected.as_bool()
                && info.fAuthenticated.as_bool()
                && name
                    .trim_end_matches('\0')
                    .eq_ignore_ascii_case("soundcore space q45")
            {
                addresses.push(info.Address.Anonymous.ullLong);
            }
            if BluetoothFindNextDevice(find, &mut info).is_err() {
                break;
            }
        }
        let _ = BluetoothFindDeviceClose(find);
        let [address] = addresses.as_slice() else {
            return Err(
                "Pair and connect one soundcore Space Q45 using its original Bluetooth name."
                    .into(),
            );
        };
        static START: OnceLock<i32> = OnceLock::new();
        if *START.get_or_init(|| WSAStartup(0x202, &mut WSADATA::default())) != 0 {
            return Err("Winsock unavailable".into());
        }
        let addr = SOCKADDR_BTH {
            addressFamily: AF_BTH,
            btAddr: *address,
            serviceClassId: SERVICE,
            port: 0,
        };
        let sock = socket(i32::from(AF_BTH), SOCK_STREAM, BTHPROTO_RFCOMM as i32)
            .map_err(|e| e.to_string())?;
        // A Winsock stream provides the same read/write/close operations for RFCOMM.
        let stream = TcpStream::from_raw_socket(sock.0 as _);
        if connect(
            sock,
            (&raw const addr).cast::<SOCKADDR>(),
            size_of::<SOCKADDR_BTH>() as i32,
        ) != 0
        {
            return Err(format!(
                "Cannot open Q45 control service. Close other soundcore apps and retry. ({})",
                WSAGetLastError().0
            ));
        }
        let timeout = Some(Duration::from_secs(4));
        stream
            .set_read_timeout(timeout)
            .and_then(|_| stream.set_write_timeout(timeout))
            .map_err(|e| e.to_string())?;
        Ok(stream)
    }
}
fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().copied().fold(0, u8::wrapping_add)
}
fn frame(cmd: [u8; 2], body: &[u8]) -> Vec<u8> {
    let mut data = vec![8, 238, 0, 0, 0];
    data.extend(cmd);
    data.extend(((10 + body.len()) as u16).to_le_bytes());
    data.extend(body);
    data.push(sum(&data));
    data
}
fn receive(stream: &mut impl Read) -> Result<Packet, String> {
    let mut head = [0u8; 9];
    stream
        .read_exact(&mut head)
        .map_err(|e| format!("Q45 response unavailable. {e}"))?;
    let len = u16::from_le_bytes([head[7], head[8]]) as usize;
    if head[..5] != [9, 255, 0, 0, 1] || !(10..=1024).contains(&len) {
        return Err("Unexpected Q45 response header".into());
    }
    let mut data = vec![0; len - 9];
    stream.read_exact(&mut data).map_err(|e| e.to_string())?;
    if data.pop() != Some(sum(&head).wrapping_add(sum(&data))) {
        return Err("Invalid Q45 checksum".into());
    }
    Ok(([head[5], head[6]], data))
}
fn request(stream: &mut TcpStream, cmd: [u8; 2], body: &[u8]) -> Result<Vec<u8>, String> {
    stream
        .write_all(&frame(cmd, body))
        .map_err(|e| e.to_string())?;
    for _ in 0..8 {
        let (key, data) = receive(stream)?;
        if key == cmd && (cmd != READ || !data.is_empty()) {
            return Ok(data);
        }
    }
    Err("No matching Q45 response".into())
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    mode: u8,
    strength: u8,
    adaptive: bool,
    wind: bool,
    talk: bool,
    transparency: u8,
    bass: bool,
    cycle: u8,
    sleep: u8,
    limit: bool,
    db: u8,
    refresh: u8,
    voice: bool,
    alert: bool,
    dual: bool,
    ldac: bool,
    eq: [i16; 8],
    preset: u16,
    hear_id: bool,
}
#[derive(Serialize)]
pub struct State {
    config: Config,
    firmware: String,
    level: u8,
}
impl Config {
    fn validate(&self) -> Result<(), String> {
        if self.mode > 2
            || !(1..=5).contains(&self.strength)
            || !(1..=5).contains(&self.transparency)
            || !matches!(self.cycle, 3 | 5 | 6 | 7)
            || self.sleep > 4
            || !(75..=100).contains(&self.db)
            || self.db % 5 != 0
            || self.refresh > 2
            || self.eq.iter().any(|v| !(-60..=60).contains(v))
            || self.dual && self.ldac
        {
            return Err(
                "Unsupported Q45 settings. Check the mode cycle, EQ and connection options.".into(),
            );
        }
        Ok(())
    }
}
fn parse(b: &[u8]) -> Result<State, String> {
    if b.len() < 135
        || b[0] > 5
        || &b[7..11] != b"3040"
        || !b[7..23].iter().all(u8::is_ascii_alphanumeric)
        || !matches!(b[47], 7 | 15)
        || b[66] > 3
        || [51, 52, 53, 61, 62, 65, 67, 70, 71, 77]
            .iter()
            .any(|&i| b[i] > 1)
    {
        return Err("Unrecognized Space Q45 firmware response. No changes sent.".into());
    }
    let config = Config {
        mode: b[49],
        strength: b[50] >> 4,
        talk: b[51] == 0,
        adaptive: b[52] == 1,
        wind: b[53] == 1,
        transparency: b[54],
        bass: b[47] == 7,
        cycle: b[48],
        ldac: b[61] == 1,
        dual: b[62] == 1,
        sleep: if b[65] == 1 { b[66] + 1 } else { 0 },
        limit: b[67] == 1,
        db: b[68],
        refresh: b[69],
        voice: b[70] == 1,
        alert: b[71] == 1,
        hear_id: b[77] == 1,
        preset: u16::from_le_bytes([b[23], b[24]]),
        eq: std::array::from_fn(|i| i16::from(b[25 + i]) - 120),
    };
    config.validate()?;
    Ok(State {
        config,
        level: b[0],
        firmware: String::from_utf8_lossy(&b[2..7]).into_owned(),
    })
}

// Coefficients in tenths of a dB. The two reserved bands use firmware defaults.
fn drc(eq: &[i16; 8]) -> [u8; 10] {
    const A: f64 = -0.71 * 0.85;
    const B: f64 = -0.81 * 0.85;
    const C: f64 = -0.82 * 0.85;
    const D: f64 = 1.73 * 0.95;
    let matrix = [
        [1.26, A, 0.177, -0.0494, 0.0345, -0.0197, 0.0075, -0.00217],
        [A, D, B, 0.204, -0.068, 0.045, -0.0235, 0.0075],
        [0.177, B, D, B, 0.208, -0.07, 0.045, -0.0197],
        [-0.0494, 0.204, B, D, C, 0.208, -0.068, 0.0345],
        [0.0345, -0.068, 0.208, C, D, B, 0.204, -0.0494],
        [-0.0197, 0.045, -0.07, 0.208, B, D, B, 0.177],
        [0.0075, -0.0235, 0.045, -0.068, 0.204, B, 1.83 * 0.95, A],
        [-0.00217, 0.0075, -0.0197, 0.0345, -0.0494, 0.177, A, 1.5],
    ];
    let mut bytes = [120; 10];
    bytes[9] = 0;
    for (i, row) in matrix.iter().enumerate() {
        let db = row
            .iter()
            .zip(eq)
            .map(|(k, v)| k * f64::from(*v) / 10.)
            .sum::<f64>();
        bytes[i] = (120. + db.round()) as u8;
    }
    bytes
}
fn changes(b: &[u8], new: &Config) -> Result<Vec<Packet>, String> {
    let old = parse(b)?.config;
    new.validate()?;
    let mut out = Vec::new();
    let n = new;
    let mode = [
        n.mode,
        (n.strength << 4) | (b[50] & 15),
        (!n.talk) as u8,
        n.adaptive as u8,
        n.wind as u8,
        n.transparency,
    ];
    if mode != b[49..55] {
        out.push(([6, 129], mode.to_vec()));
    }
    if n.bass != old.bass {
        out.push(([4, 129], vec![0, 0, if n.bass { 7 } else { 15 }]));
    }
    if n.cycle != old.cycle {
        out.push(([6, 130], vec![n.cycle]));
    }
    if n.sleep != old.sleep {
        out.push((
            [1, 134],
            vec![
                (n.sleep > 0) as u8,
                if n.sleep > 0 { n.sleep - 1 } else { b[66] },
            ],
        ));
    }
    if n.limit != old.limit || n.db != old.db {
        out.push(([32, 130], vec![n.limit as u8, n.db]));
    }
    if n.refresh != old.refresh {
        out.push(([32, 129], vec![n.refresh]));
    }
    if n.voice != old.voice {
        out.push(([1, 174], vec![n.voice as u8]));
    }
    if n.alert != old.alert {
        out.push(([1, 175], vec![n.alert as u8]));
    }
    if n.eq != old.eq || n.preset != old.preset || n.hear_id != old.hear_id {
        if n.hear_id || !(n.preset == 0xfefe || n.preset == 0 && n.eq == [0; 8]) {
            return Err("Select Signature or Custom to replace active HearID processing.".into());
        }
        let mut body = n.preset.to_le_bytes().to_vec();
        body.extend(&b[133..135]);
        let mut bands = n.eq.map(|v| (v + 120) as u8).to_vec();
        bands.extend(if n.preset == 0 { [120, 0] } else { [120, 120] });
        body.extend(bands.repeat(2));
        body.extend([0, 1, 0]);
        body.extend(&b[78..103]);
        body.extend(b[103..113].repeat(2));
        body.extend(drc(&n.eq).repeat(2));
        body.push(0);
        out.push(([3, 135], body));
    }
    if n.dual != old.dual {
        out.push(([11, 132], vec![n.dual as u8]));
    }
    if n.ldac != old.ldac {
        out.push(([1, 255], vec![n.ldac as u8]));
    }
    if n.ldac != old.ldac && out.len() > 1 {
        return Err("Save other changes before switching LDAC.".into());
    }
    Ok(out)
}
#[tauri::command]
pub async fn read_q45(id: String) -> Result<State, String> {
    crate::blocking(move || {
        let _guard = LOCK.lock().map_err(|_| "Headset busy")?;
        parse(&request(&mut connect_q45(&id)?, READ, &[])?)
    })
    .await
}
#[tauri::command]
pub async fn apply_q45(
    id: String,
    base: Config,
    config: Config,
    confirmed: bool,
) -> Result<State, String> {
    crate::blocking(move || {
        let _guard = LOCK.lock().map_err(|_| "Headset busy")?;
        if !confirmed {
            return Err("Confirm the changes first.".into());
        }
        let mut stream = connect_q45(&id)?;
        let raw = request(&mut stream, READ, &[])?;
        if parse(&raw)?.config != base {
            return Err("Headset settings changed. Reload before saving.".into());
        }
        for (cmd, body) in changes(&raw, &config)? {
            request(&mut stream, cmd, &body)
                .map_err(|e| format!("Some changes may have applied. Reconnect and reload. {e}"))?;
        }
        let state = parse(&request(&mut stream, READ, &[])?)?;
        if state.config != config {
            return Err("Readback differs. Reload to check what the headset kept.".into());
        }
        Ok(state)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Vec<u8> {
        serde_json::from_str(include_str!("../../fixtures/q45-state.json")).unwrap()
    }
    #[test]
    fn state_and_controls() {
        let raw = fixture();
        let mut c = parse(&raw).unwrap().config;
        assert!(c.adaptive && c.talk && c.bass && c.hear_id);
        assert_eq!(
            (c.mode, c.strength, c.transparency, c.sleep, c.db),
            (0, 5, 5, 1, 90)
        );
        assert!(changes(&raw, &c).unwrap().is_empty());
        c.mode = 2;
        assert_eq!(
            changes(&raw, &c).unwrap(),
            vec![([6, 129], vec![2, 80, 0, 1, 0, 5])]
        );
        c.cycle = 1;
        assert!(changes(&raw, &c).is_err());
    }
    #[test]
    fn eq_reference() {
        let b = fixture();
        let mut c = parse(&b).unwrap().config;
        c.eq = [60, 0, 0, 0, 0, 0, 0, -60];
        c.preset = 0xfefe;
        c.hear_id = false;
        let data = &changes(&b, &c).unwrap()[0].1;
        assert_eq!(data.len(), 93);
        assert_eq!(
            &data[72..82],
            &[128, 116, 121, 119, 121, 119, 124, 111, 120, 0]
        );
        assert_eq!(&data[27..52], &b[78..103]);
        c.eq[0] = 70;
        assert!(changes(&b, &c).is_err());
    }
    #[test]
    fn frame_validation() {
        assert_eq!(
            frame([4, 129], &[0, 0, 7]),
            [8, 238, 0, 0, 0, 4, 129, 13, 0, 0, 0, 7, 143]
        );
        let mut b = fixture();
        assert!(parse(&b[..56]).is_err());
        b[7] = 0;
        assert!(parse(&b).is_err());
        let mut ack = vec![9, 255, 0, 0, 1, 6, 129, 10, 0];
        ack.push(sum(&ack));
        assert_eq!(receive(&mut ack.as_slice()).unwrap().0, [6, 129]);
        ack[9] ^= 1;
        assert!(receive(&mut ack.as_slice()).is_err());
    }
}
