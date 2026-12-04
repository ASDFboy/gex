//! JLB Docs: the .jlb language reference (third_party/jlb/docs), built in and searchable,
//! next to GEX Docs (the engine's commands) in script windows.

use std::sync::OnceLock;

use eframe::egui::{self, text::LayoutJob, Color32, FontId, RichText, TextFormat};

use crate::theme;

const FILES: &[(&str, &str)] = &[
    ("Getting started", include_str!("../../../third_party/jlb/docs/01-getting-started.md")),
    ("Syntax and style", include_str!("../../../third_party/jlb/docs/02-syntax.md")),
    ("Values and types", include_str!("../../../third_party/jlb/docs/03-values-and-types.md")),
    ("Operators", include_str!("../../../third_party/jlb/docs/04-operators.md")),
    ("Control flow", include_str!("../../../third_party/jlb/docs/05-control-flow.md")),
    ("Functions", include_str!("../../../third_party/jlb/docs/06-functions.md")),
    ("Tables and text", include_str!("../../../third_party/jlb/docs/07-tables-and-text.md")),
    ("Errors", include_str!("../../../third_party/jlb/docs/08-errors.md")),
    ("Programs, files and modules", include_str!("../../../third_party/jlb/docs/09-programs-and-files.md")),
    ("Built-in commands", include_str!("../../../third_party/jlb/docs/10-built-ins.md")),
    ("Tasks", include_str!("../../../third_party/jlb/docs/11-tasks.md")),
    ("Graphics", include_str!("../../../third_party/jlb/docs/12-graphics.md")),
    ("Quick reference", include_str!("../../../third_party/jlb/docs/README.md")),
];

/// Chapters about .jlb programs run on their own, not in a GEX game.
const OUTSIDE_GEX: &[&str] = &["Graphics"];

#[derive(Debug, Clone, PartialEq)]
enum Block {
    Heading(u8, String),
    Para(String),
    Item(String),
    Quote(String),
    Code(String, String),
    Table(Vec<Vec<String>>),
}

struct Chapter {
    title: &'static str,
    blocks: Vec<Block>,
    /// (heading, its block, all the text under it in lowercase) for search.
    sections: Vec<(String, usize, String)>,
}

fn parse(md: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let flush = |para: &mut Vec<&str>, out: &mut Vec<Block>| {
        if !para.is_empty() {
            out.push(Block::Para(para.join(" ")));
            para.clear();
        }
    };
    let mut lines = md.lines().peekable();
    while let Some(line) = lines.next() {
        let t = line.trim_end();
        if let Some(lang) = t.trim_start().strip_prefix("```") {
            flush(&mut para, &mut out);
            let mut code = Vec::new();
            for l in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                code.push(l);
            }
            out.push(Block::Code(lang.trim().to_string(), code.join("\n")));
        } else if t.starts_with('#') {
            flush(&mut para, &mut out);
            let level = t.chars().take_while(|c| *c == '#').count() as u8;
            out.push(Block::Heading(level, t.trim_start_matches('#').trim().to_string()));
        } else if t.starts_with('|') {
            flush(&mut para, &mut out);
            let mut rows = vec![cells(t)];
            while let Some(n) = lines.peek().filter(|n| n.trim_start().starts_with('|')) {
                let r = cells(n);
                if !r.iter().all(|c| c.chars().all(|ch| matches!(ch, '-' | ':' | ' '))) {
                    rows.push(r);
                }
                lines.next();
            }
            out.push(Block::Table(rows));
        } else if let Some(i) = t.trim_start().strip_prefix("- ").or_else(|| t.trim_start().strip_prefix("* ")) {
            flush(&mut para, &mut out);
            out.push(Block::Item(i.to_string()));
        } else if t.trim_start().split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) {
            flush(&mut para, &mut out);
            out.push(Block::Item(t.trim_start().to_string()));
        } else if let Some(q) = t.strip_prefix('>').filter(|_| !t.starts_with(">>")) {
            flush(&mut para, &mut out);
            out.push(Block::Quote(q.trim().to_string()));
        } else if t.trim().is_empty() || t.trim_start().starts_with("![") {
            flush(&mut para, &mut out);
        } else if let (Some(Block::Item(prev)), true) = (out.last_mut(), para.is_empty() && line.starts_with("  ")) {
            // A list item carried on to the next line.
            prev.push(' ');
            prev.push_str(t.trim());
        } else {
            para.push(t.trim());
        }
    }
    flush(&mut para, &mut out);
    out
}

fn cells(line: &str) -> Vec<String> {
    let t = line.trim().trim_start_matches('|').trim_end_matches('|');
    // A | inside `code` belongs to the code.
    let mut out = vec![String::new()];
    let mut code = false;
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '`' => {
                code = !code;
                out.last_mut().unwrap().push(c);
            }
            '\\' if chars.peek() == Some(&'|') => {
                out.last_mut().unwrap().push('|');
                chars.next();
            }
            '|' if !code => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out.into_iter().map(|c| c.trim().to_string()).collect()
}

fn plain(text: &str) -> String {
    text.replace(['`', '*'], "")
}

fn chapters() -> &'static [Chapter] {
    static C: OnceLock<Vec<Chapter>> = OnceLock::new();
    C.get_or_init(|| {
        FILES
            .iter()
            .map(|(title, md)| {
                let blocks = parse(md);
                let mut sections: Vec<(String, usize, String)> = Vec::new();
                for (i, b) in blocks.iter().enumerate() {
                    let text = match b {
                        Block::Heading(_, h) => {
                            sections.push((plain(h), i, String::new()));
                            plain(h)
                        }
                        Block::Para(t) | Block::Item(t) | Block::Quote(t) => plain(t),
                        Block::Code(_, c) => c.clone(),
                        Block::Table(rows) => rows.iter().flatten().map(|c| plain(c)).collect::<Vec<_>>().join(" "),
                    };
                    if sections.is_empty() {
                        sections.push((title.to_string(), 0, String::new()));
                    }
                    let s = sections.last_mut().unwrap();
                    s.2.push_str(&text.to_lowercase());
                    s.2.push('\n');
                }
                Chapter { title, blocks, sections }
            })
            .collect()
    })
}

/// Text with `code`, **bold** and [links](...) (shown as their words).
fn inline(ui: &egui::Ui, text: &str, size: f32, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let normal = TextFormat { font_id: FontId::proportional(size), color, ..Default::default() };
    let bold = TextFormat { color: theme::text(), ..normal.clone() };
    let code = TextFormat { font_id: FontId::monospace(size - 1.0), color: theme::c_builtin(), background: theme::alpha(theme::gray(), 50), ..Default::default() };
    let mut rest = text;
    while !rest.is_empty() {
        let next = ["`", "**", "["].iter().filter_map(|m| rest.find(m).map(|i| (i, *m))).min();
        let Some((i, m)) = next else {
            job.append(rest, 0.0, normal.clone());
            break;
        };
        job.append(&rest[..i], 0.0, normal.clone());
        let after = &rest[i + m.len()..];
        match m {
            "`" => match after.find('`') {
                Some(e) => {
                    job.append(&after[..e], 0.0, code.clone());
                    rest = &after[e + 1..];
                }
                None => {
                    job.append(&rest[i..], 0.0, normal.clone());
                    break;
                }
            },
            "**" => match after.find("**") {
                Some(e) => {
                    job.append(&after[..e], 0.0, bold.clone());
                    rest = &after[e + 2..];
                }
                None => {
                    job.append(&rest[i..], 0.0, normal.clone());
                    break;
                }
            },
            _ => match (after.find("]("), after.find(')')) {
                (Some(a), Some(b)) if a < b => {
                    job.append(&after[..a], 0.0, TextFormat { color: theme::accent(), ..normal.clone() });
                    rest = &after[b + 1..];
                }
                _ => {
                    job.append("[", 0.0, normal.clone());
                    rest = after;
                }
            },
        }
    }
    job.wrap.max_width = ui.available_width();
    job
}

/// A link in the text to another chapter ("06-functions.md") opens it.
fn chapter_of_link(text: &str) -> Option<usize> {
    let name = text.split("](").nth(1)?.split(')').next()?;
    let n: usize = name.split('-').next()?.parse().ok()?;
    (1..FILES.len()).contains(&n).then_some(n - 1)
}

/// Sections whose heading or text has every word of `query`: (chapter, chapter title,
/// heading, block).
pub fn search(query: &str) -> Vec<(usize, &'static str, String, usize)> {
    let f = query.trim().to_lowercase();
    let words: Vec<&str> = f.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, c) in chapters().iter().enumerate() {
        for (h, b, t) in &c.sections {
            if words.iter().all(|w| t.contains(w) || h.to_lowercase().contains(w)) {
                out.push((i, c.title, h.clone(), *b));
            }
        }
    }
    out
}

/// Shows a section of JLB Docs (opened from GEX Docs' search).
pub fn show(st: &mut crate::state::EditorState, ctx: &egui::Context, chapter: usize, block: usize) {
    let id = egui::Id::new("jlb docs");
    let filter: String = ctx.data(|d| d.get_temp::<(String, usize, Option<usize>)>(id)).map(|s| s.0).unwrap_or_default();
    ctx.data_mut(|d| d.insert_temp(id, (filter, chapter, Some(block))));
    open(st);
}

/// A JLB built-in's inputs and what it does, from the Built-in commands chapter's tables
/// (a row starting `NAME(...)`).
pub fn builtin(upper: &str) -> Option<(String, String)> {
    static ROWS: OnceLock<Vec<(String, String)>> = OnceLock::new();
    let rows = ROWS.get_or_init(|| {
        let mut out = Vec::new();
        for c in chapters() {
            for b in &c.blocks {
                if let Block::Table(rows) = b {
                    for r in rows.iter().filter(|r| r.len() >= 2) {
                        out.push((r[0].clone(), plain(&r[1])));
                    }
                }
            }
        }
        out
    });
    let want = format!("`{}(", upper);
    let want_bare = format!("`{}`", upper);
    let (cell, what) = rows.iter().find(|(c, _)| c.contains(&want) || c.contains(&want_bare))?;
    // The cell can name a few (`ROUND(x)`, `FLOOR(x)`): this one's.
    let sig = cell.split('`').find(|p| p.starts_with(&format!("{}(", upper)) || *p == upper).unwrap_or(upper).to_string();
    Some((sig, what.clone()))
}

/// GEX Docs' page for a command, asked for from JLB Docs (picked up by the workspace).
pub const OPEN_GEX_COMMAND: &str = "open gex command";

/// Opens JLB Docs (or brings it to the front).
pub fn open(st: &mut crate::state::EditorState) {
    st.jlb_docs_open = true;
    crate::docks::focus(crate::docks::Pane::JlbDocs);
}

pub fn page(ui: &mut egui::Ui) {
    let id = egui::Id::new("jlb docs");
    // (search, chapter, section block to scroll to once)
    let (mut filter, mut pick, mut goto): (String, usize, Option<usize>) = ui.data(|d| d.get_temp(id)).unwrap_or((String::new(), 0, None));
    let all = chapters();
    egui::Panel::left("jlb docs list").resizable(true).default_size(230.0).min_size(160.0).show(ui, |ui| {
        ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Search the JLB docs").desired_width(f32::INFINITY));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let f = filter.trim().to_lowercase();
            if f.is_empty() {
                for (i, c) in all.iter().enumerate() {
                    if ui.selectable_label(pick == i, RichText::new(c.title).strong()).clicked() {
                        pick = i;
                        goto = Some(0);
                    }
                    if pick == i {
                        for (h, b, _) in c.sections.iter().skip(1) {
                            if ui.selectable_label(false, RichText::new(format!("   {}", h)).small()).clicked() {
                                goto = Some(*b);
                            }
                        }
                    }
                }
            } else {
                let words: Vec<&str> = f.split_whitespace().collect();
                let mut any = false;
                for (i, c) in all.iter().enumerate() {
                    let hits: Vec<_> = c.sections.iter().filter(|(h, _, t)| words.iter().all(|w| t.contains(w) || h.to_lowercase().contains(w))).collect();
                    if hits.is_empty() {
                        continue;
                    }
                    any = true;
                    ui.add_space(6.0);
                    ui.label(RichText::new(c.title.to_uppercase()).small().color(theme::text_dim()));
                    for (h, b, _) in hits {
                        if ui.selectable_label(pick == i && goto == Some(*b), h.as_str()).clicked() {
                            pick = i;
                            goto = Some(*b);
                        }
                    }
                }
                // The engine's commands too (they're in GEX Docs).
                let cmds: Vec<_> = gex_script::commands::COMMANDS.iter().filter(|c| words.iter().all(|w| c.0.to_lowercase().contains(w) || c.2.to_lowercase().contains(w))).take(30).collect();
                if !cmds.is_empty() {
                    any = true;
                    ui.add_space(6.0);
                    ui.label(RichText::new("IN GEX DOCS").small().color(theme::text_dim()));
                    for c in cmds {
                        if ui.selectable_label(false, RichText::new(c.0).monospace()).on_hover_text(c.2).clicked() {
                            ui.data_mut(|d| d.insert_temp(egui::Id::new(OPEN_GEX_COMMAND), c.0.to_string()));
                        }
                    }
                }
                if !any {
                    ui.label(RichText::new("Nothing found").color(theme::text_dim()));
                }
            }
        });
    });
    egui::CentralPanel::default().show(ui, |ui| {
        let c = &all[pick.min(all.len() - 1)];
        egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(("jlb doc", pick)).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(820.0));
            if OUTSIDE_GEX.contains(&c.title) {
                ui.label(RichText::new("This chapter is about .jlb programs run by themselves. In a GEX game, draw with the engine's DRAW_ commands (GEX Docs → Drawing) instead.").color(theme::warn()));
                ui.add_space(6.0);
            }
            for (i, b) in c.blocks.iter().enumerate() {
                let r = match b {
                    Block::Heading(level, h) => {
                        ui.add_space(if *level <= 1 { 4.0 } else { 10.0 });
                        let size = match level {
                            1 => 24.0,
                            2 => 19.0,
                            _ => 16.0,
                        };
                        ui.label(RichText::new(plain(h)).size(size).strong().color(if *level <= 2 { theme::accent() } else { theme::text() }))
                    }
                    Block::Para(t) => {
                        let r = ui.label(inline(ui, t, 14.0, theme::text()));
                        if let Some(n) = chapter_of_link(t).filter(|_| r.clicked()) {
                            pick = n;
                        }
                        r
                    }
                    Block::Item(t) => {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("•").color(theme::text_dim()));
                            let r = ui.add(egui::Label::new(inline(ui, t, 14.0, theme::text())).sense(egui::Sense::click()));
                            if let Some(n) = chapter_of_link(t).filter(|_| r.clicked()) {
                                pick = n;
                                goto = Some(0);
                            }
                        })
                        .response
                    }
                    Block::Quote(t) => ui.label(inline(ui, t, 13.5, theme::text_dim())),
                    Block::Code(lang, code) => {
                        let r = egui::Frame::new()
                            .fill(theme::alpha(Color32::BLACK, 90))
                            .inner_margin(10.0)
                            .corner_radius(4.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if lang.is_empty() || lang == "jlb" {
                                    ui.label(crate::code::highlight(&code.replace('\t', "    "), FontId::monospace(13.5)));
                                } else {
                                    ui.label(RichText::new(code).monospace().size(13.0));
                                }
                            })
                            .response;
                        r.context_menu(|ui| {
                            if ui.button("Copy").clicked() {
                                ui.ctx().copy_text(code.clone());
                                ui.close();
                            }
                        });
                        r
                    }
                    Block::Table(rows) => {
                        egui::Grid::new(("jlb table", pick, i))
                            .striped(true)
                            .spacing([14.0, 5.0])
                            .show(ui, |ui| {
                                for (n, row) in rows.iter().enumerate() {
                                    for cell in row {
                                        if n == 0 {
                                            ui.label(RichText::new(plain(cell)).strong().size(13.0));
                                        } else {
                                            ui.label(inline(ui, cell, 13.0, theme::text()));
                                        }
                                    }
                                    ui.end_row();
                                }
                            })
                            .response
                    }
                };
                if goto == Some(i) {
                    r.scroll_to_me(Some(egui::Align::TOP));
                    goto = None;
                }
                ui.add_space(4.0);
            }
            // A chapter jumped to from a link or the list starts at the top.
            if goto == Some(0) {
                goto = None;
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(id, (filter, pick, goto)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_ins_have_docs_and_search_looks_inside() {
        let (sig, what) = super::builtin("ROUND").unwrap();
        assert!(sig.starts_with("ROUND(") && what.contains("round"), "{} / {}", sig, what);
        assert!(super::search("round").iter().any(|h| h.1 == "Built-in commands"));
        assert!(crate::code::builtin_doc("spawn").is_some(), "GEX commands, in any case");
    }

    #[test]
    fn every_chapter_reads() {
        for c in chapters() {
            assert!(!c.blocks.is_empty(), "{}", c.title);
            assert!(matches!(c.blocks[0], Block::Heading(1, _)), "{} starts with its title", c.title);
        }
        let b = parse("# T\n\nsome `x | y` text\nmore\n\n| a | b |\n|---|---|\n| `c\\|d` | e |\n\n```\nPRINT(1)\n```\n- one\n  two\n");
        assert_eq!(b[1], Block::Para("some `x | y` text more".into()));
        assert_eq!(b[2], Block::Table(vec![vec!["a".into(), "b".into()], vec!["`c|d`".into(), "e".into()]]));
        assert_eq!(b[3], Block::Code(String::new(), "PRINT(1)".into()));
        assert_eq!(b[4], Block::Item("one two".into()));
        // Search finds a command in its chapter.
        assert!(chapters().iter().any(|c| c.sections.iter().any(|s| s.2.contains("try"))));
    }
}
