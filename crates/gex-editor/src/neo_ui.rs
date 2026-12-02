//! The neoScript editor (see gex_core::neo): a script as rows. Each row has its trigger, its
//! conditions on the left (each can be turned around with NOT) and its actions on the right,
//! with sub-events under it. Conditions and actions are picked from the engine's commands, or
//! typed as small pieces of JLB. It opens wherever scripts do (script windows, tabs).

use eframe::egui::{self, Color32, RichText, Stroke};
use gex_core::neo::{self, Act, Cond, CondKind, Event, Sheet};

use crate::state::EditorState;
use crate::theme;
use crate::docs::Tip as _;

/// Commands that answer true or false: the checks offered for conditions.
const CHECKS: &[&str] = &["KEY_DOWN", "KEY_PRESSED", "KEY_RELEASED", "COLLIDING", "POINT_ON", "HAS_GLOBAL", "PAUSED", "ONLINE", "IS_HOST", "IS_MINE"];
const COMPARE: &[&str] = &["==", "!=", "<", "<=", ">", ">="];
const ASSIGN: &[&str] = &["=", "+=", "-=", "*=", "/="];

/// A command's inputs by name, from its summary ("(object, property, value)").
fn inputs(command: &str) -> Vec<String> {
    let sig = gex_script::commands::COMMANDS.iter().find(|c| c.0 == command).map_or("", |c| c.1);
    sig.trim_matches(|c| c == '(' || c == ')')
        .split(',')
        .map(|s| s.trim().trim_matches(|c| c == '[' || c == ']').split('=').next().unwrap_or("").trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn summary(command: &str) -> &'static str {
    gex_script::commands::COMMANDS.iter().find(|c| c.0 == command).map_or("", |c| c.2)
}

/// A change to the rows' structure, done after they're drawn.
enum Op {
    Delete(Vec<usize>),
    Up(Vec<usize>),
    Down(Vec<usize>),
    Duplicate(Vec<usize>),
    AddChild(Vec<usize>),
    AddAfter(Vec<usize>),
}

/// The list a row at `path` is in, and its place there.
fn list_of<'a>(events: &'a mut Vec<Event>, path: &[usize]) -> Option<(&'a mut Vec<Event>, usize)> {
    let (last, parents) = path.split_last()?;
    let mut list = events;
    for i in parents {
        list = &mut list.get_mut(*i)?.children;
    }
    (*last < list.len()).then_some((list, *last))
}

fn apply(sheet: &mut Sheet, op: Op) {
    match op {
        Op::Delete(p) => {
            if let Some((l, i)) = list_of(&mut sheet.events, &p) {
                l.remove(i);
            }
        }
        Op::Up(p) => {
            if let Some((l, i)) = list_of(&mut sheet.events, &p) {
                if i > 0 {
                    l.swap(i, i - 1);
                }
            }
        }
        Op::Down(p) => {
            if let Some((l, i)) = list_of(&mut sheet.events, &p) {
                if i + 1 < l.len() {
                    l.swap(i, i + 1);
                }
            }
        }
        Op::Duplicate(p) => {
            if let Some((l, i)) = list_of(&mut sheet.events, &p) {
                let e = l[i].clone();
                l.insert(i + 1, e);
            }
        }
        Op::AddChild(p) => {
            if let Some((l, i)) = list_of(&mut sheet.events, &p) {
                let trigger = l[i].trigger.clone();
                l[i].children.push(Event { trigger, ..Default::default() });
            }
        }
        Op::AddAfter(p) => {
            if let Some((l, i)) = list_of(&mut sheet.events, &p) {
                let trigger = l[i].trigger.clone();
                l.insert(i + 1, Event { trigger, ..Default::default() });
            }
        }
    }
}

/// A one-line field for a piece of JLB (an input, a value): code font, sized to fit.
fn field(ui: &mut egui::Ui, text: &mut String, hint: &str) -> egui::Response {
    let w = (text.chars().count().max(hint.chars().count()) as f32 * 7.6 + 16.0).clamp(36.0, 320.0);
    ui.add(egui::TextEdit::singleline(text).font(egui::TextStyle::Monospace).hint_text(RichText::new(hint).color(theme::text_dim())).desired_width(w))
}

fn pick(ui: &mut egui::Ui, value: &mut String, choices: &[&str], salt: impl std::hash::Hash + std::fmt::Debug) {
    egui::ComboBox::from_id_salt(salt).width(44.0).selected_text(RichText::new(value.as_str()).monospace()).show_ui(ui, |ui| {
        for c in choices {
            ui.selectable_value(value, c.to_string(), RichText::new(*c).monospace());
        }
    });
}

fn remove_button(ui: &mut egui::Ui) -> bool {
    ui.add(egui::Button::new(RichText::new("✖").small().color(theme::text_dim())).frame(false)).tip("Remove").clicked()
}

fn command_args(ui: &mut egui::Ui, command: &str, args: &mut Vec<String>) {
    let names = inputs(command);
    if args.len() < names.len() {
        args.resize(names.len(), String::new());
    }
    ui.label(RichText::new(command).monospace().strong().color(theme::accent())).on_hover_text(summary(command));
    ui.label(RichText::new("(").monospace().color(theme::text_dim()));
    for (i, a) in args.iter_mut().enumerate() {
        if i > 0 {
            ui.label(RichText::new(",").monospace().color(theme::text_dim()));
        }
        field(ui, a, names.get(i).map_or("", |s| s.as_str()));
    }
    ui.label(RichText::new(")").monospace().color(theme::text_dim()));
}

/// A condition's line. True: remove it.
fn cond_ui(ui: &mut egui::Ui, c: &mut Cond, salt: &str) -> bool {
    let mut gone = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let not = RichText::new("NOT").small().strong().color(if c.not { theme::bad() } else { theme::text_dim() });
        if ui.selectable_label(c.not, not).tip("Turned around: true when this isn't").clicked() {
            c.not = !c.not;
        }
        match &mut c.kind {
            CondKind::Compare { left, op, right } => {
                field(ui, left, "value");
                pick(ui, op, COMPARE, (salt, "op"));
                field(ui, right, "value");
            }
            CondKind::Check { command, args } => {
                let command = command.clone();
                command_args(ui, &command, args);
            }
            CondKind::Code(x) => {
                ui.label(RichText::new("JLB").small().color(theme::text_dim()));
                field(ui, x, "an expression, e.g. hp < 10 AND !dead");
            }
        }
        gone = remove_button(ui);
    });
    gone
}

/// An action's line. True: remove it.
fn act_ui(ui: &mut egui::Ui, a: &mut Act, salt: &str) -> bool {
    let mut gone = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        match a {
            Act::Set { target, op, value } => {
                field(ui, target, "property or variable");
                pick(ui, op, ASSIGN, (salt, "op"));
                field(ui, value, "value");
            }
            Act::Call { command, args } => {
                let command = command.clone();
                command_args(ui, &command, args);
            }
            Act::Code(x) => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("JLB").small().color(theme::text_dim()));
                    let rows = x.lines().count().max(1);
                    ui.add(egui::TextEdit::multiline(x).font(egui::TextStyle::Monospace).desired_rows(rows).desired_width(f32::INFINITY).hint_text("lines of JLB"));
                });
            }
        }
        gone = remove_button(ui);
    });
    gone
}

fn add_condition(ui: &mut egui::Ui, conds: &mut Vec<Cond>) {
    let r = ui.menu_button(RichText::new("+ condition").color(theme::text_dim()), |ui| {
        theme::fade_in(ui);
        let mut add = |k: CondKind| conds.push(Cond { kind: k, not: false });
        if ui.button("Compare two values").tip("Such as hp < 10, or GET(\"Door\", \"open\") == TRUE").clicked() {
            add(CondKind::Compare { left: String::new(), op: "==".into(), right: String::new() });
            ui.close_kind(egui::UiKind::Menu);
        }
        if ui.button("JLB expression").tip("Any true-or-false piece of JLB").clicked() {
            add(CondKind::Code(String::new()));
            ui.close_kind(egui::UiKind::Menu);
        }
        ui.separator();
        ui.label(RichText::new("Checks").small().color(theme::text_dim()));
        for c in CHECKS {
            if ui.button(RichText::new(*c).monospace()).on_hover_text(summary(c)).clicked() {
                add(CondKind::Check { command: c.to_string(), args: vec![String::new(); inputs(c).len()] });
                ui.close_kind(egui::UiKind::Menu);
            }
        }
    });
    r.response.tip("Adds a condition: the row's actions happen when its conditions are true");
}

fn add_action(ui: &mut egui::Ui, acts: &mut Vec<Act>) {
    let r = ui.menu_button(RichText::new("+ action").color(theme::text_dim()), |ui| {
        theme::fade_in(ui);
        if ui.button("Change a value").tip("Such as x += speed * dt, or GLOBAL.score += 1").clicked() {
            acts.push(Act::Set { target: String::new(), op: "=".into(), value: String::new() });
            ui.close_kind(egui::UiKind::Menu);
        }
        if ui.button("JLB code").tip("Lines of JLB, for anything the rows can't say").clicked() {
            acts.push(Act::Code(String::new()));
            ui.close_kind(egui::UiKind::Menu);
        }
        ui.separator();
        for (group, _) in gex_script::command_guide::GROUPS {
            ui.menu_button(*group, |ui| {
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for g in gex_script::command_guide::GUIDE.iter().filter(|g| g.1 == *group) {
                        if ui.button(RichText::new(g.0).monospace()).on_hover_text(summary(g.0)).clicked() {
                            acts.push(Act::Call { command: g.0.to_string(), args: vec![String::new(); inputs(g.0).len()] });
                            ui.close_kind(egui::UiKind::Menu);
                        }
                    }
                });
            });
        }
    });
    r.response.tip("Adds an action: what happens when the row's conditions are true");
}

fn trigger_label(t: &str) -> String {
    match neo::TRIGGERS.iter().find(|x| x.0 == t) {
        Some(x) => x.1.to_string(),
        None => t.to_string(),
    }
}

fn trigger_ui(ui: &mut egui::Ui, trigger: &mut String, salt: &str) {
    egui::ComboBox::from_id_salt((salt, "trigger")).width(150.0).selected_text(RichText::new(trigger_label(trigger)).strong()).show_ui(ui, |ui| {
        for (name, label, when) in neo::TRIGGERS {
            ui.selectable_value(trigger, name.to_string(), *label).on_hover_text(*when);
        }
    });
    // The event's own name: any event works (on_press_a, on_hit from SEND...).
    let r = ui.add(egui::TextEdit::singleline(trigger).font(egui::TextStyle::Monospace).desired_width(130.0));
    r.tip("The event it runs in: any on_... event works, such as on_press_a, on_release_left, or on_hit from SEND or EMIT");
}

fn row_fill() -> Color32 {
    crate::themes::current().code.row.c()
}
fn sub_fill() -> Color32 {
    crate::themes::current().code.sub_row.c()
}
fn row_edge() -> Stroke {
    Stroke::new(theme::edge_width(), crate::themes::current().code.row_edge.c())
}

fn event_ui(ui: &mut egui::Ui, e: &mut Event, path: &[usize], ops: &mut Vec<Op>, problems: &[(Vec<usize>, String)]) {
    let salt = format!("{:?}", path);
    let top = path.len() == 1;
    let problem = problems.iter().find(|(p, _)| p.as_slice() == path).map(|(_, m)| m.clone());
    let stroke = if problem.is_some() { Stroke::new(1.0, theme::bad()) } else { row_edge() };
    let frame = egui::Frame::new().fill(if top { row_fill() } else { sub_fill() }).stroke(stroke).inner_margin(6.0).corner_radius(crate::themes::current().code.row_radius);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if e.off {
            ui.set_opacity(0.5);
        }
        ui.horizontal(|ui| {
            if top {
                trigger_ui(ui, &mut e.trigger, &salt);
            } else {
                ui.label(RichText::new("sub-event").small().color(theme::text_dim()));
            }
            if e.conditions.len() > 1 {
                let label = if e.any { "any is true" } else { "all are true" };
                if ui.selectable_label(false, RichText::new(label).small()).tip("When the actions happen: when all the conditions are true, or when any one of them is").clicked() {
                    e.any = !e.any;
                }
            }
            if e.off {
                ui.label(RichText::new("off").small().color(theme::warn()));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("•••", |ui| {
                    theme::fade_in(ui);
                    let close = |ui: &mut egui::Ui| ui.close_kind(egui::UiKind::Menu);
                    if ui.button("Add a sub-event").tip("Looked at after this row's actions, only when its conditions are true").clicked() {
                        ops.push(Op::AddChild(path.to_vec()));
                        close(ui);
                    }
                    if ui.button("Add a row below").clicked() {
                        ops.push(Op::AddAfter(path.to_vec()));
                        close(ui);
                    }
                    if ui.button("Duplicate").clicked() {
                        ops.push(Op::Duplicate(path.to_vec()));
                        close(ui);
                    }
                    if ui.button("Move up").clicked() {
                        ops.push(Op::Up(path.to_vec()));
                        close(ui);
                    }
                    if ui.button("Move down").clicked() {
                        ops.push(Op::Down(path.to_vec()));
                        close(ui);
                    }
                    if ui.button(if e.off { "Turn on" } else { "Turn off" }).tip("A row turned off is kept but left out of the game").clicked() {
                        e.off = !e.off;
                        close(ui);
                    }
                    if ui.button(if e.note.is_empty() { "Add a note" } else { "Remove the note" }).clicked() {
                        e.note = if e.note.is_empty() { "note".into() } else { String::new() };
                        close(ui);
                    }
                    ui.separator();
                    if ui.button(RichText::new("Delete").color(theme::bad())).clicked() {
                        ops.push(Op::Delete(path.to_vec()));
                        close(ui);
                    }
                });
            });
        });
        if !e.note.is_empty() {
            ui.add(egui::TextEdit::singleline(&mut e.note).desired_width(f32::INFINITY).text_color(theme::text_dim()).frame(egui::Frame::NONE));
        }
        if let Some(m) = &problem {
            ui.label(RichText::new(m).small().color(theme::bad()));
        }
        ui.columns(2, |c| {
            c[0].label(RichText::new("Conditions").small().color(theme::text_dim()));
            let mut gone = None;
            for (i, cond) in e.conditions.iter_mut().enumerate() {
                if cond_ui(&mut c[0], cond, &format!("{}c{}", salt, i)) {
                    gone = Some(i);
                }
            }
            if let Some(i) = gone {
                e.conditions.remove(i);
            }
            if e.conditions.is_empty() {
                c[0].label(RichText::new("always").italics().color(theme::text_dim()));
            }
            add_condition(&mut c[0], &mut e.conditions);
            c[1].label(RichText::new("Actions").small().color(theme::text_dim()));
            let mut gone = None;
            for (i, a) in e.actions.iter_mut().enumerate() {
                if act_ui(&mut c[1], a, &format!("{}a{}", salt, i)) {
                    gone = Some(i);
                }
            }
            if let Some(i) = gone {
                e.actions.remove(i);
            }
            add_action(&mut c[1], &mut e.actions);
        });
        if !e.children.is_empty() {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.vertical(|ui| {
                    for (i, child) in e.children.iter_mut().enumerate() {
                        let mut p = path.to_vec();
                        p.push(i);
                        event_ui(ui, child, &p, ops, problems);
                        ui.add_space(3.0);
                    }
                });
            });
        }
    });
}

/// The sheet as last read from the script's text (read again only when the text changed).
fn sheet_of(ui: &egui::Ui, res: &str, text: &str) -> Result<Sheet, String> {
    let id = egui::Id::new(("neo sheet", res));
    let hash = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        h.finish()
    };
    if let Some((h, s)) = ui.data(|d| d.get_temp::<(u64, Sheet)>(id)) {
        if h == hash {
            return Ok(s);
        }
    }
    let s = neo::parse(text)?;
    ui.data_mut(|d| d.insert_temp(id, (hash, s.clone())));
    Ok(s)
}

/// The rows the script's problems are in (from the JLB it runs as).
fn problem_rows(sheet: &Sheet, problems: &[(usize, String)]) -> Vec<(Vec<usize>, String)> {
    if problems.is_empty() {
        return Vec::new();
    }
    let (_, map) = neo::to_jlb(sheet);
    problems.iter().filter_map(|(line, m)| map.get(line.saturating_sub(1)).cloned().flatten().map(|p| (p, m.clone()))).collect()
}

pub fn sheet_ui(ui: &mut egui::Ui, st: &mut EditorState, res: &str) {
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:script_editor");
    let Some(s) = st.scripts.get(res) else {
        ui.label("This script isn't open.");
        return;
    };
    let (text, dirty, problems) = (s.text.clone(), s.dirty(), s.problems.clone());
    let mut sheet = match sheet_of(ui, res, &text) {
        Ok(s) => s,
        Err(e) => {
            ui.colored_label(theme::bad(), format!("This neoScript can't be read: {}", e));
            ui.label(RichText::new("Fix it in a text editor, or undo the change that broke it.").color(theme::text_dim()));
            return;
        }
    };
    let before = sheet.clone();
    let vars_id = egui::Id::new(("neo vars", res));
    let mut show_vars: bool = ui.data(|d| d.get_temp(vars_id)).unwrap_or(!sheet.variables.is_empty());
    let (mut save, mut commands, mut convert) = (false, false, false);
    ui.horizontal(|ui| {
        if ui.add_enabled(dirty, egui::Button::new("Save")).tip("Saves this neoScript (Ctrl+S).").clicked() {
            save = true;
        }
        if ui.button("+ Event").tip("Adds a row: when something happens, check conditions, do actions").clicked() {
            sheet.events.push(Event::default());
        }
        if ui.selectable_label(show_vars, "Variables").tip("The script's own variables and what they start as").clicked() {
            show_vars = !show_vars;
        }
        if ui.button("JLB Docs").tip("The .jlb language itself, for the bits of JLB in rows. Searchable").clicked() {
            crate::jlb_docs::open(st);
        }
        if ui.button("GEX Docs").tip("Every engine command, explained with examples (F1)").clicked() {
            commands = true;
        }
        if ui.button("Convert to JLB…").tip("Turns this neoScript into a typed JLB script (it can't be turned back)").clicked() {
            convert = true;
        }
        if let Some((l, m)) = problems.first() {
            ui.separator();
            ui.add(egui::Label::new(RichText::new(format!("Line {} of its JLB: {}", l, m)).color(theme::bad())).truncate());
        }
    });
    ui.data_mut(|d| d.insert_temp(vars_id, show_vars));
    let rows = problem_rows(&sheet, &problems);
    let mut ops = Vec::new();
    egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(("neo scroll", res)).show(ui, |ui| {
        if show_vars {
            egui::Frame::new().fill(row_fill()).stroke(row_edge()).inner_margin(6.0).corner_radius(crate::themes::current().code.row_radius).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Variables (each object with this script has its own)").small().color(theme::text_dim()));
                let mut gone = None;
                for (i, (name, value)) in sheet.variables.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        field(ui, name, "name");
                        ui.label(RichText::new("=").monospace().color(theme::text_dim()));
                        field(ui, value, "starts as");
                        if remove_button(ui) {
                            gone = Some(i);
                        }
                    });
                }
                if let Some(i) = gone {
                    sheet.variables.remove(i);
                }
                if ui.button(RichText::new("+ variable").color(theme::text_dim())).clicked() {
                    sheet.variables.push((String::new(), "0".into()));
                }
            });
            ui.add_space(6.0);
        }
        for (i, e) in sheet.events.iter_mut().enumerate() {
            event_ui(ui, e, &[i], &mut ops, &rows);
            ui.add_space(6.0);
        }
        if sheet.events.is_empty() {
            ui.label(RichText::new("No rows yet: + Event adds one.").color(theme::text_dim()));
        }
    });
    for op in ops {
        apply(&mut sheet, op);
    }
    if sheet != before {
        let t = neo::to_text(&sheet);
        if let Some(s) = st.scripts.get_mut(res) {
            s.text = t;
        }
    }
    if save {
        st.save_script(res);
    }
    if commands {
        st.commands_open = true;
    }
    let confirm_id = egui::Id::new(("neo convert", res));
    if convert {
        ui.data_mut(|d| d.insert_temp(confirm_id, true));
    }
    if ui.data(|d| d.get_temp::<bool>(confirm_id)).unwrap_or(false) {
        let mut keep = true;
        let mut go = false;
        egui::Modal::new(confirm_id.with("modal")).show(ui.ctx(), |ui| {
            ui.set_max_width(420.0);
            ui.label(RichText::new("Convert to a JLB script?").strong());
            ui.add_space(4.0);
            ui.label(format!(
                "{} becomes a typed JLB script that does exactly the same. It can't be turned back into a neoScript: from then on it's edited as code. (A copy of the neoScript is kept in the project's .trash folder.)",
                neo::script_name(res)
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Convert").color(theme::warn())).clicked() {
                    go = true;
                    keep = false;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if !keep {
            ui.data_mut(|d| d.remove::<bool>(confirm_id));
        }
        if go {
            match st.convert_neo(res) {
                Ok(new) => st.status = format!("{} is a JLB script now", new),
                Err(e) => st.status = format!("couldn't convert: {}", e),
            }
        }
    }
}
