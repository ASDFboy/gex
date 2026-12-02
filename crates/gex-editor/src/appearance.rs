//! GEX settings → Appearance: picking, making and sharing themes (themes.rs). Every change
//! shows at once all over the editor; a built-in theme is never changed, editing one makes
//! your own copy first.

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
}

const SECTIONS: [(Section, &str, &str); 4] = [
    (Section::Colors, "Colors", "Every color of the editor, in groups"),
    (Section::Code, "Code", "How scripts look: code colors, the code font, line numbers, the cursor, neoScript rows"),
    (Section::Shapes, "Shapes", "Rounded or square corners, tabs, spacing, outlines, shadows"),
    (Section::Fonts, "Fonts", "The font of the editor and of headings, and how big text is"),
];

fn section_id() -> egui::Id {
    egui::Id::new("appearance section")
}

pub fn page(ui: &mut egui::Ui) {
    let cur = themes::current();
    let mut t: Theme = (*cur).clone();
    let before = t.clone();
    let mut message: Option<String> = ui.data(|d| d.get_temp(egui::Id::new("appearance message")));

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
            match themes::save(&c) {
                Ok(()) => pick = Some(c),
                Err(e) => message = Some(e),
            }
        }
        if ui.button("Import…").tip("Adds a theme someone shared (a .gextheme file)").clicked() {
            if let Some(f) = dialog::open("GEX theme", &[themes::EXT]) {
                match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|s| themes::import(&s)) {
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
                message = Some(match std::fs::write(&f, themes::export(&t)) {
                    Ok(()) => format!("Saved {}", f.display()),
                    Err(e) => format!("Couldn't save it: {}", e),
                });
            }
        }
        if !themes::is_preset(&t.name) {
            if ui.button("Delete").tip("Deletes this theme of yours (GEX goes back to GEX Dark)").clicked() {
                themes::delete(&t.name);
                pick = Some(Theme::default());
            }
        } else if t != themes::find(&t.name).unwrap_or_default() {
            // (Can't happen: edits to a built-in theme become a copy.)
        }
    });
    if let Some(m) = &message {
        ui.label(RichText::new(m).small().color(theme::text_dim()));
    }
    if !themes::is_preset(&t.name) {
        ui.horizontal(|ui| {
            ui.label("Name");
            let mut name = t.name.clone();
            let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(180.0));
            if r.lost_focus() && name.trim() != t.name && !name.trim().is_empty() {
                let new = themes::free_name(name.trim());
                themes::delete(&t.name);
                t.name = new;
            }
            ui.label("By");
            ui.add(egui::TextEdit::singleline(&mut t.author).desired_width(140.0).hint_text("you"));
        });
    }
    ui.add_space(6.0);

    let mut section: Section = ui.data(|d| d.get_temp(section_id())).unwrap_or_default();
    ui.horizontal(|ui| {
        for (s, label, tip) in SECTIONS {
            if ui.selectable_label(section == s, label).tip(tip).clicked() {
                section = s;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(section_id(), section));
    ui.separator();
    egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("appearance scroll").show(ui, |ui| match section {
        Section::Colors => colors_ui(ui, &mut t),
        Section::Code => code_ui(ui, &mut t),
        Section::Shapes => shapes_ui(ui, &mut t),
        Section::Fonts => fonts_ui(ui, &mut t),
    });

    if let Some(p) = pick {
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
    ui.data_mut(|d| d.insert_temp(egui::Id::new("appearance message"), message));
}

/// A theme as a small picture: its backdrop, a bar, a button and text.
fn card(ui: &mut egui::Ui, t: &Theme, current: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(120.0, 78.0), egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let p = &t.colors;
    let painter = ui.painter_at(rect.expand(2.0));
    let pic = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 56.0));
    painter.add(theme::vgradient(pic, p.backdrop_top.c(), p.backdrop_bottom.c()));
    let bar = egui::Rect::from_min_size(pic.min, egui::vec2(pic.width(), 10.0));
    painter.add(theme::vgradient(bar, p.header_top.c(), p.header_bottom.c()));
    let panel = egui::Rect::from_min_size(pic.min + egui::vec2(6.0, 15.0), egui::vec2(44.0, 36.0));
    painter.rect_filled(panel, t.form.window_radius.min(6.0), p.panel.c());
    let b = egui::Rect::from_min_size(pic.min + egui::vec2(58.0, 18.0), egui::vec2(54.0, 13.0));
    painter.rect(b, t.form.button_radius.min(6.0), p.button.c(), egui::Stroke::new(1.0, p.button_edge.c()), egui::StrokeKind::Inside);
    let a = egui::Rect::from_min_size(pic.min + egui::vec2(58.0, 36.0), egui::vec2(54.0, 13.0));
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
    egui::CollapsingHeader::new(RichText::new(title).strong()).default_open(open).show(ui, add);
}

fn colors_ui(ui: &mut egui::Ui, t: &mut Theme) {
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
        color_row(ui, "Start screen, top", "Behind the start screen, at the top", &mut p.start_top);
        color_row(ui, "Start screen, bottom", "Behind the start screen, at the bottom", &mut p.start_bottom);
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
        ui.label(RichText::new("Colors for marks: people working together, highlights, the axes in a view...").small().color(theme::text_dim()));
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
    ui.horizontal(|ui| {
        ui.add(egui::Slider::new(v, range).max_decimals(1));
        ui.label(label).tip(help);
    });
}

const SAMPLE: &str = ">> A sample of how code looks\nDEF on_update(dt) {\n\tIF KEY_DOWN(\"right\") AND $speed > 0 {\n\t\tx = x + $speed * dt\n\t}\n\tPRINT(\"score: \" + score)\n}";

fn code_ui(ui: &mut egui::Ui, t: &mut Theme) {
    // A live sample.
    let job = crate::code::highlight(SAMPLE, egui::FontId::monospace(t.code.size));
    egui::Frame::new().fill(if t.code.background.c().a() > 0 { t.code.background.c() } else { theme::alpha(Color32::BLACK, 90) }).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(job);
    });
    ui.add_space(4.0);
    if ui.button("Match the editor's colors").tip("Code colors made from the theme's colors (Marks, text and accent)").clicked() {
        t.code = t.code.matching(&t.colors);
    }
    let k = &mut t.code;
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
    });
    group(ui, "Editor", true, |ui| {
        font_pick(ui, "Code font", "The font code is written in (a fixed-width one reads best)", &mut k.font);
        slider(ui, "Text size", "How big code is", &mut k.size, 8.0..=32.0);
        slider(ui, "Letter spacing", "Extra room between letters", &mut k.letter_spacing, -1.0..=6.0);
        color_row(ui, "Background", "Behind the code (see-through for none)", &mut k.background);
        color_row(ui, "Line numbers", "The numbers down the left", &mut k.line_numbers);
        color_row(ui, "Line number strip", "Behind the line numbers (see-through for none)", &mut k.gutter);
        color_row(ui, "Cursor's line", "Behind the line being written (see-through for none)", &mut k.current_line);
        ui.checkbox(&mut k.indent_guides, "Indent guides").tip("Faint lines down each step of indenting");
        if k.indent_guides {
            color_row(ui, "Indent guide color", "", &mut k.indent_guide);
        }
        color_row(ui, "Cursor", "The blinking line where you type", &mut k.cursor);
        slider(ui, "Cursor width", "", &mut k.cursor_width, 1.0..=8.0);
        ui.checkbox(&mut k.cursor_blink, "Cursor blinks");
        color_row(ui, "Selection", "Behind selected code", &mut k.selection);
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
    static FONTS: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    ui.horizontal(|ui| {
        let shown = if path.is_empty() { "GEX's own".to_string() } else { std::path::Path::new(path.as_str()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() };
        egui::ComboBox::from_id_salt(("font", label)).selected_text(shown).width(220.0).height(320.0).show_ui(ui, |ui| {
            if ui.selectable_label(path.is_empty(), "GEX's own").clicked() {
                path.clear();
            }
            for (name, p) in FONTS.get_or_init(themes::system_fonts) {
                if ui.selectable_label(path == p, name).clicked() {
                    *path = p.clone();
                }
            }
        });
        if ui.button("File…").tip("A .ttf or .otf font file").clicked() {
            if let Some(f) = dialog::open("Font", &["ttf", "otf"]) {
                *path = f.to_string_lossy().into_owned();
            }
        }
        ui.label(label).tip(help);
    });
}

fn fonts_ui(ui: &mut egui::Ui, t: &mut Theme) {
    font_pick(ui, "Editor font", "The font of nearly all text in GEX", &mut t.fonts.ui);
    font_pick(ui, "Headings", "The font of big titles", &mut t.fonts.heading);
    slider(ui, "Text size", "Every text size is multiplied by this", &mut t.fonts.scale, 0.7..=1.6);
    ui.label(RichText::new("The code font is under Code. Fonts go inside an exported theme, so whoever imports it gets them too.").small().color(theme::text_dim()));
    ui.add_space(6.0);
    ui.heading("A heading");
    ui.label("Ordinary text, as it is all over GEX.");
    ui.label(RichText::new("Small dim text").small().color(theme::text_dim()));
}

/// The system's file dialogs (Windows' own; elsewhere zenity or the Mac's).
mod dialog {
    use std::path::PathBuf;

    #[cfg(windows)]
    pub fn open(name: &str, exts: &[&str]) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter(name, exts).pick_file()
    }

    #[cfg(windows)]
    pub fn save(name: &str, ext: &str, file: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter(name, &[ext]).set_file_name(file).save_file()
    }

    #[cfg(not(windows))]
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

    #[cfg(all(not(windows), not(target_os = "macos")))]
    pub fn open(name: &str, exts: &[&str]) -> Option<PathBuf> {
        let filter = format!("{} | {}", name, exts.iter().map(|e| format!("*.{}", e)).collect::<Vec<_>>().join(" "));
        run("zenity", &["--file-selection".into(), format!("--file-filter={}", filter)])
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    pub fn save(_name: &str, _ext: &str, file: &str) -> Option<PathBuf> {
        run("zenity", &["--file-selection".into(), "--save".into(), "--confirm-overwrite".into(), format!("--filename={}", file)])
    }
}
