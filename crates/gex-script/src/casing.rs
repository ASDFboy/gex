//! Built-in names in any case: in GEX, `print(x)`, `if lives == 0 { ... }` and `move(self, 1, 0)`
//! work like their capital forms. JLB itself only knows the capital forms, so scripts are read
//! through `source`, which turns built-in names written in small letters into capitals before
//! JLB sees them (same length, so lines and columns stay where they are).
//!
//! A script's own names win: a variable, function or input called `move` stays `move`. So do the
//! names of the scripts it shares names with through IMPORT (either way: the files it imports,
//! and the ones that import it), since they run as one: a `def play()` in game.jlb is called as
//! `play()` from a file game.jlb imports.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;

/// Is `upper` (in capitals) a name JLB or GEX knows: a keyword, a built-in, a word operator
/// (AND, OR...), or a GEX command?
pub fn is_builtin(upper: &str) -> bool {
    jlb::lexer::find_word(upper).is_some() || jlb::lexer::word_op(upper).is_some() || crate::commands::COMMANDS.iter().any(|c| c.0 == upper)
}

/// A script as JLB reads it: a neoScript turned into JLB, then built-in names in small letters
/// made capitals.
pub fn source(path: &str, text: String) -> String {
    // (Other files read the same way, like a game's data, stay exactly as they are.)
    if !gex_core::neo::is_script(path) {
        return text;
    }
    let src = gex_core::neo::source(path, text);
    if let Some(names) = group_names(Path::new(path), &src) {
        return upper_with(&src, |w| names.contains(w));
    }
    let linked = linked_names(Path::new(path), &src);
    upper_builtins_with(&src, &linked)
}

/// What GEX keeps of a script file for its IMPORT group: its own names and the files it imports.
#[derive(Clone)]
struct FileNames {
    own: HashSet<String>,
    imports: Vec<PathBuf>,
}

/// Scripts already looked at, by file (with when they last changed), so loading a game's
/// scripts reads each file once.
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
type Seen = HashMap<PathBuf, (u64, u64, FileNames)>;

fn text_hash(t: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

/// `a/./b/../c` as `a/c` (without asking the disk: a browser has none to ask).
fn tidy(p: &Path) -> PathBuf {
    // (Windows' full paths, which IMPORT asks for, start with `\\?\`: the same file as without
    // it. As another file, every script of the project was read and looked at a second time.)
    let p = &plain(p);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// `\\?\C:\game\a.jlb` as `C:\game\a.jlb`, `\\?\UNC\pc\game` as `\\pc\game`.
fn plain(p: &Path) -> std::borrow::Cow<'_, Path> {
    let Some(rest) = p.to_str().and_then(|t| t.strip_prefix(r"\\?\")) else { return p.into() };
    match rest.strip_prefix(r"UNC\") {
        Some(share) => PathBuf::from(format!(r"\\{share}")).into(),
        None if rest.as_bytes().get(1) == Some(&b':') => Path::new(rest).into(),
        None => p.into(),
    }
}

/// The project folder a script is in (where project.jproj is), else the script's own folder.
fn project_root(file: &Path) -> PathBuf {
    let dir = file.parent().unwrap_or(Path::new(""));
    dir.ancestors().find(|d| gex_core::fs::is_file(d.join(gex_core::project::PROJECT_FILE))).unwrap_or(dir).to_path_buf()
}

/// The files a script IMPORTs (`IMPORT "x.jlb"` from its own folder, `"res://..."` from the
/// project's), as paths.
fn imports_of(src: &str, file: &Path, root: &Path) -> Vec<PathBuf> {
    files_after(&["IMPORT"], src, file, root)
}

/// Does running `script` run `file` too: does it IMPORT or LOAD it, itself or through the files
/// it takes in?
pub fn takes_in(script: &Path, file: &Path) -> bool {
    let (root, file) = (project_root(script), tidy(file));
    let mut seen = HashSet::new();
    let mut todo = vec![tidy(script)];
    while let Some(f) = todo.pop() {
        let Ok(text) = gex_core::fs::read_to_string(&f) else { continue };
        let src = gex_core::neo::source(&f.to_string_lossy(), text);
        for next in files_after(&["IMPORT", "LOAD"], &src, &f, &root) {
            if next == file {
                return true;
            }
            if seen.insert(next.clone()) {
                todo.push(next);
            }
        }
    }
    false
}

/// The files named after these words.
fn files_after(which: &[&str], src: &str, file: &Path, root: &Path) -> Vec<PathBuf> {
    let c: Vec<char> = jlb::lexer::chars_of(src);
    let dir = file.parent().unwrap_or(Path::new(""));
    let mut out = Vec::new();
    for w in words(&c) {
        let word = c[w.0..w.1].iter().collect::<String>();
        if !which.iter().any(|k| word.eq_ignore_ascii_case(k)) {
            continue;
        }
        let q = next_index(&c, w.1);
        if c.get(q) != Some(&'"') {
            continue;
        }
        let name: String = c[q + 1..].iter().take_while(|ch| **ch != '"' && **ch != '\n').collect();
        out.push(tidy(&match name.strip_prefix("res://") {
            Some(rest) => root.join(rest),
            None => dir.join(&name),
        }));
    }
    out
}

fn file_names(src: &str, file: &Path, root: &Path) -> FileNames {
    FileNames { own: own_names(src), imports: imports_of(src, file, root) }
}

/// Whether a file changed: when it last changed and its size, or (in a browser, which can't say
/// when) its text, as one number; with the text, if it had to be read for that.
fn stamp(file: &Path) -> Option<(u64, Option<String>)> {
    use std::hash::{Hash, Hasher};
    let m = gex_core::fs::metadata(file).ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let text = match m.modified {
        Some(t) => {
            (t, m.len).hash(&mut h);
            None
        }
        None => {
            let t = gex_core::fs::read_to_string(file).ok()?;
            t.hash(&mut h);
            Some(t)
        }
    };
    Some((h.finish(), text))
}

/// A script file's names, read through the cache.
fn names_on_disk(file: &Path, root: &Path, seen: &mut Seen, st: Option<(u64, Option<String>)>) -> Option<FileNames> {
    let (stamp, text) = st.or_else(|| stamp(file))?;
    if let Some((s, _, f)) = seen.get(file) {
        if *s == stamp {
            return Some(f.clone());
        }
    }
    let text = match text {
        Some(t) => t,
        None => gex_core::fs::read_to_string(file).ok()?,
    };
    let text = gex_core::neo::source(&file.to_string_lossy(), text);
    let f = file_names(&text, file, root);
    seen.insert(file.to_path_buf(), (stamp, text_hash(&text), f.clone()));
    Some(f)
}

/// The last answer of `linked_names` for each file: (what it was worked out from, files outside
/// the project it came from with their stamps, the names). Loading a game asks once per script
/// file, and every answer stays the same until a script changes.
type Answer = (u64, Vec<(PathBuf, u64)>, HashSet<String>);
static ANSWERS: Mutex<Option<HashMap<PathBuf, Answer>>> = Mutex::new(None);

/// The scripts in a folder and the folders in it (skipping hidden ones, like .git).
fn scripts_in(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    let Ok(entries) = gex_core::fs::read_dir(dir) else { return };
    for e in entries {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if e.is_dir() {
            if depth < 16 {
                scripts_in(&p, out, depth + 1);
            }
        } else if gex_core::neo::is_script(&p.to_string_lossy()) {
            out.push(tidy(&p));
        }
    }
}

/// The own names of the other scripts `file` (whose text is `src`) shares names with through
/// IMPORT: the files it imports, the ones that import it, and so on along both ways.
pub fn linked_names(file: &Path, src: &str) -> HashSet<String> {
    if file.as_os_str().is_empty() || file.to_string_lossy().starts_with("res://") {
        return HashSet::new();
    }
    let file = tidy(file);
    let root = project_root(&file);
    let mut files = Vec::new();
    scripts_in(&root, &mut files, 0);
    files.sort();
    // What the answer comes from: this script's text and every script's stamp.
    let stamps: Vec<Option<(u64, Option<String>)>> = files.iter().map(|f| stamp(f)).collect();
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        src.hash(&mut h);
        for (f, s) in files.iter().zip(&stamps) {
            (f, s.as_ref().map(|s| s.0)).hash(&mut h);
        }
        h.finish()
    };
    {
        let answers = ANSWERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((k, outside, names)) = answers.as_ref().and_then(|a| a.get(&file)) {
            if *k == key && outside.iter().all(|(f, s)| stamp(f).is_some_and(|n| n.0 == *s)) {
                return names.clone();
            }
        }
    }
    let mut guard = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let seen = guard.get_or_insert_with(HashMap::new);
    // Every script's names and imports (this one as given: an editor may not have saved it).
    let mut all: HashMap<PathBuf, FileNames> = HashMap::new();
    for (f, st) in files.iter().zip(stamps) {
        if let Some(n) = names_on_disk(f, &root, seen, st) {
            all.insert(f.clone(), n);
        }
    }
    // (Usually the same text as on disk, already looked at.)
    let src_hash = text_hash(src);
    let mine = match seen.get(&file) {
        Some((_, h, f)) if *h == src_hash => f.clone(),
        _ => file_names(src, &file, &root),
    };
    all.insert(file.clone(), mine);
    add_outside(&mut all, &root, seen);
    drop(guard);
    let group = group_of(&file, &links_of(&all));
    let mut out = HashSet::new();
    for f in group.into_iter().filter(|f| **f != file) {
        out.extend(all[f].own.iter().cloned());
    }
    let outside: Vec<(PathBuf, u64)> = all.keys().filter(|f| **f != file && files.binary_search(f).is_err()).filter_map(|f| Some((f.clone(), stamp(f)?.0))).collect();
    ANSWERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_with(HashMap::new).insert(file, (key, outside, out.clone()));
    out
}

/// Imported files outside the project folder count too.
fn add_outside(all: &mut HashMap<PathBuf, FileNames>, root: &Path, seen: &mut Seen) {
    let mut k = 0;
    let mut order: Vec<PathBuf> = all.keys().cloned().collect();
    while k < order.len() {
        let imports = all[&order[k]].imports.clone();
        for i in imports {
            if !all.contains_key(&i) {
                if let Some(n) = names_on_disk(&i, root, seen, None) {
                    all.insert(i.clone(), n);
                    order.push(i);
                }
            }
        }
        k += 1;
    }
}

/// Who is linked to whom through IMPORT, both ways.
fn links_of(all: &HashMap<PathBuf, FileNames>) -> HashMap<&PathBuf, Vec<&PathBuf>> {
    let mut links: HashMap<&PathBuf, Vec<&PathBuf>> = HashMap::new();
    for (f, n) in all {
        for i in &n.imports {
            if let Some((i, _)) = all.get_key_value(i) {
                links.entry(f).or_default().push(i);
                links.entry(i).or_default().push(f);
            }
        }
    }
    links
}

/// A file and everyone it's linked to, through others too.
fn group_of<'a>(file: &'a PathBuf, links: &HashMap<&'a PathBuf, Vec<&'a PathBuf>>) -> HashSet<&'a PathBuf> {
    let mut group: HashSet<&PathBuf> = HashSet::from([file]);
    let mut todo = vec![file];
    while let Some(f) = todo.pop() {
        for g in links.get(f).into_iter().flatten() {
            if group.insert(g) {
                todo.push(g);
            }
        }
    }
    group
}

// ---------- while scripts load ----------

/// Every script of a project as it was when this load began: the text (as a number) of each, and
/// the names of its IMPORT group (its own too).
struct Scan {
    root: PathBuf,
    files: HashMap<PathBuf, (u64, Rc<HashSet<String>>)>,
}

thread_local! {
    /// How many loads are going on, one inside another, and what they have looked at.
    static LOADING: RefCell<(usize, Vec<Scan>)> = const { RefCell::new((0, Vec::new())) };
}

/// While this lives, a project's scripts are looked at once, not again for every file read: a
/// script that IMPORTs 60 files asks 60 times, and each time every script's time of change was
/// asked of the disk.
pub struct Loading(());

impl Loading {
    pub fn begin() -> Loading {
        LOADING.with(|l| l.borrow_mut().0 += 1);
        Loading(())
    }
}

impl Drop for Loading {
    fn drop(&mut self) {
        LOADING.with(|l| {
            let mut l = l.borrow_mut();
            l.0 -= 1;
            if l.0 == 0 {
                l.1.clear();
            }
        });
    }
}

/// While scripts load: the names of the group `file` is in, its own included. `None` when nothing's
/// loading, or its text isn't the one the project was looked at with.
fn group_names(file: &Path, src: &str) -> Option<Rc<HashSet<String>>> {
    if file.as_os_str().is_empty() || file.to_string_lossy().starts_with("res://") {
        return None;
    }
    LOADING.with(|l| {
        let mut l = l.borrow_mut();
        if l.0 == 0 {
            return None;
        }
        let file = tidy(file);
        let hash = text_hash(src);
        if !l.1.iter().any(|s| s.files.contains_key(&file)) {
            let root = project_root(&file);
            if l.1.iter().any(|s| s.root == root) {
                return None;
            }
            l.1.push(scan(root));
        }
        let (h, names) = l.1.iter().find_map(|s| s.files.get(&file))?;
        (*h == hash).then(|| names.clone())
    })
}

/// Reads the scripts not looked at yet, on a few threads at once: with a hundred of them it's a
/// good part of a game's start, most of it waiting for the disk (and, on Windows, for the virus
/// scanner, which looks at each file as it's opened).
#[cfg(not(target_arch = "wasm32"))]
fn look_at_all(files: &[PathBuf], root: &Path, seen: &mut Seen) {
    let new: Vec<&PathBuf> = files.iter().filter(|f| !seen.contains_key(*f)).collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8).min(new.len() / 4);
    if threads < 2 {
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut mine: Seen = HashMap::new();
        while let Some(f) = new.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            names_on_disk(f, root, &mut mine, None);
        }
        mine
    };
    std::thread::scope(|s| {
        // (One that can't be started, or fails, leaves its files to the caller.)
        let others: Vec<_> = (1..threads).filter_map(|_| std::thread::Builder::new().name("scripts".into()).spawn_scoped(s, work).ok()).collect();
        seen.extend(work());
        for o in others {
            seen.extend(o.join().unwrap_or_default());
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn look_at_all(_: &[PathBuf], _: &Path, _: &mut Seen) {}

fn scan(root: PathBuf) -> Scan {
    let mut files = Vec::new();
    scripts_in(&root, &mut files, 0);
    files.sort();
    let mut guard = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let seen = guard.get_or_insert_with(HashMap::new);
    look_at_all(&files, &root, seen);
    let mut all: HashMap<PathBuf, FileNames> = HashMap::new();
    for f in &files {
        if let Some(n) = names_on_disk(f, &root, seen, None) {
            all.insert(f.clone(), n);
        }
    }
    add_outside(&mut all, &root, seen);
    let links = links_of(&all);
    let mut out: HashMap<PathBuf, (u64, Rc<HashSet<String>>)> = HashMap::new();
    for f in all.keys() {
        if out.contains_key(f) {
            continue;
        }
        let group = group_of(f, &links);
        let names: Rc<HashSet<String>> = Rc::new(group.iter().flat_map(|g| all[*g].own.iter().cloned()).collect());
        for g in group {
            if let Some((_, h, _)) = seen.get(g) {
                out.insert(g.clone(), (*h, names.clone()));
            }
        }
    }
    Scan { root, files: out }
}

/// The words of a script outside its text and comments: (start, end) in characters.
fn words(c: &[char]) -> Vec<(usize, usize)> {
    let n = c.len();
    let at = |i: usize| if i < n { c[i] } else { '\0' };
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let ch = c[i];
        if ch == '>' && at(i + 1) == '>' {
            if at(i + 2) == '>' {
                i += 3;
                while i < n && !(c[i] == '<' && at(i + 1) == '<' && at(i + 2) == '<') {
                    i += 1;
                }
                i += 3;
            } else {
                while i < n && c[i] != '\n' {
                    i += 1;
                }
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            i += 1;
            while i < n && c[i] != ch {
                if ch == '\'' && c[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let s = i;
            while i < n && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push((s, i));
            continue;
        }
        i += 1;
    }
    out
}

/// The next character after `i` that isn't a space or tab.
fn next_char(c: &[char], mut i: usize) -> char {
    while i < c.len() && (c[i] == ' ' || c[i] == '\t') {
        i += 1;
    }
    c.get(i).copied().unwrap_or('\0')
}

/// The last character before `i` that isn't a space or tab.
fn prev_char(c: &[char], i: usize) -> char {
    c[..i].iter().rev().find(|ch| **ch != ' ' && **ch != '\t').copied().unwrap_or('\0')
}

/// Built-in names written in small letters, made capitals (unless the script uses that name
/// for something of its own).
pub fn upper_builtins(src: &str) -> String {
    upper_builtins_with(src, &HashSet::new())
}

/// `upper_builtins`, with `linked` (names from scripts this one shares names with) winning too.
pub fn upper_builtins_with(src: &str, linked: &HashSet<String>) -> String {
    let own = own_names(src);
    upper_with(src, |w| own.contains(w) || linked.contains(w))
}

/// The same, with `taken`: is this word a name of the script's own (or one it shares)?
fn upper_with(src: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut c: Vec<char> = jlb::lexer::chars_of(src);
    let ws = words(&c);
    let text = |c: &[char], w: &(usize, usize)| c[w.0..w.1].iter().collect::<String>();
    // (The same few words come up again and again.)
    let mut known: HashMap<String, bool> = HashMap::new();
    for w in &ws {
        let word = text(&c, w);
        if word.chars().any(|ch| ch.is_uppercase()) || taken(&word) {
            continue;
        }
        // self.text, [frame: 3]: names of entries, not built-ins.
        if prev_char(&c, w.0) == '.' || (next_char(&c, w.1) == ':' && next_char(&c, next_index(&c, w.1) + 1) != '=') {
            continue;
        }
        let upper = word.to_ascii_uppercase();
        if *known.entry(word).or_insert_with(|| is_builtin(&upper)) {
            for (i, ch) in upper.chars().enumerate() {
                c[w.0 + i] = ch;
            }
        }
    }
    c.into_iter().collect()
}

/// The script's own names (in small letters): these win over a built-in's name.
pub fn own_names(src: &str) -> HashSet<String> {
    let c: Vec<char> = jlb::lexer::chars_of(src);
    let ws = words(&c);
    own_in(&c, &ws)
}

fn own_in(c: &[char], ws: &[(usize, usize)]) -> HashSet<String> {
    let text = |c: &[char], w: &(usize, usize)| c[w.0..w.1].iter().collect::<String>();
    // The script's own names: assigned (`x = `, `x += `), defined (`def f(a, b)`), looped over
    // (`for i`), declared (`local x`).
    let mut own: HashSet<String> = HashSet::new();
    let mut in_def_inputs = false;
    for (k, w) in ws.iter().enumerate() {
        let word = text(c, w);
        let next = next_char(c, w.1);
        let prev_word = k.checked_sub(1).map(|p| text(c, &ws[p]).to_ascii_uppercase());
        let assigned = next == '=' && next_char(c, next_index(c, w.1) + 1) != '=';
        let op_assign = matches!(next, '+' | '-' | '*' | '/' | '^' | '%' | '@') && next_char(c, next_index(c, w.1) + 1) == '=';
        let declared = matches!(prev_word.as_deref(), Some("DEF" | "FUNC" | "FOR" | "LOCAL" | "GLOBAL" | "CONST" | "TASK" | "FUNCTION"));
        if prev_word.as_deref().is_some_and(|p| p == "DEF" || p == "FUNC") {
            in_def_inputs = true;
        } else if in_def_inputs && prev_char(c, w.0) != '(' && prev_char(c, w.0) != ',' {
            in_def_inputs = false;
        }
        let input = in_def_inputs && matches!(prev_char(c, w.0), '(' | ',');
        // (A property used with a dot, self.done, is an own name too: it can be used bare.)
        let property = prev_char(c, w.0) == '.';
        if (assigned || op_assign || declared || input || property) && word.chars().all(|ch| !ch.is_uppercase()) {
            own.insert(word);
        }
    }
    own
}

/// What follows the keyword on a line that defines a function: `DEF name(...)`, also
/// `FUNC` and `GLOBAL DEF`, in capitals or small letters (`def on_step(dt)`). `None` if the
/// line doesn't start a function.
pub fn def_rest(line: &str) -> Option<&str> {
    let l = line.trim_start();
    let l = strip_word(l, "GLOBAL").map(str::trim_start).unwrap_or(l);
    strip_word(l, "DEF").or_else(|| strip_word(l, "FUNC")).map(str::trim_start)
}

/// `l` after the keyword `kw` (written in capitals or small letters) and a space.
fn strip_word<'a>(l: &'a str, kw: &str) -> Option<&'a str> {
    let head = l.get(..kw.len())?;
    let rest = &l[kw.len()..];
    ((head == kw || head == kw.to_ascii_lowercase()) && rest.starts_with([' ', '\t'])).then_some(rest)
}

/// Where the next character that isn't a space or tab is.
fn next_index(c: &[char], mut i: usize) -> usize {
    while i < c.len() && (c[i] == ' ' || c[i] == '\t') {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_letters_work_and_own_names_win() {
        let src = "def on_step(dt) {\n\tif lives == 0 and ready {\n\t\tprint(\"if and print stay\") >> print here too\n\t}\n\tmove = 3\n\tx = move + abs(-2)\n\tself.text = [size: 3]\n}\n";
        let out = upper_builtins(src);
        assert_eq!(out.len(), src.len());
        assert!(out.starts_with("DEF on_step(dt) {\n\tIF lives == 0 AND ready {\n\t\tPRINT(\"if and print stay\") >> print here too"), "{}", out);
        assert!(out.contains("move = 3") && out.contains("x = move + ABS(-2)"), "{}", out);
        assert!(out.contains("self.text = [size: 3]"), "{}", out);
        // An input named like a command stays.
        let out = upper_builtins("def f(wait, x) {\n\treturn wait + x\n}\n");
        assert!(out.contains("RETURN wait + x"), "{}", out);
        // GEX commands too.
        assert!(upper_builtins("spawn(\"res://a.jblueprint\")").starts_with("SPAWN("));
        // A property set with self. and used bare stays.
        assert!(upper_builtins("self.done = 1\nprint(done)\n").contains("PRINT(done)"));
    }

    #[test]
    fn windows_full_paths_are_the_same_file() {
        let same = |a: &str, b: &str| assert_eq!(plain(Path::new(a)), Path::new(b));
        same(r"\\?\C:\games\a.jlb", r"C:\games\a.jlb");
        same(r"\\?\UNC\pc\games\a.jlb", r"\\pc\games\a.jlb");
        same(r"\\?\Volume{1}\a.jlb", r"\\?\Volume{1}\a.jlb");
        same("/games/a.jlb", "/games/a.jlb");
    }

    /// Looked at on several threads, a project's scripts give what one after another gives.
    #[test]
    fn scripts_looked_at_together_are_all_seen() {
        let dir = std::env::temp_dir().join(format!("gex-together-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<PathBuf> = (0..40).map(|i| dir.join(format!("s{i}.jlb"))).collect();
        for (i, f) in files.iter().enumerate() {
            std::fs::write(f, format!("IMPORT \"s{}.jlb\"\ndef only_{i}() {{\n}}\n", (i + 1) % 40)).unwrap();
        }
        let mut seen = Seen::new();
        look_at_all(&files, &dir, &mut seen);
        for (i, f) in files.iter().enumerate() {
            let one = names_on_disk(f, &dir, &mut Seen::new(), None).unwrap();
            assert!(one.own.contains(&format!("only_{i}")));
            if let Some((_, _, n)) = seen.get(f) {
                assert!(n.own == one.own && n.imports == one.imports);
            }
        }
        // (With one processor nothing is looked at ahead.)
        assert!(seen.len() == 40 || std::thread::available_parallelism().map_or(1, |n| n.get()) < 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_from_imported_files_win_both_ways() {
        // game.jlb defines play() and IMPORTs combat.jlb, which calls it; combat.jlb defines
        // distance() and game.jlb calls it. Neither call may turn into the GEX command.
        let dir = std::env::temp_dir().join(format!("gex-casing-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("scripts/more")).unwrap();
        std::fs::write(dir.join(gex_core::project::PROJECT_FILE), "()").unwrap();
        let game = "IMPORT \"combat.jlb\"\ndef play(name) {\n\tprint(name)\n}\ndef on_step(dt) {\n\td = distance(1, 2)\n\twait(1)\n}\n";
        let combat = "IMPORT \"res://scripts/more/far.jlb\"\ndef distance(a, b) {\n\treturn abs(a - b)\n}\ndef hit() {\n\tplay(\"melee\")\n\tfar_away()\n}\n";
        let far = "def far_away() {\n\tplay(\"far\")\n}\n";
        // Not imported by anyone here: its names stay its own.
        let other = "spawn = 1\n";
        std::fs::write(dir.join("scripts/game.jlb"), game).unwrap();
        std::fs::write(dir.join("scripts/combat.jlb"), combat).unwrap();
        std::fs::write(dir.join("scripts/more/far.jlb"), far).unwrap();
        std::fs::write(dir.join("scripts/other.jlb"), other).unwrap();
        let read = |f: &str| source(&dir.join(f).to_string_lossy(), std::fs::read_to_string(dir.join(f)).unwrap());
        let g = read("scripts/game.jlb");
        assert!(g.contains("d = distance(1, 2)") && g.contains("PRINT(name)") && g.contains("WAIT(1)"), "{}", g);
        let c = read("scripts/combat.jlb");
        assert!(c.contains("play(\"melee\")") && c.contains("RETURN ABS(a - b)"), "{}", c);
        // Two steps away (far.jlb is imported by combat.jlb, which game.jlb imports).
        let f = read("scripts/more/far.jlb");
        assert!(f.contains("play(\"far\")"), "{}", f);
        // Read as part of one load, each file comes out the same, and a text that isn't the one on
        // disk (being edited) goes by its own names.
        let one_by_one: Vec<String> = ["scripts/game.jlb", "scripts/combat.jlb", "scripts/more/far.jlb", "scripts/other.jlb"].map(|f| read(f)).to_vec();
        {
            let _loading = Loading::begin();
            let _inside = Loading::begin();
            assert_eq!(["scripts/game.jlb", "scripts/combat.jlb", "scripts/more/far.jlb", "scripts/other.jlb"].map(|f| read(f)).to_vec(), one_by_one);
            let edited = source(&dir.join("scripts/other.jlb").to_string_lossy(), "wait = 1\nspawn(2)\nx = wait\n".into());
            assert_eq!(edited, "wait = 1\nSPAWN(2)\nx = wait\n");
        }
        assert!(LOADING.with(|l| l.borrow().1.is_empty()));
        // A file outside the group still gets the command.
        std::fs::write(dir.join("scripts/lone.jlb"), "play(\"x\")\n").unwrap();
        assert!(read("scripts/lone.jlb").starts_with("PLAY("));
        // An unsaved edit in the editor counts (the text given, not the file).
        assert!(linked_names(&dir.join("scripts/lone.jlb"), "IMPORT \"combat.jlb\"\n").contains("play"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
