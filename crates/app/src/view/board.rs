//! The keys of a keyboard, to choose some of them. Going over more with the button down takes them along.
use armourless_glass::controls::Pointer;
use armourless_glass::paint::{rect, WHITE};
use armourless_glass::text::{style, Align};
use armourless_glass::{Painter, Rect};

const ROWS: [&str; 6] = [
    "Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12",
    "` 1 2 3 4 5 6 7 8 9 0 - = Bksp Ins",
    "Tab Q W E R T Y U I O P [ ] \\ Del",
    "Caps A S D F G H J K L ; ' Enter PgUp",
    "Shift Z X C V B N M , . / RShift \u{2191} PgDn",
    "Ctrl Win Alt Space RAlt Fn RCtrl \u{2190} \u{2193} \u{2192}",
];
const HIGH: f32 = 24.0;
const GAP: f32 = 3.0;
pub const TALL: f32 = 6.0 * (HIGH + GAP) - GAP;

/// In the order the keyboard counts them.
pub fn keys() -> impl Iterator<Item = &'static str> {
    ROWS.iter().flat_map(|r| r.split(' '))
}

/// What fits on it. Its place tells left from right.
fn print(key: &str) -> &str {
    match key {
        "RShift" => "Shift",
        "RAlt" => "Alt",
        "RCtrl" => "Ctrl",
        "PgUp" => "Pg\u{2191}",
        "PgDn" => "Pg\u{2193}",
        key => key,
    }
}

fn wide(key: &str) -> f32 {
    match key {
        "Bksp" => 2.0,
        "Tab" | "\\" => 1.5,
        "Caps" | "RShift" => 1.75,
        "Enter" | "Shift" => 2.25,
        "Space" => 6.25,
        "Ctrl" | "Win" | "Alt" => 1.25,
        _ => 1.0,
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Face {
    pub chosen: bool,
    /// Does something else than what is printed on it.
    pub changed: bool,
    pub colour: Option<[u8; 3]>,
}

pub struct Board {
    pub area: Rect,
    faces: Vec<Face>,
    /// Whether keys the pointer goes over are chosen or let go.
    held: Option<bool>,
    near: Option<usize>,
    /// The keyboard of the user is on it, not the pointer.
    by_keys: bool,
    stale: bool,
}

impl Board {
    pub fn new(faces: Vec<Face>) -> Self {
        Self { area: Rect::default(), faces, held: None, near: None, by_keys: false, stale: false }
    }
    pub fn after(&mut self, old: Self) {
        self.stale = old.stale || old.faces != self.faces;
        (self.held, self.near, self.by_keys) = (old.held, old.near, old.by_keys);
    }

    fn places(&self) -> Vec<Rect> {
        let mut all = vec![];
        for (n, row) in ROWS.iter().enumerate() {
            let sum: f32 = row.split(' ').map(wide).sum();
            let count = row.split(' ').count() as f32;
            let unit = (self.area.w - GAP * (count - 1.0)) / sum;
            let mut x = self.area.x;
            for key in row.split(' ') {
                let w = wide(key) * unit;
                all.push(rect(x, self.area.y + n as f32 * (HIGH + GAP), w, HIGH));
                x += w + GAP;
            }
        }
        all
    }
    fn find(&self, at: (f32, f32)) -> Option<usize> {
        self.places().iter().position(|r| r.grow(GAP / 2.0).holds(at)).filter(|i| *i < self.faces.len())
    }

    /// The key to choose or to let go.
    pub fn pointer(&mut self, e: Pointer) -> Option<usize> {
        let near = match e {
            Pointer::Down(at) | Pointer::Move(at) | Pointer::Up(at) => self.find(at),
            Pointer::Leave => None,
        };
        self.stale |= near != self.near || self.by_keys;
        (self.near, self.by_keys) = (near, false);
        match e {
            Pointer::Down(_) => {
                self.held = near.map(|i| !self.faces[i].chosen);
                near
            }
            Pointer::Move(_) => near.filter(|i| self.held.is_some_and(|h| self.faces[*i].chosen != h)),
            Pointer::Up(_) | Pointer::Leave => {
                self.held = None;
                None
            }
        }
    }

    /// Goes to the nearest key in that direction.
    pub fn go(&mut self, x: i32, y: i32) {
        let all = self.places();
        self.stale = true;
        self.by_keys = true;
        let Some(now) = self.near else {
            self.near = Some(0);
            return;
        };
        let from = all[now].center();
        let far = |r: &Rect| {
            let (dx, dy) = (r.center().0 - from.0, r.center().1 - from.1);
            let (ahead, aside) = if x != 0 { (dx * x as f32, dy.abs()) } else { (dy * y as f32, dx.abs()) };
            (ahead > 1.0 && (x == 0 || aside < 1.0)).then_some(ahead * 4.0 + aside)
        };
        let next = all.iter().enumerate().filter_map(|(i, r)| Some((i, far(r)?)));
        self.near = next.min_by(|a, b| a.1.total_cmp(&b.1)).map(|n| n.0).or(self.near);
    }
    pub fn near(&self) -> Option<usize> {
        self.near
    }

    pub fn moving(&self) -> bool {
        self.stale
    }
    pub fn step(&mut self) -> bool {
        self.stale = false;
        false
    }

    pub fn draw(&self, p: &mut Painter) {
        for (i, (r, (face, key))) in self.places().into_iter().zip(self.faces.iter().zip(keys())).enumerate() {
            let near = self.near == Some(i);
            let cover = if face.chosen { 0.92 } else if near { 0.2 } else { 0.1 };
            p.fill(r, 6.0, WHITE, cover);
            let ink = if face.chosen { [0.0; 3] } else { WHITE };
            let key = print(key);
            let size = if key.starts_with("Pg") { 7.5 } else if key.chars().count() > 2 { 8.5 } else { 10.0 };
            p.write(key, style(size, 560.0, Align::Center), rect(r.x, r.y - 1.5, r.w, r.h), ink, if face.chosen { 0.95 } else { 0.8 });
            if let Some(c) = face.colour {
                p.fill(rect(r.x + 5.0, r.y + r.h - 4.6, r.w - 10.0, 2.0), 1.0, c.map(|v| v as f32 / 255.0), 1.0);
            }
            if face.changed {
                p.fill(rect(r.x + r.w - 6.5, r.y + 2.8, 3.6, 3.6), 1.8, armourless_glass::theme::BLUE, 1.0);
            }
            if near && self.by_keys {
                p.ring(r, 6.0, WHITE, 0.85);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(chosen: &[usize]) -> Board {
        let faces = keys().enumerate().map(|(i, _)| Face { chosen: chosen.contains(&i), ..Default::default() }).collect();
        let mut b = Board::new(faces);
        b.area = rect(0.0, 0.0, 324.0, TALL);
        b
    }

    #[test]
    fn every_key_has_a_place_inside() {
        let b = board(&[]);
        let all = b.places();
        assert_eq!((all.len(), keys().count()), (81, 81));
        for r in &all {
            assert!(r.x >= 0.0 && r.x + r.w <= 324.1 && r.y + r.h <= TALL + 0.1);
            assert_eq!(all.iter().filter(|o| o.touches(&r.grow(-0.1))).count(), 1);
        }
    }

    #[test]
    fn going_over_keys_takes_them_the_same_way() {
        let mut b = board(&[2]);
        let at = b.places().iter().map(Rect::center).collect::<Vec<_>>();
        assert_eq!(b.pointer(Pointer::Down(at[1])), Some(1));
        // The one that is chosen already stays that way.
        assert_eq!(b.pointer(Pointer::Move(at[2])), None);
        assert_eq!(b.pointer(Pointer::Move(at[3])), Some(3));
        b.pointer(Pointer::Up(at[3]));
        assert_eq!(b.pointer(Pointer::Move(at[4])), None);
    }

    #[test]
    fn arrows_reach_the_neighbours() {
        let mut b = board(&[]);
        b.go(1, 0);
        assert_eq!(b.near(), Some(0));
        b.go(1, 0);
        assert_eq!(b.near(), Some(1));
        b.go(0, 1);
        assert_eq!(b.near(), Some(14));
        b.go(-1, 0);
        b.go(-1, 0);
        assert_eq!(b.near(), Some(13), "stops at the edge");
    }
}
