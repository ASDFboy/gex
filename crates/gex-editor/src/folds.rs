//! Code folding in the script editor: a block in { } [ ] or ( ) that spans lines can be folded
//! to its first line. Which ones are folded is kept per script in the project's .gex/folds.ron,
//! so it lasts across closing the script, the project and GEX.
//!
//! Folded lines stay in the text (copying, undo, line numbers and breakpoints see them as
//! always); they're only drawn with no height. A fold follows its lines as text is added or
//! taken away above it, and opens when an edit reaches into the lines it hides.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use eframe::egui::{self, text::LayoutJob};

/// Blocks that can fold, as (first line, last line), 0-based: the first line opens a bracket
/// that the last line closes, with at least one line between them. Brackets in strings and
/// comments don't count (read as JLB reads them).
pub fn regions(text: &str) -> Vec<(usize, usize)> {
    let c: Vec<char> = text.chars().collect();
    let n = c.len();
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let mut open: Vec<(char, usize)> = Vec::new();
    let mut out = Vec::new();
    let mut line = 0;
    let mut i = 0;
    while i < n {
        let ch = c[i];
        if ch == '>' && at(i + 1) == '>' {
            if at(i + 2) == '>' {
                i += 3;
                while i < n && !(at(i) == '<' && at(i + 1) == '<' && at(i + 2) == '<') {
                    line += usize::from(c[i] == '\n');
                    i += 1;
                }
                i = (i + 3).min(n);
            } else {
                while i < n && c[i] != '\n' {
                    i += 1;
                }
            }
            continue;
        }
        match ch {
            '"' => {
                i += 1;
                while i < n && c[i] != '"' {
                    line += usize::from(c[i] == '\n');
                    i += 1;
                }
            }
            '\'' => {
                i += 1;
                while i < n && c[i] != '\'' {
                    if c[i] == '\\' {
                        i += 1;
                    }
                    if i < n {
                        line += usize::from(c[i] == '\n');
                    }
                    i += 1;
                }
            }
            '{' | '[' | '(' => open.push((ch, line)),
            '}' | ']' | ')' => {
                let want = match ch {
                    '}' => '{',
                    ']' => '[',
                    _ => '(',
                };
                // A stray closer is skipped; one that closes an inner bracket left open drops it.
                if let Some(p) = open.iter().rposition(|o| o.0 == want) {
                    let (_, from) = open[p];
                    open.truncate(p);
                    if line >= from + 2 {
                        out.push((from, line));
                    }
                }
            }
            '\n' => line += 1,
            _ => {}
        }
        i += 1;
    }
    // One per first line: the outermost (it hides the most).
    out.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    out.dedup_by_key(|r| r.0);
    out
}

/// How an edit changed the text: lines before `line` are untouched, `removed` old lines from it
/// became `added` new ones; and the old text's changed characters, `from..to`.
struct Edit {
    line: usize,
    removed: usize,
    added: usize,
    from: usize,
    to: usize,
}

fn edit(old: &str, new: &str) -> Edit {
    let a: Vec<char> = old.chars().collect();
    let b: Vec<char> = new.chars().collect();
    let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let room = a.len().min(b.len()) - pre;
    let suf = a.iter().rev().zip(b.iter().rev()).take(room).take_while(|(x, y)| x == y).count();
    let line = a[..pre].iter().filter(|x| **x == '\n').count();
    let removed = a[pre..a.len() - suf].iter().filter(|x| **x == '\n').count();
    let added = b[pre..b.len() - suf].iter().filter(|x| **x == '\n').count();
    Edit { line, removed, added, from: pre, to: a.len() - suf }
}

/// The character where each line starts.
fn line_starts(text: &str) -> Vec<usize> {
    let mut v = vec![0];
    for (i, ch) in text.chars().enumerate() {
        if ch == '\n' {
            v.push(i + 1);
        }
    }
    v
}

/// One script's folds.
#[derive(Default, Clone)]
pub struct Folds {
    /// The text the folds are for.
    base: String,
    regions: Vec<(usize, usize)>,
    /// First lines of the folded blocks.
    pub folded: BTreeSet<usize>,
}

impl Folds {
    fn new(text: &str, kept: &[(usize, String)]) -> Folds {
        let regions = regions(text);
        let lines: Vec<&str> = text.split('\n').collect();
        let mut folded = BTreeSet::new();
        // Each by its line; if that line's text changed outside GEX, the nearest block whose
        // first line reads the same.
        for (l, t) in kept {
            let same = |i: usize| lines.get(i).is_some_and(|x| x.trim() == t);
            let found = if same(*l) && regions.iter().any(|r| r.0 == *l) {
                Some(*l)
            } else {
                regions.iter().map(|r| r.0).filter(|i| same(*i)).min_by_key(|i| i.abs_diff(*l))
            };
            folded.extend(found);
        }
        Folds { base: text.to_string(), regions, folded }
    }

    /// Follows the text to `text`. True when the folds changed.
    fn update(&mut self, text: &str) -> bool {
        if self.base == text {
            return false;
        }
        let before = self.folded.clone();
        let starts = line_starts(&self.base);
        let e = edit(&self.base, text);
        let ends: HashMap<usize, usize> = self.regions.iter().copied().collect();
        let mut moved = BTreeSet::new();
        for &l in &self.folded {
            let Some(&end) = ends.get(&l) else { continue };
            // The hidden part: from the first line's line break to the end of the last hidden line.
            let (h0, h1) = (starts[l + 1] - 1, starts[end] - 1);
            if e.from <= h1 && e.to >= h0 {
                continue;
            }
            moved.insert(if l > e.line { (l + e.added).saturating_sub(e.removed) } else { l });
        }
        self.base = text.to_string();
        self.regions = regions(text);
        let starts_now: BTreeSet<usize> = self.regions.iter().map(|r| r.0).collect();
        self.folded = moved.intersection(&starts_now).copied().collect();
        self.folded != before
    }

    /// Made for this text (no edits since)?
    pub fn is_for(&self, text: &str) -> bool {
        self.base == text
    }

    /// Follows the text to `text` (a copy for drawing an edit made this frame).
    pub fn follow(&mut self, text: &str) {
        self.update(text);
    }

    /// The block starting on this line, if one can fold there.
    pub fn region_at(&self, line: usize) -> Option<(usize, usize)> {
        self.regions.iter().copied().find(|r| r.0 == line)
    }

    pub fn regions(&self) -> &[(usize, usize)] {
        &self.regions
    }

    /// The lines that aren't shown, as (first, last) ranges, in order and apart.
    pub fn hidden(&self) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for r in &self.regions {
            if !self.folded.contains(&r.0) {
                continue;
            }
            let (a, b) = (r.0 + 1, r.1 - 1);
            match out.last_mut() {
                // Inside a fold that's already hiding it.
                Some(last) if r.0 >= last.0 && r.0 <= last.1 => last.1 = last.1.max(b),
                _ => out.push((a, b)),
            }
        }
        out
    }

    /// Is this line hidden in a fold?
    #[cfg(test)]
    pub fn is_hidden(&self, line: usize) -> bool {
        self.hidden().iter().any(|h| line >= h.0 && line <= h.1)
    }

    /// Opens every fold hiding this line. True when one opened.
    pub fn reveal(&mut self, line: usize) -> bool {
        let opened: Vec<usize> = self.regions.iter().filter(|r| line > r.0 && line < r.1 && self.folded.contains(&r.0)).map(|r| r.0).collect();
        for l in &opened {
            self.folded.remove(l);
        }
        !opened.is_empty()
    }
}

fn file(dir: &Path) -> PathBuf {
    dir.join(".gex").join("folds.ron")
}

/// Every script's folds, for one project.
#[derive(Default)]
pub struct Mem {
    dir: Option<PathBuf>,
    /// As kept on disk: script → (first line, that line's text) per fold.
    kept: BTreeMap<String, Vec<(usize, String)>>,
    live: HashMap<String, Folds>,
    dirty: Option<f64>,
}

impl Mem {
    /// Loaded for this project (once).
    pub fn for_project(&mut self, dir: &Path) -> &mut Self {
        if self.dir.as_deref() != Some(dir) {
            self.save_now();
            let kept = gex_core::disk::read_to_string(file(dir)).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default();
            *self = Mem { dir: Some(dir.to_path_buf()), kept, live: HashMap::new(), dirty: None };
        }
        self
    }

    /// A script's folds, following its text as it is now.
    pub fn script(&mut self, res: &str, text: &str, now: f64) -> &mut Folds {
        if !self.live.contains_key(res) {
            let f = Folds::new(text, self.kept.get(res).map(|v| v.as_slice()).unwrap_or(&[]));
            self.live.insert(res.to_string(), f);
        }
        if self.live.get_mut(res).is_some_and(|f| f.update(text)) {
            self.changed(res, now);
        }
        self.live.get_mut(res).expect("just made")
    }

    /// Call after changing a script's `folded` by hand.
    pub fn changed(&mut self, res: &str, now: f64) {
        let Some(f) = self.live.get(res) else { return };
        let lines: Vec<&str> = f.base.split('\n').collect();
        let v: Vec<(usize, String)> = f.folded.iter().map(|l| (*l, lines.get(*l).map(|t| t.trim().to_string()).unwrap_or_default())).collect();
        if v.is_empty() {
            self.kept.remove(res);
        } else {
            self.kept.insert(res.to_string(), v);
        }
        self.dirty = Some(now);
    }

    /// Written a second after the last change.
    pub fn tick(&mut self, now: f64) {
        if self.dirty.is_some_and(|t| now - t > 1.0) {
            self.save_now();
        }
    }

    pub fn save_now(&mut self) {
        let (Some(dir), Some(_)) = (&self.dir, self.dirty) else { return };
        let f = file(dir);
        if let Some(d) = f.parent() {
            let _ = gex_core::disk::create_dir_all(d);
        }
        if let Ok(t) = ron::ser::to_string_pretty(&self.kept, Default::default()) {
            let _ = gex_core::disk::write(f, t);
        }
        self.dirty = None;
    }
}

impl Drop for Mem {
    fn drop(&mut self) {
        self.save_now();
    }
}

/// Hidden lines take no room: their text is cut out of the layout's sections into ones with
/// no height and no color.
pub fn hide(job: &mut LayoutJob, text: &str, hidden: &[(usize, usize)]) {
    if hidden.is_empty() {
        return;
    }
    // The bytes of each hidden range (its last line break included).
    let mut starts = vec![0usize];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let line_byte = |l: usize| starts.get(l).copied().unwrap_or(text.len());
    let cuts: Vec<(usize, usize)> = hidden.iter().map(|h| (line_byte(h.0), line_byte(h.1 + 1))).filter(|c| c.1 > c.0).collect();
    let mut sections = Vec::with_capacity(job.sections.len() + cuts.len() * 2);
    for s in std::mem::take(&mut job.sections) {
        let (a, b) = (s.byte_range.start.0, s.byte_range.end.0);
        let bi = egui::text::ByteIndex;
        let mut at = a;
        for &(c0, c1) in &cuts {
            if c1 <= at || c0 >= b {
                continue;
            }
            if c0 > at {
                sections.push(egui::text::LayoutSection { leading_space: 0.0, byte_range: bi(at)..bi(c0), format: s.format.clone() });
            }
            let end = c1.min(b);
            let mut f = s.format.clone();
            f.line_height = Some(0.0);
            f.color = egui::Color32::TRANSPARENT;
            f.background = egui::Color32::TRANSPARENT;
            f.underline = egui::Stroke::NONE;
            sections.push(egui::text::LayoutSection { leading_space: 0.0, byte_range: bi(at.max(c0))..bi(end), format: f });
            at = end;
        }
        if at < b {
            sections.push(egui::text::LayoutSection { leading_space: if at == a { s.leading_space } else { 0.0 }, byte_range: bi(at)..bi(b), format: s.format });
        }
    }
    job.sections = sections;
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "DEF a() {\n\tx = [\n\t\t1,\n\t\t2\n\t]\n}\ny = \"{\n\"\n>> {\nDEF b() { }\n";

    #[test]
    fn blocks_that_span_lines_fold() {
        assert_eq!(regions(S), vec![(0, 5), (1, 4)]);
        assert_eq!(regions("a = (1,\n2)\n"), vec![], "a block needs a line between its ends");
    }

    #[test]
    fn folds_follow_edits_and_open_when_touched() {
        let mut f = Folds::new(S, &[(1, "x = [".into())]);
        assert_eq!(f.folded.iter().copied().collect::<Vec<_>>(), vec![1]);
        assert_eq!(f.hidden(), vec![(2, 3)]);
        // A line added above: the fold moves down with its block.
        let t = format!("q = 1\n{}", S);
        assert!(f.update(&t));
        assert_eq!(f.folded.iter().copied().collect::<Vec<_>>(), vec![2]);
        // Typing at the start of the closing line keeps it folded.
        let t2 = t.replacen("\t]", "\t ]", 1);
        f.update(&t2);
        assert!(f.folded.contains(&2));
        // An edit in the hidden lines opens it.
        let t3 = t2.replacen("\t\t1,", "\t\t10,", 1);
        f.update(&t3);
        assert!(f.folded.is_empty());
    }

    #[test]
    fn folds_inside_folds_hide_once() {
        let mut f = Folds::new(S, &[(0, "DEF a() {".into()), (1, "x = [".into())]);
        assert_eq!(f.hidden(), vec![(1, 4)]);
        assert!(f.is_hidden(3));
        assert!(f.reveal(3));
        assert!(f.folded.is_empty());
    }

    #[test]
    fn hidden_lines_take_no_room() {
        let mut job = LayoutJob::simple(S.to_string(), egui::FontId::monospace(14.0), egui::Color32::WHITE, f32::INFINITY);
        hide(&mut job, S, &[(2, 3)]);
        let hidden: Vec<_> = job.sections.iter().filter(|s| s.format.line_height == Some(0.0)).map(|s| &S[s.byte_range.start.0..s.byte_range.end.0]).collect();
        assert_eq!(hidden.concat(), "\t\t1,\n\t\t2\n");
    }
}
