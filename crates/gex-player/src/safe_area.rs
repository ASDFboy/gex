//! The part of the screen the game may use: on phones, the screen less its cutout (a camera
//! hole or notch), told by the platform's player (gex-android). Elsewhere all of it.

use eframe::egui;
use std::sync::atomic::{AtomicU32, Ordering};

static INSETS: [AtomicU32; 4] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
];

/// The cutout's room at each edge, in screen pixels: left, top, right, bottom.
pub fn set(px: [u32; 4]) {
    for (a, v) in INSETS.iter().zip(px) {
        a.store(v, Ordering::Relaxed);
    }
}

pub fn get() -> [u32; 4] {
    [0, 1, 2, 3].map(|i| INSETS[i].load(Ordering::Relaxed))
}

/// `rect` (in points, `ppp` pixels per point) less the insets; all of it if they'd leave too little.
pub fn inside(rect: egui::Rect, ppp: f32) -> egui::Rect {
    let [l, t, r, b] = get().map(|v| v as f32 / ppp.max(0.01));
    if l + t + r + b == 0.0 {
        return rect;
    }
    let inner = egui::Rect::from_min_max(rect.min + egui::vec2(l, t), rect.max - egui::vec2(r, b));
    if inner.width() < rect.width() * 0.5 || inner.height() < rect.height() * 0.5 {
        return rect;
    }
    inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_keeps_clear_of_the_cutout() {
        let full = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 500.0));
        assert_eq!(inside(full, 2.0), full);
        set([80, 0, 80, 0]);
        let r = inside(full, 2.0);
        set([0; 4]);
        assert_eq!(
            r,
            egui::Rect::from_min_max(egui::pos2(40.0, 0.0), egui::pos2(960.0, 500.0))
        );
        // Silly insets leave the whole screen.
        set([900, 0, 900, 0]);
        let r = inside(full, 1.0);
        set([0; 4]);
        assert_eq!(r, full);
    }
}
