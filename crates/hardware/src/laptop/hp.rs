//! HP laptops, through the one method their firmware has for all of HP's own programs.
//!
//! Most of them have the four thermal modes of the BIOS, which can be read back. OMEN and Victus
//! have commands of their own. Those need the right number for the board, so only boards that are
//! known get them. The boards come from the Linux driver.
use super::firmware::{Firmware, Value};
use super::{Has, Laptop, Sensors};
use control_core::state::{BALANCED, SILENT, TURBO};

pub const CLASS: &str = "hpqBIntM";

const READ: u32 = 1;
const WRITE: u32 = 2;
const GAMING: u32 = 0x20008;

const THERMAL: u32 = 0x4C;
const FAN: u32 = 0x11;
const MODE: u32 = 0x1A;
const HEAT: u32 = 0x23;
const DESIGN: u32 = 0x28;
const FANS: u32 = 0x2D;

/// The code for a size that the firmware does not want.
const WRONG_SIZE: u32 = 5;

/// What the firmware calls balanced, turbo and silent. The same number twice is a mode it lacks.
type Modes = [u8; 3];
/// The thermal modes of the BIOS.
const BIOS: Modes = [1, 0, 3];
const OMEN: Modes = [0, 1, 2];
const OMEN_NEW: Modes = [0x30, 0x31, 0x50];
const OMEN_LATE: Modes = [0x30, 0x31, 0x30];
const VICTUS: Modes = [0, 1, 3];
const VICTUS_S: Modes = [0, 1, 0];

/// Boards of an OMEN, whose firmware tells which of the two sets of numbers it takes.
const OMEN_BOARDS: &[&str] = &[
    "84DA", "84DB", "84DC", "8572", "8573", "8574", "8575", "8600", "8601", "8602", "8603", "8604", "8605", "8606", "8607", "860A", "8746",
    "8747", "8748", "8749", "874A", "8786", "8787", "8788", "878A", "878B", "878C", "87B5", "886B", "886C", "88C8", "88CB", "88D1", "88F4",
    "88F5", "88F6", "88F7", "88FD", "88FE", "88FF", "8900", "8901", "8912", "8917", "8918", "8949", "894A", "89EB", "8A18", "8A43", "8C58",
];
/// Their firmware tells the wrong set.
const OLD_NUMBERS: &[&str] = &["8607", "8746", "8747", "8748", "8749", "874A"];
/// These fall back to balanced after two minutes unless the embedded controller is written to, which this program never does.
const TIMED: &[&str] = &["8A15", "8A17", "8A42", "8BAD"];
const VICTUS_BOARDS: &[&str] = &["88EE", "88F8", "8A25", "8A26"];
const LATE_BOARDS: &[(&[&str], Modes)] = &[
    (&["8A3D"], VICTUS),
    (&["8B2F", "8BBE", "8BD4", "8BD5", "8C30", "8C99", "8C9A", "8C9C", "8DE1"], VICTUS_S),
    (&[
        "88D2", "8902", "8A44", "8A4D", "8BA9", "8BAA", "8BAB", "8BB3", "8BC2", "8BCA", "8BCD", "8C76", "8C77", "8C78", "8CC0", "8D24", "8D26",
        "8D3F", "8D40", "8D41", "8D42", "8D87", "8D88", "8DD0", "8DD6", "8E35", "8E41", "8F06", "8F1C", "8F21",
    ], OMEN_LATE),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Everything that is not made for games.
    Plain,
    Gaming { modes: Option<Modes>, late: bool },
}

pub struct Hp<F> {
    firmware: F,
    kind: Kind,
}

impl<F: Firmware> Hp<F> {
    pub fn new(firmware: F, board: &str) -> Self {
        let mut me = Self { firmware, kind: Kind::Plain };
        let gaming = |modes, late| Kind::Gaming { modes, late };
        me.kind = if let Some(late) = LATE_BOARDS.iter().find(|l| l.0.contains(&board)) {
            gaming(Some(late.1), true)
        } else if VICTUS_BOARDS.contains(&board) {
            gaming(Some(VICTUS), false)
        } else if OLD_NUMBERS.contains(&board) {
            gaming(Some(OMEN), false)
        } else if OMEN_BOARDS.contains(&board) {
            let version = me.ask(GAMING, DESIGN, &[0; 8], 128).ok().map(|d| d[3]);
            gaming(match version { Some(0) => Some(OMEN), Some(1) => Some(OMEN_NEW), _ => None }, false)
        } else if TIMED.contains(&board) {
            gaming(None, false)
        } else {
            Kind::Plain
        };
        me
    }

    /// `room` is how much comes back: nothing, 4 bytes or 128. The error is the code of the firmware.
    fn ask(&self, command: u32, kind: u32, data: &[u8], room: usize) -> Result<Vec<u8>, Option<u32>> {
        let object = Value::Object("hpqBDataIn", vec![
            ("Sign", Value::Bytes(b"SECU".to_vec())), ("Command", command.into()), ("CommandType", kind.into()),
            ("Size", (data.len() as u32).into()), ("hpqBData", Value::Bytes(data.to_vec())),
        ]);
        let (method, out) = match room {
            0 => ("hpqBIOSInt0", &["OutData.rwReturnCode"][..]),
            4 => ("hpqBIOSInt4", &["OutData.rwReturnCode", "OutData.Data"][..]),
            _ => ("hpqBIOSInt128", &["OutData.rwReturnCode", "OutData.Data"][..]),
        };
        let mut gave = self.firmware.call(CLASS, method, &[("InData", object)], out).map_err(|_| None)?;
        match gave[0].number() {
            Some(0) => {}
            code => return Err(code.map(|c| c as u32)),
        }
        match gave.pop() {
            _ if room == 0 => Ok(vec![]),
            Some(Value::Bytes(b)) if b.len() >= 4 => Ok(b),
            _ => Err(None),
        }
    }

    /// The thermal mode of the BIOS. The rest of the number is something else on some models.
    fn thermal(&self) -> Option<u8> {
        let gave = match self.ask(READ, THERMAL, &[0; 4], 4) {
            Err(Some(WRONG_SIZE)) => self.ask(READ, THERMAL, &[], 4),
            gave => gave,
        };
        gave.ok().map(|d| d[0]).filter(|m| *m < 4)
    }

    fn fan(&self, which: u8, late: bool) -> Option<u32> {
        if late {
            return self.ask(GAMING, FANS, &[0], 128).ok().map(|d| d[which as usize] as u32 * 100);
        }
        self.ask(GAMING, FAN, &[which, 0, 0, 0], 4).ok().map(|d| u16::from_be_bytes([d[2], d[3]]).into()).filter(|r| *r < 15_000)
    }
}

impl<F: Firmware> Laptop for Hp<F> {
    fn sensors(&self) -> Sensors {
        let Kind::Gaming { late, .. } = self.kind else { return Sensors::default() };
        let heat = self.ask(GAMING, HEAT, &[1, 0, 0, 0], 4).ok().map(|d| d[0].into());
        Sensors { cpu_temp: heat.filter(|t| (1..=110).contains(t)), gpu_temp: None, cpu_fan: self.fan(0, late), gpu_fan: self.fan(1, late) }
    }

    fn has(&self) -> Has {
        match self.kind {
            Kind::Plain => Has { mode: self.thermal().is_some(), ..Default::default() },
            Kind::Gaming { modes, .. } => {
                Has { mode: modes.is_some(), lacks: [false, false, modes.is_some_and(|m| m[2] == m[0])], ..Default::default() }
            }
        }
    }

    fn mode(&self) -> Option<u32> {
        if self.kind != Kind::Plain {
            // The firmware takes it and never tells it.
            return None;
        }
        self.thermal().map(|m| match m { 0 => TURBO, 1 => BALANCED, _ => SILENT })
    }

    fn set_mode(&self, mode: u32) -> Result<(), String> {
        let refused = |code: Option<u32>| format!("The laptop refused the mode{}.", code.map_or(String::new(), |c| format!(" (code {c})")));
        let i = mode as usize;
        if mode > 2 || self.has().lacks[i] {
            return Err("This laptop doesn't have that mode.".into());
        }
        match self.kind {
            Kind::Plain => {
                self.thermal().ok_or("This laptop has no modes that can be changed.")?;
                self.ask(WRITE, THERMAL, &[BIOS[i], 0, 0, 0], 0).map_err(refused)?;
                if self.mode() == Some(mode) { Ok(()) } else { Err("The laptop did not change its mode.".into()) }
            }
            Kind::Gaming { modes, .. } => {
                let modes = modes.ok_or("This laptop has no modes that can be changed.")?;
                self.ask(GAMING, MODE, &[0xFF, modes[i]], 0).map(|_| ()).map_err(refused)
            }
        }
    }

    fn probe(&self) {
        println!("{:?}, thermal mode {:?}", self.kind, self.thermal());
    }
}

#[cfg(test)]
mod tests {
    use super::super::firmware::fake::Fake;
    use super::*;
    use std::{cell::Cell, rc::Rc};

    struct Sent {
        command: u32,
        kind: u32,
        data: Vec<u8>,
    }
    fn sent(input: &[(&str, Value)]) -> Sent {
        let Value::Object("hpqBDataIn", parts) = &input[0].1 else { panic!() };
        let number = |i: usize| parts[i].1.number().unwrap() as u32;
        let Value::Bytes(data) = &parts[4].1 else { panic!() };
        assert_eq!((&parts[0].1, number(3) as usize), (&Value::Bytes(b"SECU".to_vec()), data.len()));
        Sent { command: number(1), kind: number(2), data: data.clone() }
    }
    fn ok(data: &[u8], room: usize) -> Option<Vec<Value>> {
        let mut all = data.to_vec();
        all.resize(room, 0);
        Some(vec![Value::from(0), Value::Bytes(all)])
    }
    /// The board, which numbers it takes, and what it was told last.
    fn gaming(board: &str, version: u8) -> (Hp<Fake>, Rc<Cell<u8>>) {
        let last = Rc::new(Cell::new(99));
        let keep = last.clone();
        let firmware = Fake::new(&[CLASS], move |_, input| {
            let s = sent(input);
            match (s.command, s.kind) {
                (GAMING, DESIGN) => ok(&[200, 0, 0, version], 128),
                (GAMING, HEAT) => ok(&[58], 4),
                (GAMING, FAN) => ok(if s.data[0] == 0 { &[0, 0, 0x0A, 0x28] } else { &[0; 4] }, 4),
                (GAMING, FANS) => ok(&[24, 26], 128),
                (GAMING, MODE) => {
                    assert_eq!(s.data[0], 0xFF);
                    keep.set(s.data[1]);
                    ok(&[], 0)
                }
                _ => Some(vec![Value::from(4), Value::Bytes(vec![0; 4])]),
            }
        });
        (Hp::new(firmware, board), last)
    }

    #[test]
    fn every_board_gets_its_own_numbers() {
        for (board, version, numbers, silent) in [
            ("8786", 0, OMEN, true), ("8900", 1, OMEN_NEW, true), ("8748", 1, OMEN, true), ("88F8", 9, VICTUS, true), ("8BD5", 9, VICTUS_S, false),
            ("8BCD", 9, OMEN_LATE, false), ("8A3D", 9, VICTUS, true),
        ] {
            let (l, last) = gaming(board, version);
            assert_eq!((l.has().mode, l.has().lacks[2], l.mode()), (true, !silent, None), "{board}");
            for (mode, number) in numbers.iter().enumerate().take(if silent { 3 } else { 2 }) {
                l.set_mode(mode as u32).unwrap();
                assert_eq!(last.get(), *number, "{board}");
            }
            assert_eq!(l.set_mode(SILENT).is_ok(), silent, "{board}");
        }
        assert_eq!(gaming("8900", 0).0.sensors(), Sensors { cpu_temp: Some(58), gpu_temp: None, cpu_fan: Some(2600), gpu_fan: Some(0) });
        assert_eq!(gaming("8BCD", 0).0.sensors().gpu_fan, Some(2600));
    }

    #[test]
    fn unknown_ones_are_left_alone() {
        // Neither set of numbers, and one that forgets its mode.
        for (board, version) in [("8900", 7), ("8A15", 1), ("FFFF", 1)] {
            let (l, last) = gaming(board, version);
            assert!(!l.has().mode && l.set_mode(TURBO).is_err(), "{board}");
            assert_eq!(last.get(), 99, "{board}");
        }
        assert_eq!(gaming("FFFF", 1).0.sensors(), Sensors::default());
    }

    #[test]
    fn no_board_is_listed_twice() {
        let mut all: Vec<_> = LATE_BOARDS.iter().flat_map(|l| l.0).chain(VICTUS_BOARDS).chain(OMEN_BOARDS).chain(TIMED).collect();
        let many = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), many);
        assert!(OLD_NUMBERS.iter().all(|b| OMEN_BOARDS.contains(b)));
    }

    #[test]
    fn everyday_laptops_have_the_modes_of_the_bios() {
        let now = Cell::new(1u8);
        let firmware = Fake::new(&[CLASS], move |_, input| {
            let s = sent(input);
            match (s.command, s.kind, s.data.len()) {
                (READ, THERMAL, 0) => ok(&[now.get(), 0x5A], 4),
                // Newer ones want no input for a question.
                (READ, THERMAL, _) => Some(vec![Value::from(WRONG_SIZE), Value::Bytes(vec![0; 4])]),
                (WRITE, THERMAL, 4) => {
                    now.set(s.data[0]);
                    ok(&[], 0)
                }
                _ => panic!("{:x} {:x}", s.command, s.kind),
            }
        });
        let l = Hp::new(firmware, "87FE");
        assert_eq!((l.has().mode, l.mode()), (true, Some(BALANCED)));
        for mode in [TURBO, SILENT, BALANCED] {
            l.set_mode(mode).unwrap();
            assert_eq!(l.mode(), Some(mode));
        }
    }
}
