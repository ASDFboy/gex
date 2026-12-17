//! Built-in names in any case: in GEX, `print(x)`, `if lives == 0 { ... }` and `move(self, 1, 0)`
//! work like their capital forms. JLB itself only knows the capital forms, so scripts are read
//! through `source`, which turns built-in names written in small letters into capitals before
//! JLB sees them (same length, so lines and columns stay where they are).
//!
//! A script's own names win: a variable, function or input called `move` stays `move`.

use std::collections::HashSet;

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
    upper_builtins(&gex_core::neo::source(path, text))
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
    let mut c: Vec<char> = src.chars().collect();
    let ws = words(&c);
    let text = |c: &[char], w: &(usize, usize)| c[w.0..w.1].iter().collect::<String>();
    let own = own_in(&c, &ws);
    for w in &ws {
        let word = text(&c, w);
        if word.chars().any(|ch| ch.is_uppercase()) || own.contains(&word) {
            continue;
        }
        // self.text, [frame: 3]: names of entries, not built-ins.
        if prev_char(&c, w.0) == '.' || (next_char(&c, w.1) == ':' && next_char(&c, next_index(&c, w.1) + 1) != '=') {
            continue;
        }
        let upper = word.to_ascii_uppercase();
        if is_builtin(&upper) {
            for (i, ch) in upper.chars().enumerate() {
                c[w.0 + i] = ch;
            }
        }
    }
    c.into_iter().collect()
}

/// The script's own names (in small letters): these win over a built-in's name.
pub fn own_names(src: &str) -> HashSet<String> {
    let c: Vec<char> = src.chars().collect();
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
}
