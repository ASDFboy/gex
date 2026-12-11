//! Tile grids and sprite-sheet animations, stored as plain text properties so they show
//! (and diff) nicely in blueprint files.

/// A TileMap2D's cells. `rows[0][0]` is cell (`col0`, `row0`): a map grows left of and above
/// its origin by moving those below 0. Stored as text, rows on lines ("0,1,1,-1\n2,2,2,2", -1 =
/// empty), with a first line "@col0,row0" only when the map reaches left of or above the origin
/// (so older maps read and write the same text).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    pub col0: i32,
    pub row0: i32,
    pub rows: Vec<Vec<i32>>,
}

/// The most columns and rows a tile map grows to, each way (a stray huge number would take all memory).
pub const MAX_CELLS: i32 = 8192;

impl Grid {
    pub fn get(&self, col: i32, row: i32) -> i32 {
        let (c, r) = (col - self.col0, row - self.row0);
        if c < 0 || r < 0 {
            return -1;
        }
        self.rows.get(r as usize).and_then(|l| l.get(c as usize)).copied().unwrap_or(-1)
    }

    /// Sets a cell, growing the grid as needed (left and up too). Cells further than
    /// MAX_CELLS from the origin are ignored.
    pub fn set(&mut self, col: i32, row: i32, id: i32) {
        if !(-MAX_CELLS..MAX_CELLS).contains(&col) || !(-MAX_CELLS..MAX_CELLS).contains(&row) {
            return;
        }
        if id < 0 && self.get(col, row) < 0 {
            return;
        }
        if row < self.row0 {
            let add = (self.row0 - row) as usize;
            self.rows.splice(0..0, std::iter::repeat_n(Vec::new(), add));
            self.row0 = row;
        }
        if col < self.col0 {
            let add = (self.col0 - col) as usize;
            for l in self.rows.iter_mut().filter(|l| !l.is_empty()) {
                l.splice(0..0, std::iter::repeat_n(-1, add));
            }
            self.col0 = col;
        }
        let (c, r) = ((col - self.col0) as usize, (row - self.row0) as usize);
        while self.rows.len() <= r {
            self.rows.push(Vec::new());
        }
        let line = &mut self.rows[r];
        while line.len() <= c {
            line.push(-1);
        }
        line[c] = id;
        if id < 0 {
            self.tidy();
        }
    }

    /// Drops empty rows and columns left of and above the origin (an erased edge shrinks back).
    fn tidy(&mut self) {
        while self.row0 < 0 && self.rows.first().is_some_and(|l| l.iter().all(|t| *t < 0)) {
            self.rows.remove(0);
            self.row0 += 1;
        }
        while self.col0 < 0 && self.rows.iter().all(|l| l.first().is_none_or(|t| *t < 0)) {
            for l in self.rows.iter_mut().filter(|l| !l.is_empty()) {
                l.remove(0);
            }
            self.col0 += 1;
        }
        if self.rows.iter().all(|l| l.is_empty()) {
            self.rows.clear();
            self.col0 = self.col0.max(0);
            self.row0 = self.row0.max(0);
        }
    }

    /// Sets every cell from (c0, r0) to (c1, r1), both included, either way round.
    pub fn fill_rect(&mut self, c0: i32, r0: i32, c1: i32, r1: i32, id: i32) {
        for r in r0.min(r1)..=r0.max(r1) {
            for c in c0.min(c1)..=c0.max(c1) {
                self.set(c, r, id);
            }
        }
    }

    /// Sets every cell on the straight line from (c0, r0) to (c1, r1), both ends included (a
    /// pen stroke between two pointer positions, so a fast move leaves no gaps). Whether any
    /// cell changed.
    pub fn line(&mut self, c0: i32, r0: i32, c1: i32, r1: i32, id: i32) -> bool {
        let (dc, dr) = ((c1 - c0).abs(), -(r1 - r0).abs());
        let (sc, sr) = (if c0 < c1 { 1 } else { -1 }, if r0 < r1 { 1 } else { -1 });
        let (mut c, mut r, mut err, mut changed) = (c0, r0, dc + dr, false);
        loop {
            if self.get(c, r) != id {
                self.set(c, r, id);
                changed = true;
            }
            if c == c1 && r == r1 {
                return changed;
            }
            let e2 = 2 * err;
            if e2 >= dr {
                err += dr;
                c += sc;
            }
            if e2 <= dc {
                err += dc;
                r += sr;
            }
        }
    }

    /// Bucket fill: the cells joined (side by side) to (col, row) that hold the same tile become
    /// `id`. Empty cells spread only within the grid's own bounds (an empty map fills one
    /// cell), and at most `limit` cells change. How many changed.
    pub fn flood(&mut self, col: i32, row: i32, id: i32, limit: usize) -> usize {
        let from = self.get(col, row);
        if from == id {
            return 0;
        }
        let (c0, r0, c1, r1) = self.bounds();
        let inside = |c: i32, r: i32| from >= 0 || (c >= c0 && r >= r0 && c < c1 && r < r1);
        let mut todo = vec![(col, row)];
        let mut done = 0;
        while let Some((c, r)) = todo.pop() {
            if done >= limit || self.get(c, r) != from || (done > 0 && !inside(c, r)) {
                continue;
            }
            self.set(c, r, id);
            done += 1;
            todo.extend([(c + 1, r), (c - 1, r), (c, r + 1), (c, r - 1)]);
        }
        done
    }

    /// Every filled cell: (col, row, tile id).
    pub fn cells(&self) -> impl Iterator<Item = (i32, i32, i32)> + '_ {
        self.rows.iter().enumerate().flat_map(move |(r, l)| l.iter().enumerate().filter(|(_, t)| **t >= 0).map(move |(c, t)| (c as i32 + self.col0, r as i32 + self.row0, *t)))
    }

    /// The cells the grid covers: first column and row, and one past the last.
    pub fn bounds(&self) -> (i32, i32, i32, i32) {
        let cols = self.rows.iter().map(|r| r.len()).max().unwrap_or(0) as i32;
        (self.col0, self.row0, self.col0 + cols, self.row0 + self.rows.len() as i32)
    }

    pub fn to_text(&self) -> String {
        let mut rows: Vec<String> = self.rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(",")).collect();
        while rows.last().is_some_and(|r| r.split(',').all(|c| c == "-1" || c.is_empty())) {
            rows.pop();
        }
        let body = rows.join("\n");
        if (self.col0, self.row0) == (0, 0) || body.is_empty() {
            body
        } else {
            format!("@{},{}\n{body}", self.col0, self.row0)
        }
    }
}

/// Reads a TileMap2D's `tiles` text. Blank or "." cells are empty; "|" also ends a row.
pub fn parse(text: &str) -> Grid {
    // (Leading blank lines are empty rows: only an "@" header line is taken off.)
    let (mut col0, mut row0, mut text) = (0, 0, text);
    if let Some(rest) = text.trim_start_matches([' ', '\t']).strip_prefix('@') {
        let (head, body) = rest.split_once(['\n', '|']).unwrap_or((rest, ""));
        let mut it = head.split(',').map(|v| v.trim().parse::<i32>().unwrap_or(0).clamp(-MAX_CELLS, 0));
        col0 = it.next().unwrap_or(0);
        row0 = it.next().unwrap_or(0);
        text = body;
    }
    let rows = text
        .split(['\n', '|'])
        .map(|row| {
            let row = row.trim();
            if row.is_empty() {
                return Vec::new();
            }
            row.split([',', ' ']).filter(|c| !c.is_empty()).map(|c| c.trim().parse::<i32>().unwrap_or(-1)).collect()
        })
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .skip_while(|r| r.is_empty())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Grid { col0, row0, rows }
}

/// Which tile ids are solid: "" = every tile; else "1,2,5-9".
pub fn solid_set(spec: &str) -> Option<Vec<i32>> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for part in spec.split([',', ' ']).filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => {
                if let (Ok(a), Ok(b)) = (a.trim().parse::<i32>(), b.trim().parse::<i32>()) {
                    out.extend(a.min(b)..=a.max(b));
                }
            }
            None => {
                if let Ok(v) = part.parse() {
                    out.push(v);
                }
            }
        }
    }
    Some(out)
}

/// The frames of a named animation in "idle=0; walk=1-4; jump=5,6,7".
pub fn animation_frames(spec: &str, name: &str) -> Option<Vec<u32>> {
    for part in spec.split([';', '\n']) {
        let Some((n, frames)) = part.split_once('=') else { continue };
        if n.trim() != name {
            continue;
        }
        let ids = solid_set(frames)?;
        return Some(ids.into_iter().filter(|f| *f >= 0).map(|f| f as u32).collect());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grids_and_animations() {
        let mut g = parse("0,1,-1\n\n2, 3\n");
        assert_eq!(g.rows, vec![vec![0, 1, -1], vec![], vec![2, 3]]);
        g.set(4, 3, 7);
        assert_eq!(g.get(4, 3), 7);
        assert_eq!(g.get(9, 9), -1);
        assert_eq!(parse(&g.to_text()), g);
        assert_eq!(animation_frames("idle=0; walk=1-4; jump = 5,7", "walk"), Some(vec![1, 2, 3, 4]));
        assert_eq!(animation_frames("idle=0", "run"), None);
        assert_eq!(solid_set(""), None);
        assert_eq!(solid_set("1, 3-4"), Some(vec![1, 3, 4]));
    }

    #[test]
    fn tiles_go_left_of_and_above_the_origin() {
        // An old map reads and writes the same text (blank rows at the top too).
        assert_eq!(parse("1,2\n3").to_text(), "1,2\n3");
        assert_eq!(parse("\n\n5").get(0, 2), 5);
        let mut g = parse("1,2\n3");
        g.set(-2, -1, 5);
        assert_eq!((g.col0, g.row0), (-2, -1));
        assert_eq!(g.get(-2, -1), 5);
        assert_eq!(g.get(0, 0), 1);
        assert_eq!(g.get(1, 0), 2);
        assert_eq!(g.get(0, 1), 3);
        assert_eq!(g.to_text(), "@-2,-1\n5\n-1,-1,1,2\n-1,-1,3");
        assert_eq!(parse(&g.to_text()), g);
        let mut cells: Vec<_> = g.cells().collect();
        cells.sort();
        assert_eq!(cells, vec![(-2, -1, 5), (0, 0, 1), (0, 1, 3), (1, 0, 2)]);
        assert_eq!(g.bounds(), (-2, -1, 2, 2));
        // A pen stroke between two far-apart pointer positions leaves no gaps.
        let mut l = Grid::default();
        assert!(l.line(0, 0, 5, 2, 1));
        assert_eq!(l.to_text(), "1,1\n-1,-1,1,1\n-1,-1,-1,-1,1,1");
        assert!(!l.line(0, 0, 0, 0, 1), "nothing new");
        // A box of tiles, and a bucket fill of what's joined.
        let mut f = parse("1,1,2\n1,2,2");
        f.flood(0, 0, 5, 100);
        assert_eq!(f.to_text(), "5,5,2\n5,2,2");
        // Empty cells fill within the map's bounds only.
        assert_eq!(parse("1,-1\n-1,-1").flood(1, 1, 3, 100), 3);
        assert_eq!(Grid::default().flood(4, 4, 3, 100), 1);
        let mut b = Grid::default();
        b.fill_rect(1, 1, -1, 0, 7);
        assert_eq!(b.to_text(), "@-1,0\n7,7,7\n7,7,7");
        // Erasing it shrinks the map back to the old text.
        g.set(-2, -1, -1);
        assert_eq!(g.to_text(), "1,2\n3");
    }
}
