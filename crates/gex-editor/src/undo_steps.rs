//! Settings that are kept as you change them, with Undo: the earlier values, one step per change
//! (changes a moment apart, like typing a word or dragging a slider, make one step).

use eframe::egui;

#[derive(Clone, Default)]
pub struct Steps<T> {
    last: Option<T>,
    back: Vec<T>,
    at: f64,
}

/// How many steps back are kept.
const MAX: usize = 100;

impl<T: Clone + PartialEq> Steps<T> {
    /// Notes the value now (`time`: seconds): when it changed, what it was becomes a step back.
    pub fn track(&mut self, cur: &T, time: f64) {
        match &self.last {
            None => self.last = Some(cur.clone()),
            Some(l) if l != cur => {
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
    pub fn undo(&mut self) -> Option<T> {
        let v = self.back.pop()?;
        self.last = Some(v.clone());
        self.at = 0.0;
        Some(v)
    }

    /// Starts over from `cur` with nothing to undo.
    pub fn reset(&mut self, cur: &T) {
        self.back.clear();
        self.last = Some(cur.clone());
    }
}


/// Steps kept in the UI's memory under `id` (for pages without a struct of their own).
pub fn with<T: Clone + PartialEq + Default + Send + Sync + 'static, R>(ui: &egui::Ui, id: egui::Id, f: impl FnOnce(&mut Steps<T>) -> R) -> R {
    ui.data_mut(|d| f(d.get_temp_mut_or_default::<Steps<T>>(id)))
}
