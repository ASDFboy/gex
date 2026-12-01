// Where there's no C graphics core (the web): jlb's own windows and drawing aren't there.
// (A game engine embedding jlb draws its own way.)

use crate::interp::Interp;
use crate::value::*;

pub struct ImageBox(());

impl ImageBox {
    pub fn width(&self) -> i32 {
        0
    }
    pub fn height(&self) -> i32 {
        0
    }
}

pub struct FontBox(());

impl FontBox {
    pub fn is_pixel(&self) -> bool {
        false
    }
}

#[derive(Default)]
pub struct Gfx;

fn none() -> Fault {
    fault("jlb's windows and drawing aren't available here")
}

pub fn draw_to_slot(_it: &mut Interp, _s: Slot) -> R<()> {
    Err(none())
}

pub fn finish(_it: &mut Interp) -> R<()> {
    Ok(())
}

pub fn window_title(_id: usize) -> String {
    String::new()
}

pub fn field(_it: &Interp, _base: &Value, _name: &str) -> R<Value> {
    Err(none())
}

pub const NAMES: &[&str] = &[];

pub fn call(_it: &mut Interp, _name: &'static str, _a: Vec<Value>) -> R<Value> {
    Err(none())
}

pub fn check_layout() -> bool {
    true
}
