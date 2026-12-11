//! Settings that are kept as you change them, with Undo: the earlier values, one step per change
//! (changes a moment apart, like typing a word or dragging a slider, make one step).
//! Edit → Undo and Redo (Ctrl+Z, Ctrl+Y) reach them: when a showing page was changed after the
//! blueprint, they go to that page (`route`, `asked`) instead of the blueprint.

use eframe::egui;
use std::cell::RefCell;

#[derive(Clone, Default)]
pub struct Steps<T> {
    last: Option<T>,
    back: Vec<T>,
    fwd: Vec<T>,
    at: f64,
    /// A step was added since `with` last looked.
    stepped: bool,
}

/// Undo or Redo, asked of a page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Undo,
    Redo,
}

struct Routes {
    /// The page changed most recently (None: the blueprint was).
    last: Option<egui::Id>,
    /// Pages shown: the frame, and whether they can undo and redo.
    shown: Vec<(egui::Id, u64, bool, bool)>,
    asked: Option<(egui::Id, Ask)>,
}

thread_local! {
    // (The editor's UI runs on one thread.)
    static ROUTES: RefCell<Routes> = const { RefCell::new(Routes { last: None, shown: Vec::new(), asked: None }) };
}

/// The blueprint was changed: Undo goes to it again.
pub fn blueprint_changed() {
    ROUTES.with_borrow_mut(|r| r.last = None);
}

/// Ctrl+Z (or Ctrl+Y): asks the page changed last for it, when that page is showing and has
/// something to take back (or put back). False: it's the blueprint's.
pub fn route(ctx: &egui::Context, ask: Ask) -> bool {
    let frame = ctx.cumulative_frame_nr();
    ROUTES.with_borrow_mut(|r| {
        let Some(id) = r.last else { return false };
        let ok = r.shown.iter().any(|(i, f, u, d)| *i == id && *f + 1 >= frame && if ask == Ask::Undo { *u } else { *d });
        if ok {
            r.asked = Some((id, ask));
            ctx.request_repaint();
        }
        ok
    })
}

/// Called by a page every frame it shows: gives Undo or Redo when Ctrl+Z / Ctrl+Y (or the
/// Edit menu) asked it of this page.
pub fn asked<T: Clone + PartialEq + Default + Send + Sync + 'static>(ui: &egui::Ui, id: egui::Id) -> Option<Ask> {
    let (u, d) = with(ui, id, |s: &mut Steps<T>| (s.can_undo(), s.can_redo()));
    let frame = ui.ctx().cumulative_frame_nr();
    ROUTES.with_borrow_mut(|r| {
        r.shown.retain(|e| e.0 != id && e.1 + 2 >= frame);
        r.shown.push((id, frame, u, d));
        match r.asked {
            Some((i, a)) if i == id => {
                r.asked = None;
                Some(a)
            }
            _ => None,
        }
    })
}

/// How many steps back are kept.
const MAX: usize = 100;

impl<T: Clone + PartialEq> Steps<T> {
    /// Notes the value now (`time`: seconds): when it changed, what it was becomes a step back.
    pub fn track(&mut self, cur: &T, time: f64) {
        match &self.last {
            None => self.last = Some(cur.clone()),
            Some(l) if l != cur => {
                self.fwd.clear();
                self.stepped = true;
                if self.back.is_empty() || time - self.at > 1.0 {
                    self.back.push(l.clone());
                    if self.back.len() > MAX {
                        self.back.remove(0);
                    }
                }
                self.at = time;
                self.last = Some(cur.clone());
            }
            _ => {}
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.back.is_empty()
    }

    /// The value before the last change (it becomes the current one).
    pub fn can_redo(&self) -> bool {
        !self.fwd.is_empty()
    }

    pub fn undo(&mut self) -> Option<T> {
        let v = self.back.pop()?;
        if let Some(l) = self.last.replace(v.clone()) {
            self.fwd.push(l);
        }
        self.at = 0.0;
        Some(v)
    }

    /// What Undo took back (it becomes the current one).
    pub fn redo(&mut self) -> Option<T> {
        let v = self.fwd.pop()?;
        if let Some(l) = self.last.replace(v.clone()) {
            self.back.push(l);
        }
        self.at = 0.0;
        Some(v)
    }

    /// Starts over from `cur` with nothing to undo.
    pub fn reset(&mut self, cur: &T) {
        self.back.clear();
        self.fwd.clear();
        self.last = Some(cur.clone());
    }
}

/// Steps kept in the UI's memory under `id` (for pages without a struct of their own).
pub fn with<T: Clone + PartialEq + Default + Send + Sync + 'static, R>(ui: &egui::Ui, id: egui::Id, f: impl FnOnce(&mut Steps<T>) -> R) -> R {
    with_ctx(ui.ctx(), id, f)
}

pub fn with_ctx<T: Clone + PartialEq + Default + Send + Sync + 'static, R>(ctx: &egui::Context, id: egui::Id, f: impl FnOnce(&mut Steps<T>) -> R) -> R {
    let (out, stepped) = ctx.data_mut(|d| {
        let s = d.get_temp_mut_or_default::<Steps<T>>(id);
        let out = f(s);
        (out, std::mem::take(&mut s.stepped))
    });
    if stepped {
        ROUTES.with_borrow_mut(|r| r.last = Some(id));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_undo_and_redo() {
        let mut s = Steps::<i32>::default();
        s.track(&1, 0.0);
        s.track(&2, 5.0);
        s.track(&3, 10.0);
        assert_eq!(s.undo(), Some(2));
        assert_eq!(s.undo(), Some(1));
        assert!(s.can_redo());
        assert_eq!(s.redo(), Some(2));
        // A new change after undoing drops what could be redone.
        s.track(&7, 20.0);
        assert!(!s.can_redo());
        assert_eq!(s.undo(), Some(2));
    }

    #[test]
    fn ctrl_z_goes_to_the_page_changed_last_then_the_blueprint() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("test page steps");
        let mut asked_now = None;
        let mut frame = |ctx: &egui::Context, v: i32| {
            let _ = ctx.run_ui(Default::default(), |ui| {
                asked_now = asked::<i32>(ui, id);
                with(ui, id, |s: &mut Steps<i32>| s.track(&v, 100.0 * v as f64));
            });
        };
        frame(&ctx, 1);
        frame(&ctx, 2);
        // (A page tells whether it can undo as it's shown, so one more frame.)
        frame(&ctx, 2);
        assert!(route(&ctx, Ask::Undo), "the page was changed last");
        frame(&ctx, 2);
        assert_eq!(asked_now, Some(Ask::Undo));
        blueprint_changed();
        assert!(!route(&ctx, Ask::Undo), "the blueprint was changed last");
    }
}
