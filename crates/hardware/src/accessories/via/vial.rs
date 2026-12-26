//! Keyboards with Vial firmware need no library. They hold a description of themselves: a name,
//! where the keys are and which light they have. The messages are those of Vial's vial.c.
use super::*;
use serde_json::Value;
use std::io::{self, Write};

const PREFIX: u8 = 0xfe;
/// The largest one there is takes a tenth of this.
const LONGEST: usize = 16 * 1024;
const MOST: usize = 1 << 20;
/// Its numbers for keys are the newer ones from here on.
const NEWER: u32 = 6;

/// By number. It tells which of them it has.
const EFFECTS: [&str; 45] = [
    "Off", "", "Static", "Alphas mods", "Gradient up/down", "Gradient left/right", "Breathing", "Band sat.", "Band val.", "Pinwheel sat.",
    "Pinwheel val.", "Spiral sat.", "Spiral val.", "Cycle all", "Cycle left/right", "Cycle up/down", "Rainbow moving chevron",
    "Cycle out/in", "Cycle out/in dual", "Cycle pinwheel", "Cycle spiral", "Dual beacon", "Rainbow beacon", "Rainbow pinwheels",
    "Raindrops", "Jellybean raindrops", "Hue breathing", "Hue pendulum", "Hue wave", "Typing heatmap", "Digital rain",
    "Solid reactive simple", "Solid reactive", "Solid reactive wide", "Solid reactive multi wide", "Solid reactive cross",
    "Solid reactive multi cross", "Solid reactive nexus", "Solid reactive multi nexus", "Splash", "Multi splash", "Solid splash",
    "Solid multi splash", "Pixel rain", "Pixel fractal",
];

type Lamp = (u8, Vec<(u8, String)>);
pub(super) struct Told {
    pub board: Board,
    /// What VIA would have for its version, as far as the numbers of keys go.
    pub version: u16,
    /// How bright its light may get, and what it can do.
    pub light: Option<Lamp>,
}

/// None when it is not Vial.
pub(super) fn ask_all<W: Wire>(wire: &W) -> Result<Option<Told>> {
    // Some that only know VIA say nothing at all to this.
    let Ok(a) = say(wire, &[PREFIX, 0]) else { return Ok(None) };
    let version = u32::from_le_bytes([a[0], a[1], a[2], a[3]]);
    if version > 20 {
        return Ok(None);
    }
    let text = description(wire)?;
    // Without labels there is nothing to choose.
    let chosen = if text["layouts"]["labels"].is_array() {
        ask(wire, &[2, 2])?.map_or(0, |a| u32::from_be_bytes([a[2], a[3], a[4], a[5]]))
    } else {
        0
    };
    let board = board(&text, chosen).ok_or("It describes itself in a way that makes no sense.")?;
    let light = if text["lighting"] == "vialrgb" { light(wire)? } else { None };
    Ok(Some(Told { board, version: if version < NEWER { 9 } else { MOVED }, light }))
}

/// Its answers do not repeat the question.
fn say<W: Wire>(wire: &W, message: &[u8]) -> Result<[u8; SIZE]> {
    let mut b = [0; SIZE];
    b[..message.len()].copy_from_slice(message);
    wire.put(&b)?;
    wire.get()?.ok_or_else(|| SILENT.into())
}

fn description<W: Wire>(wire: &W) -> Result<Value> {
    let a = say(wire, &[PREFIX, 1])?;
    let size = u32::from_le_bytes([a[0], a[1], a[2], a[3]]) as usize;
    if !(1..=LONGEST).contains(&size) {
        return Err(INVALID.into());
    }
    let mut packed = Vec::with_capacity(size + SIZE);
    for page in 0..size.div_ceil(SIZE) as u16 {
        let [low, high] = page.to_le_bytes();
        packed.extend(say(wire, &[PREFIX, 2, low, high])?);
    }
    packed.truncate(size);
    unpack(&packed).ok_or_else(|| INVALID.into())
}

/// It has a checksum, so whatever got lost on the way is noticed.
pub(super) fn unpack(packed: &[u8]) -> Option<Value> {
    struct Room(Vec<u8>);
    impl Write for Room {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            if self.0.len() + b.len() > MOST {
                return Err(io::ErrorKind::OutOfMemory.into());
            }
            self.0.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut room = Room(vec![]);
    lzma_rs::xz_decompress(&mut &packed[..], &mut room).ok()?;
    serde_json::from_slice(&room.0).ok()
}

/// What was chosen of every option. The last one is in the lowest bits.
fn choices(labels: &Value, mut chosen: u32) -> Vec<u32> {
    let mut all: Vec<_> = labels.as_array().into_iter().flatten().rev().map(|l| {
        // One name is on or off. In a list the first is the name of the choice.
        let count = l.as_array().map_or(2, |l| l.len().saturating_sub(1)) as u32;
        let bits = u32::BITS - count.saturating_sub(1).leading_zeros();
        let mine = chosen & ((1u64 << bits) - 1) as u32;
        chosen = chosen.checked_shr(bits).unwrap_or(0);
        mine
    }).collect();
    all.reverse();
    all
}

fn board(text: &Value, chosen: u32) -> Option<Board> {
    let size = |of: &str| text["matrix"][of].as_u64().filter(|n| (1..=255).contains(n)).map(|n| n as u8);
    let (rows, columns) = (size("rows")?, size("cols")?);
    let name = text["name"].as_str().map(|n| n.split_whitespace().collect::<Vec<_>>().join(" "));
    let name = name.filter(|n| !n.is_empty()).map(|n| n.chars().filter(|c| !c.is_control()).take(60).collect());
    let keys = keys(text["layouts"]["keymap"].as_array()?, &choices(&text["layouts"]["labels"], chosen));
    Some(Board {
        name, rows, columns, effects: [const { None }; 3],
        keys: keys.into_iter().filter(|k| k.row < rows && k.column < columns).collect(),
    })
}

/// A key while it is laid out, with the option it is for.
struct Raw {
    at: [f64; 4],
    row: u8,
    column: u8,
    option: Option<(usize, u32)>,
}

/// The same as `keys` in tools/firmware/library.py, but with what the user chose in place of the first.
fn keys(rows: &[Value], chosen: &[u32]) -> Vec<Key> {
    let pair = |s: &str| -> Option<(u32, u32)> {
        let (a, b) = s.trim().split_once(',')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    };
    let mut all: Vec<Raw> = vec![];
    let (mut x0, mut x, mut y, mut angle, mut turn) = (0.0, 0.0, 0.0, 0.0f64, (0.0, 0.0));
    for row in rows.iter().filter_map(Value::as_array) {
        let (mut w, mut h) = (1.0, 1.0);
        for k in row {
            let Some(legends) = k.as_str() else {
                let get = |what: &str| k[what].as_f64().filter(|v| v.abs() < 1000.0);
                angle = get("r").unwrap_or(angle);
                if get("rx").is_some() || get("ry").is_some() {
                    turn = (get("rx").unwrap_or(turn.0), get("ry").unwrap_or(turn.1));
                    (x0, x, y) = (turn.0, turn.0, turn.1);
                }
                x += get("x").unwrap_or(0.0);
                y += get("y").unwrap_or(0.0);
                w = get("w").unwrap_or(w);
                h = get("h").unwrap_or(h);
                continue;
            };
            let legends: Vec<&str> = legends.split('\n').collect();
            // One that turns has two places of its own instead of one in the wiring.
            let wheel = legends[1..].iter().any(|l| l.trim() == "e");
            if let Some((row, column)) = pair(legends[0]).filter(|p| !wheel && p.0 < 256 && p.1 < 256) {
                let (sin, cos) = angle.to_radians().sin_cos();
                let (dx, dy) = (x + w / 2.0 - turn.0, y + h / 2.0 - turn.1);
                let (cx, cy) = (turn.0 + dx * cos - dy * sin, turn.1 + dx * sin + dy * cos);
                let option = legends.get(3).and_then(|l| pair(l)).map(|(i, n)| (i as usize, n));
                all.push(Raw { at: [cx - w / 2.0, cy - h / 2.0, w, h], row: row as u8, column: column as u8, option });
            }
            x += w;
            (w, h) = (1.0, 1.0);
        }
        (x, y) = (x0, y + 1.0);
    }
    let corner = |of: (usize, u32)| {
        let mine = || all.iter().filter(move |k| k.option == Some(of)).map(|k| k.at);
        mine().next().map(|_| mine().fold([f64::MAX; 2], |c, k| [c[0].min(k[0]), c[1].min(k[1])]))
    };
    let mut out: Vec<Raw> = vec![];
    for k in &all {
        let mut at = k.at;
        if let Some((i, n)) = k.option {
            // One that nothing is drawn for would leave a hole.
            let want = chosen.get(i).copied().filter(|n| corner((i, *n)).is_some()).unwrap_or(0);
            if n != want {
                continue;
            }
            // The others are drawn beside it, and belong where the first one is.
            if let (Some(from), Some(to)) = (corner((i, n)), corner((i, 0))) {
                at[0] += to[0] - from[0];
                at[1] += to[1] - from[1];
            }
        }
        // Two keys on one wire always do the same.
        if out.iter().all(|o| (o.row, o.column) != (k.row, k.column)) {
            out.push(Raw { at, option: None, ..*k });
        }
    }
    let least = |i: usize| out.iter().map(|k| k.at[i]).fold(f64::MAX, f64::min);
    let (left, top) = (least(0), least(1));
    let eighths = |v: f64| (v * 8.0).round().clamp(0.0, 60_000.0) as u16;
    out.iter().map(|k| Key {
        place: [eighths(k.at[0] - left), eighths(k.at[1] - top), eighths(k.at[2]), eighths(k.at[3])], row: k.row, column: k.column,
    }).collect()
}

/// None when it speaks a version nobody knows yet.
fn light<W: Wire>(wire: &W) -> Result<Option<Lamp>> {
    let Some(a) = ask(wire, &[8, 0x40])? else { return Ok(None) };
    let most = a[4];
    if (a[2], a[3]) != (1, 0) || most == 0 {
        return Ok(None);
    }
    let (mut effects, mut last) = (vec![(0, EFFECTS[0].to_string())], 0u16);
    // Each answer goes on after the last one it told.
    for _ in 0..EFFECTS.len() {
        let [low, high] = last.to_le_bytes();
        let a = ask_by(wire, &[8, 0x42, low, high], 2)?.ok_or(INVALID)?;
        let told = a[2..].as_chunks::<2>().0.iter().map(|n| u16::from_le_bytes(*n)).take_while(|n| *n != u16::MAX);
        let new: Vec<u16> = told.filter(|n| *n > last).collect();
        let Some(end) = new.iter().max() else { break };
        last = *end;
        // One of them waits for a colour for each key, and is dark until then.
        effects.extend(new.iter().filter_map(|n| Some((*n as u8, EFFECTS.get(*n as usize).filter(|e| !e.is_empty())?.to_string()))));
    }
    Ok(Some((most, effects)))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Small, but with all there is: options, a wheel, a turned key and two keys on one wire.
    /// Made the way Vial's own build does it: python lzma.compress of the JSON.
    pub const SMALL: &[u8] = include_bytes!("../../../fixtures/vial.xz");

    #[test]
    fn it_reads_what_the_firmware_packs() {
        let text = unpack(SMALL).unwrap();
        let b = board(&text, 0).unwrap();
        assert_eq!((b.name.as_deref(), b.rows, b.columns), (Some("Small Board"), 2, 4));
        let places = |b: &Board| b.keys.iter().map(|k| (k.row, k.column, k.place)).collect::<Vec<_>>();
        assert_eq!(places(&b), [
            (0, 0, [0, 0, 8, 8]), (0, 1, [8, 0, 8, 8]), (0, 2, [16, 0, 16, 8]),
            (1, 0, [0, 8, 16, 8]), (1, 3, [24, 16, 8, 8]),
        ]);
        // The second option splits a key, and is drawn elsewhere in the file.
        let b = board(&text, 0b01).unwrap();
        assert_eq!(places(&b)[3..], [(1, 0, [0, 8, 8, 8]), (1, 1, [8, 8, 8, 8]), (1, 3, [24, 16, 8, 8])]);
        // One that has no drawing counts as the first.
        assert_eq!(board(&text, 0b10).unwrap().keys.len(), 5);
    }

    #[test]
    fn choices_are_in_the_last_bits() {
        let labels = serde_json::json!(["Split", ["Enter", "ANSI", "ISO", "Big"], "Wheel"]);
        assert_eq!(choices(&labels, 0b1101), [1, 2, 1]);
        assert_eq!(choices(&labels, 0b0010), [0, 1, 0]);
        assert!(choices(&Value::Null, 7).is_empty());
        assert_eq!(choices(&serde_json::json!([["Only", "One"], "Split"]), 1), [0, 1]);
        assert_eq!(choices(&serde_json::json!(vec!["x"; 40]), u32::MAX).iter().sum::<u32>(), 32);
    }

    #[test]
    fn nonsense_is_no_keyboard() {
        assert!(unpack(&SMALL[..SMALL.len() - 40]).is_none());
        let mut broken = SMALL.to_vec();
        broken[60] ^= 1;
        assert!(unpack(&broken).is_none());
        for text in ["{}", r#"{"matrix":{"rows":0,"cols":4},"layouts":{"keymap":[]}}"#, r#"{"matrix":{"rows":1,"cols":999},"layouts":{"keymap":[]}}"#] {
            assert!(board(&serde_json::from_str(text).unwrap(), 0).is_none(), "{text}");
        }
        let odd = r#"{"matrix":{"rows":1,"cols":1},"layouts":{"keymap":[["5,5","0,0","x","1,-1"],3,{"w":1e300}]}}"#;
        assert_eq!(board(&serde_json::from_str(odd).unwrap(), 9).unwrap().keys.len(), 1);
    }
}
