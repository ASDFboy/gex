//! Values of every type, for custom properties and the project's Data: picking a type, and
//! editing tables (named and numbered entries, tables inside tables).

use eframe::egui::{self, RichText};
use gex_core::Variant;

use crate::docs::Tip as _;
use crate::theme;

/// The types a value can be made as: what menus show, what it starts as, and the help.
pub fn types() -> [(&'static str, Variant, &'static str); 8] {
    [
        ("Number", Variant::Num(0.0), "A number: 3, -0.5, 1200"),
        ("Text", Variant::Text(String::new()), "Words: a name, a line of dialogue"),
        ("Switch", Variant::Bool(false), "TRUE or FALSE"),
        ("Color", Variant::Color([1.0; 4]), "A color, with its see-through amount (scripts get [r:, g:, b:, a:])"),
        ("Vector 2", Variant::Vec2([0.0; 2]), "Two numbers, x and y (scripts get [x:, y:])"),
        ("Vector 3", Variant::Vec3([0.0; 3]), "Three numbers, x, y and z (scripts get [x:, y:, z:])"),
        ("Asset", Variant::Res(String::new()), "A file in the project (drop one from Assets): its res:// path"),
        ("Table", Variant::Table(Vec::new()), "A table: numbered entries (a list) and named ones, holding any of these, tables too"),
    ]
}

/// A value's type as the menus call it.
pub fn type_label(v: &Variant) -> &'static str {
    match v {
        Variant::Num(_) => "Number",
        Variant::Text(_) => "Text",
        Variant::Bool(_) => "Switch",
        Variant::Color(_) => "Color",
        Variant::Vec2(_) => "Vector 2",
        Variant::Vec3(_) => "Vector 3",
        Variant::Res(_) => "Asset",
        Variant::List(_) | Variant::Table(_) => "Table",
        Variant::Null => "Nothing",
    }
}

/// The types as menu buttons: the one clicked.
pub fn type_menu(ui: &mut egui::Ui) -> Option<Variant> {
    theme::fade_in(ui);
    let mut out = None;
    for (label, v, tip) in types() {
        if ui.button(label).tip(tip).clicked() {
            out = Some(v);
            ui.close();
        }
    }
    out
}

/// A name nothing else uses yet: base, base_2, base_3...
pub fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|i| format!("{}_{}", base, i)).find(|n| !taken(n)).unwrap()
}

/// Edits a table (or a list, which becomes a table when it gets a named entry): one row per
/// entry, a name (empty: numbered), its value, and a cross; tables inside fold.
pub fn table_ui(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, v: &mut Variant, edit: &mut dyn FnMut(&mut egui::Ui, &mut Variant, &str) -> bool) -> bool {
    let mut entries: Vec<(String, Variant)> = match v {
        Variant::Table(e) => e.clone(),
        Variant::List(l) => l.iter().map(|x| (String::new(), x.clone())).collect(),
        _ => return false,
    };
    let id = ui.make_persistent_id(("table", salt));
    let mut changed = false;
    let n = entries.len();
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, n <= 6);
    state
        .show_header(ui, |ui| {
            ui.label(RichText::new(format!("table of {}", n)).color(theme::text_dim()));
        })
        .body(|ui| {
            let mut remove = None;
            let mut swap = None;
            let mut number = 0;
            egui::Grid::new(id.with("rows")).num_columns(3).spacing([6.0, 3.0]).show(ui, |ui| {
                for (i, (k, val)) in entries.iter_mut().enumerate() {
                    let hint = if k.is_empty() {
                        number += 1;
                        format!("[{}]", number)
                    } else {
                        String::new()
                    };
                    let r = ui.add_sized([72.0, 20.0], egui::TextEdit::singleline(k).hint_text(hint)).tip("The entry's name (scripts: t.name), or nothing for a numbered entry (t[1], t[2]...)");
                    if r.changed() {
                        *k = k.chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
                        changed = true;
                    }
                    ui.push_id(i, |ui| {
                        ui.set_min_width(140.0);
                        changed |= edit(ui, val, k);
                    });
                    ui.horizontal(|ui| {
                        if i > 0 && ui.small_button("⏶").tip("Move up").clicked() {
                            swap = Some(i);
                        }
                        if ui.small_button("✖").tip("Remove this entry").clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.end_row();
                }
            });
            if let Some(i) = swap {
                entries.swap(i - 1, i);
                changed = true;
            }
            if let Some(i) = remove {
                entries.remove(i);
                changed = true;
            }
            let r = ui.menu_button("+ Entry", type_menu);
            if let Some(Some(nv)) = r.inner {
                entries.push((String::new(), nv));
                changed = true;
            }
        });
    if changed {
        *v = Variant::Table(entries);
    }
    changed
}

/// Assets → Data: the project's GLOBAL variables, which every script has from the start
/// (GLOBAL.name). Kept in the project file.
pub fn data_page(ui: &mut egui::Ui, st: &mut crate::state::EditorState) {
    if let Some(p) = &st.playing {
        return live_globals(ui, &st.project.config.data, &p.globals);
    }
    ui.label(
        RichText::new("Variables for the whole game: every script has them from the start as GLOBAL.name (GLOBAL.hero.hp for a table's entry). Scripts can change them while the game runs; each run starts from these.")
            .small()
            .color(theme::text_dim()),
    );
    ui.add_space(4.0);
    let editing = st.playing.is_none();
    let mut data = st.project.config.data.clone();
    let mut changed = false;
    let mut remove = None;
    let mut swap = None;
    egui::ScrollArea::vertical().id_salt("data vars").auto_shrink([false, true]).max_height((ui.available_height() - 40.0).max(80.0)).show(ui, |ui| {
        ui.add_enabled_ui(editing, |ui| {
            if data.is_empty() {
                ui.label(RichText::new("None yet: name one below and pick its type.").color(theme::text_dim()));
            }
            egui::Grid::new("data grid").num_columns(3).spacing([8.0, 4.0]).striped(true).show(ui, |ui| {
                let names: Vec<String> = data.iter().map(|d| d.0.clone()).collect();
                for (i, (name, v)) in data.iter_mut().enumerate() {
                    let twice = names.iter().filter(|n| *n == name).count() > 1;
                    let ok = jlb::value::is_ident(name) && !twice;
                    let r = ui.add_sized([110.0, 20.0], egui::TextEdit::singleline(name).text_color_opt((!ok).then(theme::bad)));
                    let r = r.tip(if ok { format!("In scripts: GLOBAL.{}  ({})", name, type_label(v)) } else { "Needs a name scripts can use (letters, digits and _), not used twice".to_string() });
                    if r.changed() {
                        *name = name.chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
                        changed = true;
                    }
                    ui.push_id(("data value", i), |ui| {
                        changed |= crate::panels::variant_ui(ui, v, name);
                    });
                    ui.horizontal(|ui| {
                        if i > 0 && ui.small_button("⏶").tip("Move up").clicked() {
                            swap = Some(i);
                        }
                        if ui.small_button("✖").tip("Remove this variable").clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.end_row();
                }
            });
        });
    });
    if let Some(i) = swap {
        data.swap(i - 1, i);
        changed = true;
    }
    if let Some(i) = remove {
        data.remove(i);
        changed = true;
    }
    if editing {
        let mem = egui::Id::new("new data name");
        let mut name: String = ui.data(|d| d.get_temp(mem)).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut name).hint_text("new_variable").desired_width(120.0));
            let taken = |n: &str| data.iter().any(|d| d.0 == n);
            let ok = name.is_empty() || (jlb::value::is_ident(&name) && !taken(&name));
            let r = ui.add_enabled_ui(ok, |ui| ui.menu_button("+ Variable", type_menu)).inner;
            if let Some(Some(v)) = r.inner {
                let n = if name.is_empty() { free_name("variable", |n| taken(n)) } else { name.clone() };
                data.push((n, v));
                name.clear();
                changed = true;
            }

        });
        ui.data_mut(|d| d.insert_temp(mem, name));
    }
    if changed {
        st.project.config.data = data;
    }
    keep_config(ui, st, editing, changed);
}

/// The end of a page that edits the project file (Data, Sequence): Ctrl+Z through the
/// project's own undo steps, and saving once a change is done (not on every step of a drag).
pub fn keep_config(ui: &mut egui::Ui, st: &mut crate::state::EditorState, editing: bool, changed: bool) {
    let steps_id = egui::Id::new(("project config steps", st.project.dir.clone()));
    let undo = if editing { crate::undo_steps::asked::<String>(ui, steps_id) } else { None };
    let pending = egui::Id::new("data unsaved");
    if changed {
        ui.data_mut(|d| d.insert_temp(pending, true));
    }
    if let Some(ask) = undo {
        if let Some(cfg) = crate::undo_steps::with(ui, steps_id, |s: &mut crate::undo_steps::Steps<String>| if ask == crate::undo_steps::Ask::Redo { s.redo() } else { s.undo() }).and_then(|t| ron::from_str(&t).ok()) {
            st.project.config = cfg;
            ui.data_mut(|d| d.insert_temp(pending, true));
        }
    } else {
        let text = ron::to_string(&st.project.config).unwrap_or_default();
        let now = ui.input(|i| i.time);
        crate::undo_steps::with(ui, steps_id, |s: &mut crate::undo_steps::Steps<String>| s.track(&text, now));
    }
    if ui.data(|d| d.get_temp::<bool>(pending)).unwrap_or(false) && !ui.input(|i| i.pointer.any_down()) {
        match st.project.save() {
            Ok(()) => {
                ui.data_mut(|d| d.insert_temp(pending, false));
            }
            Err(e) => st.status = format!("couldn't save the project: {}", e),
        }
    }
}

/// While the game runs: every GLOBAL variable's value now (the project's data first, in its
/// order, then the ones scripts made), read-only, like Properties shows a selected object.
fn live_globals(ui: &mut egui::Ui, data: &[(String, Variant)], globals: &[(String, String)]) {
    ui.label(RichText::new("Live values from the running game").small().color(theme::good()));
    ui.separator();
    if globals.is_empty() {
        ui.label(RichText::new("No GLOBAL variables yet.").color(theme::text_dim()));
        return;
    }
    let order = |name: &str| data.iter().position(|d| d.0 == name).unwrap_or(usize::MAX);
    let mut rows: Vec<&(String, String)> = globals.iter().collect();
    rows.sort_by_key(|(n, _)| order(n));
    egui::ScrollArea::vertical().id_salt("live globals").auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new("live globals grid").num_columns(2).spacing([8.0, 4.0]).striped(true).show(ui, |ui| {
            for (name, value) in rows {
                let from = if order(name) == usize::MAX { "made by a script" } else { "from Data" };
                ui.label(name.as_str()).tip(format!("In scripts: GLOBAL.{}  ({})", name, from));
                ui.add(egui::Label::new(RichText::new(value.as_str()).monospace()).truncate()).tip(value.as_str());
                ui.end_row();
            }
        });
    });
}
