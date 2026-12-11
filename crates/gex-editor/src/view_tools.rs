//! The blueprint view's tools above the view (snap steps, the grid, collider outlines): kept
//! as they were left, for each blueprint or for the whole project (GEX settings → Editor), in the
//! project's own .gex/layout.ron. New blueprints start with the defaults set there.

use serde::{Deserialize, Serialize};
use std::sync::Mutex;

use crate::state::EditorState;

/// The view tools' values.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewTools {
    /// Moving goes in steps of this in 2D (pixels) and 3D (meters); 0 is off.
    pub snap2: f32,
    pub snap3: f32,
    /// Turning goes in steps of this many degrees; 0 is off.
    pub snap_angle: f32,
    pub grid: bool,
    pub colliders: bool,
    /// The colour colliders and bodies are outlined in (in the editor and while playing).
    pub collider_color: [f32; 4],
    /// Particles play in the blueprint view (off: they hold still, and the view isn't redrawn
    /// for them).
    pub particles: bool,
}

/// Colliders' outline colour until another is picked.
pub const COLLIDER_COLOR: [f32; 4] = [0.3, 0.9, 0.5, 0.8];

impl Default for ViewTools {
    fn default() -> Self {
        ViewTools { snap2: 0.0, snap3: 0.0, snap_angle: 0.0, grid: true, colliders: true, collider_color: COLLIDER_COLOR, particles: true }
    }
}

impl ViewTools {
    pub fn of(st: &EditorState) -> ViewTools {
        ViewTools { snap2: st.snap2, snap3: st.snap3, snap_angle: st.snap_angle, grid: st.show_grid, colliders: st.show_colliders, collider_color: st.collider_color, particles: st.animate_particles }
    }
    pub fn apply(&self, st: &mut EditorState) {
        st.snap2 = self.snap2;
        st.snap3 = self.snap3;
        st.snap_angle = self.snap_angle;
        st.show_grid = self.grid;
        st.show_colliders = self.colliders;
        st.collider_color = self.collider_color;
        st.animate_particles = self.particles;
    }
}

/// What the view tools are remembered for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Scope {
    /// Each blueprint keeps its own.
    #[default]
    Blueprint,
    /// One set for every blueprint in the project.
    Project,
}

/// The blueprint view's grid: its squares and where they start (GEX settings → Editor).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    /// A square's width and height in 2D (pixels).
    pub size: [f32; 2],
    /// A square's size in 3D (units).
    pub size_3d: f32,
    /// Where the grid starts, from the blueprint's origin: x and y in 2D (pixels); x, y
    /// (height) and z in 3D (units).
    pub offset: [f32; 3],
}

impl Default for Grid {
    fn default() -> Self {
        Grid { size: [16.0, 16.0], size_3d: 1.0, offset: [0.0; 3] }
    }
}

/// GEX settings → Editor (this computer, every project).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub scope: Scope,
    /// What a blueprint (or project) starts with.
    pub defaults: ViewTools,
    /// New scripts are neoScripts (rows) rather than typed JLB.
    pub neo_scripts: bool,
    /// "+ Instance" offers the generic prefabs too (coins, chests, platforms...), not just players.
    pub more_prefabs: bool,
    pub grid: Grid,
    /// The whole editor bigger or smaller (1: as designed).
    pub ui_zoom: f32,
    /// Script text bigger or smaller (Ctrl+wheel over a script).
    pub code_zoom: f32,
    /// The panels' sizes as they were last dragged to.
    pub panels: PanelSizes,
    /// GEX's own icons from KDE's Oxygen set instead of Silk.
    pub oxygen_icons: bool,
    /// Changed blueprints and scripts are saved every this many minutes (0: off).
    pub autosave_minutes: f32,
    /// What one indent step is in scripts: a tab (0) or this many spaces.
    pub indent_spaces: u8,
    /// Typing ( [ { or a quote puts its closing one after the cursor.
    pub auto_close: bool,
    /// GEX opens the project used last (instead of the start screen).
    pub open_last: bool,
    /// Undo steps kept for each blueprint.
    pub undo_steps: u32,
    /// Earlier versions kept of each file (Assets → Earlier versions).
    pub backups_kept: u32,
    /// Box select in the blueprint view takes only what's wholly inside the box (else: what
    /// it touches).
    pub box_inside: bool,
}

/// How wide the side panels and how tall Properties/Events were dragged to (0: the theme's own).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelSizes {
    /// Assets / Data.
    pub assets: f32,
    /// Blueprint, with Properties / Events.
    pub side: f32,
    /// Properties / Events, under (or over) the blueprint's objects.
    pub inspector: f32,
}

/// Keeps a panel's size once it's been dragged (when the mouse is let go of).
pub fn keep_panel_size(ctx: &eframe::egui::Context, which: fn(&mut PanelSizes) -> &mut f32, size: f32) {
    if ctx.input(|i| i.pointer.any_down()) || size <= 0.0 {
        return;
    }
    let mut p = prefs();
    let v = which(&mut p.panels);
    if (*v - size).abs() > 1.0 {
        *v = size;
        set_prefs(p);
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { scope: Scope::default(), defaults: ViewTools::default(), neo_scripts: false, more_prefabs: false, grid: Grid::default(), ui_zoom: 1.0, code_zoom: 1.0, panels: PanelSizes::default(), oxygen_icons: false, autosave_minutes: 2.0, indent_spaces: 0, auto_close: false, open_last: false, undo_steps: 200, backups_kept: crate::backups::KEEP as u32, box_inside: false }
    }
}

fn prefs_file() -> std::path::PathBuf {
    crate::state::config_dir().join("editor.ron")
}

static PREFS: Mutex<Option<Prefs>> = Mutex::new(None);

pub fn prefs() -> Prefs {
    *PREFS.lock().unwrap().get_or_insert_with(|| gex_core::disk::read_to_string(prefs_file()).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default())
}

pub fn set_prefs(p: Prefs) {
    *PREFS.lock().unwrap() = Some(p);
    let f = prefs_file();
    if let Some(d) = f.parent() {
        let _ = gex_core::disk::create_dir_all(d);
    }
    if let Ok(t) = ron::ser::to_string_pretty(&p, Default::default()) {
        let _ = gex_core::disk::write(f, t);
    }
}

/// Where a project keeps its view tools (in its layout).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// For the whole project (Scope::Project).
    pub project: Option<ViewTools>,
    /// For each blueprint (Scope::Blueprint), by its res:// path.
    pub blueprints: std::collections::BTreeMap<String, ViewTools>,
}

impl Kept {
    fn key(scope: Scope, blueprint: &str) -> Option<String> {
        (scope == Scope::Blueprint).then(|| blueprint.to_string())
    }

    fn get(&self, scope: Scope, blueprint: &str) -> Option<ViewTools> {
        match Self::key(scope, blueprint) {
            Some(k) => self.blueprints.get(&k).copied(),
            None => self.project,
        }
    }

    fn set(&mut self, scope: Scope, blueprint: &str, v: ViewTools) {
        match Self::key(scope, blueprint) {
            Some(k) => {
                self.blueprints.insert(k, v);
            }
            None => self.project = Some(v),
        }
    }

    /// Called every frame: when the blueprint being edited (or the setting) changed, its view
    /// tools are put back; otherwise any change to them is kept. `showing`: what they were last
    /// put back for (the blueprint and the scope).
    pub fn follow(&mut self, st: &mut EditorState, showing: &mut Option<(String, Scope)>) {
        let p = prefs();
        let bp = st.blueprint_res.clone().unwrap_or_default();
        let now = (bp.clone(), p.scope);
        if showing.as_ref() != Some(&now) {
            self.get(p.scope, &bp).unwrap_or(p.defaults).apply(st);
            *showing = Some(now);
            return;
        }
        let v = ViewTools::of(st);
        if self.get(p.scope, &bp).unwrap_or(p.defaults) != v {
            self.set(p.scope, &bp, v);
        }
    }

    /// A blueprint renamed or moved: its view tools go with it; a deleted one's go.
    pub fn renamed(&mut self, fix: &dyn Fn(&str) -> String, gone: &dyn Fn(&str) -> bool) {
        self.blueprints = std::mem::take(&mut self.blueprints).into_iter().map(|(k, v)| (fix(&k), v)).filter(|(k, _)| !gone(k)).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_blueprint_keeps_its_view_tools() {
        let dir = std::env::temp_dir().join(format!("gex-view-tools-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        crate::templates::create_demo(&dir).unwrap();
        let mut st = EditorState::new(gex_core::project::Project::open(&dir).unwrap());
        // (Not written to this computer's settings.)
        *PREFS.lock().unwrap() = Some(Prefs { scope: Scope::Blueprint, defaults: ViewTools { snap2: 8.0, ..Default::default() }, ..Default::default() });
        let (mut kept, mut showing) = (Kept::default(), None);
        st.open_blueprint("res://blueprints/main.jblueprint");
        kept.follow(&mut st, &mut showing);
        assert_eq!(st.snap2, 8.0, "a blueprint starts with the defaults");
        st.snap2 = 16.0;
        st.show_grid = false;
        kept.follow(&mut st, &mut showing);
        st.open_blueprint("res://blueprints/menu.jblueprint");
        kept.follow(&mut st, &mut showing);
        assert_eq!((st.snap2, st.show_grid), (8.0, true), "another blueprint has its own");
        st.open_blueprint("res://blueprints/main.jblueprint");
        kept.follow(&mut st, &mut showing);
        assert_eq!((st.snap2, st.show_grid), (16.0, false), "back as it was left");
        // Kept with the project's layout: the same after opening it again.
        let text = ron::to_string(&kept).unwrap();
        let mut again: Kept = ron::from_str(&text).unwrap();
        let mut st2 = EditorState::new(gex_core::project::Project::open(&dir).unwrap());
        st2.open_blueprint("res://blueprints/main.jblueprint");
        again.follow(&mut st2, &mut None);
        assert_eq!((st2.snap2, st2.show_grid), (16.0, false));
        // For the whole project: one set.
        *PREFS.lock().unwrap() = Some(Prefs { scope: Scope::Project, defaults: ViewTools::default(), ..Default::default() });
        kept.follow(&mut st, &mut showing);
        st.snap_angle = 15.0;
        kept.follow(&mut st, &mut showing);
        st.open_blueprint("res://blueprints/menu.jblueprint");
        kept.follow(&mut st, &mut showing);
        assert_eq!(st.snap_angle, 15.0);
        *PREFS.lock().unwrap() = None;
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
