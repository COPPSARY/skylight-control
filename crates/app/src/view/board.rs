//! The keys of a keyboard, to choose some of them. Going over more with the button down takes them along.
use control_glass::controls::Pointer;
use control_glass::paint::{rect, WHITE};
use control_glass::text::{style, Align};
use control_glass::{Painter, Rect};

const ROWS: [&str; 6] = [
    "Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12",
    "` 1 2 3 4 5 6 7 8 9 0 - = Bksp Ins",
    "Tab Q W E R T Y U I O P [ ] \\ Del",
    "Caps A S D F G H J K L ; ' Enter PgUp",
    "Shift Z X C V B N M , . / RShift \u{2191} PgDn",
    "Ctrl Win Alt Space RAlt Fn RCtrl \u{2190} \u{2193} \u{2192}",
];
const GAP: f32 = 3.0;
/// How many keys fit next to each other before they get too small to read.
const MOST: f32 = 17.0;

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
        "RWin" => "Win",
        "PgUp" => "Pg\u{2191}",
        "PgDn" => "Pg\u{2193}",
        "Volume up" => "Vol+",
        "Volume down" => "Vol\u{2212}",
        "Play / pause" => "Play",
        "Next track" => "Next",
        "Previous track" => "Prev",
        "Screen brighter" => "Bri+",
        "Screen darker" => "Bri\u{2212}",
        "Calculator" => "Calc",
        "PrtSc" => "Prt",
        "ScrLk" => "Scr",
        "NumLk" => "Num",
        "Pause" => "Brk",
        "Nothing" => "\u{2013}",
        "Same as the layer below" => "",
        // Only a number: the keyboard has it from elsewhere.
        key if key.starts_with("0x") => "\u{b7}\u{b7}\u{b7}",
        key => key.strip_prefix("Num ").or(key.strip_prefix("Hold for layer ")).unwrap_or(key),
    }
}

/// Where the keys of the usual one are, all rows as long as the longest.
pub fn usual() -> Vec<Rect> {
    let mut all = vec![];
    for (n, row) in ROWS.iter().enumerate() {
        let unit = 16.0 / row.split(' ').map(wide).sum::<f32>();
        let mut x = 0.0;
        for key in row.split(' ') {
            let w = wide(key) * unit;
            all.push(rect(x, n as f32, w, 1.0));
            x += w;
        }
    }
    all
}
/// From eighths of a key. What does not fit next to the others goes below, such as the numbers.
pub fn placed(keys: &[[u16; 4]]) -> Vec<Rect> {
    let mut all: Vec<Rect> = keys.iter().map(|k| k.map(|v| v as f32 / 8.0)).map(|[x, y, w, h]| rect(x, y, w, h)).collect();
    let mut some: Vec<usize> = (0..all.len()).collect();
    loop {
        let end = some.iter().map(|i| all[*i].x + all[*i].w).fold(0.0, f32::max);
        if end <= MOST {
            return all;
        }
        // As far right as nothing is cut through, at best where there is a gap anyway.
        let free = |x: f32, gap: f32| some.iter().all(|i| all[*i].x >= x - 0.01 || all[*i].x + all[*i].w <= x + 0.01 - gap);
        let last = |gap| some.iter().map(|i| all[*i].x).filter(|x| (4.0..=MOST).contains(x) && free(*x, gap)).fold(0.0, f32::max);
        let cut = if last(0.2) > 0.0 { last(0.2) } else { last(0.0) };
        if cut == 0.0 {
            return all;
        }
        let low = some.iter().map(|i| all[*i].y + all[*i].h).fold(0.0, f32::max) + 0.4;
        some.retain(|i| all[*i].x >= cut - 0.01);
        let top = some.iter().map(|i| all[*i].y).fold(f32::MAX, f32::min);
        for i in &some {
            (all[*i].x, all[*i].y) = (all[*i].x - cut, all[*i].y - top + low);
        }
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
    pub label: String,
    pub chosen: bool,
    /// Does something else than what is printed on it.
    pub changed: bool,
    pub colour: Option<[u8; 3]>,
}

pub struct Board {
    pub area: Rect,
    faces: Vec<Face>,
    keys: Vec<Rect>,
    /// Whether keys the pointer goes over are chosen or let go.
    held: Option<bool>,
    near: Option<usize>,
    /// The keyboard of the user is on it, not the pointer.
    by_keys: bool,
    stale: bool,
}

impl Board {
    pub fn new(faces: Vec<Face>, keys: Vec<Rect>) -> Self {
        Self { area: Rect::default(), faces, keys, held: None, near: None, by_keys: false, stale: false }
    }
    pub fn after(&mut self, old: Self) {
        self.stale = old.stale || old.faces != self.faces;
        if old.keys.len() != self.keys.len() {
            return;
        }
        (self.held, self.near, self.by_keys) = (old.held, old.near, old.by_keys);
    }

    /// One key and the gap after it. Few keys do not get bigger than fingers.
    fn unit(&self, wide: f32) -> (f32, f32) {
        let end = self.keys.iter().map(|k| k.x + k.w).fold(1.0, f32::max);
        let unit = ((wide + GAP) / end).min(40.0);
        (unit, (unit * 1.32).min(36.0))
    }
    pub fn tall(&self, wide: f32) -> f32 {
        self.keys.iter().map(|k| k.y + k.h).fold(0.0, f32::max) * self.unit(wide).1 - GAP
    }
    fn places(&self) -> Vec<Rect> {
        let (across, down) = self.unit(self.area.w);
        let place = |k: &Rect| rect(self.area.x + k.x * across, self.area.y + k.y * down, k.w * across - GAP, k.h * down - GAP);
        self.keys.iter().map(place).collect()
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
        for (i, (r, face)) in self.places().into_iter().zip(&self.faces).enumerate() {
            let near = self.near == Some(i);
            let cover = if face.chosen { 0.92 } else if near { 0.2 } else { 0.1 };
            p.fill(r, 6.0, WHITE, cover);
            let ink = if face.chosen { [0.0; 3] } else { WHITE };
            let key = print(&face.label);
            let long = key.chars().count().max(1) as f32;
            let size = if long > 2.0 { ((r.w - 2.0) / long * 1.5).clamp(5.0, 8.5) } else { 10.0 };
            p.write(key, style(size, 560.0, Align::Center), rect(r.x, r.y - 1.5, r.w, r.h), ink, if face.chosen { 0.95 } else { 0.8 });
            if let Some(c) = face.colour {
                p.fill(rect(r.x + 5.0, r.y + r.h - 4.6, r.w - 10.0, 2.0), 1.0, c.map(|v| v as f32 / 255.0), 1.0);
            }
            if face.changed {
                p.fill(rect(r.x + r.w - 6.5, r.y + 2.8, 3.6, 3.6), 1.8, control_glass::theme::BLUE, 1.0);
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
        let faces = keys().enumerate().map(|(i, k)| Face { label: k.into(), chosen: chosen.contains(&i), ..Default::default() }).collect();
        let mut b = Board::new(faces, usual());
        b.area = rect(0.0, 0.0, 324.0, b.tall(324.0));
        b
    }

    #[test]
    fn every_key_has_a_place_inside() {
        let b = board(&[]);
        let all = b.places();
        assert_eq!((all.len(), keys().count()), (81, 81));
        for r in &all {
            assert!(r.x >= 0.0 && r.x + r.w <= 324.1 && r.y + r.h <= b.area.h + 0.1);
            assert_eq!(all.iter().filter(|o| o.touches(&r.grow(-0.1))).count(), 1);
        }
    }

    #[test]
    fn a_wide_one_continues_below() {
        // Fifteen, three more after a gap, and four numbers.
        let row: Vec<_> = (0..15).map(|i| i * 8).chain([122, 130, 138]).chain([148, 156, 164, 172]).map(|x| [x, 0, 8, 8]).collect();
        let all = placed(&row);
        assert!(all.iter().all(|r| r.x + r.w <= MOST));
        assert_eq!((all[14].y, all[15].y, all[21].y), (0.0, 1.4, 1.4));
        assert_eq!(all[15].x, 0.0);
        for r in &all {
            assert_eq!(all.iter().filter(|o| o.touches(&r.grow(-0.1))).count(), 1);
        }
        assert!(placed(&[]).is_empty());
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
