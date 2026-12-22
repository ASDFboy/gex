//! GEX settings → Shortcuts: every action's keys, rebinding them.

use super::*;

impl EditorApp {
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        let Some(st) = &mut self.st else { return };
        let view: Option<egui::Id> = ctx.data(|d| d.get_temp(egui::Id::new("gex viewport id")));
        let focused = ctx.memory(|m| m.focused());
        // Typing in a text box (a script, a name, a number being typed): the keys are its. A
        // focused button or list row doesn't count (clicking one focuses it).
        let typing = ctx.text_edit_focused() && focused != view;
        use crate::shortcuts::{consume, pressed};
        let sprite = crate::shortcuts::editor_active();
        let (play_game, play_bp, stop, save, undo, redo, dup, del, colon) = ctx.input_mut(|i| {
            (
                consume(i, "play_game"),
                consume(i, "play_blueprint"),
                consume(i, "stop"),
                consume(i, "save"),
                // While typing, Ctrl+Z and Ctrl+Y are the text box's own undo and redo.
                !typing && !sprite && consume(i, "undo"),
                !typing && !sprite && consume(i, "redo"),
                !typing && consume(i, "bp.duplicate"),
                !typing && pressed(i, "bp.delete"),
                !typing && consume(i, "command_line"),
            )
        });
        let mut find_in_files = false;
        let (copy, cut, all, rename, paste, close_blueprint, tool, origin) = ctx.input_mut(|i| {
            let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            let cut = i.events.iter().any(|e| matches!(e, egui::Event::Cut));
            let all = !typing && pressed(i, "bp.select_all");
            let rename = !typing && pressed(i, "bp.rename");
            let paste = i.events.iter().find_map(|e| match e {
                egui::Event::Paste(t) => Some(t.clone()),
                _ => None,
            });
            let close = consume(i, "bp.close");
            if consume(i, "find") {
                find_in_files = true;
            }
            let tool = if typing {
                None
            } else if pressed(i, "bp.move") {
                Some(state::Tool::Move)
            } else if pressed(i, "bp.rotate") {
                Some(state::Tool::Rotate)
            } else if pressed(i, "bp.scale") {
                Some(state::Tool::Scale)
            } else {
                None
            };
            (copy, cut, all, rename, paste, close, tool, !typing && pressed(i, "bp.origin"))
        });
        let (f8, f10) = ctx.input_mut(|i| (consume(i, "resume"), consume(i, "step")));
        let (pause, next_frame) = ctx.input_mut(|i| (consume(i, "pause"), consume(i, "next_frame")));
        if let Some(p) = &mut st.playing {
            if pause {
                p.frozen = !p.frozen;
            }
            if next_frame {
                p.frozen = true;
                p.steps += 1;
            }
            if pause || next_frame {
                ctx.request_repaint();
            }
            if f8 {
                p.handle.resume();
            }
            if f10 {
                p.handle.step();
            }
        }
        // F5: the game from its start (the main blueprint); F6: the blueprint being edited.
        // Either stops a game that's running.
        if stop {
            st.stop();
        } else if play_game || play_bp {
            if st.playing.is_some() {
                st.stop();
            } else {
                if play_game {
                    st.play_from_start();
                }
                st.play();
            }
        }
        if save {
            st.save_all();
        }
        if find_in_files {
            st.search.open = true;
            st.search.focus = true;
            crate::docks::focus(crate::docks::Pane::Find);
        }
        // F1 anywhere (outside a script, where F1 on a command opens its page): the Command reference.
        if !typing && ctx.input_mut(|i| consume(i, "docs")) {
            st.commands_open = true;
        }
        if std::mem::take(&mut st.open_timeline) {
            self.ws.open_tool("Timeline");
        }
        if std::mem::take(&mut st.open_sprite) {
            self.ws.open_tool("Sprite");
        }
        if typing {
            return;
        }
        // Over the Sprite editor (or the node shader editor), its keys (undo, delete, copy and
        // paste...) are its own.
        if sprite && st.playing.is_none() {
            return;
        }
        if origin {
            st.origin_mode = !st.origin_mode;
        }
        if !typing && ctx.input(|i| crate::shortcuts::pressed(i, "bp.local")) {
            st.local_axes = !st.local_axes;
        }
        if !typing && ctx.input(|i| crate::shortcuts::pressed(i, "bp.frame")) {
            st.frame_selected = true;
        }
        if undo && !crate::undo_steps::route(ctx, crate::undo_steps::Ask::Undo) {
            st.undo();
        }
        if redo && !crate::undo_steps::route(ctx, crate::undo_steps::Ask::Redo) {
            st.redo();
        }
        if dup {
            st.duplicate_selected();
        }
        if del && st.playing.is_none() {
            st.delete_selected();
        }
        if (colon || std::mem::take(&mut st.open_command)) && st.playing.is_none() && self.cmd.is_none() {
            self.cmd = Some(String::new());
        }
        if st.playing.is_none() {
            if let Some(t) = tool {
                st.tool = t;
            }
            if copy || cut {
                if let Some(t) = st.copy_selected() {
                    ctx.copy_text(t);
                    if cut {
                        st.delete_selected();
                        st.status = "cut".into();
                    }
                }
            }
            if all {
                st.select_all();
            }
            if rename {
                st.renaming = st.selected;
            }
            if let Some(t) = paste {
                if st.paste_text(&t) {
                    st.status = "pasted".into();
                }
            }
            if close_blueprint {
                // (The tab showing, the same as its cross: what was changed in it is saved.)
                st.close_tab = true;
            }
        }
    }

}
