//! The color picker: click anything in GEX and the color under the pointer is copied as a hex
//! code (#rrggbb). One click, then it turns itself off; Esc or a right click cancels.
//!
//! The click is caught by a see-through layer over everything (so nothing under it is
//! pressed or lit up), and the color is read from a picture of the window taken right after.

use std::cell::RefCell;

use eframe::egui::{self, Pos2, RichText};

#[derive(Clone, PartialEq)]
enum State {
    Off,
    Picking,
    /// Clicked here (in points): waiting for the window's picture.
    Waiting(Pos2, f64),
    /// Copied: say so near the pointer for a moment.
    Copied(String, f64),
}

thread_local! {
    static S: RefCell<State> = const { RefCell::new(State::Off) };
}

/// Turns the picker on (a second time turns it off).
pub fn toggle() {
    S.with(|s| {
        let mut s = s.borrow_mut();
        *s = if *s == State::Picking { State::Off } else { State::Picking };
    });
}

pub fn active() -> bool {
    S.with(|s| matches!(*s.borrow(), State::Picking | State::Waiting(..)))
}

/// The hex code of a picture's pixel.
fn hex_at(img: &egui::ColorImage, x: usize, y: usize) -> Option<String> {
    let [w, h] = img.size;
    if x >= w || y >= h {
        return None;
    }
    let [r, g, b, _] = img.pixels[y * w + x].to_srgba_unmultiplied();
    Some(format!("#{:02x}{:02x}{:02x}", r, g, b))
}

/// Every frame, once: the layer that takes the click, and the copying when the picture comes.
/// Gives the code copied this frame, if one was.
pub fn show(ctx: &egui::Context) -> Option<String> {
    let state = S.with(|s| s.borrow().clone());
    let now = ctx.input(|i| i.time);
    let mut copied = None;
    match &state {
        State::Off => return None,
        State::Copied(hex, until) => {
            if now > *until {
                S.with(|s| *s.borrow_mut() = State::Off);
                return None;
            }
            if let Some(p) = ctx.pointer_hover_pos() {
                note(ctx, p, &format!("Copied {}", hex), Some(hex));
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return None;
        }
        State::Waiting(at, since) => {
            let pic = ctx.input(|i| {
                i.raw.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = pic {
                let ppp = img.size[0] as f32 / ctx.content_rect().width().max(1.0);
                let hex = hex_at(&img, (at.x * ppp) as usize, (at.y * ppp) as usize);
                if let Some(h) = &hex {
                    ctx.copy_text(h.clone());
                    copied = Some(h.clone());
                }
                S.with(|s| *s.borrow_mut() = hex.map(|h| State::Copied(h, now + 1.5)).unwrap_or(State::Off));
            } else if now - since > 2.0 {
                // The picture never came (it can't be taken here): give up.
                S.with(|s| *s.borrow_mut() = State::Off);
            } else {
                ctx.request_repaint();
            }
        }
        State::Picking => {}
    }
    // Over everything: takes the click so nothing under it reacts.
    let screen = ctx.content_rect();
    let picking = state == State::Picking;
    egui::Area::new(egui::Id::new("color picker layer")).order(egui::Order::Debug).fixed_pos(screen.min).show(ctx, |ui| {
        let r = ui.allocate_rect(screen, egui::Sense::click());
        if !picking {
            return;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let cancel = r.secondary_clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        if cancel {
            S.with(|s| *s.borrow_mut() = State::Off);
        } else if r.clicked() {
            if let Some(p) = r.interact_pointer_pos() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                S.with(|s| *s.borrow_mut() = State::Waiting(p, now));
            }
        } else if let Some(p) = r.hover_pos() {
            note(ui.ctx(), p, "Click anything to copy its color · Esc cancels", None);
        }
    });
    if picking {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
    copied
}

/// A small note beside the pointer (out of the way of what's being picked).
fn note(ctx: &egui::Context, p: Pos2, text: &str, swatch: Option<&str>) {
    let screen = ctx.content_rect();
    let at = Pos2::new((p.x + 18.0).min(screen.right() - 260.0), (p.y + 18.0).min(screen.bottom() - 30.0));
    egui::Area::new(egui::Id::new("color picker note")).order(egui::Order::Debug).fixed_pos(at).interactable(false).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(c) = swatch.and_then(crate::theme::hex) {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 2.0, c);
                }
                ui.label(RichText::new(text).small());
            });
        });
    });
}
