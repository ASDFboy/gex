//! Play, Stop, Pause, Next frame and Build in the toolbar.

use super::*;

/// Play (or Stop) and Build. In a right-to-left row, Build is added first so they still read
/// Play, Build.
pub(super) fn play_controls(ui: &mut egui::Ui, st: &mut EditorState, rtl: bool) {
    let build = |ui: &mut egui::Ui, st: &mut EditorState| {
        // Build: the game as players get it, in a window of its own.
        let building = st.poll_build();
        if building {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        let b = theme::primary_button(ui, if building { "■  Build" } else { "⚙  Build" }, crate::themes::palette().build.c());
        crate::docs::mark(ui, b.rect, "ui:build");
        if b.on_hover_text(if building { "Close the built game" } else { "Build the game and run it in its own window, with the project's window and graphics settings. Nothing is kept when it closes." }).clicked() {
            if building {
                st.build = None;
            } else {
                st.build_and_run();
            }
        }
    };
    // While playing in the editor: tiny Pause and Next frame, between Play/Stop and Build.
    let frame_controls = |ui: &mut egui::Ui, st: &mut EditorState| {
        let Some(p) = &mut st.playing else { return };
        let pause = |ui: &mut egui::Ui, p: &mut crate::state::Playing| {
            let r = ui.add(egui::Button::selectable(p.frozen, if p.frozen { "▶" } else { "⏸" }).small());
            if r.tip(crate::shortcuts::tip(if p.frozen { "Go on" } else { "Pause the game" }, "pause")).clicked() {
                p.frozen = !p.frozen;
                ui.ctx().request_repaint();
            }
        };
        let next = |ui: &mut egui::Ui, p: &mut crate::state::Playing| {
            if ui.add(egui::Button::new("⏭").small()).tip(crate::shortcuts::tip("Next frame: pauses and runs one frame", "next_frame")).clicked() {
                p.frozen = true;
                p.steps += 1;
                ui.ctx().request_repaint();
            }
        };
        ui.spacing_mut().item_spacing.x = 2.0;
        if rtl {
            next(ui, p);
            pause(ui, p);
        } else {
            pause(ui, p);
            next(ui, p);
        }
    };
    if rtl {
        build(ui, st);
        frame_controls(ui, st);
    }
    let playing = st.playing.is_some();
    let r = if !playing {
        let r = theme::primary_button(ui, "▶  Play", crate::themes::palette().play.c()).tip(format!("Run the game from its main blueprint ({}). {} runs the blueprint you're editing.", crate::shortcuts::label("play_game"), crate::shortcuts::label("play_blueprint")));
        if r.clicked() {
            st.play_from_start();
            st.play();
        }
        r
    } else {
        let r = theme::primary_button(ui, "■  Stop", crate::themes::palette().stop.c()).tip(crate::shortcuts::tip("Stop the game", "stop"));
        if r.clicked() {
            st.stop();
        }
        r
    };
    crate::docs::mark(ui, r.rect, "ui:play");
    if !rtl {
        frame_controls(ui, st);
        build(ui, st);
    }
}
