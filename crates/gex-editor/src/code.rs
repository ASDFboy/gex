//! The script editor: JLB syntax highlighting, line numbers, live syntax checks.

use crate::docs::Tip as _;
use eframe::egui::{self, text::LayoutJob, Color32, FontId, RichText, TextFormat};

use crate::vim::{Mode, Outcome};

use crate::state::EditorState;
use crate::theme;

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The character before `i` (skipping spaces), for `self.text`-style names.
fn prev_char(chars: &[(usize, char)], i: usize) -> char {
    chars[..i].iter().rev().map(|c| c.1).find(|c| *c != ' ' && *c != '\t').unwrap_or('\0')
}

/// What a built-in is (any case): its inputs and what it does, from GEX Docs or JLB Docs.
pub fn builtin_doc(word: &str) -> Option<(String, String)> {
    let upper = word.to_ascii_uppercase();
    if let Some(c) = gex_script::commands::COMMANDS.iter().find(|c| c.0 == upper) {
        return Some((format!("{}{}", c.0, c.1), c.2.to_string()));
    }
    crate::jlb_docs::builtin(&upper)
}

thread_local! {
    /// The last few colourings (the editor asks every frame; the text rarely changes).
    static HIGHLIGHTS: std::cell::RefCell<Vec<(u64, LayoutJob)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// JLB coloured for showing: keywords, built-ins and GEX commands (in either case, unless the
/// script uses that name itself), both kinds of text (with backslash codes), numbers, comments,
/// $vars, events, function names, TRUE/FALSE/NULL.
pub fn highlight(text: &str, font: FontId) -> LayoutJob {
    highlight_linked(text, font, &Default::default())
}

/// `highlight`, for a script whose IMPORT group (`linked`: the other scripts' own names) is known.
pub fn highlight_linked(text: &str, font: FontId, linked: &std::collections::HashSet<String>) -> LayoutJob {
    let look = crate::code_schemes::look();
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        let mut names: Vec<&String> = linked.iter().collect();
        names.sort();
        names.hash(&mut h);
        font.size.to_bits().hash(&mut h);
        font.family.hash(&mut h);
        (std::rc::Rc::as_ptr(&look) as usize).hash(&mut h);
        h.finish()
    };
    if let Some(j) = HIGHLIGHTS.with(|c| c.borrow().iter().find(|e| e.0 == key).map(|e| e.1.clone())) {
        return j;
    }
    let job = highlight_job_linked(text, font, &look, linked);
    HIGHLIGHTS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= 8 {
            c.remove(0);
        }
        c.push((key, job.clone()));
    });
    job
}

pub fn highlight_job(text: &str, font: FontId, k: &crate::themes::CodeLook) -> LayoutJob {
    highlight_job_linked(text, font, k, &Default::default())
}

fn highlight_job_linked(text: &str, font: FontId, k: &crate::themes::CodeLook, linked: &std::collections::HashSet<String>) -> LayoutJob {
    use crate::themes::Ink;
    let mut job = LayoutJob::default();
    let fmt = |c: Ink| TextFormat {
        font_id: font.clone(),
        color: c.color.c(),
        italics: c.italic,
        underline: if c.underline { egui::Stroke::new(1.0, c.color.c()) } else { egui::Stroke::NONE },
        background: c.back.c(),
        extra_letter_spacing: k.letter_spacing,
        ..Default::default()
    };
    let function = k.function.unwrap_or(k.plain);
    let constant = k.constant.unwrap_or(k.number);
    let own = gex_script::casing::own_names(text);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let n = chars.len();
    let at = |i: usize| chars.get(i).map(|c| c.1).unwrap_or('\0');
    let byte = |i: usize| chars.get(i).map(|c| c.0).unwrap_or(text.len());
    let next_solid = |mut i: usize| {
        while at(i) == ' ' || at(i) == '\t' {
            i += 1;
        }
        i
    };
    let push = |job: &mut LayoutJob, a: usize, b: usize, ink: Ink| {
        if b > a {
            job.append(&text[byte(a)..byte(b)], 0.0, fmt(ink));
        }
    };
    // The word before (in capitals), for DEF name.
    let mut last_word = String::new();
    let mut i = 0;
    while i < n {
        let c = at(i);
        let start = i;
        if c == '>' && at(i + 1) == '>' {
            if at(i + 2) == '>' {
                // A block comment, to <<<.
                i += 3;
                while i < n && !(at(i) == '<' && at(i + 1) == '<' && at(i + 2) == '<') {
                    i += 1;
                }
                i = (i + 3).min(n);
            } else {
                while i < n && at(i) != '\n' {
                    i += 1;
                }
            }
            push(&mut job, start, i, k.comment);
            continue;
        }
        if c == '"' {
            // Exactly as written, over lines too; no backslash codes.
            i += 1;
            while i < n && at(i) != '"' {
                i += 1;
            }
            i = (i + 1).min(n);
            push(&mut job, start, i, k.string);
            continue;
        }
        if c == '\'' {
            // Backslash codes (\n \t \' \" \\) stand out.
            i += 1;
            let mut from = start;
            while i < n && at(i) != '\'' {
                if at(i) == '\\' {
                    push(&mut job, from, i, k.string);
                    let e = (i + 2).min(n);
                    push(&mut job, i, e, constant);
                    i = e;
                    from = i;
                    continue;
                }
                i += 1;
            }
            i = (i + 1).min(n);
            push(&mut job, from, i, k.string);
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && at(i + 1).is_ascii_digit() && !is_word(at(i.wrapping_sub(1)))) {
            if c == '0' && matches!(at(i + 1), 'x' | 'X') {
                i += 2;
                while at(i).is_ascii_hexdigit() {
                    i += 1;
                }
            } else {
                while at(i).is_ascii_digit() || (at(i) == '.' && at(i + 1).is_ascii_digit()) {
                    i += 1;
                }
                if matches!(at(i), 'e' | 'E') && (at(i + 1).is_ascii_digit() || (matches!(at(i + 1), '+' | '-') && at(i + 2).is_ascii_digit())) {
                    i += 2;
                    while at(i).is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            push(&mut job, start, i, k.number);
            continue;
        }
        if c == '$' && is_word(at(i + 1)) {
            // A variable set per instance in Properties.
            i += 1;
            while is_word(at(i)) {
                i += 1;
            }
            push(&mut job, start, i, k.event);
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            while i < n && (at(i).is_alphanumeric() || at(i) == '_') {
                i += 1;
            }
            let w = &text[byte(start)..byte(i)];
            let after = at(next_solid(i));
            let call = after == '(';
            let dotted = prev_char(&chars, start) == '.';
            // [frame: 3]: an entry's name, not a built-in.
            let entry = after == ':' && at(next_solid(next_solid(i) + 1)) != '=';
            let caps = w.chars().any(|c| c.is_ascii_uppercase()) && !w.chars().any(|c| c.is_ascii_lowercase());
            let small = !w.chars().any(|c| c.is_ascii_uppercase());
            let upper = w.to_ascii_uppercase();
            // Built-ins in small letters work in GEX (see gex_script::casing) unless the script
            // uses the name itself.
            let builtin_word = (caps || (small && !dotted && !entry && !own.contains(w) && !linked.contains(w))) && gex_script::casing::is_builtin(&upper);
            let ink = if builtin_word {
                let kw = jlb::lexer::find_word(&upper).unwrap_or(upper.as_str());
                if matches!(kw, "TRUE" | "FALSE" | "NULL") {
                    constant
                } else if jlb::lexer::KEYWORDS.contains(&kw) || jlb::lexer::word_op(&upper).is_some() || upper == "TEXT" {
                    k.keyword
                } else if gex_script::commands::COMMANDS.iter().any(|c| c.0 == upper) {
                    k.engine
                } else {
                    k.builtin
                }
            } else if w == "self" && !dotted {
                k.keyword
            } else if (w.starts_with("on_") || w.starts_with("when_")) && !dotted {
                k.event
            } else if call || matches!(last_word.as_str(), "DEF" | "FUNC" | "TASK") {
                function
            } else {
                k.plain
            };
            last_word = upper;
            push(&mut job, start, i, ink);
            continue;
        }
        // Punctuation and spaces, as one run.
        while i < n {
            let d = at(i);
            if d.is_alphanumeric() || d == '_' || d == '"' || d == '\'' || d == '$' || (d == '>' && at(i + 1) == '>') {
                break;
            }
            if !d.is_whitespace() {
                last_word.clear();
            }
            i += 1;
            if d == '.' && at(i).is_ascii_digit() {
                break;
            }
        }
        if i == start {
            i += 1;
        }
        push(&mut job, start, i, k.punctuation);
    }
    job
}

/// Syntax problems as (line, message), from the interpreter's own checker.
pub fn check(text: &str) -> Vec<(usize, String)> {
    let json = jlb::ide::check(text);
    let mut out = Vec::new();
    let Some(list) = json.find("\"errors\":[").map(|i| &json[i + 10..]) else { return out };
    for obj in list.split("},{") {
        let msg = obj.find("\"message\":\"").map(|i| {
            let rest = &obj[i + 11..];
            let mut s = String::new();
            let mut esc = false;
            for c in rest.chars() {
                if esc {
                    s.push(match c {
                        'n' => '\n',
                        't' => '\t',
                        o => o,
                    });
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    break;
                } else {
                    s.push(c);
                }
            }
            s
        });
        let line = obj.find("\"line\":").and_then(|i| obj[i + 7..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok());
        if let (Some(m), Some(l)) = (msg, line) {
            out.push((l, m));
        }
    }
    out
}

/// A function giving a value to one of the script's outside names (`hits = 0` at the top,
/// `hits = hits + 1` in on_hit) makes a new name of its own instead, and the outside one
/// never changes: JLB wants GLOBAL there. Almost always a mistake, so it's pointed out (once
/// the script has no real errors) as (line, message).
pub fn outside_names_set(text: &str) -> Vec<(usize, String)> {
    let word = |s: &str| -> String { s.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect() };
    // Lines without comments and strings.
    let lines: Vec<String> = text
        .lines()
        .map(|l| {
            let mut out = String::new();
            let mut q = None;
            let cs: Vec<char> = l.chars().collect();
            let mut i = 0;
            while i < cs.len() {
                let c = cs[i];
                if let Some(o) = q {
                    if c == '\\' {
                        i += 1;
                    } else if c == o {
                        q = None;
                    }
                } else if c == '"' || c == '\'' {
                    q = Some(c);
                } else if c == '>' && cs.get(i + 1) == Some(&'>') {
                    break;
                } else {
                    out.push(c);
                }
                i += 1;
            }
            out
        })
        .collect();
    let mut outside = std::collections::HashSet::new();
    let mut depth = 0i32;
    for l in &lines {
        if depth == 0 {
            let w = word(l);
            if own_name(&w) && l[w.len()..].trim_start().starts_with('=') && !l[w.len()..].trim_start().starts_with("==") {
                outside.insert(w);
            }
        }
        depth += l.matches('{').count() as i32 - l.matches('}').count() as i32;
    }
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut own: std::collections::HashSet<String> = Default::default();
    for (n, l) in lines.iter().enumerate() {
        let t = l.trim_start();
        if depth == 0 && gex_script::casing::def_rest(t).is_some() {
            own.clear();
            if let (Some(a), Some(b)) = (t.find('('), t.find(')')) {
                for p in t[a + 1..b.max(a + 1)].split(',') {
                    own.insert(word(p.trim().trim_start_matches('@')));
                }
            }
        }
        // The function's own lines (and the rest of a one-line DEF after its `{`).
        let body = if depth > 0 {
            Some(t)
        } else if gex_script::casing::def_rest(t).is_some() {
            t.find('{').map(|i| &t[i + 1..])
        } else {
            None
        };
        if let Some(body) = body {
            // Each statement on the line: after `{`, `;` or the line's start.
            for part in body.split(['{', ';']) {
                let p = part.trim_start();
                let low = p.to_ascii_lowercase();
                if let Some(rest) = low.strip_prefix("local ") {
                    own.insert(word(rest.trim_start()));
                    continue;
                }
                if low.starts_with("for ") {
                    for w in p[4..].split(" IN ").next().unwrap_or("").split(" in ").next().unwrap_or("").split(',') {
                        own.insert(word(w.trim()));
                    }
                    continue;
                }
                let w = word(p);
                if w.is_empty() || own.contains(&w) || !outside.contains(&w) {
                    continue;
                }
                let after = p[w.len()..].trim_start();
                let sets = ["=", "+=", "-=", "*=", "/=", "%="].iter().any(|op| after.starts_with(op)) && !after.starts_with("==");
                if sets {
                    out.push((n + 1, format!("This gives {w} a value inside the function, which makes a new {w} just for the function: the script's own {w} doesn't change. Write GLOBAL {w} = ... to change it (or LOCAL {w} = ... if a new one is meant).")));
                    own.insert(w);
                }
            }
        }
        depth += l.matches('{').count() as i32 - l.matches('}').count() as i32;
    }
    out
}

/// Could `w` be one of the script's own names? In GEX they may have capitals (`Score`,
/// `MAX_SPEED`); a word in ALL CAPS that JLB or GEX knows is that command instead.
fn own_name(w: &str) -> bool {
    w.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && !(w.chars().any(|c| c.is_ascii_uppercase()) && !w.chars().any(|c| c.is_ascii_lowercase()) && gex_script::casing::is_builtin(w))
}

/// Words worth completing: engine commands, built-ins, keywords, events, and the file's own names.
fn completions(text: &str, prefix: &str) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = Vec::new();
    let mut push = |w: &str, kind: &'static str| {
        if w.len() > prefix.len() && w.starts_with(prefix) && !out.iter().any(|(x, _)| x == w) {
            out.push((w.to_string(), kind));
        }
    };
    // Built-ins in the case they're being typed in (small letters work too).
    let small = prefix.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    let case = |w: &str| if small { w.to_ascii_lowercase() } else { w.to_string() };
    for (c, _, _) in gex_script::commands::COMMANDS {
        push(&case(c), "engine");
    }
    for b in jlb::lexer::BUILTINS {
        push(&case(b), "built-in");
    }
    for k in jlb::lexer::KEYWORDS {
        push(&case(k), "keyword");
    }
    if small {
        for (sig, _) in crate::panels::EVENTS {
            push(sig.split('(').next().unwrap_or(""), "event");
        }
        push("self", "keyword");
    }
    // The script's own names (any case: they may have capitals).
    let mut w = String::new();
    for ch in text.chars().chain(std::iter::once(' ')) {
        if is_word(ch) {
            w.push(ch);
        } else {
            if own_name(&w) {
                push(&w, "name");
            }
            w.clear();
        }
    }
    out.sort_by_key(|(w, _)| w.len());
    out.truncate(12);
    out
}

/// The word around a char index: (start, end).
fn word_at(c: &[char], at: usize) -> (usize, usize) {
    let mut a = at.min(c.len());
    while a > 0 && is_word(c[a - 1]) {
        a -= 1;
    }
    let mut b = at.min(c.len());
    while b < c.len() && is_word(c[b]) {
        b += 1;
    }
    (a, b)
}

/// Where `DEF name(` is: in this script first, then any script in the project.
fn find_definition(st: &EditorState, res: &str, name: &str) -> Option<(String, usize)> {
    let find = |text: &str| {
        text.lines().position(|l| {
            gex_script::casing::def_rest(l).is_some_and(|r| r.starts_with(&format!("{}(", name)))
        })
    };
    if let Some(l) = find(&st.script_text(res)) {
        return Some((res.to_string(), l + 1));
    }
    for f in crate::panels::list_files(st, "res://", "jlb") {
        if let Some(l) = find(&st.script_text(&f)) {
            return Some((f, l + 1));
        }
    }
    None
}

/// After a line break typed at `at` (just after the '\n'): the text with the new line indented,
/// and where the cursor goes. None when nothing changes.
fn indent_after_enter(c: &[char], at: usize) -> Option<(String, usize)> {
    indent_after_enter_with(c, at, &indent_unit())
}

/// One step of indenting, as GEX settings → Editor has it: a tab, or spaces.
fn indent_unit() -> String {
    match crate::view_tools::prefs().indent_spaces {
        0 => "\t".to_string(),
        n => " ".repeat(n.min(8) as usize),
    }
}

/// `indent_after_enter` with `unit` as the step for a line that isn't indented yet.
fn indent_after_enter_with(c: &[char], at: usize, unit: &str) -> Option<(String, usize)> {
    let ls = c[..at - 1].iter().rposition(|x| *x == '\n').map(|p| p + 1).unwrap_or(0);
    let prev: String = c[ls..at - 1].iter().collect();
    let base: String = prev.chars().take_while(|x| *x == ' ' || *x == '\t').collect();
    // One step more, the way the line is indented already: a tab, or spaces (as many as a step
    // has when the step is spaces, otherwise four).
    let spaces = if unit.starts_with(' ') { unit.to_string() } else { "    ".to_string() };
    let unit = if base.contains(' ') { spaces.as_str() } else if base.contains('\t') { "\t" } else { unit };
    let opener = prev.trim_end().chars().last().filter(|x| matches!(x, '{' | '(' | '['));
    let mut indent = base.clone();
    if opener.is_some() {
        indent.push_str(unit);
    }
    // What follows the cursor on its line (spaces before it go).
    let rest_start = at + c[at..].iter().take_while(|x| **x == ' ' || **x == '\t').count();
    let closer = opener.map(|o| match o {
        '{' => '}',
        '(' => ')',
        _ => ']',
    });
    let split = closer.is_some() && c.get(rest_start) == closer.as_ref();
    if indent.is_empty() && !split {
        return None;
    }
    let mut out: Vec<char> = c[..at].to_vec();
    out.extend(indent.chars());
    let cursor = out.len();
    if split {
        out.push('\n');
        out.extend(base.chars());
        out.extend(&c[rest_start..]);
    } else {
        out.extend(&c[at..]);
    }
    Some((out.into_iter().collect(), cursor))
}

/// After `c[at - 1]` was typed: with an opening bracket or quote, its closing one goes in at
/// `at` (when nothing but space or a closer follows, and a quote doesn't end a word); a closer
/// typed just before the one GEX put in (`auto_at`) takes its place instead. Gives the text and
/// where an auto closer now is (None: none).
fn auto_close(c: &[char], at: usize, auto_at: Option<usize>) -> Option<(String, Option<usize>)> {
    let ch = *c.get(at - 1)?;
    let next = c.get(at).copied();
    if matches!(ch, ')' | ']' | '}' | '"' | '\'') && next == Some(ch) && auto_at == Some(at) {
        let mut out = c.to_vec();
        out.remove(at);
        return Some((out.into_iter().collect(), None));
    }
    let close = match ch {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '"' | '\'' => ch,
        _ => return None,
    };
    if !next.is_none_or(|n| n.is_whitespace() || matches!(n, ')' | ']' | '}' | ',' | ';')) {
        return None;
    }
    if matches!(ch, '"' | '\'') && at >= 2 && (c[at - 2].is_alphanumeric() || c[at - 2] == '_' || c[at - 2] == '\\') {
        return None;
    }
    let mut out = c.to_vec();
    out.insert(at, close);
    Some((out.into_iter().collect(), Some(at)))
}

/// Indents (one tab) or outdents (one tab, or up to four spaces) the lines from `anchor`'s to
/// `head`'s (a selection ending at a line's very start leaves that line out; empty lines aren't
/// indented). Gives back the text and the selection's new ends.
fn shift_lines(text: &str, anchor: usize, head: usize, outdent: bool) -> (String, usize, usize) {
    shift_lines_with(text, anchor, head, outdent, &indent_unit())
}

/// `shift_lines` with `unit` as one step (a tab, or spaces).
fn shift_lines_with(text: &str, anchor: usize, head: usize, outdent: bool, unit: &str) -> (String, usize, usize) {
    let width = unit.chars().count() as i64;
    let max_spaces = if unit.starts_with(' ') { unit.len() } else { 4 };
    let c: Vec<char> = text.chars().collect();
    let (lo, hi) = (anchor.min(head).min(c.len()), anchor.max(head).min(c.len()));
    let first = c[..lo].iter().rposition(|x| *x == '\n').map(|p| p + 1).unwrap_or(0);
    let mut starts = vec![first];
    for (i, x) in c.iter().enumerate().take(hi).skip(first) {
        if *x == '\n' && i + 1 < hi {
            starts.push(i + 1);
        }
    }
    // (start of line, characters added there: 1, or taken away: the count, negative)
    let mut changes: Vec<(usize, i64)> = Vec::new();
    for &st in &starts {
        if outdent {
            let n = match c.get(st) {
                Some('\t') => 1,
                Some(' ') => c[st..].iter().take(max_spaces).take_while(|x| **x == ' ').count(),
                _ => 0,
            };
            if n > 0 {
                changes.push((st, -(n as i64)));
            }
        } else if c.get(st).is_some_and(|x| *x != '\n') {
            changes.push((st, width));
        }
    }
    let mut out = String::with_capacity(text.len() + starts.len());
    let mut i = 0;
    for &(st, d) in &changes {
        out.extend(&c[i..st]);
        if d > 0 {
            out.push_str(unit);
            i = st;
        } else {
            i = st + (-d) as usize;
        }
    }
    out.extend(&c[i..]);
    let moved = |p: usize| -> usize {
        let mut q = p as i64;
        for &(st, d) in &changes {
            if d > 0 && st < p {
                q += d;
            } else if d < 0 && st < p {
                q -= (-d).min((p - st) as i64);
            }
        }
        q.max(0) as usize
    };
    (out, moved(anchor), moved(head))
}

/// Colored indent marks: each step of indenting (4 spaces or a tab) gets a thin line and a faint
/// band in its own color. Blank lines inside a block keep its marks.
fn indent_marks(ui: &egui::Ui, galley: &egui::Galley, origin: egui::Vec2, font: &FontId, out: &mut Vec<egui::Shape>) {
    let clip = ui.clip_rect();
    let step = ui.fonts_mut(|f| f.glyph_width(font, ' ')) * 4.0;
    if step <= 0.0 {
        return;
    }
    let colors = [theme::yellow(), theme::pink(), theme::purple(), theme::cyan(), theme::green(), theme::orange()];
    let rows = &galley.rows;
    // Each row's indent in steps; a blank row takes the smaller of its neighbours'.
    let mut levels: Vec<Option<usize>> = rows
        .iter()
        .map(|r| {
            let g = &r.row.glyphs;
            let blank = g.iter().all(|g| g.chr == ' ' || g.chr == '\t');
            let w: f32 = g.iter().take_while(|g| g.chr == ' ' || g.chr == '\t').map(|g| g.advance_width).sum();
            (!blank).then(|| (w / step + 0.01).floor() as usize)
        })
        .collect();
    let mut prev = vec![0usize; rows.len()];
    let mut last = 0;
    for (i, l) in levels.iter().enumerate() {
        if let Some(l) = l {
            last = *l;
        }
        prev[i] = last;
    }
    let mut next = 0;
    for i in (0..rows.len()).rev() {
        match levels[i] {
            Some(l) => next = l,
            None => levels[i] = Some(prev[i].min(next)),
        }
    }
    for (row, level) in rows.iter().zip(levels) {
        let y = row.pos.y + origin.y;
        let h = row.row.size.y;
        // (Folded lines have no height.)
        if h < 1.0 || y > clip.bottom() || y + h < clip.top() {
            continue;
        }
        for n in 0..level.unwrap_or(0) {
            let c = colors[n % colors.len()];
            let x = row.pos.x + origin.x + n as f32 * step;
            let band = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(step, h));
            out.push(egui::Shape::rect_filled(band, 0.0, theme::alpha(c, 10)));
            let gx = (x + 1.0).round() + 0.5;
            out.push(egui::Shape::line_segment([egui::pos2(gx, y), egui::pos2(gx, y + h)], egui::Stroke::new(1.5, theme::alpha(c, 80))));
        }
    }
}

pub fn script_ui(ui: &mut egui::Ui, st: &mut EditorState, res: &str) {
    if res.ends_with(gex_core::neo::EXT) {
        return crate::neo_ui::sheet_ui(ui, st, res);
    }
    if gex_core::sfx::is_sfx(res) {
        return crate::sfx_ui::sheet_ui(ui, st, res);
    }
    if crate::pixel::is_pixel(res) {
        return crate::pixel::sheet_ui(ui, st, res);
    }
    if gex_core::shader_graph::is_graph(res) {
        return crate::shader_ui::sheet_ui(ui, st, res);
    }
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:script_editor");
    let vim_on = st.vim_enabled;
    let paused_here: Option<usize> = st.playing.as_ref().and_then(|p| p.handle.paused.as_ref()).and_then(|p| {
        let path = st.project.res_to_path(res)?.canonicalize().ok()?;
        (std::path::Path::new(&p.file) == path).then_some(p.line)
    });
    if let Some(s) = st.scripts.get(res).filter(|s| s.checked_text != s.text && s.checked_text != "\0" && st.breakpoints.contains_key(res)) {
        let (old, new) = (s.checked_text.clone(), s.text.clone());
        st.move_breakpoints(res, &old, &new);
    }
    let bps: Vec<usize> = st.breakpoints.get(res).map(|b| b.iter().copied().collect()).unwrap_or_default();
    let conditional: Vec<usize> = st.bp_conditions.keys().filter(|(r, _)| r == res).map(|(_, l)| *l).collect();
    let dir = st.project.dir.clone();
    let file = st.project.res_to_path(res).unwrap_or_default();
    let collab = st.collab.as_mut();
    let Some(s) = st.scripts.get_mut(res) else {
        ui.label("This script isn't open.");
        return;
    };
    if s.checked_text != s.text {
        // (Read as JLB reads it in GEX: built-ins in small letters count.)
        s.problems = if res.ends_with(".jlb") || res.ends_with(gex_core::neo::EXT) {
            // (Names from the scripts it shares names with through IMPORT win too.)
            s.linked = gex_script::casing::linked_names(&file, &s.text);
            let mut found = check(&gex_script::casing::upper_builtins_with(&s.text, &s.linked));
            if found.is_empty() {
                found = outside_names_set(&s.text);
            }
            found
        } else {
            Vec::new()
        };
        s.checked_text = s.text.clone();
    }
    let linked = s.linked.clone();
    let mut save = false;
    let mut f1_command: Option<String> = None;
    let mut open_jlb = false;
    ui.horizontal(|ui| {
        if ui.add_enabled(s.dirty(), egui::Button::new("Save")).tip(crate::shortcuts::tip("Saves this script", "save")).clicked() {
            save = true;
        }
        if ui.selectable_label(s.find.is_some(), "Find").tip(crate::shortcuts::tip("Find and replace in this script", "script.replace")).clicked() {
            s.find = if s.find.is_some() { None } else { Some((String::new(), String::new())) };
        }
        if ui.button("JLB Docs").tip("The .jlb language itself: syntax, values, operators, IF and loops, functions, tables, errors, built-in commands. Searchable").clicked() {
            open_jlb = true;
        }
        if ui.button("GEX Docs").tip("Every engine command, explained with examples (F1; F1 on a command opens its page)").clicked() {
            f1_command = Some(String::new());
        }
        if vim_on {
            let m = if s.vim.mode == Mode::Insert { "INSERT" } else { "NORMAL" };
            ui.label(RichText::new(m).small().strong().color(if s.vim.mode == Mode::Insert { theme::good() } else { theme::accent() }));
        }
        // The first problem, if there is one (the file's name is on its tab).
        if let Some((l, m)) = s.problems.first() {
            ui.separator();
            ui.add(egui::Label::new(RichText::new(format!("Line {}: {}", l, m)).color(theme::bad())).truncate());
        }
    });
    let id = egui::Id::new(("script", res));
    let focused = ui.memory(|m| m.has_focus(id));
    if focused && ui.input_mut(|i| crate::shortcuts::consume(i, "script.replace")) {
        s.find = Some((s.find.take().map(|f| f.0).unwrap_or_default(), String::new()));
    }

    // Find / replace.
    let mut select: Option<(usize, usize)> = None;
    if let Some((q, r)) = &mut s.find {
        let mut next = false;
        let mut replace_one = false;
        let mut replace_all = false;
        let mut close = false;
        ui.horizontal(|ui| {
            let fr = ui.add(egui::TextEdit::singleline(q).hint_text("find").desired_width(160.0));
            if fr.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                next = true;
                fr.request_focus();
            }
            ui.add(egui::TextEdit::singleline(r).hint_text("replace with").desired_width(160.0));
            next |= ui.button("Next").tip("Jumps to the next match.").clicked();
            replace_one = ui.button("Replace").tip("Replaces this match and moves to the next.").clicked();
            replace_all = ui.button("All").tip("Replaces every match in this script.").clicked();
            close = ui.small_button("✖").tip("Closes find and replace").clicked();
            let n = if q.is_empty() { 0 } else { s.text.matches(q.as_str()).count() };
            ui.label(RichText::new(format!("{} found", n)).small().color(theme::text_dim()));
        });
        let state = egui::TextEdit::load_state(ui.ctx(), id);
        let cur = state.as_ref().and_then(|st| st.cursor.char_range()).map(|r| r.primary.index.0).unwrap_or(0);
        if !q.is_empty() {
            let c: Vec<char> = s.text.chars().collect();
            let qc: Vec<char> = q.chars().collect();
            let find_from = |from: usize| -> Option<usize> {
                (from..c.len()).chain(0..from).find(|i| c[*i..].starts_with(&qc))
            };
            if replace_all {
                s.text = s.text.replace(q.as_str(), r.as_str());
            } else if replace_one {
                let sel = state.as_ref().and_then(|st| st.cursor.char_range()).map(|r| (r.primary.index.0.min(r.secondary.index.0), r.primary.index.0.max(r.secondary.index.0)));
                if let Some((a, b)) = sel.filter(|(a, b)| c[*a..*b] == qc[..]) {
                    let mut nc = c.clone();
                    nc.splice(a..b, r.chars());
                    s.text = nc.iter().collect();
                    let nc: Vec<char> = s.text.chars().collect();
                    if let Some(i) = (a + r.chars().count()..nc.len()).find(|i| nc[*i..].starts_with(&qc)) {
                        select = Some((i, i + qc.len()));
                    }
                } else if let Some(i) = find_from(cur) {
                    select = Some((i, i + qc.len()));
                }
            } else if next {
                if let Some(i) = find_from(cur + 1) {
                    select = Some((i, i + qc.len()));
                }
            }
        }
        if close {
            s.find = None;
        }
    }
    ui.separator();

    // Keys handled before the text box sees them: Vim normal mode, completion, F12.
    let completion_id = id.with("completion");
    let mut popup: Option<(Vec<(String, &'static str)>, usize)> = ui.data(|d| d.get_temp(completion_id));
    let mut set_cursor: Option<usize> = None;
    let state = egui::TextEdit::load_state(ui.ctx(), id);
    let cursor = state.as_ref().and_then(|st| st.cursor.char_range()).map(|r| r.primary.index.0).unwrap_or(0);
    if focused {
        if let Some((items, sel)) = &mut popup {
            let (up, down, accept, esc) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    // Only Tab takes a suggestion (Enter is a new line, as always).
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Tab),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                )
            });
            if up {
                *sel = sel.saturating_sub(1);
            }
            if down {
                *sel = (*sel + 1).min(items.len().saturating_sub(1));
            }
            if accept && !items.is_empty() {
                let c: Vec<char> = s.text.chars().collect();
                let (a, _) = word_at(&c, cursor);
                let (w, _) = &items[*sel];
                // Just the name: its inputs are only shown, never typed in.
                let ins = w.clone();
                let mut nc = c.clone();
                nc.splice(a..cursor, ins.chars());
                s.text = nc.iter().collect();
                set_cursor = Some(a + ins.chars().count());
                popup = None;
            } else if esc {
                popup = None;
            }
        }
        // F1 on a command: its page in the Command reference.
        if ui.input_mut(|i| crate::shortcuts::consume(i, "script.help")) {
            let c: Vec<char> = s.text.chars().collect();
            let (a, b) = word_at(&c, cursor);
            let w: String = c[a..b].iter().collect();
            let up = w.to_ascii_uppercase();
            f1_command = Some(if gex_script::commands::COMMANDS.iter().any(|x| x.0 == up) { up } else { String::new() });
        }
        if ui.input(|i| crate::shortcuts::pressed(i, "script.goto")) {
            let c: Vec<char> = s.text.chars().collect();
            let (a, b) = word_at(&c, cursor);
            let w: String = c[a..b].iter().collect();
            if !w.is_empty() {
                let found = find_definition_text(&s.text, &w).map(|l| (res.to_string(), l));
                ui.data_mut(|d| d.insert_temp(id.with("goto"), (w, found)));
            }
        }
        if vim_on {
            let mut keys: Vec<(char, bool)> = Vec::new();
            let mut escape = false;
            ui.input_mut(|i| {
                i.events.retain(|e| match e {
                    egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } => {
                        escape = true;
                        false
                    }
                    _ if s.vim.mode == Mode::Insert => true,
                    egui::Event::Text(t) => {
                        keys.extend(t.chars().map(|c| (c, false)));
                        false
                    }
                    egui::Event::Key { key, pressed: true, modifiers, .. } if modifiers.ctrl && *key == egui::Key::R => {
                        keys.push(('r', true));
                        false
                    }
                    egui::Event::Key { key, .. } => !matches!(key, egui::Key::Backspace | egui::Key::Delete | egui::Key::Enter | egui::Key::Tab),
                    _ => true,
                })
            });
            if escape && s.vim.mode == Mode::Insert {
                s.vim.mode = Mode::Normal;
                set_cursor = Some(cursor.saturating_sub(1));
                popup = None;
            }
            if s.vim.mode == Mode::Normal {
                let mut cur = set_cursor.unwrap_or(cursor);
                for (k, ctrl) in keys {
                    if s.vim.key(k, ctrl, &mut s.text, &mut cur) == Outcome::Command {
                        st_open_command(ui);
                    }
                    if s.vim.mode == Mode::Insert {
                        break;
                    }
                }
                if cur != cursor || set_cursor.is_some() {
                    set_cursor = Some(cur);
                }
            }
        }
        // Tab over lines (a selection that spans more than one) indents them all one step;
        // Shift+Tab takes one step off each (or off this line, with nothing selected).
        if !vim_on || s.vim.mode == Mode::Insert {
            let range = state.as_ref().and_then(|st| st.cursor.char_range());
            if let Some(r) = range {
                let (anchor, head) = (r.secondary.index.0, r.primary.index.0);
                let many = s.text.chars().skip(anchor.min(head)).take(anchor.abs_diff(head)).any(|c| c == '\n');
                let indent = many && ui.input_mut(|i| crate::shortcuts::consume(i, "script.indent"));
                let outdent = !indent && ui.input_mut(|i| crate::shortcuts::consume(i, "script.outdent"));
                let unit = indent_unit();
                // Tab on one line, when a step is spaces: the spaces (over anything selected).
                if !many && !outdent && unit != "\t" && ui.input_mut(|i| crate::shortcuts::consume(i, "script.indent")) {
                    let (lo, hi) = (anchor.min(head), anchor.max(head));
                    let mut c: Vec<char> = s.text.chars().collect();
                    let (lo, hi) = (lo.min(c.len()), hi.min(c.len()));
                    // Up to the next step's column.
                    let col = lo - c[..lo].iter().rposition(|x| *x == '\n').map(|p| p + 1).unwrap_or(0);
                    let n = unit.len() - col % unit.len();
                    c.splice(lo..hi, std::iter::repeat_n(' ', n));
                    s.text = c.into_iter().collect();
                    select = Some((lo + n, lo + n));
                }
                if indent || outdent {
                    let (text, a, h) = shift_lines(&s.text, anchor, head, outdent);
                    s.text = text;
                    select = Some((a, h));
                }
            }
        }
    }

    let look = crate::code_schemes::look();
    let k = &*look;
    // Ctrl+wheel over the script zooms its text (kept for every script); Ctrl+0 puts it back.
    let mut zoom = crate::view_tools::prefs().code_zoom;
    if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
        let (z, reset) = ui.input(|i| (i.zoom_delta(), crate::shortcuts::pressed(i, "script.zoom_reset")));
        let new = if reset { 1.0 } else { (zoom * z).clamp(0.5, 4.0) };
        if (new - zoom).abs() > 1e-4 {
            zoom = new;
            let mut p = crate::view_tools::prefs();
            p.code_zoom = zoom;
            crate::view_tools::set_prefs(p);
        }
    }
    let font = FontId::monospace((k.size * zoom).round().max(6.0));
    let spacing = k.line_spacing.clamp(0.5, 3.0);
    let row_h = (ui.fonts_mut(|f| f.row_height(&font)) * spacing).round();
    // Lines further apart (or closer) than the font has them: every line the same height.
    let line_height = (spacing != 1.0).then_some(row_h);
    let lines = s.text.lines().count().max(1) + usize::from(s.text.ends_with('\n'));
    let bad_lines: Vec<usize> = s.problems.iter().map(|p| p.0).collect();
    let goto = s.goto_line.take().or(paused_here.filter(|_| ui.data(|d| d.get_temp::<usize>(id.with("shown pause"))) != paused_here));
    if paused_here.is_some() {
        ui.data_mut(|d| d.insert_temp(id.with("shown pause"), paused_here.unwrap()));
    }
    // Folds: a line about to be shown (a jump, a find, a stop) comes out of any fold first.
    let now_t = ui.input(|i| i.time);
    let fm = st.folds.for_project(&dir);
    let fold = fm.script(res, &s.text, now_t);
    let mut fold_changed = false;
    if let Some(l) = goto {
        fold_changed |= fold.reveal(l.saturating_sub(1));
    }
    if let Some((a, _)) = select {
        fold_changed |= fold.reveal(s.text.chars().take(a).filter(|c| *c == '\n').count());
    }
    let fold_view = fold.clone();
    if fold_changed {
        fm.changed(res, now_t);
    }
    let hidden = fold_view.hidden();
    // Where each line is drawn (in rows from the top), None when folded away.
    let mut rows_of: Vec<Option<usize>> = Vec::with_capacity(lines);
    let mut shown_lines: Vec<usize> = Vec::with_capacity(lines);
    for l in 0..lines {
        if hidden.iter().any(|h| l >= h.0 && l <= h.1) {
            rows_of.push(None);
        } else {
            rows_of.push(Some(shown_lines.len()));
            shown_lines.push(l);
        }
    }
    let row_of = |n: usize| rows_of.get(n.saturating_sub(1)).copied().flatten().unwrap_or(n.saturating_sub(1));
    let mut fold_toggle: Option<usize> = None;
    let mut fold_reveal: Option<usize> = None;
    let mut scroll = egui::ScrollArea::both().auto_shrink([false, false]).id_salt(("scroll", res));
    if let Some(l) = goto {
        scroll = scroll.vertical_scroll_offset(((row_of(l) as f32 - 5.0).max(0.0)) * row_h);
    }
    let mut toggle_bp: Option<usize> = None;
    let mut edit_condition: Option<usize> = None;
    let mut cursor_rect: Option<egui::Rect> = None;
    let mut typed = false;
    // Characters added by this frame's typing (negative when deleting).
    let mut grew: i64 = 0;
    let mut st_status: Option<String> = None;
    if k.background.c().a() > 0 {
        ui.painter().rect_filled(ui.available_rect_before_wrap(), 0.0, k.background.c());
    }
    scroll.show(ui, |ui| {
        ui.visuals_mut().text_cursor.stroke = egui::Stroke::new(k.cursor_width, k.cursor.c());
        ui.visuals_mut().text_cursor.blink = k.cursor_blink;
        ui.visuals_mut().selection.bg_fill = k.selection.c();
        ui.horizontal_top(|ui| {
            // Gutter: line numbers; click one for a breakpoint.
            // (and, at its right, the arrows that fold blocks).
            let arrow_w = row_h;
            let gutter_w = ui.fonts_mut(|f| f.glyph_width(&font, '0')) * 6.0 + arrow_w;
            let (g_rect, g_resp) = ui.allocate_exact_size(egui::vec2(gutter_w, row_h * shown_lines.len().max(30) as f32), egui::Sense::click());
            let arrows_x = g_rect.right() - arrow_w;
            let painter = ui.painter_at(g_rect);
            if k.gutter.c().a() > 0 {
                painter.rect_filled(g_rect, 0.0, k.gutter.c());
            }
            // The empty line after a file's last line break gets no number unless the cursor is
            // on it (there's nothing there).
            let at_end = ui.memory(|m| m.has_focus(id)) && egui::TextEdit::load_state(ui.ctx(), id).and_then(|t| t.cursor.char_range()).is_some_and(|r| r.primary.index.0 >= s.text.chars().count());
            let numbered = if s.text.ends_with('\n') && !at_end { lines.saturating_sub(1).max(1) } else { lines };
            // The fold arrows show while the mouse is near; a folded block's always shows.
            let near = ui.rect_contains_pointer(g_rect.expand2(egui::vec2(row_h * 2.0, 0.0)));
            let pointer = ui.ctx().pointer_hover_pos();
            for n in 1..=numbered {
                let Some(row) = rows_of.get(n - 1).copied().flatten() else { continue };
                let y = g_rect.top() + row as f32 * row_h;
                let r = egui::Rect::from_min_size(egui::pos2(g_rect.left(), y), egui::vec2(gutter_w - arrow_w, row_h));
                let folded = fold_view.folded.contains(&(n - 1));
                if (near || folded) && fold_view.region_at(n - 1).is_some() {
                    let a = egui::Rect::from_min_size(egui::pos2(arrows_x, y), egui::vec2(arrow_w, row_h));
                    let over = pointer.is_some_and(|p| a.contains(p));
                    let col = if over { k.line_numbers.c().gamma_multiply(1.6) } else { k.line_numbers.c() };
                    if over {
                        painter.rect_filled(a.shrink(1.0), 3.0, theme::alpha(col, 40));
                    }
                    let c = a.center();
                    let h = row_h * 0.22;
                    let pts = if folded {
                        vec![egui::pos2(c.x - h * 0.6, c.y - h), egui::pos2(c.x + h * 0.8, c.y), egui::pos2(c.x - h * 0.6, c.y + h)]
                    } else {
                        vec![egui::pos2(c.x - h, c.y - h * 0.6), egui::pos2(c.x + h, c.y - h * 0.6), egui::pos2(c.x, c.y + h * 0.8)]
                    };
                    painter.add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
                }
                if paused_here == Some(n) {
                    painter.rect_filled(r, 0.0, theme::warn().gamma_multiply(0.35));
                }
                if bps.contains(&n) {
                    let c = egui::pos2(r.left() + row_h * 0.45, r.center().y);
                    painter.circle_filled(c, row_h * 0.3, theme::bad());
                    if conditional.contains(&n) {
                        painter.text(c, egui::Align2::CENTER_CENTER, "?", egui::FontId::monospace(row_h * 0.55), Color32::WHITE);
                    }
                }
                let c = if bad_lines.contains(&n) { theme::bad() } else { k.line_numbers.c() };
                painter.text(egui::pos2(r.right() - 6.0, r.center().y), egui::Align2::RIGHT_CENTER, n.to_string(), font.clone(), c);
            }
            // The line (1 on) drawn at a point of the gutter.
            let line_at = |p: egui::Pos2| shown_lines.get(((p.y - g_rect.top()) / row_h).floor().max(0.0) as usize).map(|l| l + 1).unwrap_or(usize::MAX);
            if let Some(p) = g_resp.interact_pointer_pos().filter(|_| g_resp.clicked()) {
                let l = line_at(p);
                if p.x >= arrows_x {
                    if l != usize::MAX && fold_view.region_at(l - 1).is_some() {
                        fold_toggle = Some(l - 1);
                    }
                } else {
                    toggle_bp = Some(l);
                }
            }
            if let Some(p) = g_resp.interact_pointer_pos().filter(|_| g_resp.secondary_clicked()) {
                let l = line_at(p);
                if l >= 1 && l <= lines {
                    edit_condition = Some(l);
                }
            }
            let g_resp = g_resp.tip("click a line number for a breakpoint (the game stops there); right-click for one that stops only when something is true. The arrows fold a block away (GEX remembers which)");
            let _ = g_resp;
            let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                let mut job = highlight_linked(text.as_str(), font.clone(), &linked);
                if let Some(h) = line_height {
                    for sec in &mut job.sections {
                        sec.format.line_height = Some(h);
                    }
                }
                // (Typing this frame may have moved lines: the folds follow it.)
                if fold_view.is_for(text.as_str()) {
                    crate::folds::hide(&mut job, text.as_str(), &hidden);
                } else {
                    let mut f = fold_view.clone();
                    f.follow(text.as_str());
                    crate::folds::hide(&mut job, text.as_str(), &f.hidden());
                }
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let under = ui.painter().add(egui::Shape::Noop);
            let before = s.text.clone();
            let out = egui::TextEdit::multiline(&mut s.text)
                .id(id)
                .font(font.clone())
                .code_editor()
                .lock_focus(true)
                .desired_width(f32::INFINITY)
                .desired_rows(lines.max(30))
                .frame(egui::Frame::NONE)
                .layouter(&mut layouter)
                .show(ui);
            typed = s.text != before;
            // Behind the text: the cursor's line and indent guides (if the theme has them).
            {
                let mut back = Vec::new();
                let origin = out.galley_pos.to_vec2();
                if k.current_line.c().a() > 0 && out.response.has_focus() {
                    if let Some(r) = out.cursor_range {
                        let p = out.galley.pos_from_cursor(r.primary).translate(origin);
                        back.push(egui::Shape::rect_filled(egui::Rect::from_x_y_ranges(out.response.rect.x_range(), p.y_range()), 0.0, k.current_line.c()));
                    }
                }
                if k.indent_colors {
                    indent_marks(ui, &out.galley, origin, &font, &mut back);
                }
                if k.indent_guides {
                    let clip = ui.clip_rect();
                    let space = ui.fonts_mut(|f| f.glyph_width(&font, ' ')) * 4.0;
                    for row in out.galley.rows.iter() {
                        let y = row.pos.y + origin.y;
                        if row.row.size.y < 1.0 || y > clip.bottom() || y + row.row.size.y < clip.top() {
                            continue;
                        }
                        let mut x = 0.0;
                        let indent: f32 = row.row.glyphs.iter().take_while(|g| g.chr == ' ' || g.chr == '\t').map(|g| g.advance_width).sum();
                        while x + 0.5 < indent && space > 0.0 {
                            let gx = (row.pos.x + origin.x + x + 1.0).round() + 0.5;
                            back.push(egui::Shape::line_segment([egui::pos2(gx, y), egui::pos2(gx, y + row.row.size.y)], egui::Stroke::new(1.0, k.indent_guide.c())));
                            x += space;
                        }
                    }
                }
                if !back.is_empty() {
                    ui.painter().set(under, egui::Shape::Vec(back));
                }
            }
            grew = s.text.chars().count() as i64 - before.chars().count() as i64;
            // Middle-click a word: what it is.
            if let (true, Some(p)) = (crate::docs::clicked(ui.ctx()) && out.response.contains_pointer(), ui.ctx().pointer_latest_pos()) {
                let at: usize = out.galley.cursor_from_pos(p - out.galley_pos).index.0;
                let chars: Vec<char> = s.text.chars().collect();
                let word_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
                let (mut a, mut b) = (at.min(chars.len()), at.min(chars.len()));
                while a > 0 && word_char(chars[a - 1]) {
                    a -= 1;
                }
                while b < chars.len() && word_char(chars[b]) {
                    b += 1;
                }
                let w: String = chars[a..b].iter().collect();
                let topic = if w.starts_with('$') {
                    "ui:script_vars".to_string()
                } else if w.starts_with("on_") || w.starts_with("when_") {
                    format!("event:{}", w)
                } else if w.len() > 1 && w.chars().all(|c| !c.is_ascii_lowercase()) && gex_script::casing::is_builtin(&w) {
                    format!("cmd:{}", w)
                } else {
                    "ui:script_editor".to_string()
                };
                crate::docs::open(ui.ctx(), topic);
            }
            // Hovering a built-in (any case): what it is.
            if let (true, Some(p)) = (out.response.hovered(), ui.ctx().pointer_hover_pos()) {
                let at: usize = out.galley.cursor_from_pos(p - out.galley_pos).index.0;
                let chars: Vec<char> = s.text.chars().collect();
                let (a, b) = word_at(&chars, at);
                let before = chars[..a].iter().rev().find(|c| **c != ' ').copied();
                let over_word = out.galley.rows.iter().any(|r| r.rect().translate(out.galley_pos.to_vec2()).contains(p));
                if b > a && over_word && before != Some('.') {
                    let w: String = chars[a..b].iter().collect();
                    // (A name in mixed case, like Move, is the script's own.)
                    let mixed = w != w.to_ascii_uppercase() && w != w.to_ascii_lowercase();
                    if let Some((sig, what)) = builtin_doc(&w).filter(|_| !mixed) {
                        egui::Response::clone(&out.response).on_hover_ui_at_pointer(|ui| {
                            ui.set_max_width(420.0);
                            ui.label(RichText::new(sig).monospace().color(theme::accent()));
                            ui.label(what);
                        });
                    }
                }
            }
            // A script dropped in from Assets: an IMPORT of it on this line (once per script).
            if let Some(p) = out.response.dnd_release_payload::<crate::panels::AssetPath>() {
                let path = p.0.clone();
                if gex_core::neo::is_script(&path) && path != res {
                    let line = format!("IMPORT \"{}\"", path);
                    if s.text.lines().any(|l| l.trim() == line) {
                        st_status = Some(format!("{} is already imported", path));
                    } else {
                        let at = ui.ctx().pointer_latest_pos().map(|q| out.galley.cursor_from_pos(q - out.galley_pos).index.0).unwrap_or(0);
                        let chars: Vec<char> = s.text.chars().collect();
                        let start = chars[..at.min(chars.len())].iter().rposition(|c| *c == '\n').map(|i| i + 1).unwrap_or(0);
                        let end = chars[start..].iter().position(|c| *c == '\n').map(|i| start + i).unwrap_or(chars.len());
                        let indent: String = chars[start..end].iter().take_while(|c| c.is_whitespace()).collect();
                        let blank = chars[start..end].iter().all(|c| c.is_whitespace());
                        // On an empty line it fills it; otherwise it goes on a new line above.
                        let ins: Vec<char> = if blank { format!("{}{}", indent, line).chars().collect() } else { format!("{}{}\n", indent, line).chars().collect() };
                        let mut nc = chars.clone();
                        if blank {
                            nc.splice(start..end, ins);
                        } else {
                            nc.splice(start..start, ins);
                        }
                        s.text = nc.into_iter().collect();
                    }
                }
            }
            if let Some(l) = paused_here {
                let r = egui::Rect::from_min_size(egui::pos2(out.response.rect.left(), out.response.rect.top() + row_of(l) as f32 * row_h), egui::vec2(out.response.rect.width(), row_h));
                ui.painter().rect_filled(r, 0.0, theme::warn().gamma_multiply(0.12));
            }
            let target = set_cursor.map(|c| (c, c)).or(select).or(goto.map(|l| {
                // After the line's indent, ready to type.
                let indent = s.text.lines().nth(l.saturating_sub(1)).map(|x| x.chars().take_while(|c| c.is_whitespace()).count()).unwrap_or(0);
                let idx: usize = s.text.lines().take(l.saturating_sub(1)).map(|x| x.chars().count() + 1).sum::<usize>() + indent;
                (idx, idx)
            }));
            if let Some((a, b)) = target {
                let mut state = out.state.clone();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b))));
                state.store(ui.ctx(), id);
                out.response.request_focus();
            }
            // A folded block's first line ends in a "⋯" (click it to open the block).
            for &(a, b) in fold_view.regions() {
                if !fold_view.folded.contains(&a) || rows_of.get(a).copied().flatten().is_none() {
                    continue;
                }
                let Some(row) = out.galley.rows.get(a) else { continue };
                let rr = row.rect().translate(out.galley_pos.to_vec2());
                let w = row_h * 1.6;
                let badge = egui::Rect::from_min_size(egui::pos2(rr.right() + row_h * 0.4, rr.top() + row_h * 0.15), egui::vec2(w, row_h * 0.7));
                let r = ui.interact(badge, id.with(("fold", a)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let col = k.line_numbers.c();
                ui.painter().rect(badge, row_h * 0.2, theme::alpha(col, if r.hovered() { 70 } else { 35 }), egui::Stroke::new(1.0, theme::alpha(col, 120)), egui::StrokeKind::Inside);
                ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, "⋯", FontId::proportional(row_h * 0.7), col);
                let r = r.tip(format!("{} lines folded: click to show them", b - a - 1));
                if r.clicked() {
                    fold_toggle = Some(a);
                }
            }
            // The cursor never rests in folded lines: Up/Down step over them, anything else
            // (a find, a jump) opens the fold.
            if let (Some(r), None) = (out.cursor_range, target) {
                let at = r.primary.index.0;
                let chars: Vec<char> = s.text.chars().collect();
                let line = chars[..at.min(chars.len())].iter().filter(|c| **c == '\n').count();
                if let Some(h) = hidden.iter().find(|h| line >= h.0 && line <= h.1).filter(|_| !typed) {
                    let starts: Vec<usize> = std::iter::once(0).chain(chars.iter().enumerate().filter(|c| *c.1 == '\n').map(|c| c.0 + 1)).collect();
                    // Kept from where it came from.
                    let from_line = starts.iter().rposition(|s| *s <= cursor.min(chars.len())).unwrap_or(0);
                    let col = cursor.min(chars.len()) - starts[from_line];
                    let place = |l: usize| {
                        let len = starts.get(l + 1).map(|e| e - 1).unwrap_or(chars.len()) - starts[l];
                        starts[l] + col.min(len)
                    };
                    let to = if at >= cursor { place((h.1 + 1).min(starts.len() - 1)) } else { place(h.0 - 1) };
                    let mut state = out.state.clone();
                    let mut range = r;
                    range.primary = egui::text::CCursor::new(to);
                    if !ui.input(|i| i.modifiers.shift) {
                        range.secondary = range.primary;
                    }
                    state.cursor.set_char_range(Some(range));
                    state.store(ui.ctx(), id);
                    ui.ctx().request_repaint();
                } else if hidden.iter().any(|h| line >= h.0 && line <= h.1) {
                    fold_reveal = Some(line);
                }
            }
            if let Some(r) = out.cursor_range {
                let p = out.galley.pos_from_cursor(r.primary);
                cursor_rect = Some(p.translate(out.galley_pos.to_vec2()));
            }
            // Working together: the others' text cursors here, and this one for them.
            if let Some(c) = collab {
                if let (true, Some(r)) = (out.response.has_focus(), out.cursor_range) {
                    c.local.script = res.to_string();
                    c.local.caret = Some(r.primary.index.0 as u32);
                    c.caret_frame = c.frame;
                }
                crate::collab::carets(ui, Some(&*c), res, &s.text, &out.galley, out.galley_pos);
            }
            // Ctrl+click: go to a function's definition.
            if out.response.clicked() && ui.input(|i| i.modifiers.command) {
                if let Some(r) = out.cursor_range {
                    let c: Vec<char> = s.text.chars().collect();
                    let (a, b) = word_at(&c, r.primary.index.0);
                    let w: String = c[a..b].iter().collect();
                    if !w.is_empty() {
                        ui.data_mut(|d| d.insert_temp(id.with("goto"), (w, Option::<(String, usize)>::None)));
                    }
                }
            }
        });
    });

    // Completion popup, from what's just been typed.
    let mut now_cursor = egui::TextEdit::load_state(ui.ctx(), id).and_then(|st| st.cursor.char_range()).map(|r| r.primary.index.0).unwrap_or(0);
    // Enter keeps the indentation (one more level after a "{", "(" or "["). Between a pair
    // ("{|}") the closing one goes on a line of its own below, back at the line's indent:
    //     {
    //         |
    //     }
    // Only when a line break was just typed: Backspace that leaves the cursor at a line's
    // start mustn't put the indent back.
    if typed && grew > 0 && now_cursor > 0 {
        let c: Vec<char> = s.text.chars().collect();
        if c.get(now_cursor - 1) == Some(&'\n') {
            if let Some((text, cursor)) = indent_after_enter(&c, now_cursor) {
                s.text = text;
                now_cursor = cursor;
                let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(now_cursor))));
                state.store(ui.ctx(), id);
            }
        }
    }
    // Closing brackets and quotes typed for you (GEX settings → Editor), and typed over when
    // you type them yourself right before one GEX put in.
    if typed && grew == 1 && now_cursor > 0 && crate::view_tools::prefs().auto_close && (!vim_on || s.vim.mode == Mode::Insert) {
        let auto_id = id.with("auto closed");
        let auto_at: Option<usize> = ui.data(|d| d.get_temp(auto_id));
        let c: Vec<char> = s.text.chars().collect();
        if let Some((text, at)) = auto_close(&c, now_cursor, auto_at) {
            s.text = text;
            ui.data_mut(|d| d.insert_temp(auto_id, at));
            if at.is_none() {
                // Typed over: the cursor is past the one that was there already.
                let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(now_cursor))));
                state.store(ui.ctx(), id);
            }
        }
    }
    if typed && (!vim_on || s.vim.mode == Mode::Insert) {
        let c: Vec<char> = s.text.chars().collect();
        let (a, _) = word_at(&c, now_cursor);
        let prefix: String = c[a..now_cursor.min(c.len())].iter().collect();
        let in_comment = c[..a].iter().rposition(|x| *x == '\n').map(|p| p + 1).map(|ls| c[ls..a].iter().collect::<String>().contains(">>")).unwrap_or(false);
        popup = if prefix.chars().count() >= 2 && !in_comment {
            let items = completions(&s.text, &prefix);
            (!items.is_empty()).then_some((items, 0))
        } else {
            None
        };
    } else if !focused {
        popup = None;
    }
    if let (Some((items, sel)), Some(r)) = (&popup, cursor_rect) {
        egui::Area::new(completion_id).fixed_pos(r.left_bottom()).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                for (i, (w, kind)) in items.iter().enumerate() {
                    let help = builtin_doc(w).map(|(sig, what)| format!("{}  {}", sig, what));
                    let r = ui.add(egui::Button::selectable(i == *sel, RichText::new(format!("{}  ", w)).monospace()).right_text(RichText::new(*kind).small().color(theme::text_dim())));
                    if let Some(h) = help {
                        r.tip(h);
                    }
                }
                // The chosen one's inputs, as a hint (nothing is typed in).
                if let Some((sig, what)) = items.get(*sel).and_then(|(w, _)| builtin_doc(w)) {
                    ui.separator();
                    ui.label(RichText::new(sig).monospace().color(theme::accent()));
                    ui.add(egui::Label::new(RichText::new(what).small()).wrap());
                }
                ui.label(RichText::new("Tab to take it, Up/Down to choose").small().color(theme::text_dim()));
            });
        });
    }
    ui.data_mut(|d| match popup {
        Some(p) => {
            d.insert_temp(completion_id, p);
        }
        None => d.remove::<(Vec<(String, &'static str)>, usize)>(completion_id),
    });

    if fold_toggle.is_some() || fold_reveal.is_some() {
        let text = st.scripts.get(res).map(|s| s.text.clone()).unwrap_or_default();
        let fm = st.folds.for_project(&dir);
        let f = fm.script(res, &text, now_t);
        if let Some(l) = fold_toggle {
            if !f.folded.remove(&l) {
                f.folded.insert(l);
            }
        }
        if let Some(l) = fold_reveal {
            f.reveal(l);
        }
        fm.changed(res, now_t);
        ui.ctx().request_repaint();
    }
    st.folds.tick(now_t);
    if let Some(l) = toggle_bp {
        if l >= 1 && l <= lines {
            st.toggle_breakpoint(res, l);
        }
    }
    if let Some(l) = edit_condition {
        let now = st.bp_conditions.get(&(res.to_string(), l)).cloned().unwrap_or_default();
        st.bp_edit = Some((res.to_string(), l, now));
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("bp condition focus"), true));
    }
    condition_window(ui.ctx(), st);
    if save {
        st.save_script(res);
    }
    if open_jlb {
        crate::jlb_docs::open(st);
    }
    if ui.data(|d| d.get_temp::<bool>(egui::Id::new("vim wants command"))).unwrap_or(false) {
        ui.data_mut(|d| d.remove::<bool>(egui::Id::new("vim wants command")));
        st.open_command = true;
    }
    // Go to a definition (F12 or Ctrl+click).
    if let Some((w, _)) = ui.data_mut(|d| d.remove_temp::<(String, Option<(String, usize)>)>(id.with("goto"))) {
        match find_definition(st, res, &w) {
            Some((file, line)) => st.open_script(&file, Some(line)),
            None => st.status = format!("no DEF {}( found in the project", w),
        }
    }
    if let Some(m) = st_status {
        st.status = m;
    }
    if let Some(w) = f1_command {
        st.commands_open = true;
        st.commands_show = (!w.is_empty()).then_some(w);
    }
}

fn find_definition_text(text: &str, name: &str) -> Option<usize> {
    text.lines().position(|l| gex_script::casing::def_rest(l).is_some_and(|r| r.starts_with(&format!("{}(", name)))).map(|l| l + 1)
}

fn st_open_command(ui: &egui::Ui) {
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("vim wants command"), true));
}

/// The little window for a breakpoint's condition (right-click a line number).
fn condition_window(ctx: &egui::Context, st: &mut EditorState) {
    let Some((res, line, mut text)) = st.bp_edit.take() else { return };
    let mut open = true;
    let mut done = None;
    let first = ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("bp condition focus"))).unwrap_or(false);
    let mut w = egui::Window::new(format!("Breakpoint on line {}", line)).id(egui::Id::new("bp condition")).collapsible(false).resizable(false).open(&mut open);
    if first {
        if let Some(p) = ctx.pointer_latest_pos() {
            w = w.current_pos(p + egui::vec2(12.0, -10.0));
        }
    }
    w.show(ctx, |ui| {
        ui.label("Stop only when this is TRUE (empty: always stop):");
        let r = ui.add(egui::TextEdit::singleline(&mut text).hint_text("hp < 10 AND self.x > 300").font(egui::TextStyle::Monospace).desired_width(280.0));
        if first {
            r.request_focus();
        }
        let enter = (r.has_focus() || r.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            if ui.button("Set").tip("Keeps this condition: the game stops here only when it's true.").clicked() || enter {
                done = Some(true);
            }
            if ui.button("Remove breakpoint").tip("The game no longer stops at this line.").clicked() {
                done = Some(false);
            }
        });
    });
    match done {
        Some(true) => st.set_breakpoint_condition(&res, line, &text),
        Some(false) => {
            st.set_breakpoint_condition(&res, line, "");
            if st.breakpoints.get(&res).is_some_and(|b| b.contains(&line)) {
                st.toggle_breakpoint(&res, line);
            }
        }
        None if open => st.bp_edit = Some((res, line, text)),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tab_and_shift_tab_shift_selected_lines() {
        let t = "a\n\tb\n\n    c\nd";
        // From inside "a" to the start of "d": a, b, the empty line and c.
        let (s, a, h) = super::shift_lines(t, 1, 12, false);
        assert_eq!(s, "\ta\n\t\tb\n\n\t    c\nd");
        assert_eq!((a, h), (2, 15));
        let (s2, _, _) = super::shift_lines(&s, a, h, true);
        assert_eq!(s2, t);
        // Shift+Tab with nothing selected: this line only; four spaces count as one step.
        assert_eq!(super::shift_lines(t, 10, 10, true).0, "a\n\tb\n\nc\nd");
    }

    #[test]
    fn outside_names_set_in_functions_are_pointed_out() {
        let text = "hits = 0\nover = FALSE\nDEF on_hit(n) {\n    hits += 1\n    LOCAL over = TRUE\n    over = FALSE\n    n = 2\n}\nDEF on_enter() { over = TRUE }\nDEF fine() {\n    GLOBAL hits = 0\n    PRINT(\"hits = 3\")\n    IF hits == 0 { RETURN 1 }\n}\n";
        let found = super::outside_names_set(text);
        assert_eq!(found.iter().map(|(l, _)| *l).collect::<Vec<_>>(), vec![4, 9], "{:?}", found);
        // GEX's own scripts are fine.
        let demo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/demo/scripts");
        for f in gex_core::disk::read_dir(demo).unwrap() {
            let f = f.unwrap().path();
            assert_eq!(super::outside_names_set(&gex_core::disk::read_to_string(&f).unwrap()), vec![], "{}", f.display());
        }
        for (_, text) in crate::tutorial::scripts_for_tests() {
            assert_eq!(super::outside_names_set(text), vec![], "{}", text);
        }
    }

    use super::{check, completions, indent_after_enter, outside_names_set};

    #[test]
    fn indent_steps_can_be_spaces() {
        let (s, a, h) = super::shift_lines_with("a\nb", 0, 3, false, "  ");
        assert_eq!((s.as_str(), a, h), ("  a\n  b", 0, 7));
        assert_eq!(super::shift_lines_with(&s, a, h, true, "  ").0, "a\nb");
        let c: Vec<char> = "if x {\n".chars().collect();
        assert_eq!(super::indent_after_enter_with(&c, 7, "  ").unwrap().0, "if x {\n  ");
        // A line indented with a tab keeps tabs.
        let c: Vec<char> = "\tif x {\n".chars().collect();
        assert_eq!(super::indent_after_enter_with(&c, 8, "  ").unwrap().0, "\tif x {\n\t\t");
    }

    #[test]
    fn brackets_and_quotes_close_themselves() {
        let typed = |t: &str, auto: Option<usize>| {
            let at = t.find('|').unwrap();
            let c: Vec<char> = t.replace('|', "").chars().collect();
            super::auto_close(&c, at, auto)
        };
        assert_eq!(typed("f(|", None), Some(("f()".into(), Some(2))));
        assert_eq!(typed("say(\"|)", None), Some(("say(\"\")".into(), Some(5))));
        // Not before a word, not a quote ending a word.
        assert_eq!(typed("(|x", None), None);
        assert_eq!(typed("don'|", None), None);
        // Typing the closer GEX put in goes over it.
        assert_eq!(typed("f()|)", Some(3)), Some(("f()".into(), None)));
        assert_eq!(typed("f()|)", None), None);
    }

    fn enter(text: &str) -> (String, usize) {
        // `|` marks the cursor; a line break is typed there.
        let at = text.find('|').unwrap();
        let typed = format!("{}\n{}", &text[..at], &text[at + 1..]);
        let c: Vec<char> = typed.chars().collect();
        indent_after_enter(&c, at + 1).unwrap_or((typed.clone(), at + 1))
    }

    #[test]
    fn colors_every_kind_of_word() {
        let k = crate::code_schemes::find("Monokai").unwrap().apply(&crate::themes::CodeLook::default());
        let src = "def jump(h) {\n\tif key_down(\"a\\\") AND x > 0x1F { PRINT('a\\tb') }\n\tmove = 2\n\tmove(1) >> note\n\tRETURN TRUE\n}\n$speed";
        let job = super::highlight_job(src, super::FontId::monospace(12.0), &k);
        let ink = |w: &str| {
            let at = src.find(w).unwrap();
            let s = job.sections.iter().find(|s| s.byte_range.start.0 <= at && at < s.byte_range.end.0).unwrap();
            assert!(s.byte_range.end.0 >= at + w.len(), "{} is all one color", w);
            s.format.color
        };
        assert_eq!(ink("def"), k.keyword.color.c());
        assert_eq!(ink("jump"), k.function.unwrap().color.c());
        assert_eq!(ink("if"), k.keyword.color.c());
        assert_eq!(ink("key_down"), k.engine.color.c());
        // Double quotes are as written: the backslash doesn't run on past the end.
        assert_eq!(ink("\"a\\\""), k.string.color.c());
        assert_eq!(ink("AND"), k.keyword.color.c());
        assert_eq!(ink("0x1F"), k.number.color.c());
        assert_eq!(ink("PRINT"), k.builtin.color.c());
        assert_eq!(ink("\\t"), k.constant.unwrap().color.c());
        // The script's own `move` isn't the command MOVE.
        assert_ne!(ink("move"), k.engine.color.c());
        assert_eq!(ink(">> note"), k.comment.color.c());
        assert_eq!(ink("TRUE"), k.constant.unwrap().color.c());
        assert_eq!(ink("$speed"), k.event.color.c());
    }

    #[test]
    fn enter_between_brackets_opens_a_block() {
        let (t, cur) = enter("DEF f() {|}");
        assert_eq!(t, "DEF f() {\n\t\n}");
        assert_eq!(cur, "DEF f() {\n\t".chars().count());
        // Indented with spaces: four more, and the closer back at the line's indent.
        let (t, _) = enter("    IF a {|}");
        assert_eq!(t, "    IF a {\n        \n    }");
        let (t, _) = enter("x = foo(|)");
        assert_eq!(t, "x = foo(\n\t\n)");
        let (t, _) = enter("t = [|  ]");
        assert_eq!(t, "t = [\n\t\n]");
        // After an opener with no closer: just one more step.
        let (t, _) = enter("IF a {|");
        assert_eq!(t, "IF a {\n\t");
        // Otherwise the line's own indent.
        let (t, _) = enter("\tx = 1|");
        assert_eq!(t, "\tx = 1\n\t");
    }

    #[test]
    fn names_with_capitals_are_own_names() {
        gex_script::commands::register();
        // No syntax error, suggested while typing, and the missing-GLOBAL hint still works.
        assert!(check(&gex_script::casing::source("res://a.jlb", "Score = 0\ndef addPoints(N) {\n\tScore = Score + N\n}\n".into())).is_empty());
        assert!(completions("playerName = 1\nMAX_SPEED = 2\n", "pla").iter().any(|(w, _)| w == "playerName"));
        assert!(completions("MAX_SPEED = 2\n", "MAX").iter().any(|(w, _)| w == "MAX_SPEED"));
        let found = outside_names_set("Score = 0\ndef addPoints(N) {\n\tScore = Score + N\n}\n");
        assert_eq!(found.len(), 1, "{:?}", found);
        assert_eq!(found[0].0, 3);
    }
}
