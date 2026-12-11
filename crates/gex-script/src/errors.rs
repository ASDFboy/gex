//! Script errors as GEX shows them: one plain headline (where, what, and a hint for the usual
//! mistakes), the line of code, and the call chain and variables kept apart, shortened, for
//! a fold-out.

use jlb::value::{ErrorInfo, Value};

/// A value, at most `max` characters long (a table shows its first few entries).
fn short(v: &Value, max: usize) -> String {
    let s = jlb::value::repr(v);
    if s.chars().count() <= max {
        return s;
    }
    let cut: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut)
}

/// How many single-letter changes turn `a` into `b`.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let cur = row[j + 1];
            row[j + 1] = (prev + (ca != b[j]) as usize).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// Every name the failing code could see: its function's locals, the file's variables and
/// the object's own entries (self.<name>).
fn names_in_reach(e: &ErrorInfo) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, _, vars) in e.frames.iter().take(1) {
        out.extend(vars.iter().map(|(k, _)| k.to_string()));
    }
    for (k, v) in &e.outside {
        out.push(k.to_string());
        if &**k == "self" {
            if let Value::Table(t, _) = v {
                out.extend(t.named.iter().map(|(k, _)| k.to_string()));
            }
        }
    }
    out.extend(crate::commands::COMMANDS.iter().map(|c| c.0.to_string()));
    out
}

/// A hint for the usual mistakes behind a message (None when there's nothing to add).
pub fn hint(msg: &str, e: Option<&ErrorInfo>) -> Option<String> {
    if msg.contains("can't be used as TRUE or FALSE") {
        return Some(if msg.starts_with("the text") {
            "IF, WHILE, AND, OR and NOT need TRUE or FALSE. To test text, compare it: name == \"Bob\"".into()
        } else {
            "IF, WHILE, AND, OR and NOT need TRUE or FALSE. To test a number, compare it: distance < 100, lives == 0".into()
        });
    }
    if let Some(name) = msg.strip_suffix(" isn't defined") {
        let close = e.map(names_in_reach).unwrap_or_default().into_iter().filter(|c| c != name).map(|c| (edit_distance(&c.to_lowercase(), &name.to_lowercase()), c)).filter(|(d, c)| *d <= if c.len() <= 4 { 1 } else { 2 }).min_by_key(|(d, _)| *d);
        return Some(match close {
            Some((_, c)) => format!("Did you mean {}?", c),
            None => format!("Give it a value before using it ({} = 0), or for another object's property use OBJECT(\"Name\").{}", name, name),
        });
    }
    if let Some(rest) = msg.strip_prefix("couldn't find the file ") {
        if !rest.starts_with("res://") {
            return Some("IMPORT and LOAD paths start from this script's folder; res://... starts from the project's".into());
        }
    }
    if msg.contains(" takes ") && msg.contains(" inputs, but got ") {
        let name = msg.split_whitespace().next().unwrap_or("");
        if let Some(c) = crate::commands::COMMANDS.iter().find(|c| c.0 == name) {
            return Some(format!("{}{}: {}", c.0, c.1, c.2));
        }
    }
    if msg.contains("needs a file name in quotes") || msg.contains("needs the file name in quotes") {
        return None;
    }
    None
}

/// The error in GEX's words: (headline, details). The headline says where and what, with a
/// hint and the line of code; the details hold the call chain and variables.
pub fn friendly(e: &ErrorInfo) -> (String, String) {
    let file = if e.file.is_empty() { "a script".to_string() } else { e.file.clone() };
    let mut head = format!("{}, line {}: {}", file, e.line, e.msg);
    let code = (!e.path.is_empty() && e.line > 0)
        .then(|| gex_core::disk::read_to_string(&e.path).ok())
        .flatten()
        .and_then(|t| t.lines().nth(e.line - 1).map(|l| l.trim().to_string()))
        .filter(|l| !l.is_empty());
    if let Some(c) = code {
        head.push_str(&format!("\n    {}", c));
    }
    if let Some(h) = hint(&e.msg, Some(e)) {
        head.push_str(&format!("\n    → {}", h));
    }
    let mut d = String::new();
    if !e.frames.is_empty() {
        d.push_str("Called from:");
        for (name, line, _) in &e.frames {
            d.push_str(&format!("\n    {}()  line {}", name, line));
        }
    }
    if e.traced {
        let rows: Vec<(String, &jlb::value::VarList)> = e.frames.iter().map(|f| (format!("in {}():", f.0), &f.2)).chain(std::iter::once(("outside:".to_string(), &e.outside))).collect();
        for (label, vars) in rows {
            if vars.is_empty() {
                continue;
            }
            if !d.is_empty() {
                d.push('\n');
            }
            d.push_str(&format!("Variables {}", label));
            for (k, v) in vars.iter() {
                d.push_str(&format!("\n    {} = {}", k, short(v, 90)));
            }
        }
    }
    (head, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_for_the_usual_mistakes() {
        assert!(hint("404.7 can't be used as TRUE or FALSE (only 1 and 0 can)", None).unwrap().contains("compare it"));
        let mut e = jlb::value::fault("scroe isn't defined");
        if let jlb::value::Fault::Error(info) = &mut e {
            info.outside = vec![("score".into(), Value::Null)];
            assert_eq!(hint(&info.msg, Some(&**info)).unwrap(), "Did you mean score?");
        }
        assert!(hint("HEIGHT_AT takes 3 inputs, but got 2", None).unwrap().starts_with("HEIGHT_AT(terrain, x, z)"));
        assert!(hint("couldn't find the file helpers.jlb", None).unwrap().contains("res://"));
        assert_eq!(hint("something else", None), None);
    }
}
