//! Autotiling: tile types (walls, grass, sand...) whose tiles are picked by what's around them.
//!
//! A TileMap2D's `tiles` stay plain tile ids: a cell's type is the type its tile was given to.
//! So nothing is worked out while a game draws, and TILE, solid_tiles and the rest see ordinary
//! tiles. Changing cells (painting, SET_TERRAIN) picks the tiles again there and around.

use crate::tiles::Grid;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The neighbours of a cell: (column, row, bit). Sides first, clockwise from above, then corners.
pub const AROUND: [(i32, i32, u8); 8] = [(0, -1, 1), (1, 0, 2), (0, 1, 4), (-1, 0, 8), (1, -1, 16), (1, 1, 32), (-1, 1, 64), (-1, -1, 128)];

/// The cases of a type that looks at 4 sides, laid out as tilesets usually are (4 across, 4 down):
/// the sides where it goes on. A case's place here is its place in the picture.
pub const SIDES_4: [i16; 16] = [4, 6, 14, 12, 5, 7, 15, 13, 1, 3, 11, 9, 0, 2, 10, 8];

/// The same for 8 sides (12 across, 4 down; the first 4 columns are SIDES_4's; -1: not used).
#[rustfmt::skip]
pub const SIDES_8: [i16; 48] = [
    4, 6, 14, 12, 143,  46,  78,  31, 38, 111, 110,  76,
    5, 7, 15, 13,  39, 127, 239,  77, 55,  95,  -1, 207,
    1, 3, 11,  9,  23, 191, 223, 141, 63, 255, 175, 205,
    0, 2, 10,  8,  79,  27, 139,  47, 19, 155, 159, 137,
];

/// A corner only counts between two sides that go on (the 256 ways come down to 47).
pub fn tidy_mask(mask: u8, eight: bool) -> u8 {
    let mut m = mask & 15;
    if eight {
        for (corner, sides) in [(16, 1 | 2), (32, 2 | 4), (64, 4 | 8), (128, 8 | 1)] {
            if mask & corner != 0 && m & sides == sides {
                m |= corner;
            }
        }
    }
    m
}

/// Which tile each case shows, by the case's mask.
pub type Cases = BTreeMap<u8, i32>;

/// How a type meets another one it touches.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Touch {
    /// An edge, as against empty cells.
    #[default]
    Edge,
    /// They join: no edge.
    Join,
    /// Tiles of its own (grass going over into sand).
    Tiles(Cases),
}

/// A type of tile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Terrain {
    pub name: String,
    /// Looks at the corners too (8 sides, 47 cases), not only the 4 sides (16 cases).
    pub eight: bool,
    pub tiles: Cases,
    /// Other types by name; those not here are Edge.
    pub touch: BTreeMap<String, Touch>,
}

impl Terrain {
    /// The tile that stands for it: in the middle of a lot of it, or the nearest there is.
    pub fn icon(&self) -> Option<i32> {
        nearest(&self.tiles, if self.eight { 255 } else { 15 })
    }

    /// Every tile that is this type.
    pub fn ids(&self) -> impl Iterator<Item = i32> + '_ {
        let own = self.touch.values().filter_map(|t| if let Touch::Tiles(c) = t { Some(c) } else { None });
        self.tiles.values().chain(own.flat_map(|c| c.values())).copied()
    }
}

/// The case's tile, or that of the case most like it (sides matter more than corners; as
/// near, the one with more around it).
fn nearest(cases: &Cases, mask: u8) -> Option<i32> {
    if let Some(t) = cases.get(&mask) {
        return Some(*t);
    }
    let off = |m: u8| ((m ^ mask) & 15).count_ones() * 5 + ((m ^ mask) & 240).count_ones();
    cases.iter().min_by_key(|(m, _)| (off(**m), std::cmp::Reverse(**m))).map(|(_, t)| *t)
}

/// The cases for 4 sides out of those for 8 (each: the one with the most corners).
pub fn four_sides(cases: &Cases) -> Cases {
    let mut out = Cases::new();
    for (m, id) in cases.iter().rev() {
        out.entry(m & 15).or_insert(*id);
    }
    out
}

/// A map's types, as its `terrains` property says them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Terrains(pub Vec<Terrain>);

/// A type's name as it can be written: no commas, line breaks or =, which the text uses.
pub fn clean_name(name: &str) -> String {
    name.replace(['\n', '\r', ',', '=', '|'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Terrains {
    /// Reads the `terrains` text:
    /// ```text
    /// terrain=grass
    /// sides=8
    /// tiles=0:12,2:13
    /// touch sand=tiles 1:20,3:21
    /// touch wall=join
    /// ```
    pub fn parse(text: &str) -> Terrains {
        let cases = |s: &str| -> Cases {
            s.split(',').filter_map(|p| p.split_once(':')).filter_map(|(m, t)| Some((m.trim().parse().ok()?, t.trim().parse().ok().filter(|t| *t >= 0)?))).collect()
        };
        let mut out: Vec<Terrain> = Vec::new();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            if k == "terrain" {
                out.push(Terrain { name: clean_name(v), ..Default::default() });
                continue;
            }
            let Some(t) = out.last_mut() else { continue };
            match k {
                "sides" => t.eight = v == "8",
                "tiles" => t.tiles = cases(v),
                _ => {
                    if let Some(other) = k.strip_prefix("touch ") {
                        let how = match v.strip_prefix("tiles") {
                            Some(c) => Touch::Tiles(cases(c)),
                            None if v == "join" => Touch::Join,
                            None => Touch::Edge,
                        };
                        t.touch.insert(clean_name(other), how);
                    }
                }
            }
        }
        Terrains(out)
    }

    pub fn to_text(&self) -> String {
        let cases = |c: &Cases| c.iter().map(|(m, t)| format!("{}:{}", m, t)).collect::<Vec<_>>().join(",");
        let mut out = Vec::new();
        for t in &self.0 {
            out.push(format!("terrain={}", t.name));
            out.push(format!("sides={}", if t.eight { 8 } else { 4 }));
            if !t.tiles.is_empty() {
                out.push(format!("tiles={}", cases(&t.tiles)));
            }
            for (other, how) in &t.touch {
                match how {
                    Touch::Edge => {}
                    Touch::Join => out.push(format!("touch {}=join", other)),
                    Touch::Tiles(c) => out.push(format!("touch {}=tiles {}", other, cases(c)).trim_end().to_string()),
                }
            }
        }
        out.join("\n")
    }

    /// The types in use for a TileMap2D's `autotile`: "off" none, "simple" its first one looking
    /// at 4 sides and at nothing else, "complex" all of them.
    pub fn of(autotile: &str, terrains: &str) -> Terrains {
        match autotile {
            "complex" => Terrains::parse(terrains).tidied(),
            "simple" => {
                let mut t = Terrains::parse(terrains).0;
                t.truncate(1);
                for t in &mut t {
                    t.eight = false;
                    t.touch.clear();
                }
                Terrains(t).tidied()
            }
            _ => Terrains::default(),
        }
    }

    /// Types looking at 4 sides that were set up for 8: their cases for 4.
    fn tidied(mut self) -> Terrains {
        for t in self.0.iter_mut().filter(|t| !t.eight) {
            t.tiles = four_sides(&t.tiles);
            for h in t.touch.values_mut() {
                if let Touch::Tiles(c) = h {
                    *c = four_sides(c);
                }
            }
        }
        self
    }

    /// The types a TileMap2D uses.
    pub fn of_object(n: &crate::Object) -> Terrains {
        Terrains::of(n.text("autotile"), n.text("terrains"))
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.0.iter().position(|t| t.name.eq_ignore_ascii_case(name.trim()))
    }

    /// Which type each tile is (the first one, if several have it).
    pub fn kinds(&self) -> HashMap<i32, usize> {
        let mut out = HashMap::new();
        for (i, t) in self.0.iter().enumerate() {
            for id in t.ids() {
                out.entry(id).or_insert(i);
            }
        }
        out
    }

    /// The tile for a cell of type `me`, with what's around it (each neighbour's type, in AROUND's
    /// order). None: it has no tiles yet.
    pub fn tile(&self, me: usize, around: [Option<usize>; 8]) -> Option<i32> {
        let t = self.0.get(me)?;
        let how = |k: usize| self.0.get(k).and_then(|o| t.touch.get(&o.name));
        let n = if t.eight { 8 } else { 4 };
        let mut mask = 0;
        let mut own: Vec<(u32, &Cases, usize)> = Vec::new();
        for (i, k) in around.iter().enumerate().take(n) {
            let Some(k) = *k else { continue };
            match how(k) {
                _ if k == me => mask |= AROUND[i].2,
                Some(Touch::Join) => mask |= AROUND[i].2,
                Some(Touch::Tiles(c)) if !c.is_empty() => {
                    let weight = if i < 4 { 2 } else { 1 };
                    match own.iter_mut().find(|o| o.2 == k) {
                        Some(o) => o.0 += weight,
                        None => own.push((weight, c, k)),
                    }
                }
                _ => {}
            }
        }
        let mask = tidy_mask(mask, t.eight);
        // Touching several it has tiles for: those for the one it touches most (then the first).
        let own = own.into_iter().min_by_key(|(w, _, k)| (std::cmp::Reverse(*w), *k));
        match own {
            // (A corner of the other type past a side that isn't its own changes nothing.)
            Some((_, c, _)) if mask != if t.eight { 255 } else { 15 } => nearest(c, mask),
            _ => nearest(&t.tiles, mask),
        }
    }

    /// Picks the tiles again at `cells` (those that are a type).
    pub fn retile(&self, grid: &mut Grid, cells: impl IntoIterator<Item = (i32, i32)>) {
        let kinds = self.kinds();
        let kind = |g: &Grid, c: i32, r: i32| kinds.get(&g.get(c, r)).copied();
        // (Changing a tile never changes its cell's type, so the order doesn't matter.)
        for (c, r) in cells {
            let Some(me) = kind(grid, c, r) else { continue };
            let mut around = [None; 8];
            for (i, (dc, dr, _)) in AROUND.iter().enumerate() {
                around[i] = kind(grid, c + dc, r + dr);
            }
            if let Some(t) = self.tile(me, around).filter(|t| *t != grid.get(c, r)) {
                grid.set(c, r, t);
            }
        }
    }

    /// After cells were changed: picks the tiles again around them and in them. `keep`: a tile put
    /// there on purpose instead, which stays (also where it was put just before, next to these).
    pub fn changed(&self, grid: &mut Grid, cells: &[(i32, i32)], keep: Option<i32>) {
        if self.0.is_empty() || cells.is_empty() {
            return;
        }
        let own: HashSet<(i32, i32)> = cells.iter().copied().collect();
        let mut todo: HashSet<(i32, i32)> = cells.iter().flat_map(|(c, r)| AROUND.iter().map(move |(dc, dr, _)| (c + dc, r + dr))).filter(|c| !own.contains(c)).collect();
        match keep {
            None => todo.extend(own),
            Some(tile) => todo.retain(|(c, r)| grid.get(*c, *r) != tile),
        }
        self.retile(grid, todo);
    }

    /// The whole map picked again, after the types were changed from `old` to these: a cell stays
    /// the type it was, by name (`renamed`: old name, new name).
    pub fn retile_all(&self, grid: &mut Grid, old: &Terrains, renamed: Option<(&str, &str)>) {
        let was = old.kinds();
        let now: Vec<Option<i32>> = old
            .0
            .iter()
            .map(|t| {
                let name = renamed.filter(|r| r.0 == t.name).map_or(t.name.as_str(), |r| r.1);
                self.0.iter().find(|n| n.name == name).and_then(|n| n.icon())
            })
            .collect();
        let cells: Vec<(i32, i32, i32)> = grid.cells().collect();
        for (c, r, id) in &cells {
            if let Some(new) = was.get(id).and_then(|k| now[*k]) {
                grid.set(*c, *r, new);
            }
        }
        self.retile(grid, cells.into_iter().map(|(c, r, _)| (c, r)));
    }

    /// The cases of a type (`other`: against that type).
    pub fn cases(&self, terrain: usize, other: Option<&str>) -> Option<&Cases> {
        let t = self.0.get(terrain)?;
        match other {
            None => Some(&t.tiles),
            Some(o) => match t.touch.get(o) {
                Some(Touch::Tiles(c)) => Some(c),
                _ => None,
            },
        }
    }

    /// Clears a case (`four`: as seen with 4 sides).
    pub fn clear(&mut self, terrain: usize, other: Option<&str>, mask: u8, four: bool) {
        let Some(t) = self.0.get_mut(terrain) else { return };
        let c = match other {
            None => &mut t.tiles,
            Some(o) => match t.touch.get_mut(o) {
                Some(Touch::Tiles(c)) => c,
                _ => return,
            },
        };
        c.retain(|m, _| if four { m & 15 != mask } else { *m != mask });
    }

    /// Gives a tile to a case of a type (`other`: its tiles against that type), taking it from
    /// any other type that had it: a tile is one type's. `four`: the case as seen with 4 sides.
    pub fn assign(&mut self, terrain: usize, other: Option<&str>, mask: u8, four: bool, tile: i32) {
        // (A type set up for 8 sides keeps its corners while it's used with 4.)
        let mask = if four { self.cases(terrain, other).and_then(|c| c.keys().rev().find(|m| *m & 15 == mask).copied()).unwrap_or(mask) } else { mask };
        for (i, t) in self.0.iter_mut().enumerate() {
            if i != terrain {
                t.tiles.retain(|_, v| *v != tile);
                for h in t.touch.values_mut() {
                    if let Touch::Tiles(c) = h {
                        c.retain(|_, v| *v != tile);
                    }
                }
            }
        }
        let Some(t) = self.0.get_mut(terrain) else { return };
        match other {
            None => {
                t.tiles.insert(mask, tile);
            }
            Some(o) => {
                if let Touch::Tiles(c) = t.touch.entry(o.to_string()).and_modify(|h| if !matches!(h, Touch::Tiles(_)) { *h = Touch::Tiles(Cases::new()) }).or_insert(Touch::Tiles(Cases::new())) {
                    c.insert(mask, tile);
                }
            }
        }
    }

    /// A new name for a type, wherever it's named.
    pub fn rename(&mut self, terrain: usize, name: &str) -> bool {
        let name = clean_name(name);
        let Some(old) = self.0.get(terrain).map(|t| t.name.clone()) else { return false };
        if name.is_empty() || self.find(&name).is_some_and(|i| i != terrain) {
            return false;
        }
        self.0[terrain].name = name.clone();
        for t in &mut self.0 {
            if let Some(h) = t.touch.remove(&old) {
                t.touch.insert(name.clone(), h);
            }
        }
        true
    }

    /// Takes a type away (its cells keep their tiles).
    pub fn remove(&mut self, terrain: usize) {
        if terrain < self.0.len() {
            let name = self.0.remove(terrain).name;
            for t in &mut self.0 {
                t.touch.remove(&name);
            }
        }
    }
}

/// The cells where two maps differ.
pub fn differing(a: &Grid, b: &Grid) -> Vec<(i32, i32)> {
    let (x, y) = (a.bounds(), b.bounds());
    let mut out = Vec::new();
    for r in x.1.min(y.1)..x.3.max(y.3) {
        for c in x.0.min(y.0)..x.2.max(y.2) {
            if a.get(c, r) != b.get(c, r) {
                out.push((c, r));
            }
        }
    }
    out
}

/// Like tiles::solid_set for a TileMap2D's list of tiles (`solid_tiles`, `one_way_tiles`...),
/// where a type's name stands for all its tiles: "walls, 40-42".
pub fn tile_list(n: &crate::Object, prop: &str) -> Option<Vec<i32>> {
    let text = n.text(prop);
    if !text.contains(|c: char| c.is_alphabetic()) {
        return crate::tiles::solid_set(text);
    }
    let types = Terrains::parse(n.text("terrains"));
    let mut out = Vec::new();
    for part in text.split(',') {
        match types.find(part) {
            Some(i) => out.extend(types.0[i].ids()),
            None => out.extend(crate::tiles::solid_set(part).unwrap_or_default()),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiles::parse;

    /// A type whose tiles are its cases' masks plus `from`.
    fn terrain(name: &str, eight: bool, from: i32) -> Terrain {
        let cases = if eight { &SIDES_8[..] } else { &SIDES_4[..] };
        Terrain { name: name.into(), eight, tiles: cases.iter().filter(|m| **m >= 0).map(|m| (*m as u8, *m as i32 + from)).collect(), ..Default::default() }
    }

    #[test]
    fn the_cases_are_all_there() {
        let all = |eight| (0..=255u8).map(|m| tidy_mask(m, eight)).collect::<HashSet<_>>();
        for (list, eight, n) in [(&SIDES_4[..], false, 16), (&SIDES_8[..], true, 47)] {
            let have: Vec<u8> = list.iter().filter(|m| **m >= 0).map(|m| *m as u8).collect();
            assert_eq!(have.len(), n);
            assert_eq!(have.into_iter().collect::<HashSet<_>>(), all(eight));
        }
        for (i, m) in SIDES_4.iter().enumerate() {
            assert_eq!(SIDES_8[i / 4 * 12 + i % 4], *m, "the 4 sides are the 8 sides' first columns");
        }
    }

    #[test]
    fn tiles_follow_their_sides_and_corners() {
        // A 3 by 3 block with 4 sides, then with 8 and its corner cut out.
        let four = Terrains(vec![terrain("wall", false, 0)]);
        let mut g = parse("15,15,15\n15,15,15\n15,15,15");
        four.retile_all(&mut g, &four, None);
        assert_eq!(g.to_text(), "6,14,12\n7,15,13\n3,11,9");
        let eight = Terrains(vec![terrain("wall", true, 0)]);
        eight.retile_all(&mut g, &four, None);
        assert_eq!(g.to_text(), "38,110,76\n55,255,205\n19,155,137");
        let before = g.clone();
        g.set(0, 0, -1);
        let cells = differing(&before, &g);
        eight.changed(&mut g, &cells, None);
        assert_eq!(g.to_text(), "-1,38,76\n38,127,205\n19,155,137");
        // Only what's around a change is touched, and putting it back gives the same map.
        g.set(0, 0, 255);
        eight.changed(&mut g, &[(0, 0)], None);
        assert_eq!(g, before);
        // A tile put there on purpose stays; what's around it follows.
        g.set(1, 1, 0);
        eight.changed(&mut g, &[(1, 1)], Some(0));
        g.set(2, 1, 0);
        eight.changed(&mut g, &[(2, 1)], Some(0));
        assert_eq!((g.get(1, 1), g.get(2, 1)), (0, 0));
    }

    #[test]
    fn missing_tiles_use_the_nearest() {
        let mut t = terrain("wall", true, 0);
        t.tiles.retain(|m, _| [0, 15, 255].contains(m));
        assert_eq!(t.icon(), Some(255));
        let ts = Terrains(vec![t]);
        let s = Some(0);
        assert_eq!(ts.tile(0, [s, s, s, s, None, None, s, s]), Some(255), "two corners off either way: the fuller one");
        assert_eq!(ts.tile(0, [s, s, s, s, None, None, None, s]), Some(15));
        assert_eq!(ts.tile(0, [s, s, s, None, s, s, s, s]), Some(255), "a side off");
        assert_eq!(Terrains(vec![Terrain::default()]).tile(0, [None; 8]), None);
    }

    #[test]
    fn types_meet_as_they_were_told() {
        let (mut grass, mut sand) = (terrain("grass", false, 100), terrain("sand", false, 200));
        // As an edge at first.
        let map = "115,215,-1";
        let run = |ts: &Terrains, map: &str| {
            let mut g = parse(map);
            ts.retile_all(&mut g, ts, None);
            g.to_text()
        };
        assert_eq!(run(&Terrains(vec![grass.clone(), sand.clone()]), map), run(&Terrains::default(), "100,200,-1"));
        // Sand goes on under grass, grass has tiles for sand.
        sand.touch.insert("grass".into(), Touch::Join);
        grass.touch.insert("sand".into(), Touch::Tiles((0..15).map(|m| (m as u8, 300 + m)).collect()));
        let ts = Terrains(vec![grass, sand]);
        assert_eq!(run(&ts, "115,215"), "300,208");
        assert_eq!(run(&ts, "115,115,215"), "102,308,208", "only the one touching sand");
        // The text says it all.
        assert_eq!(Terrains::parse(&ts.to_text()), ts);
        // A new name keeps what meets what, and the cells.
        let mut new = ts.clone();
        assert!(new.rename(1, "beach, dry") && !new.rename(0, "Beach dry"));
        assert!(new.0[0].touch.contains_key("beach dry"));
        let mut g = parse("300,208");
        new.retile_all(&mut g, &ts, Some(("sand", "beach dry")));
        assert_eq!(g.to_text(), "300,208");
        // Simple: the first type alone, 4 sides.
        let simple = Terrains::of("simple", &Terrains(vec![terrain("a", true, 0), terrain("b", true, 500)]).to_text());
        assert_eq!((simple.0.len(), simple.0[0].eight, simple.0[0].tiles.len(), simple.0[0].icon()), (1, false, 16, Some(255)));
        assert_eq!(Terrains::of("off", &ts.to_text()).0.len(), 0);
    }

    #[test]
    fn a_tile_is_one_types_and_lists_take_names() {
        let mut ts = Terrains(vec![terrain("grass", false, 100), terrain("wall", false, 200)]);
        ts.assign(0, None, 3, true, 207);
        assert!(!ts.0[1].ids().any(|i| i == 207));
        ts.assign(0, Some("wall"), 1, true, 40);
        // Set up for 8 sides, used with 4: the fullest case is the one seen and changed.
        let mut both = Terrains(vec![terrain("wall", true, 0)]);
        both.assign(0, None, 15, true, 900);
        assert_eq!((both.0[0].tiles[&255], both.0[0].tiles[&15]), (900, 15));
        assert_eq!(Terrains::of("simple", &both.to_text()).0[0].tiles[&15], 900);
        both.clear(0, None, 15, true);
        assert_eq!(Terrains::of("simple", &both.to_text()).0[0].tiles.get(&15), None);
        assert_eq!(ts.kinds().get(&40), Some(&0));
        let mut n = crate::Object::new("Map", crate::ObjectKind::TileMap2D);
        n.props.insert("terrains".into(), crate::Variant::Text(ts.to_text()));
        for (text, has, not) in [("Wall, 7-9", vec![200, 215, 8], vec![100, 40]), ("1 2", vec![1, 2], vec![200]), ("nobody", vec![], vec![0, 200])] {
            n.props.insert("solid_tiles".into(), crate::Variant::Text(text.into()));
            let l = tile_list(&n, "solid_tiles").unwrap();
            assert!(has.iter().all(|i| l.contains(i)) && !not.iter().any(|i| l.contains(i)), "{} {:?}", text, l);
        }
        n.props.insert("solid_tiles".into(), crate::Variant::Text(String::new()));
        assert_eq!(tile_list(&n, "solid_tiles"), None, "empty: every tile");
    }
}
