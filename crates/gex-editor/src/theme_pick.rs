//! Appearance → Find by clicking: click any part of GEX and the Appearance page shows the
//! settings that color and shape it (as if their name had been searched for).
//!
//! The click is caught by a see-through layer over everything. What was under it is worked
//! out at the end of the next frame, from that frame's drawing: the tagged surface (button,
//! panel, field...) on the top-most layer there, GEX's own surfaces (tabs, bars, Play), and
//! which panel it's in. Costs nothing while not picking.

use std::cell::{Cell, RefCell};

use eframe::egui::{self, Pos2, Rect};

use crate::effects::Kind;
use crate::themes::PanelPart;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Off,
    Picking,
    /// Clicked here: worked out at the end of this frame.
    Clicked(Pos2),
}

thread_local! {
    static S: Cell<State> = const { Cell::new(State::Off) };
    /// GEX's own surfaces and the panels drawn this frame (only while picking).
    static OWN: RefCell<Vec<(Kind, Rect)>> = const { RefCell::new(Vec::new()) };
    static PANELS: RefCell<Vec<(PanelPart, Rect)>> = const { RefCell::new(Vec::new()) };
}

pub fn start() {
    S.with(|s| s.set(State::Picking));
}

/// Whether drawing should be noted this frame.
pub fn active() -> bool {
    S.with(|s| s.get()) != State::Off
}

/// A surface GEX draws itself (only noted while picking).
pub fn note_own(kind: Kind, rect: Rect) {
    if active() {
        OWN.with(|o| o.borrow_mut().push((kind, rect)));
    }
}

/// Where a panel is (only noted while picking).
pub fn note_panel(part: PanelPart, rect: Rect) {
    if active() {
        PANELS.with(|o| o.borrow_mut().push((part, rect)));
    }
}

/// What to search for to find a kind of surface's settings.
fn words(kind: Kind) -> &'static str {
    match kind {
        Kind::Backdrop => "backdrop",
        Kind::Start => "empty view",
        Kind::Bar => "bar",
        Kind::Panel => "panel",
        Kind::Window => "window",
        Kind::Menu => "menu",
        Kind::Group => "box",
        Kind::Button => "button",
        Kind::Primary => "play",
        Kind::Field => "field",
        Kind::Check => "check",
        Kind::Switch => "switch",
        Kind::Scroll => "scroll",
        Kind::Tab => "tab",
    }
}

/// Every frame, early: the layer that takes the click.
pub fn show(ctx: &egui::Context) {
    if S.with(|s| s.get()) != State::Picking {
        return;
    }
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("theme pick layer")).order(egui::Order::Debug).fixed_pos(screen.min).show(ctx, |ui| {
        let r = ui.allocate_rect(screen, egui::Sense::click());
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        if r.secondary_clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            S.with(|s| s.set(State::Off));
        } else if r.clicked() {
            if let Some(p) = r.interact_pointer_pos() {
                S.with(|s| s.set(State::Clicked(p)));
                ui.ctx().request_repaint();
            }
        } else if let Some(p) = r.hover_pos() {
            let at = Pos2::new((p.x + 18.0).min(screen.right() - 300.0), (p.y + 18.0).min(screen.bottom() - 30.0));
            egui::Area::new(egui::Id::new("theme pick note")).order(egui::Order::Debug).fixed_pos(at).interactable(false).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| ui.label(egui::RichText::new("Click any part of GEX to find its settings · Esc cancels").small()));
            });
        }
    });
}

/// Tagged surfaces (smallest first wins) on the top-most layer that has one under `p`.
fn tagged_at(ctx: &egui::Context, p: Pos2) -> Option<Kind> {
    fn walk(shape: &egui::Shape, p: Pos2, best: &mut Option<(f32, Kind)>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, p, best)),
            egui::Shape::Rect(r) if r.surface != 0 && r.rect.contains(p) && (r.fill.a() > 0 || r.stroke.width > 0.0) => {
                if let Some(k) = Kind::from_tag(r.surface) {
                    let area = r.rect.area();
                    if best.is_none_or(|b| area < b.0) {
                        *best = Some((area, k));
                    }
                }
            }
            _ => {}
        }
    }
    let layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
    ctx.graphics_mut(|g| {
        for l in layers.iter().rev() {
            let Some(list) = g.get_mut(*l) else { continue };
            let mut best = None;
            for cs in list.shapes_mut().iter() {
                if cs.clip_rect.contains(p) {
                    walk(&cs.shape, p, &mut best);
                }
            }
            if let Some((_, k)) = best {
                return Some(k);
            }
        }
        None
    })
}

/// At the end of every frame: when a click is waiting, what was under it goes to the
/// Appearance page's search box.
pub fn at_end(ctx: &egui::Context) {
    let own = OWN.with(|o| std::mem::take(&mut *o.borrow_mut()));
    let panels = PANELS.with(|o| std::mem::take(&mut *o.borrow_mut()));
    let State::Clicked(p) = S.with(|s| s.get()) else { return };
    S.with(|s| s.set(State::Off));
    // GEX's own small surfaces (tabs, Play) sit on bars and panels: the smallest wins.
    let own_hit = own.iter().filter(|(_, r)| r.contains(p)).min_by(|a, b| a.1.area().total_cmp(&b.1.area())).map(|(k, r)| (*k, r.area()));
    let tagged = tagged_at(ctx, p);
    let panel = panels.iter().filter(|(_, r)| r.contains(p)).min_by(|a, b| a.1.area().total_cmp(&b.1.area())).map(|(k, _)| *k);
    let kind = match (own_hit, tagged) {
        // A tab or Play on a bar or panel; the bar or backdrop only when nothing else is there.
        (Some((k, _)), Some(t)) => {
            if matches!(k, Kind::Backdrop | Kind::Start | Kind::Bar) { t } else { k }
        }
        (Some((k, _)), None) => k,
        (None, t) => t.unwrap_or(Kind::Backdrop),
    };
    let query = match (kind, panel) {
        // A panel's own background: that panel's colors come first.
        (Kind::Panel, Some(part)) => PanelPart::ALL.iter().find(|x| x.0 == part).map(|x| x.1.split(' ').next().unwrap_or("")).unwrap_or("panel").to_lowercase(),
        _ => words(kind).to_string(),
    };
    ctx.data_mut(|d| d.insert_temp(crate::appearance::find_id(), query));
    ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_finds_settings() {
        // Each kind's words must find at least one row of the Appearance page (its effects
        // always do: "Effects on <name>"); here: the words appear in its name or help.
        for k in Kind::ALL {
            let w = words(k);
            let hay = format!("Effects on {} {}", k.name(), k.help()).to_lowercase();
            assert!(w.split(' ').all(|x| hay.contains(x)), "{:?}: {}", k, w);
        }
    }
}
