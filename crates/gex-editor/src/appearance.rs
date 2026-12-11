//! GEX settings → Appearance: picking, making and sharing themes (themes.rs). Every change
//! shows at once all over the editor; a built-in theme is never changed, editing one makes
//! your own copy first.

use gex_core::disk::PathExt as _;
use eframe::egui::{self, Color32, RichText};

use crate::docs::Tip as _;
use crate::theme;
use crate::themes::{self, Col, Ink, TabStyle, Theme};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Section {
    #[default]
    Colors,
    Code,
    Shapes,
    Fonts,
    Effects,
    Layout,
}

const SECTIONS: [(Section, &str, &str); 6] = [
    (Section::Colors, "Colors", "Every color of the editor, in groups"),
    (Section::Code, "Code", "How scripts look: code colors, the code font, line numbers, the cursor, neoScript rows"),
    (Section::Shapes, "Shapes", "Rounded or square corners, tabs, spacing, outlines, shadows"),
    (Section::Fonts, "Fonts", "The font of the editor and of headings, and how big text is"),
    (Section::Effects, "Effects", "Gloss, bevels, blur, gradients, pictures and your own scripts or shaders, on any kind of surface"),
    (Section::Layout, "Layout", "Which side panels go on, or let them float as windows; where the menu bar and Play go"),
];

fn section_id() -> egui::Id {
    egui::Id::new("appearance section")
}

/// The search box's text (lower case; empty: not searching).
pub(crate) fn find_id() -> egui::Id {
    egui::Id::new("appearance find")
}

/// While searching: rows show only if they match, each under the heading it's found in.
#[derive(Default)]
struct Find {
    words: Vec<String>,
    heading: Option<String>,
    sub: Option<String>,
    sub_shown: bool,
    hits: usize,
}

thread_local! {
    static FIND: std::cell::RefCell<Find> = std::cell::RefCell::new(Find::default());
    /// Each theme as it was when first shown this run (for "Reset this section").
    static STARTED: std::cell::RefCell<std::collections::HashMap<String, Theme>> = std::cell::RefCell::new(Default::default());
}

fn searching() -> bool {
    FIND.with(|f| !f.borrow().words.is_empty())
}

/// Whether a row shows (always, unless searching). A row found while searching puts the
/// headings it's under first.
fn hit(ui: &mut egui::Ui, label: &str, help: &str) -> bool {
    let (shown, heading, sub) = FIND.with(|f| {
        let mut f = f.borrow_mut();
        if f.words.is_empty() {
            return (true, None, None);
        }
        let hay = format!("{} {} {}", label, help, f.sub.as_deref().unwrap_or("")).to_lowercase();
        if !f.words.iter().all(|w| hay.contains(w.as_str())) {
            return (false, None, None);
        }
        f.hits += 1;
        let sub = if f.sub_shown { None } else { f.sub.clone() };
        f.sub_shown = true;
        (true, f.heading.take(), sub)
    });
    if let Some(h) = heading {
        ui.add_space(4.0);
        theme::title(ui, &h);
    }
    if let Some(s) = sub {
        ui.label(RichText::new(s).strong());
    }
    shown
}

/// A checkbox row (found by search like the others).
fn check(ui: &mut egui::Ui, v: &mut bool, label: &str, help: &str) -> egui::Response {
    if !hit(ui, label, help) {
        return ui.allocate_response(egui::Vec2::ZERO, egui::Sense::hover());
    }
    let r = ui.checkbox(v, label);
    if help.is_empty() { r } else { r.tip(help) }
}

pub fn page(ui: &mut egui::Ui) {
    // The whole page scrolls (the windows it's in are often small).
    egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("appearance scroll").show(ui, page_inner);
}

fn page_inner(ui: &mut egui::Ui) {
    let cur = themes::current();
    let mut t: Theme = (*cur).clone();
    let before = t.clone();
    let mut message: Option<String> = ui.data(|d| d.get_temp(egui::Id::new("appearance message")));

    let steps_id = egui::Id::new("appearance steps");
    let ask = crate::undo_steps::asked::<Theme>(ui, steps_id);
    let undo = ask.is_some();
    ui.label(RichText::new("Kept as you change them (Ctrl+Z takes a change back)").small().color(theme::text_dim()));
    theme::title(ui, "Theme");
    ui.label(RichText::new("How GEX itself looks (your games aren't changed). Click one to use it.").small().color(theme::text_dim()));
    ui.add_space(4.0);
    let mut pick: Option<Theme> = None;
    let saved = themes::saved();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        for p in themes::presets().into_iter().chain(saved.iter().cloned()) {
            let builtin = themes::is_preset(&p.name);
            if card(ui, &p, p.name == t.name).tip(if builtin { "A built-in theme" } else { "Your theme (saved on this computer)" }).clicked() && p.name != t.name {
                pick = Some(p);
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.button("Make a copy").tip("A new theme of your own, starting as this one").clicked() {
            let mut c = t.clone();
            c.name = themes::free_name(&format!("{} copy", t.name));
            c.author = String::new();
            themes::copy_files(&t.name, &c.name);
            match themes::save(&c) {
                Ok(()) => pick = Some(c),
                Err(e) => message = Some(e),
            }
        }
        if ui.button("Import…").tip("Adds a theme someone shared (a .gextheme file)").clicked() || dialog::waiting("GEX theme") {
            if let Some(f) = dialog::open("GEX theme", &[themes::EXT]) {
                match gex_core::disk::read_to_string(&f).map_err(|e| e.to_string()).and_then(|s| themes::import(&s)) {
                    Ok(n) => {
                        message = Some(format!("Imported \"{}\".", n.name));
                        pick = Some(n);
                    }
                    Err(e) => message = Some(format!("Couldn't import that theme: {}", e)),
                }
            }
        }
        if ui.button("Export…").tip("Saves this theme as one file to share (its fonts go inside it)").clicked() {
            if let Some(f) = dialog::save("GEX theme", themes::EXT, &format!("{}.{}", t.name, themes::EXT)) {
                message = Some(match gex_core::disk::write(&f, themes::export(&t)) {
                    Ok(()) => {
                        dialog::saved(&f);
                        format!("Saved {}", f.display())
                    }
                    Err(e) => format!("Couldn't save it: {}", e),
                });
            }
        }
        if ui.button("Copy as text").tip("Copies this theme as text, to paste in a message (its fonts and pictures go inside it)").clicked() {
            ui.ctx().copy_text(themes::export(&t));
            message = Some("Copied. Whoever gets it uses Paste a theme… to add it.".into());
        }
        if ui.button("Paste a theme…").tip("Adds a theme someone shared as text").clicked() {
            ui.data_mut(|d| d.insert_temp(egui::Id::new("appearance paste"), String::new()));
        }
        if !themes::is_preset(&t.name) {
            let sure_id = egui::Id::new("appearance delete sure");
            let sure: bool = ui.data(|d| d.get_temp(sure_id)).unwrap_or(false);
            let label = if sure { RichText::new("Really delete it?").color(theme::bad()) } else { RichText::new("Delete") };
            let r = ui.button(label).tip("Deletes this theme of yours (GEX goes back to GEX Dark)");
            if r.clicked() {
                if sure {
                    themes::delete(&t.name);
                    pick = Some(Theme::default());
                }
                ui.data_mut(|d| d.insert_temp(sure_id, !sure));
            } else if sure && ui.input(|i| i.pointer.any_click()) && !r.hovered() {
                ui.data_mut(|d| d.insert_temp(sure_id, false));
            }
        }
    });
    let paste_id = egui::Id::new("appearance paste");
    if let Some(mut text) = ui.data(|d| d.get_temp::<String>(paste_id)) {
        let ready = !text.trim().is_empty();
        let answer = theme::dialog(ui.ctx(), "Paste a theme", "Add it", false, ready, |ui| {
            ui.label(RichText::new(format!("Paste the theme's text here ({}).", crate::shortcuts::system("V"))).small().color(theme::text_dim()));
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut text).font(egui::TextStyle::Monospace).desired_rows(8).desired_width(f32::INFINITY));
            });
        }, |_| {});
        match answer {
            theme::Answer::Open => {
                ui.data_mut(|d| d.insert_temp(paste_id, text));
            }
            theme::Answer::No => {
                ui.data_mut(|d| d.remove::<String>(paste_id));
            }
            theme::Answer::Yes => {
                ui.data_mut(|d| d.remove::<String>(paste_id));
                match themes::import(&text) {
                    Ok(n) => {
                        message = Some(format!("Added \"{}\".", n.name));
                        pick = Some(n);
                    }
                    Err(e) => message = Some(format!("That isn't a theme GEX can read: {}", e)),
                }
            }
        }
    }
    if let Some(m) = &message {
        ui.label(RichText::new(m).small().color(theme::text_dim()));
    }
    if !themes::is_preset(&t.name) {
        ui.horizontal(|ui| {
            ui.label("Name");
            let id = egui::Id::new("appearance name");
            let mut name: String = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| t.name.clone());
            let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(180.0));
            if r.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, name.clone()));
            } else {
                ui.data_mut(|d| d.remove::<String>(id));
            }
            if r.lost_focus() && name.trim() != t.name && !name.trim().is_empty() {
                let new = themes::free_name(name.trim());
                themes::rename(&t.name, &new);
                t.name = new;
            }
            ui.label("By");
            ui.add(egui::TextEdit::singleline(&mut t.author).desired_width(140.0).hint_text("you"));
        });
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Icons").tip("The icons GEX uses for its menus, objects and files (an icon you picked for an object stays as picked)");
        let mut p = crate::view_tools::prefs();
        if theme::segmented(ui, &mut p.oxygen_icons, "Silk", "Oxygen", true).changed() {
            crate::view_tools::set_prefs(p);
        }
        ui.label(RichText::new(if p.oxygen_icons { "KDE's Oxygen set" } else { "The Silk set (famfamfam)" }).small().color(theme::text_dim()));
    });
    ui.add_space(6.0);

    follow_ui(ui, &t);
    ui.add_space(6.0);

    // Find a setting by name, or by clicking the part of GEX it changes.
    let mut query: String = ui.data(|d| d.get_temp(find_id())).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut query).hint_text("Find a setting (tabs, button, console…)").desired_width(240.0));
        if !query.is_empty() && ui.small_button("✖").tip("Stop searching").clicked() {
            query.clear();
        }
        if ui.button("Find by clicking").tip("Click any part of GEX to see the settings that color and shape it (Esc stops)").clicked() {
            crate::theme_pick::start();
        }
    });
    ui.data_mut(|d| d.insert_temp(find_id(), query.clone()));
    let mut section: Section = ui.data(|d| d.get_temp(section_id())).unwrap_or_default();
    let started = STARTED.with(|m| m.borrow_mut().entry(t.name.clone()).or_insert_with(|| t.clone()).clone());
    if query.trim().is_empty() {
        ui.horizontal(|ui| {
            for (s, label, tip) in SECTIONS {
                if ui.selectable_label(section == s, label).tip(tip).clicked() {
                    section = s;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let changed = !same_section(section, &t, &started);
                if ui.add_enabled(changed, egui::Button::new("Reset this section").small()).tip("Puts just this section back as it was when you started changing this theme (since GEX opened)").clicked() {
                    reset_section(section, &mut t, &started);
                }
            });
        });
        ui.data_mut(|d| d.insert_temp(section_id(), section));
        ui.separator();
        match section {
            Section::Colors => colors_ui(ui, &mut t),
            Section::Code => code_ui(ui, &mut t),
            Section::Shapes => shapes_ui(ui, &mut t),
            Section::Fonts => fonts_ui(ui, &mut t),
            Section::Effects => effects_ui(ui, &mut t),
            Section::Layout => layout_ui(ui, &mut t),
        }
    } else {
        ui.separator();
        FIND.with(|f| *f.borrow_mut() = Find { words: query.to_lowercase().split_whitespace().map(String::from).collect(), ..Default::default() });
        for (s, label, _) in SECTIONS {
            FIND.with(|f| f.borrow_mut().heading = Some(label.to_string()));
            match s {
                Section::Colors => colors_ui(ui, &mut t),
                Section::Code => code_ui(ui, &mut t),
                Section::Shapes => shapes_ui(ui, &mut t),
                Section::Fonts => fonts_ui(ui, &mut t),
                Section::Effects => {
                    if let Some(k) = effects_found(ui) {
                        ui.data_mut(|d| {
                            d.insert_temp(kind_id(), k);
                            d.insert_temp(section_id(), Section::Effects);
                            d.insert_temp(find_id(), String::new());
                        });
                    }
                }
                Section::Layout => layout_ui(ui, &mut t),
            }
        }
        let hits = FIND.with(|f| std::mem::take(&mut *f.borrow_mut()).hits);
        if hits == 0 {
            ui.label(RichText::new("Nothing matches. Try another word, or Find by clicking.").color(theme::text_dim()));
        }
    }

    if undo {
        if let Some(back) = crate::undo_steps::with(ui, steps_id, |s: &mut crate::undo_steps::Steps<Theme>| if ask == Some(crate::undo_steps::Ask::Redo) { s.redo() } else { s.undo() }) {
            themes::choose(&back.name);
            themes::set(ui.ctx(), back);
            ui.data_mut(|d| d.insert_temp(egui::Id::new("appearance dirty"), true));
        }
    } else if let Some(p) = pick {
        follow_picked(&p);
        themes::choose(&p.name);
        themes::set(ui.ctx(), p);
    } else if t != before {
        if themes::is_preset(&before.name) {
            // A built-in theme stays as it is: the change goes to a copy of it.
            t.name = themes::free_name(&format!("{} (mine)", before.name));
            t.author = String::new();
            message = Some(format!("Built-in themes don't change, so this is now your own copy: \"{}\".", t.name));
        }
        themes::choose(&t.name);
        themes::set(ui.ctx(), t.clone());
        ui.data_mut(|d| d.insert_temp(egui::Id::new("appearance dirty"), true));
    }
    // Saved once a change is let go of (not on every step of a drag).
    if ui.data(|d| d.get_temp::<bool>(egui::Id::new("appearance dirty"))).unwrap_or(false) && !ui.input(|i| i.pointer.any_down()) {
        let now = themes::current();
        if let Err(e) = themes::save(&now) {
            message = Some(format!("Couldn't save the theme: {}", e));
        }
        ui.data_mut(|d| d.insert_temp(egui::Id::new("appearance dirty"), false));
    }
    if !undo {
        let now = ui.input(|i| i.time);
        let cur = (*themes::current()).clone();
        crate::undo_steps::with(ui, steps_id, |s: &mut crate::undo_steps::Steps<Theme>| s.track(&cur, now));
    }
    ui.data_mut(|d| d.insert_temp(egui::Id::new("appearance message"), message));
}

/// A theme as a small picture: its backdrop, a bar, a button and text.
fn card(ui: &mut egui::Ui, t: &Theme, current: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(104.0, 70.0), egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let p = &t.colors;
    let painter = ui.painter_at(rect.expand(2.0));
    let pic = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 50.0));
    painter.add(theme::vgradient(pic, p.backdrop_top.c(), p.backdrop_bottom.c()));
    let bar = egui::Rect::from_min_size(pic.min, egui::vec2(pic.width(), 10.0));
    painter.add(theme::vgradient(bar, p.header_top.c(), p.header_bottom.c()));
    let panel = egui::Rect::from_min_size(pic.min + egui::vec2(6.0, 14.0), egui::vec2(38.0, 32.0));
    painter.rect_filled(panel, t.form.window_radius.min(6.0), p.panel.c());
    let b = egui::Rect::from_min_size(pic.min + egui::vec2(50.0, 16.0), egui::vec2(48.0, 12.0));
    painter.rect(b, t.form.button_radius.min(6.0), p.button.c(), egui::Stroke::new(1.0, p.button_edge.c()), egui::StrokeKind::Inside);
    let a = egui::Rect::from_min_size(pic.min + egui::vec2(50.0, 32.0), egui::vec2(48.0, 12.0));
    painter.rect_filled(a, t.form.button_radius.min(6.0), p.accent_dim.c());
    painter.text(panel.left_top() + egui::vec2(5.0, 4.0), egui::Align2::LEFT_TOP, "Aa", egui::FontId::proportional(12.0), p.text.c());
    painter.text(panel.left_top() + egui::vec2(5.0, 20.0), egui::Align2::LEFT_TOP, "text", egui::FontId::proportional(9.0), p.text_dim.c());
    let label_rect = egui::Rect::from_min_max(egui::pos2(rect.left(), pic.bottom()), rect.max);
    painter.rect_filled(label_rect, 0.0, if r.hovered() { theme::gray() } else { theme::alpha(theme::gray(), 120) });
    painter.text(label_rect.center(), egui::Align2::CENTER_CENTER, &t.name, egui::FontId::proportional(11.0), theme::text());
    let edge = if current { egui::Stroke::new(2.0, theme::accent()) } else if r.hovered() { egui::Stroke::new(1.0, theme::text_dim()) } else { egui::Stroke::new(1.0, theme::alpha(theme::text(), 30)) };
    painter.rect_stroke(rect, 0.0, edge, egui::StrokeKind::Inside);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One color: a swatch to pick it with, its name, and its #hex to type.
fn color_row(ui: &mut egui::Ui, label: &str, help: &str, c: &mut Col) {
    if !hit(ui, label, help) {
        return;
    }
    ui.horizontal(|ui| {
        let mut c32 = c.c();
        let r = egui::color_picker::color_edit_button_srgba(ui, &mut c32, egui::color_picker::Alpha::OnlyBlend);
        if r.changed() {
            let [r, g, b, a] = c32.to_srgba_unmultiplied();
            *c = Col::rgba(r, g, b, a);
        }
        let id = ui.id().with(("hex", label));
        let mut hex: String = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| c.hex());
        let resp = ui.add(egui::TextEdit::singleline(&mut hex).font(egui::TextStyle::Monospace).desired_width(80.0));
        if resp.changed() {
            if let Some(n) = Col::parse(&hex) {
                *c = n;
            }
        }
        if resp.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, hex));
        } else {
            ui.data_mut(|d| d.remove::<String>(id));
        }
        ui.label(label).tip(help);
    });
}

fn group(ui: &mut egui::Ui, title: &str, open: bool, add: impl FnOnce(&mut egui::Ui)) {
    if searching() {
        // Every group open, its title shown only above rows that match.
        FIND.with(|f| {
            let mut f = f.borrow_mut();
            f.sub = Some(title.to_string());
            f.sub_shown = false;
        });
        add(ui);
        FIND.with(|f| f.borrow_mut().sub = None);
        return;
    }
    egui::CollapsingHeader::new(RichText::new(title).strong()).default_open(open).show(ui, add);
}

fn colors_ui(ui: &mut egui::Ui, t: &mut Theme) {
    if !searching() {
    group(ui, "Quick start: from three colors", true, |ui| {
        ui.label(RichText::new("Pick a background, a text color and an accent, and every other color is made to go with them (you can change any of them after).").small().color(theme::text_dim()));
        let id = egui::Id::new("three colors");
        let mut three: (Col, Col, Col) = ui.data(|d| d.get_temp(id)).unwrap_or((t.colors.backdrop_bottom, t.colors.text, t.colors.accent));
        color_row(ui, "Background", "The darkest (or lightest) color, behind everything", &mut three.0);
        color_row(ui, "Text", "The color of text", &mut three.1);
        color_row(ui, "Accent", "What's picked, links, the focused field", &mut three.2);
        ui.data_mut(|d| d.insert_temp(id, three));
        ui.horizontal(|ui| {
            if ui.button("Make the colors").tip("Replaces every color with ones made from these three").clicked() {
                let [r, g, b, _] = three.0.rgba_u8();
                t.light = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 > 128.0;
                t.colors = themes::Palette::from_three(three.0, three.1, three.2);
                t.code = t.code.matching(&t.colors);
            }
            ui.checkbox(&mut t.light, "Light theme").tip("Dark text on light controls (egui's light look underneath)");
        });
    });
    }
    shift_ui(ui, t);
    readability_ui(ui, t);
    panels_ui(ui, t);
    let p = &mut t.colors;
    group(ui, "Main", true, |ui| {
        color_row(ui, "Accent", "Picked things, links, the focused field", &mut p.accent);
        color_row(ui, "Accent, dim", "Pressed buttons and the main button of a window (Save, Create)", &mut p.accent_dim);
        color_row(ui, "Text", "Most text", &mut p.text);
        color_row(ui, "Dim text", "Hints, titles, things that matter less", &mut p.text_dim);
        color_row(ui, "Good", "Things that worked", &mut p.good);
        color_row(ui, "Warning", "Unsaved changes, things to look at", &mut p.warn);
        color_row(ui, "Problem", "Errors", &mut p.bad);
    });
    group(ui, "Behind everything", false, |ui| {
        color_row(ui, "Backdrop, top", "Behind the whole window, at the top (it fades to the bottom one)", &mut p.backdrop_top);
        color_row(ui, "Backdrop, bottom", "Behind the whole window, at the bottom", &mut p.backdrop_bottom);
        color_row(ui, "Empty view, top", "Behind the view when no blueprint is open, at the top", &mut p.start_top);
        color_row(ui, "Empty view, bottom", "Behind the view when no blueprint is open, at the bottom", &mut p.start_bottom);
        color_row(ui, "Panels", "The side panels (see-through shows the backdrop)", &mut p.panel);
        color_row(ui, "Panel edges", "Thin lines around panels and boxes", &mut p.edge);
        color_row(ui, "Windows", "Windows (Project settings, Export...)", &mut p.window);
        color_row(ui, "Window edges", "The line around windows", &mut p.window_edge);
        color_row(ui, "Shadows", "Under windows and menus", &mut p.shadow);
        color_row(ui, "Bars, top", "The menu bar and status bar, at their top", &mut p.header_top);
        color_row(ui, "Bars, bottom", "The menu bar and status bar, at their bottom", &mut p.header_bottom);
        color_row(ui, "Bar edge", "The line along a bar", &mut p.header_line);
        color_row(ui, "Blueprint view, top", "Behind a 3D blueprint, at the top", &mut p.view_top);
        color_row(ui, "Blueprint view, bottom", "Behind a 3D blueprint, at the bottom", &mut p.view_bottom);
    });
    group(ui, "Buttons and fields", false, |ui| {
        color_row(ui, "Buttons", "Buttons and other controls", &mut p.button_weak);
        color_row(ui, "Controls", "Check boxes, sliders, fields' insides", &mut p.button);
        color_row(ui, "Button edges", "The line around buttons", &mut p.button_edge);
        color_row(ui, "Buttons, pointed at", "A button the mouse is over", &mut p.button_hover_weak);
        color_row(ui, "Controls, pointed at", "A control the mouse is over", &mut p.button_hover);
        color_row(ui, "Edges, pointed at", "The line around what the mouse is over", &mut p.button_hover_edge);
        color_row(ui, "Pressed", "A button being pressed", &mut p.button_down);
        color_row(ui, "Open menu", "A menu's button while it's open", &mut p.button_open);
        color_row(ui, "Text fields", "Behind text you can type in", &mut p.field);
        color_row(ui, "Selection", "Behind selected text and picked items", &mut p.selection);
        color_row(ui, "Selection edge", "Around picked items", &mut p.selection_edge);
        color_row(ui, "Links", "Links in text", &mut p.link);
        color_row(ui, "Striped rows", "Every other row of a list", &mut p.faint);
        color_row(ui, "Switches", "The track of an on/off switch", &mut p.switch_track);
        color_row(ui, "Switches, pointed at", "A switch the mouse is over", &mut p.switch_track_hover);
        color_row(ui, "Switch edges", "The line around a switch", &mut p.switch_edge);
        color_row(ui, "Close, pointed at", "The window's close button when the mouse is over it", &mut p.close_hover);
    });
    group(ui, "Tabs", false, |ui| {
        color_row(ui, "Tabs", "Tabs that aren't showing", &mut p.tab);
        color_row(ui, "Tabs, pointed at", "A tab the mouse is over", &mut p.tab_hover);
        color_row(ui, "Showing tab", "The tab that's showing", &mut p.tab_active);
        color_row(ui, "Tab edges", "Around tabs, and the line they sit on", &mut p.tab_edge);
    });
    group(ui, "Play, Stop and Build", false, |ui| {
        color_row(ui, "Play", "The Play button", &mut p.play);
        color_row(ui, "Stop", "The Stop button (and deleting buttons)", &mut p.stop);
        color_row(ui, "Build", "The Build button", &mut p.build);
    });
    group(ui, "Marks", false, |ui| {
        if !searching() { ui.label(RichText::new("Colors for marks: people working together, highlights, the axes in a view...").small().color(theme::text_dim())); }
        color_row(ui, "Pink", "", &mut p.pink);
        color_row(ui, "Green", "", &mut p.green);
        color_row(ui, "Orange", "", &mut p.orange);
        color_row(ui, "Yellow", "", &mut p.yellow);
        color_row(ui, "Purple", "", &mut p.purple);
        color_row(ui, "Cyan", "", &mut p.cyan);
        color_row(ui, "Gray", "Hovered list rows, some outlines", &mut p.gray);
        color_row(ui, "Light gray", "Picked list rows", &mut p.gray_light);
        color_row(ui, "Deepest", "The darkest color (behind code)", &mut p.bg_deep);
    });
}

fn ink_row(ui: &mut egui::Ui, label: &str, help: &str, k: &mut Ink) {
    if !hit(ui, label, help) {
        return;
    }
    ui.horizontal(|ui| {
        let mut c32 = k.color.c();
        if egui::color_picker::color_edit_button_srgba(ui, &mut c32, egui::color_picker::Alpha::OnlyBlend).changed() {
            let [r, g, b, a] = c32.to_srgba_unmultiplied();
            k.color = Col::rgba(r, g, b, a);
        }
        ui.add_sized([110.0, 18.0], egui::Label::new(label)).tip(help);
        ui.toggle_value(&mut k.italic, RichText::new("I").italics()).tip("Slanted");
        ui.toggle_value(&mut k.underline, RichText::new("U").underline()).tip("Underlined");
        let mut b = k.back.c();
        if egui::color_picker::color_edit_button_srgba(ui, &mut b, egui::color_picker::Alpha::OnlyBlend).tip("Behind the words (see-through for nothing)").changed() {
            let [r, g, bb, a] = b.to_srgba_unmultiplied();
            k.back = Col::rgba(r, g, bb, a);
        }
    });
}

fn slider(ui: &mut egui::Ui, label: &str, help: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>) {
    if !hit(ui, label, help) {
        return;
    }
    ui.horizontal(|ui| {
        ui.add(egui::Slider::new(v, range));
        ui.label(label).tip(help);
    });
}

const SAMPLE: &str = ">> A sample of how code looks\ndef on_update(dt) {\n\tif key_down(\"right\") AND $speed > 0 {\n\t\tx = x + $speed * dt\n\t\tjump(0x1F, TRUE)\n\t}\n\tPRINT('score:\\t' + ROUND(score))\n}\n\ndef jump(h, big) {\n\tRETURN h * 2.5e1\n}";

const CARD_SAMPLE: &str = "def on_ready() {\n\tIF x > 1 { say(\"hi\") }\n} >> note";

/// A small card showing a code scheme (None: the GEX theme's own colors).
fn scheme_card(ui: &mut egui::Ui, name: &str, k: &crate::themes::CodeLook, current: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(176.0, 74.0), egui::Sense::click());
    if ui.is_rect_visible(r) {
        let p = ui.painter();
        let code = egui::Rect::from_min_size(r.min, egui::vec2(r.width(), 52.0));
        let bg = if k.background.c().a() > 0 { k.background.c() } else { theme::bg_deep() };
        p.rect_filled(code, 4.0, bg);
        let job = crate::code::highlight_job(CARD_SAMPLE, egui::FontId::monospace(10.5), k);
        let g = ui.fonts_mut(|f| f.layout_job(job));
        p.with_clip_rect(code.shrink(2.0)).galley(code.min + egui::vec2(6.0, 5.0), g, Color32::WHITE);
        let edge = if current { egui::Stroke::new(2.0, theme::accent()) } else if resp.hovered() { egui::Stroke::new(1.0, theme::text_dim()) } else { egui::Stroke::new(1.0, theme::alpha(theme::gray(), 120)) };
        p.rect_stroke(code, 4.0, edge, egui::StrokeKind::Outside);
        p.text(egui::pos2(r.left() + 2.0, r.bottom() - 9.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.0), if current { theme::text() } else { theme::text_dim() });
    }
    resp
}

fn code_ui(ui: &mut egui::Ui, t: &mut Theme) {
    use crate::code_schemes;
    let chosen = code_schemes::chosen();
    let scheme = code_schemes::find(&chosen);
    if !searching() {
    // The code colors: a well-known scheme, apart from GEX's theme, or the theme's own.
    theme::title(ui, "Code colors");
    ui.label(RichText::new("How scripts are colored, apart from GEX's theme. Pick a scheme, or use the theme's own colors (which you can change below).").small().color(theme::text_dim()));
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        if scheme_card(ui, "GEX theme's own", &t.code, scheme.is_none()).tip("The code colors that come with the GEX theme in use (changed below)").clicked() {
            code_schemes::choose("");
        }
        for s in code_schemes::SCHEMES {
            if scheme_card(ui, s.name, &s.apply(&t.code), scheme.is_some_and(|c| c.name == s.name)).tip(if s.light { "A light scheme" } else { "A dark scheme" }).clicked() {
                code_schemes::choose(s.name);
            }
        }
    });
    ui.add_space(6.0);
    // A live sample.
    let shown = scheme.map(|s| s.apply(&t.code)).unwrap_or_else(|| t.code.clone());
    let job = crate::code::highlight_job(SAMPLE, egui::FontId::monospace(t.code.size), &shown);
    egui::Frame::new().fill(if shown.background.c().a() > 0 { shown.background.c() } else { theme::alpha(Color32::BLACK, 90) }).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(job);
    });
    ui.add_space(4.0);
    if let Some(s) = scheme {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Colored by {}.", s.name)).small().color(theme::text_dim()));
            if ui.button("Change these colors").tip("Copies this scheme's colors into the theme's own code colors, to change them yourself").clicked() {
                t.code = s.apply(&t.code);
                code_schemes::choose("");
            }
        });
    } else if ui.button("Match the editor's colors").tip("Code colors made from the theme's colors (Marks, text and accent)").clicked() {
        t.code = t.code.matching(&t.colors);
    }
    }
    let own = scheme.is_none();
    let k = &mut t.code;
    if own {
    group(ui, "Words", true, |ui| {
        ink_row(ui, "Keywords", "IF, DEF, WHILE, AND...", &mut k.keyword);
        ink_row(ui, "Engine commands", "KEY_DOWN, SPAWN, PLAY_SOUND...", &mut k.engine);
        ink_row(ui, "Built-ins", "Other capital names (JLB's own commands)", &mut k.builtin);
        ink_row(ui, "Events and $vars", "on_update, when_..., $speed", &mut k.event);
        ink_row(ui, "Text in quotes", "\"like this\"", &mut k.string);
        ink_row(ui, "Numbers", "1, 2.5, 0xff", &mut k.number);
        ink_row(ui, "Comments", ">> notes", &mut k.comment);
        ink_row(ui, "Names", "Variables and everything else", &mut k.plain);
        ink_row(ui, "Punctuation", "( ) { } = + ...", &mut k.punctuation);
        let mut f = k.function.unwrap_or(k.plain);
        ink_row(ui, "Function names", "Where functions are made (def jump) and used (jump(...))", &mut f);
        if Some(f) != k.function && f != k.plain {
            k.function = Some(f);
        }
        let mut c = k.constant.unwrap_or(k.number);
        ink_row(ui, "TRUE, FALSE, NULL", "And backslash codes in 'text' (\\n, \\t)", &mut c);
        if Some(c) != k.constant && c != k.number {
            k.constant = Some(c);
        }
    });
    }
    group(ui, "Editor", true, |ui| {
        font_pick(ui, "Code font", "The font code is written in (a fixed-width one reads best)", &mut k.font);
        slider(ui, "Text size", "How big code is", &mut k.size, 8.0..=32.0);
        slider(ui, "Letter spacing", "Extra room between letters", &mut k.letter_spacing, -1.0..=6.0);
        slider(ui, "Line spacing", "Room between lines of code (1 is the font's own)", &mut k.line_spacing, 0.8..=2.0);
        if own {
            color_row(ui, "Background", "Behind the code (see-through for none)", &mut k.background);
            color_row(ui, "Line numbers", "The numbers down the left", &mut k.line_numbers);
            color_row(ui, "Line number strip", "Behind the line numbers (see-through for none)", &mut k.gutter);
            color_row(ui, "Cursor's line", "Behind the line being written (see-through for none)", &mut k.current_line);
        }
        check(ui, &mut k.indent_colors, "Colored indents", "Each step of indenting gets its own color, as a thin line and a faint band, so blocks are easy to follow");
        check(ui, &mut k.indent_guides, "Indent guides", "Faint lines down each step of indenting");
        if k.indent_guides && own {
            color_row(ui, "Indent guide color", "", &mut k.indent_guide);
        }
        if own {
            color_row(ui, "Cursor", "The blinking line where you type", &mut k.cursor);
        }
        slider(ui, "Cursor width", "", &mut k.cursor_width, 1.0..=8.0);
        check(ui, &mut k.cursor_blink, "Cursor blinks", "");
        if own {
            color_row(ui, "Selection", "Behind selected code", &mut k.selection);
        }
    });
    group(ui, "neoScript rows", false, |ui| {
        color_row(ui, "Rows", "Behind each row", &mut k.row);
        color_row(ui, "Sub-rows", "Behind rows inside rows", &mut k.sub_row);
        color_row(ui, "Row edges", "The line around rows", &mut k.row_edge);
        slider(ui, "Row corners", "How round rows' corners are", &mut k.row_radius, 0.0..=16.0);
    });
}

fn shapes_ui(ui: &mut egui::Ui, t: &mut Theme) {
    let f = &mut t.form;
    group(ui, "Corners", true, |ui| {
        slider(ui, "Buttons and fields", "0 is square", &mut f.button_radius, 0.0..=16.0);
        slider(ui, "Windows", "", &mut f.window_radius, 0.0..=24.0);
        slider(ui, "Menus", "", &mut f.menu_radius, 0.0..=16.0);
        slider(ui, "Switches", "On/off switches (half their height is round)", &mut f.switch_radius, 0.0..=8.0);
    });
    group(ui, "Tabs", true, |ui| {
        if hit(ui, "Tab style", "Slanted square rounded pill underline") {
        ui.horizontal(|ui| {
            for (s, name, tip) in [
                (TabStyle::Slanted, "Slanted", "Wider at the bottom (GEX's own)"),
                (TabStyle::Square, "Square", "Plain boxes"),
                (TabStyle::Rounded, "Rounded", "Round top corners"),
                (TabStyle::Pill, "Pill", "Fully round ends"),
                (TabStyle::Underline, "Underline", "Just the name, with a line under the showing one"),
            ] {
                if ui.selectable_label(f.tab_style == s, name).tip(tip).clicked() {
                    f.tab_style = s;
                }
            }
        });
        }
        slider(ui, "Tab height", "", &mut f.tab_height, 16.0..=40.0);
        if f.tab_style == TabStyle::Slanted {
            slider(ui, "Slant", "How much wider tabs are at the bottom", &mut f.tab_slant, 0.0..=24.0);
        }
        if f.tab_style == TabStyle::Rounded {
            slider(ui, "Tab corners", "", &mut f.tab_radius, 0.0..=16.0);
        }
    });
    group(ui, "Spacing", true, |ui| {
        slider(ui, "Between things, across", "Room between things side by side", &mut f.item_spacing[0], 0.0..=20.0);
        slider(ui, "Between things, down", "Room between rows", &mut f.item_spacing[1], 0.0..=20.0);
        slider(ui, "Inside buttons, across", "Room between a button's edge and its text", &mut f.button_padding[0], 0.0..=20.0);
        slider(ui, "Inside buttons, down", "", &mut f.button_padding[1], 0.0..=14.0);
        slider(ui, "Scroll bars", "How wide scroll bars get", &mut f.scroll_width, 2.0..=20.0);
    });
    group(ui, "Lines and shadows", true, |ui| {
        slider(ui, "Outline width", "The lines around buttons, panels and windows", &mut f.edge_width, 0.0..=4.0);
        slider(ui, "Shadow size", "How soft and wide shadows under windows and menus are", &mut f.shadow_blur, 0.0..=60.0);
        slider(ui, "Shadow drop", "How far down shadows fall", &mut f.shadow_offset[1], -20.0..=30.0);
        slider(ui, "Shadow spread", "How far shadows reach past the edges", &mut f.shadow_spread, 0.0..=30.0);
    });
    group(ui, "Motion", true, |ui| {
        slider(ui, "Fade-in time", "Seconds menus and windows take to fade in (0: at once)", &mut f.fade, 0.0..=0.6);
    });
}

/// A font: GEX's own, one on this computer, or a file.
fn font_pick(ui: &mut egui::Ui, label: &str, help: &str, path: &mut String) {
    #[cfg(not(target_arch = "wasm32"))]
    static FONTS: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    if !hit(ui, label, help) {
        return;
    }
    ui.horizontal(|ui| {
        let shown = if path.is_empty() { "GEX's own".to_string() } else { std::path::Path::new(path.as_str()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() };
        egui::ComboBox::from_id_salt(("font", label)).selected_text(shown).width(220.0).height(320.0).show_ui(ui, |ui| {
            if ui.selectable_label(path.is_empty(), "GEX's own").clicked() {
                path.clear();
            }
            #[cfg(not(target_arch = "wasm32"))]
            for (name, p) in FONTS.get_or_init(themes::system_fonts) {
                if ui.selectable_label(path == p, name).clicked() {
                    *path = p.clone();
                }
            }
            // In a browser: the computer's fonts as the browser lists them (Chrome, Edge).
            #[cfg(target_arch = "wasm32")]
            match crate::web::local_fonts() {
                None => {
                    ui.label(RichText::new("Asking the browser for this computer's fonts…").small().color(theme::text_dim()));
                }
                Some(list) if list.is_empty() => {
                    ui.label(RichText::new("This browser doesn't share the computer's fonts (Chrome and Edge do, if allowed): use File… instead.").small().color(theme::text_dim()));
                }
                Some(list) => {
                    for (i, name) in list.iter().enumerate() {
                        if ui.selectable_label(false, name).clicked() {
                            crate::web::local_font_file(&format!("Font: {}", label), i);
                        }
                    }
                }
            }
        });
        let key = format!("Font: {}", label);
        if ui.button("File…").tip("A .ttf or .otf font file").clicked() || dialog::waiting(&key) {
            if let Some(f) = dialog::open(&key, &["ttf", "otf"]) {
                *path = f.to_string_lossy().into_owned();
            }
        }
        ui.label(label).tip(help);
    });
}

fn fonts_ui(ui: &mut egui::Ui, t: &mut Theme) {
    font_pick(ui, "Editor font", "The font of nearly all text in GEX", &mut t.fonts.ui);
    font_pick(ui, "Headings", "The font of big titles", &mut t.fonts.heading);
    slider(ui, "Text size, all", "Every text size is multiplied by this", &mut t.fonts.scale, 0.7..=1.6);
    slider(ui, "Ordinary text", "Points: most text, buttons and menus (13 is GEX's own)", &mut t.fonts.text_size, 9.0..=20.0);
    slider(ui, "Small text", "Points: hints and notes (10.5 is GEX's own)", &mut t.fonts.small_size, 8.0..=16.0);
    slider(ui, "Headings", "Points: big titles (18 is GEX's own)", &mut t.fonts.heading_size, 12.0..=32.0);
    if searching() {
        return;
    }
    ui.label(RichText::new("The code font and line spacing are under Code. Fonts go inside an exported theme, so whoever imports it gets them too.").small().color(theme::text_dim()));
    ui.add_space(6.0);
    ui.heading("A heading");
    ui.label("Ordinary text, as it is all over GEX.");
    ui.label(RichText::new("Small dim text").small().color(theme::text_dim()));
}

/// The system's file dialogs (Windows' own; elsewhere zenity or the Mac's; in a browser its file
/// chooser, which answers later: `waiting` says when to ask again, and then `open` has it).
pub(crate) mod dialog {
    use std::path::PathBuf;

    /// Files chosen for `name` came in (browser): do what the click did again.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn waiting(_name: &str) -> bool {
        false
    }

    /// A file written where `save` said: on a computer it's there; a browser downloads it.
    pub fn saved(_f: &std::path::Path) {
        #[cfg(target_arch = "wasm32")]
        crate::files::reveal(_f);
    }

    #[cfg(target_arch = "wasm32")]
    pub fn waiting(name: &str) -> bool {
        crate::web::has_files(name)
    }

    #[cfg(target_arch = "wasm32")]
    pub fn open(name: &str, exts: &[&str]) -> Option<PathBuf> {
        match crate::web::take_files(name) {
            Some(f) => f.into_iter().next(),
            None => {
                crate::web::pick_files(name, exts, false);
                None
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn open_many() -> Vec<PathBuf> {
        match crate::web::take_files(MANY) {
            Some(f) => f,
            None => {
                crate::web::pick_files(MANY, &[], true);
                Vec::new()
            }
        }
    }

    /// What `open_many` waits for.
    pub const MANY: &str = "files";

    /// In a browser: a file in memory, downloaded once written (`saved`).
    #[cfg(target_arch = "wasm32")]
    pub fn save(_name: &str, _ext: &str, file: &str) -> Option<PathBuf> {
        let d = PathBuf::from("/tmp/save");
        let _ = gex_core::disk::create_dir_all(&d);
        Some(d.join(file.replace(['/', '\\'], "_")))
    }

    #[cfg(windows)]
    pub fn open(name: &str, exts: &[&str]) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter(name, exts).pick_file()
    }

    /// Several files to bring in (none if cancelled).
    #[cfg(windows)]
    pub fn open_many() -> Vec<PathBuf> {
        rfd::FileDialog::new().pick_files().unwrap_or_default()
    }

    #[cfg(target_os = "macos")]
    pub fn open_many() -> Vec<PathBuf> {
        let script = "set fs to choose file with multiple selections allowed\nset out to \"\"\nrepeat with f in fs\nset out to out & POSIX path of f & linefeed\nend repeat\nreturn out";
        lines("osascript", &["-e".into(), script.into()])
    }

    #[cfg(all(not(windows), not(target_os = "macos"), not(target_arch = "wasm32")))]
    pub fn open_many() -> Vec<PathBuf> {
        lines("zenity", &["--file-selection".into(), "--multiple".into(), "--separator=\n".into()])
    }

    #[cfg(not(any(windows, target_arch = "wasm32")))]
    fn lines(cmd: &str, args: &[String]) -> Vec<PathBuf> {
        let Ok(out) = std::process::Command::new(cmd).args(args).output() else { return Vec::new() };
        if !out.status.success() {
            return Vec::new();
        }
        String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect()
    }

    #[cfg(windows)]
    pub fn save(name: &str, ext: &str, file: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter(name, &[ext]).set_file_name(file).save_file()
    }

    #[cfg(not(any(windows, target_arch = "wasm32")))]
    fn run(cmd: &str, args: &[String]) -> Option<PathBuf> {
        let out = std::process::Command::new(cmd).args(args).output().ok()?;
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !p.is_empty()).then(|| PathBuf::from(p))
    }

    #[cfg(target_os = "macos")]
    pub fn open(_name: &str, _exts: &[&str]) -> Option<PathBuf> {
        run("osascript", &["-e".into(), "POSIX path of (choose file)".into()])
    }

    #[cfg(target_os = "macos")]
    pub fn save(_name: &str, _ext: &str, file: &str) -> Option<PathBuf> {
        run("osascript", &["-e".into(), format!("POSIX path of (choose file name default name \"{}\")", file.replace('"', ""))])
    }

    #[cfg(all(not(windows), not(target_os = "macos"), not(target_arch = "wasm32")))]
    pub fn open(name: &str, exts: &[&str]) -> Option<PathBuf> {
        let filter = format!("{} | {}", name, exts.iter().map(|e| format!("*.{}", e)).collect::<Vec<_>>().join(" "));
        run("zenity", &["--file-selection".into(), format!("--file-filter={}", filter)])
    }

    #[cfg(all(not(windows), not(target_os = "macos"), not(target_arch = "wasm32")))]
    pub fn save(_name: &str, _ext: &str, file: &str) -> Option<PathBuf> {
        run("zenity", &["--file-selection".into(), "--save".into(), "--confirm-overwrite".into(), format!("--filename={}", file)])
    }
}

// ---------- light and dark, sections, shifting, readability, panels ----------

/// Following the system's light or dark mode, with a theme for each.
fn follow_ui(ui: &mut egui::Ui, t: &Theme) {
    let mut f = themes::follow();
    let before = f.clone();
    ui.horizontal(|ui| {
        ui.checkbox(&mut f.on, "Follow the system's light or dark mode").tip("GEX switches between a light theme and a dark one when your computer (or browser) does");
        if f.on {
            let names: Vec<String> = themes::presets().into_iter().chain(themes::saved()).map(|p| p.name).collect();
            for (label, slot, light) in [("Light", &mut f.light, true), ("Dark", &mut f.dark, false)] {
                if slot.is_empty() {
                    *slot = if t.light == light { t.name.clone() } else if light { "GEX Light".into() } else { "GEX Dark".into() };
                }
                ui.label(label);
                egui::ComboBox::from_id_salt(("follow", label)).selected_text(slot.as_str()).width(130.0).show_ui(ui, |ui| {
                    for n in &names {
                        ui.selectable_value(slot, n.clone(), n);
                    }
                });
            }
        }
    });
    if f != before {
        themes::set_follow(f);
    }
}

/// While following the system: a theme picked by hand becomes the one for its mode.
fn follow_picked(p: &Theme) {
    let mut f = themes::follow();
    if f.on {
        if p.light { f.light = p.name.clone() } else { f.dark = p.name.clone() }
        themes::set_follow(f);
    }
}

fn same_section(s: Section, a: &Theme, b: &Theme) -> bool {
    match s {
        Section::Colors => a.colors == b.colors && a.light == b.light && a.panels == b.panels,
        Section::Code => a.code == b.code,
        Section::Shapes => a.form == b.form,
        Section::Fonts => a.fonts == b.fonts,
        Section::Effects => a.surfaces == b.surfaces,
        Section::Layout => a.layout == b.layout,
    }
}

fn reset_section(s: Section, t: &mut Theme, from: &Theme) {
    match s {
        Section::Colors => {
            t.colors = from.colors;
            t.light = from.light;
            t.panels = from.panels.clone();
        }
        Section::Code => t.code = from.code.clone(),
        Section::Shapes => t.form = from.form.clone(),
        Section::Fonts => t.fonts = from.fonts.clone(),
        Section::Effects => t.surfaces = from.surfaces.clone(),
        Section::Layout => t.layout = from.layout.clone(),
    }
}

/// While searching: kinds of surface whose effects match. Gives the one clicked.
fn effects_found(ui: &mut egui::Ui) -> Option<crate::effects::Kind> {
    let mut out = None;
    for k in crate::effects::Kind::ALL {
        if hit(ui, &format!("Effects on {}", k.name()), k.help()) && ui.link(format!("Effects on {}…", k.name())).tip(k.help()).clicked() {
            out = Some(k);
        }
    }
    out
}

/// A color turned by `hue` degrees, its saturation and brightness changed by -1..1.
pub(crate) fn shifted(c: Col, hue: f32, sat: f32, light: f32) -> Col {
    let [r, g, b, a] = c.rgba_u8();
    let mut h = egui::ecolor::Hsva::from_srgba_unmultiplied([r, g, b, a]);
    h.h = (h.h + hue / 360.0).rem_euclid(1.0);
    h.s = (h.s * (1.0 + sat)).clamp(0.0, 1.0);
    h.v = if light >= 0.0 { h.v + (1.0 - h.v) * light } else { h.v * (1.0 + light) }.clamp(0.0, 1.0);
    let [r, g, b, _] = h.to_srgba_unmultiplied();
    Col::rgba(r, g, b, a)
}

/// Hue, saturation and brightness sliders that change every color at once (code too).
fn shift_ui(ui: &mut egui::Ui, t: &mut Theme) {
    let id = egui::Id::new("appearance shift");
    // (The colors before shifting, the shift, and what it made.)
    type Shift = (themes::Palette, themes::CodeLook, [f32; 3], themes::Palette, themes::CodeLook);
    let mut st: Shift = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| (t.colors, t.code.clone(), [0.0; 3], t.colors, t.code.clone()));
    if st.3 != t.colors || st.4 != t.code {
        // Changed some other way: shifting starts again from here.
        st = (t.colors, t.code.clone(), [0.0; 3], t.colors, t.code.clone());
    }
    let before = st.2;
    group(ui, "Shift every color", false, |ui| {
        slider(ui, "Hue", "Turns every color around the color wheel (degrees)", &mut st.2[0], -180.0..=180.0);
        slider(ui, "Saturation", "Stronger (above 0) or grayer (below) colors", &mut st.2[1], -1.0..=1.0);
        slider(ui, "Brightness", "Lighter (above 0) or darker (below) colors", &mut st.2[2], -1.0..=1.0);
    });
    if st.2 != before {
        let [h, s, v] = st.2;
        let mut p = st.0;
        for c in p.all_mut() {
            *c = shifted(*c, h, s, v);
        }
        let mut k = st.1.clone();
        for c in k.all_mut() {
            *c = shifted(*c, h, s, v);
        }
        t.colors = p;
        t.code = k;
        st.3 = t.colors;
        st.4 = t.code.clone();
    }
    ui.data_mut(|d| d.insert_temp(id, st));
}

/// `top` drawn over `under` (both not premultiplied), as an opaque color.
fn over(top: Col, under: Col) -> Col {
    let [r, g, b, a] = top.rgba_u8();
    let [ur, ug, ub, _] = under.rgba_u8();
    let t = a as f32 / 255.0;
    let m = |x: u8, y: u8| (x as f32 * t + y as f32 * (1.0 - t)).round() as u8;
    Col::rgb(m(r, ur), m(g, ug), m(b, ub))
}

fn luminance(c: Col) -> f32 {
    let [r, g, b, _] = c.rgba_u8();
    let l = |x: u8| {
        let x = x as f32 / 255.0;
        if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * l(r) + 0.7152 * l(g) + 0.0722 * l(b)
}

/// How far apart two colors are to read (WCAG's ratio: 1 the same, 21 black on white).
pub(crate) fn contrast(a: Col, b: Col) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `fg` made lighter or darker (whichever reads better) until it reads `want` on `bg`.
pub(crate) fn readable(fg: Col, bg: Col, want: f32) -> Col {
    let to = if luminance(bg) > 0.18 { Col::rgb(0, 0, 0) } else { Col::rgb(255, 255, 255) };
    let mut c = fg;
    for i in 1..=20 {
        if contrast(c, bg) >= want {
            break;
        }
        let t = i as f32 / 20.0;
        let [r, g, b, a] = fg.rgba_u8();
        let [tr, tg, tb, _] = to.rgba_u8();
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        c = Col::rgba(m(r, tr), m(g, tg), m(b, tb), a);
    }
    c
}

/// Text that matters on the surfaces it's on: (name, text, behind it, ratio wanted, which
/// color a fix changes).
type Pair = (&'static str, fn(&Theme) -> Col, fn(&Theme) -> Col, f32, fn(&mut Theme) -> &mut Col);

pub(crate) const PAIRS: [Pair; 8] = [
    ("Text on panels", |t| t.colors.text, |t| over(t.colors.panel, t.colors.backdrop_bottom), 4.5, |t| &mut t.colors.text),
    ("Text on windows", |t| t.colors.text, |t| t.colors.window, 4.5, |t| &mut t.colors.text),
    ("Dim text on windows", |t| t.colors.text_dim, |t| t.colors.window, 3.0, |t| &mut t.colors.text_dim),
    ("Text on buttons", |t| t.colors.text, |t| over(t.colors.button, t.colors.window), 4.5, |t| &mut t.colors.text),
    ("Text in fields", |t| t.colors.text, |t| over(t.colors.field, t.colors.window), 4.5, |t| &mut t.colors.text),
    ("Links", |t| t.colors.link, |t| t.colors.window, 3.0, |t| &mut t.colors.link),
    ("Text on the menu bar", |t| t.colors.text, |t| over(t.colors.header_bottom, t.colors.backdrop_top), 4.5, |t| &mut t.colors.text),
    ("Code", |t| t.code.plain.color, |t| over(t.code.background, over(t.colors.code_bg, t.colors.window)), 4.5, |t| &mut t.code.plain.color),
];

/// Warns about text that's hard to read on what's behind it, with a fix for each.
fn readability_ui(ui: &mut egui::Ui, t: &mut Theme) {
    let hard: Vec<(usize, f32)> = PAIRS.iter().enumerate().map(|(i, p)| (i, contrast(p.1(t), p.2(t)))).filter(|(i, r)| *r < PAIRS[*i].3).collect();
    let title = if hard.is_empty() { "Readability".to_string() } else { format!("Readability: {} hard to read", theme::count(hard.len(), "thing")) };
    group(ui, &title, false, |ui| {
        if hard.is_empty() && hit(ui, "All text is easy to read", "readability contrast") {
            ui.label(RichText::new("All text is easy to read on what's behind it.").color(theme::good()));
        }
        let mut fix: Option<usize> = None;
        for (i, r) in &hard {
            let p = PAIRS[*i];
            if !hit(ui, p.0, "readability contrast hard to read") {
                continue;
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("⚠").color(theme::warn()));
                ui.label(p.0).tip(format!("Contrast {:.1} to 1 (at least {:.1} reads easily)", r, p.3));
                if ui.small_button("Fix").tip("Makes the text lighter or darker until it reads easily").clicked() {
                    fix = Some(*i);
                }
            });
        }
        if let Some(i) = fix {
            let p = PAIRS[i];
            let c = readable(p.1(t), p.2(t), p.3);
            *p.4(t) = c;
        }
    });
}

/// Panels with a background or text color of their own.
fn panels_ui(ui: &mut egui::Ui, t: &mut Theme) {
    use crate::themes::PanelPart;
    group(ui, "Panels of their own", false, |ui| {
        if !searching() {
            ui.label(RichText::new("Give a panel its own background or text color (the rest of GEX keeps the theme's).").small().color(theme::text_dim()));
        }
        for (part, label, help) in PanelPart::ALL {
            if !hit(ui, label, help) {
                continue;
            }
            let mut c = t.panels.get(&part).copied().unwrap_or_default();
            ui.horizontal(|ui| {
                ui.add_sized([120.0, 18.0], egui::Label::new(label)).tip(help);
                for (what, v, dflt) in [("Background", &mut c.back, t.colors.panel), ("Text", &mut c.text, t.colors.text)] {
                    let mut on = v.is_some();
                    if ui.checkbox(&mut on, what).changed() {
                        *v = on.then_some(dflt.with_alpha(255));
                    }
                    if let Some(col) = v {
                        let mut c32 = col.c();
                        if egui::color_picker::color_edit_button_srgba(ui, &mut c32, egui::color_picker::Alpha::OnlyBlend).changed() {
                            let [r, g, b, a] = c32.to_srgba_unmultiplied();
                            *col = Col::rgba(r, g, b, a);
                        }
                    }
                }
            });
            if c == Default::default() {
                t.panels.remove(&part);
            } else {
                t.panels.insert(part, c);
            }
        }
    });
}

// ---------- effects ----------

fn kind_id() -> egui::Id {
    egui::Id::new("appearance effects kind")
}

fn stops_ui(ui: &mut egui::Ui, stops: &mut Vec<(f32, Col)>) {
    let mut remove = None;
    for (i, (at, c)) in stops.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let mut c32 = c.c();
            if egui::color_picker::color_edit_button_srgba(ui, &mut c32, egui::color_picker::Alpha::OnlyBlend).changed() {
                let [r, g, b, a] = c32.to_srgba_unmultiplied();
                *c = Col::rgba(r, g, b, a);
            }
            ui.add(egui::Slider::new(at, 0.0..=1.0).text("at"));
            if ui.small_button("✖").tip("Remove this color").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove.filter(|_| stops.len() > 2) {
        stops.remove(i);
    }
    if ui.small_button("+ color").tip("Adds a color to blend through").clicked() {
        let last = stops.last().map(|s| s.1).unwrap_or(Col::rgb(255, 255, 255));
        stops.push((1.0, last));
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
}

fn f2(ui: &mut egui::Ui, label: &str, v: &mut [f32; 2], range: std::ops::RangeInclusive<f32>) {
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut v[0]).range(range.clone()).speed(0.1).prefix("x "));
        ui.add(egui::DragValue::new(&mut v[1]).range(range).speed(0.1).prefix("y "));
        ui.label(label);
    });
}

const SCRIPT_SAMPLE: &str = ">> A theme effect in JLB. draw is called for a surface w by h points big;\n>> state is \"normal\", \"hovered\", \"pressed\", \"on\" or \"focused\", t is seconds.\n>> Draw with DRAW_RECT, DRAW_GRADIENT, DRAW_LINE and DRAW_CIRCLE (in the surface's own\n>> points, 0,0 at its top left). Put  animated = TRUE  here to be called every frame.\nDEF draw(w, h, state, t) {\n\tshine = \"#ffffff30\"\n\tIF state == \"hovered\" {\n\t\tshine = \"#ffffff60\"\n\t}\n\tDRAW_GRADIENT(1, 1, w - 2, h / 2, shine, \"#ffffff00\", 90, 3)\n\tDRAW_LINE(3, h - 1, w - 3, h - 1, \"#00000050\", 1)\n}\n";

const SHADER_SAMPLE: &str = "// A theme effect in WGSL. effect gives the color (not premultiplied) at uv, 0..1 across\n// the surface; size is its size in points. You also have:\n//   backdrop(uv)  what's behind the surface there\n//   gex.time  seconds      gex.params  the four numbers set in GEX\n//   gex.base  the surface's own color    hovered(), pressed(), picked()\nfn effect(uv: vec2<f32>, size: vec2<f32>) -> vec4<f32> {\n    let behind = backdrop(uv);\n    let wave = 0.5 + 0.5 * sin(uv.x * 6.0 + gex.time * 2.0);\n    let tint = mix(vec3(0.2, 0.6, 1.0), vec3(0.6, 0.9, 1.0), wave);\n    var light = 0.25;\n    if (hovered()) { light = 0.4; }\n    return vec4(mix(behind.rgb, tint, light), 1.0);\n}\n";

/// A file for an effect (a picture, script or shader): pick one, or start one from an example.
fn file_ui(ui: &mut egui::Ui, theme_name: &str, path: &mut String, what: &str, exts: &[&str], sample: Option<(&str, &str)>) {
    ui.horizontal(|ui| {
        let shown = if path.is_empty() { "(none)".to_string() } else { std::path::Path::new(path.trim_start_matches("theme:")).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() };
        ui.label(RichText::new(shown).monospace());
        if ui.button("File…").tip(format!("A {} on this computer", what)).clicked() {
            if let Some(f) = dialog::open(what, exts) {
                *path = f.to_string_lossy().into_owned();
            }
        }
        if let Some((name, text)) = sample {
            let mine = !themes::is_preset(theme_name);
            if ui.add_enabled(mine, egui::Button::new("New from example")).tip(if mine { "Starts a file of the theme's own from a working example, and opens its folder to edit it" } else { "Make a copy of this built-in theme first (its files go with your copy)" }).clicked() {
                let dir = themes::files_dir(theme_name);
                let _ = gex_core::disk::create_dir_all(&dir);
                let mut n = name.to_string();
                let mut i = 2;
                while dir.join(&n).fs_exists() {
                    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
                    n = format!("{} {}.{}", stem, i, ext);
                    i += 1;
                }
                if gex_core::disk::write(dir.join(&n), text).is_ok() {
                    *path = format!("theme:{}", n);
                    open_folder(&dir);
                }
            }
        }
        if !path.is_empty() && ui.button("Show file").tip("Opens the folder it's in").clicked() {
            if let Some(d) = crate::effects::resolve(path).parent() {
                open_folder(d);
            }
        }
    });
}

fn open_folder(d: &std::path::Path) {
    #[cfg(target_arch = "wasm32")]
    crate::files::reveal(d);
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(d).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(d).spawn();
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(d).spawn();
}

fn fx_ui(ui: &mut egui::Ui, theme_name: &str, fx: &mut crate::effects::Fx) {
    use crate::effects::{Fit, Fx};
    match fx {
        Fx::Fill { color } => color_row(ui, "Color", "", color),
        Fx::Gradient { angle, stops } => {
            slider(ui, "Direction", "Degrees: 90 is top to bottom, 0 left to right", angle, 0.0..=360.0);
            stops_ui(ui, stops);
        }
        Fx::Radial { center, size, stops } => {
            f2(ui, "Middle (0..1 across and down)", center, -1.0..=2.0);
            slider(ui, "Size", "1 reaches the far corner", size, 0.05..=3.0);
            stops_ui(ui, stops);
        }
        Fx::Gloss { color, height, curve } => {
            color_row(ui, "Shine", "", color);
            slider(ui, "Height", "How far down the shine goes", height, 0.05..=1.0);
            slider(ui, "Curve", "Bends the shine's lower edge", curve, -0.5..=0.5);
        }
        Fx::Bevel { light, dark, width } => {
            color_row(ui, "Light edge", "Top and left", light);
            color_row(ui, "Dark edge", "Bottom and right", dark);
            slider(ui, "Width", "", width, 0.5..=12.0);
        }
        Fx::InnerShadow { color, size, offset } => {
            color_row(ui, "Color", "", color);
            slider(ui, "Size", "", size, 0.5..=30.0);
            f2(ui, "Offset", offset, -20.0..=20.0);
        }
        Fx::Shadow { color, blur, offset, spread } => {
            color_row(ui, "Color", "", color);
            slider(ui, "Softness", "", blur, 0.0..=60.0);
            f2(ui, "Offset", offset, -40.0..=40.0);
            slider(ui, "Spread", "", spread, -10.0..=30.0);
        }
        Fx::Glow { color, size } => {
            color_row(ui, "Color", "", color);
            slider(ui, "Size", "", size, 1.0..=60.0);
        }
        Fx::Outline { color, width, inset } => {
            color_row(ui, "Color", "", color);
            slider(ui, "Width", "", width, 0.5..=8.0);
            slider(ui, "Inset", "How far inside the edge", inset, -8.0..=16.0);
        }
        Fx::Noise { amount, scale } => {
            slider(ui, "Amount", "", amount, 0.0..=0.6);
            slider(ui, "Grain size", "", scale, 0.1..=8.0);
        }
        Fx::Brushed { amount, angle, scale } => {
            slider(ui, "Amount", "", amount, 0.0..=0.8);
            slider(ui, "Direction", "Degrees", angle, 0.0..=180.0);
            slider(ui, "Streak size", "", scale, 0.1..=8.0);
        }
        Fx::Sheen { color, angle, place, width } => {
            color_row(ui, "Color", "", color);
            slider(ui, "Direction", "Degrees", angle, 0.0..=360.0);
            slider(ui, "Place", "Where the band crosses (0..1)", place, -0.5..=1.5);
            slider(ui, "Width", "", width, 0.01..=1.0);
        }
        Fx::Stripes { color, angle, width, gap } => {
            color_row(ui, "Color", "", color);
            slider(ui, "Direction", "Degrees", angle, 0.0..=180.0);
            slider(ui, "Stripe width", "", width, 0.5..=60.0);
            slider(ui, "Gap", "", gap, 0.0..=60.0);
        }
        Fx::Bubbles { color, count, size, seed } => {
            color_row(ui, "Color", "", color);
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(count, 1..=120));
                ui.label("How many");
            });
            slider(ui, "Size", "The biggest bubbles' radius", size, 2.0..=200.0);
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(seed));
                ui.label("Arrangement").tip("Another number puts them somewhere else");
            });
        }
        Fx::Waves { color, count, height, length } => {
            color_row(ui, "Color", "", color);
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(count, 1..=8));
                ui.label("How many");
            });
            slider(ui, "Height", "How far up they reach (0..1)", height, 0.02..=1.0);
            slider(ui, "Length", "How long each wave is", length, 0.1..=4.0);
        }
        Fx::Image { path, fit, tint } => {
            file_ui(ui, theme_name, path, "Picture", &["png", "jpg", "jpeg", "webp", "bmp"], None);
            ui.horizontal(|ui| {
                for (f, n) in [(Fit::Cover, "Fill"), (Fit::Stretch, "Stretch"), (Fit::Tile, "Repeat")] {
                    ui.radio_value(fit, f, n);
                }
            });
            color_row(ui, "Tint", "White shows it as it is", tint);
        }
        Fx::Blur { radius, tint, saturation } => {
            slider(ui, "Blur", "How blurred (points)", radius, 1.0..=60.0);
            color_row(ui, "Tint", "A color over the blur", tint);
            slider(ui, "Color strength", "Below 1 grays it, above 1 makes colors stronger", saturation, 0.0..=2.0);
            ui.label(RichText::new("Blur shows what's behind a surface: windows over the blueprint view, or panels over a backdrop with pictures or bubbles. The graphics card does it, only where it's used.").small().color(theme::text_dim()));
        }
        Fx::Script { path } => {
            file_ui(ui, theme_name, path, "JLB script", &["jlb"], Some(("effect.jlb", SCRIPT_SAMPLE)));
            if let Some(p) = (!path.is_empty()).then(|| crate::fx_script::problem(&crate::effects::resolve(path))).flatten() {
                ui.colored_label(theme::bad(), p);
            }
            ui.label(RichText::new("Its draw(w, h, state, t) draws with DRAW_RECT, DRAW_GRADIENT, DRAW_LINE and DRAW_CIRCLE. Changes to the file show within a second.").small().color(theme::text_dim()));
        }
        Fx::Shader { path, params } => {
            file_ui(ui, theme_name, path, "WGSL shader", &["wgsl"], Some(("effect.wgsl", SHADER_SAMPLE)));
            if let Some(p) = (!path.is_empty()).then(|| crate::backdrop::problem(&crate::effects::resolve(path))).flatten() {
                ui.colored_label(theme::bad(), p);
            }
            ui.horizontal(|ui| {
                for (i, n) in ["x", "y", "z", "w"].iter().enumerate() {
                    ui.add(egui::DragValue::new(&mut params[i]).speed(0.01).prefix(format!("{} ", n)));
                }
                ui.label("gex.params").tip("Four numbers the shader can read");
            });
            ui.label(RichText::new("Its effect(uv, size) gives each point's color; backdrop(uv) is what's behind. Changes to the file show within a second.").small().color(theme::text_dim()));
        }
    }
}

fn effects_ui(ui: &mut egui::Ui, t: &mut Theme) {
    use crate::effects::{Effect, Fx, Kind, Look, When};
    ui.label(RichText::new("Pick a kind of surface, then stack effects on it. They're drawn in order (shadows, glows and blur always go under it). Each can show only when pointed at, pressed or picked.").small().color(theme::text_dim()));
    let mut kind: Kind = ui.data(|d| d.get_temp(kind_id())).unwrap_or(Kind::Button);
    ui.horizontal_wrapped(|ui| {
        for k in Kind::ALL {
            let used = t.surfaces.get(&k).is_some_and(|l| !l.effects.is_empty() || l.radius.is_some() || l.hide_base);
            let label = if used { RichText::new(format!("{} •", k.name())) } else { RichText::new(k.name()) };
            if ui.selectable_label(kind == k, label).tip(k.help()).clicked() {
                kind = k;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(kind_id(), kind));
    ui.separator();
    let name = t.name.clone();
    let look: &mut Look = t.surfaces.entry(kind).or_default();
    ui.label(RichText::new(kind.help()).color(theme::text_dim()));
    ui.horizontal(|ui| {
        let mut own = look.radius.is_some();
        if ui.checkbox(&mut own, "Its own corners").tip("Rounder or squarer than the Shapes setting, for this kind only").changed() {
            look.radius = own.then_some(6.0);
        }
        if let Some(r) = &mut look.radius {
            ui.add(egui::Slider::new(r, 0.0..=30.0));
        }
    });
    ui.checkbox(&mut look.hide_base, "Leave out its plain color and outline").tip("Only the effects show (for glassy or picture surfaces)");
    let mut action: Option<(usize, i32)> = None;
    let n = look.effects.len();
    for (i, e) in look.effects.iter_mut().enumerate() {
        egui::Frame::new().fill(theme::alpha(Color32::BLACK, 60)).stroke(theme::glass_edge()).inner_margin(6.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.checkbox(&mut e.on, RichText::new(e.fx.name()).strong()).tip("Turns this effect on or off");
                egui::ComboBox::from_id_salt(("when", i)).selected_text(When::ALL.iter().find(|w| w.0 == e.when).map(|w| w.1).unwrap_or("")).show_ui(ui, |ui| {
                    for (w, label) in When::ALL {
                        ui.selectable_value(&mut e.when, w, label);
                    }
                });
                ui.add(egui::Slider::new(&mut e.opacity, 0.0..=1.0).show_value(false)).tip("How strongly it shows");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("✖").tip("Remove this effect").clicked() {
                        action = Some((i, 0));
                    }
                    if ui.add_enabled(i + 1 < n, egui::Button::new("▼").small()).tip("Draw it later (over the ones below)").clicked() {
                        action = Some((i, 1));
                    }
                    if ui.add_enabled(i > 0, egui::Button::new("▲").small()).tip("Draw it earlier").clicked() {
                        action = Some((i, -1));
                    }
                });
            });
            if e.on {
                fx_ui(ui, &name, &mut e.fx);
            }
        });
        ui.add_space(4.0);
    }
    match action {
        Some((i, 0)) => {
            look.effects.remove(i);
        }
        Some((i, d)) => {
            let j = (i as i32 + d) as usize;
            look.effects.swap(i, j);
        }
        None => {}
    }
    let copy = look.clone();
    let mut to: Option<Kind> = None;
    ui.horizontal(|ui| {
        crate::docs::menu(ui, "+ Add effect", |ui| {
            for (n, help, fx) in Fx::catalog() {
                if ui.button(n).tip(help).clicked() {
                    look.effects.push(Effect { fx, ..Default::default() });
                    ui.close();
                }
            }
        });
        crate::docs::menu(ui, "Copy to…", |ui| {
            for k in Kind::ALL.into_iter().filter(|k| *k != kind) {
                if ui.button(k.name()).tip("Gives that kind these same effects (replacing its own)").clicked() {
                    to = Some(k);
                    ui.close();
                }
            }
        });
        if !look.effects.is_empty() && ui.button("Clear").tip("Takes every effect off this kind of surface").clicked() {
            *look = Look::default();
        }
    });
    if let Some(k) = to {
        t.surfaces.insert(k, copy);
    }
    // Nothing kept for kinds left plain (so the file stays small and the theme stays free).
    t.surfaces.retain(|_, l| *l != Look::default());
}

fn layout_ui(ui: &mut egui::Ui, t: &mut Theme) {
    use crate::themes::Place;
    let l = &mut t.layout;
    let place = |ui: &mut egui::Ui, label: &str, help: &str, p: &mut Place, w: &mut f32| {
        if !hit(ui, label, help) {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).strong()).tip(help);
            ui.radio_value(p, Place::Left, "Left");
            ui.radio_value(p, Place::Right, "Right");
            ui.radio_value(p, Place::Floating, "Floating").tip("A window of its own: drag it anywhere, size it as you like");
        });
        slider(ui, "Starting width", "How wide it starts (drag its edge to change it any time)", w, 160.0..=700.0);
    };
    group(ui, "Panels", true, |ui| {
        place(ui, "Blueprint and Properties", "The objects of the blueprint, with Properties and Events", &mut l.blueprint, &mut l.blueprint_width);
        check(ui, &mut l.properties_above, "Properties and Events above the object list", "");
        ui.add_space(4.0);
        place(ui, "Assets", "The project's files", &mut l.assets, &mut l.assets_width);
        ui.add_space(4.0);
        check(ui, &mut l.console_top, "Console at the top of the view (instead of the bottom)", "");
    });
    group(ui, "Menu bar", true, |ui| {
        check(ui, &mut l.bar_bottom, "At the bottom of the window", "");
        check(ui, &mut l.play_right, "Play and Build at the right (instead of after the menus)", "");
        check(ui, &mut l.show_project_name, "Show the project's name", "");
    });
    if !searching() && ui.button("Put everything back").tip("GEX's own layout").clicked() {
        *l = crate::themes::Layout::default();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn examples_work() {
        // The shader example checks out.
        let dir = std::env::temp_dir().join(format!("gex-fx-{}", gex_core::disk::pid()));
        gex_core::disk::create_dir_all(&dir).unwrap();
        let sh = dir.join("e.wgsl");
        gex_core::disk::write(&sh, super::SHADER_SAMPLE).unwrap();
        assert!(crate::backdrop::shader_source(&sh).is_some(), "{:?}", crate::backdrop::problem(&sh));
        gex_core::disk::write(&sh, "fn effect(uv: vec2<f32>, size: vec2<f32>) -> vec4<f32> { return oops; }").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        assert!(crate::backdrop::shader_source(&sh).is_none());
        assert!(crate::backdrop::problem(&sh).unwrap().contains("Line 1"), "{:?}", crate::backdrop::problem(&sh));
        // The JLB example draws.
        let js = dir.join("e.jlb");
        gex_core::disk::write(&js, super::SCRIPT_SAMPLE).unwrap();
        let mut out = Vec::new();
        let mut animated = false;
        let r = eframe::egui::Rect::from_min_size(eframe::egui::pos2(10.0, 10.0), eframe::egui::vec2(80.0, 24.0));
        crate::fx_script::draw(&js, r, eframe::egui::epaint::surface::HOVERED, 0.0, 1.0, &mut out, &mut animated);
        assert!(crate::fx_script::problem(&js).is_none(), "{:?}", crate::fx_script::problem(&js));
        assert!(out.len() >= 2, "drew {}", out.len());
        assert!(!animated);
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod no_change {
    /// Just showing a page changes nothing in any built-in theme.
    #[test]
    fn showing_changes_nothing() {
        let ctx = eframe::egui::Context::default();
        for t in crate::themes::presets() {
            for f in [super::colors_ui, super::code_ui, super::shapes_ui, super::fonts_ui, super::effects_ui, super::layout_ui] {
                for k in crate::effects::Kind::ALL {
                    let mut m = t.clone();
                    let _ = ctx.run_ui(Default::default(), |ui| {
                        ui.data_mut(|d| d.insert_temp(super::kind_id(), k));
                        f(ui, &mut m);
                    });
                    if m != t {
                        for (a, b) in [(format!("{:?}", m.surfaces), format!("{:?}", t.surfaces)), (format!("{:?}", m.form), format!("{:?}", t.form)), (format!("{:?}", m.code), format!("{:?}", t.code)), (format!("{:?}", m.colors), format!("{:?}", t.colors))] {
                            if a != b {
                                let i = a.chars().zip(b.chars()).position(|(x, y)| x != y).unwrap_or(0);
                                panic!("{} {:?}: ...{}... vs ...{}...", t.name, k, &a[i.saturating_sub(80)..(i + 40).min(a.len())], &b[i.saturating_sub(80)..(i + 40).min(b.len())]);
                            }
                        }
                        panic!("{} changed", t.name);
                    }
                }
            }
        }
    }

    /// Searching shows the matching rows and changes nothing either.
    #[test]
    fn searching_changes_nothing() {
        let ctx = eframe::egui::Context::default();
        for t in crate::themes::presets() {
            for q in ["tab", "button", "console", "zzz"] {
                let mut m = t.clone();
                let _ = ctx.run_ui(Default::default(), |ui| {
                    super::FIND.with(|f| *f.borrow_mut() = super::Find { words: vec![q.into()], ..Default::default() });
                    for f in [super::colors_ui, super::code_ui, super::shapes_ui, super::fonts_ui, super::layout_ui] {
                        f(ui, &mut m);
                    }
                    let hits = super::FIND.with(|f| std::mem::take(&mut *f.borrow_mut()).hits);
                    assert_eq!(hits == 0, q == "zzz", "{}: {} found {}", t.name, q, hits);
                });
                assert!(m == t, "{} changed searching {}", t.name, q);
            }
        }
    }

    #[test]
    fn readability_fix_reads_easily() {
        use crate::themes::Col;
        assert!((super::contrast(Col::rgb(0, 0, 0), Col::rgb(255, 255, 255)) - 21.0).abs() < 0.01);
        let bg = Col::rgb(0x20, 0x20, 0x20);
        let fixed = super::readable(Col::rgb(0x40, 0x40, 0x40), bg, 4.5);
        assert!(super::contrast(fixed, bg) >= 4.5);
        // Already readable: left as it is.
        assert_eq!(super::readable(Col::rgb(250, 250, 250), bg, 4.5), Col::rgb(250, 250, 250));
        // GEX's own theme reads easily everywhere it's checked.
        let t = crate::themes::Theme::default();
        for p in super::PAIRS {
            assert!(super::contrast(p.1(&t), p.2(&t)) >= p.3, "{}", p.0);
        }
    }

    /// A theme file from before text sizes and panel colors looks the same as before.
    #[test]
    fn older_theme_files_look_the_same() {
        let old = "(name: \"Old\", fonts: (scale: 1.2))";
        let t = crate::themes::parse(old).unwrap();
        assert_eq!((t.fonts.text_size, t.fonts.small_size, t.fonts.heading_size), (13.0, 10.5, 18.0));
        assert!(t.panels.is_empty());
        assert_eq!(t.code.line_spacing, 1.0);
        // And GEX Dark's file doesn't gain a panels entry.
        assert!(!crate::themes::export(&crate::themes::Theme::default()).contains("panels"));
    }

    #[test]
    fn shifting_turns_the_hue() {
        use crate::themes::Col;
        let red = Col::rgb(255, 0, 0);
        assert_eq!(super::shifted(red, 120.0, 0.0, 0.0), Col::rgb(0, 255, 0));
        assert_eq!(super::shifted(red, 0.0, -1.0, 0.0), Col::rgb(255, 255, 255));
        // Alpha is kept.
        assert_eq!(super::shifted(Col::rgba(10, 20, 30, 77), 40.0, 0.2, 0.1).rgba_u8()[3], 77);
    }

}
