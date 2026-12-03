//! The editor's windows (Project settings, Export game, GEX settings, Work together, Find in
//! files, the Timeline, the Profiler, the Sprite panel, the Command reference). Each one is a
//! tab: a window holds one or more of them in a row along its top, like the blueprint tabs.
//!
//! - Drag a tab along its row to reorder it.
//! - Drag it onto another window's row: it joins that window.
//! - Drag it onto the tabs at the top of GEX: it becomes a tab there, filling the whole area.
//! - Drag it anywhere else: it becomes a window of its own (a window with one tab just moves).
//! - Drag a tab at the top of GEX down out of the row: it's a window again.
//!
//! Pages inside a window (Project settings' General, Display...) are a second row of tabs that
//! stay where they are.
//!
//! Each window's code calls `show` every frame while it's open, as it used to make its own
//! egui window; `end_frame` then tidies up and finishes drags.

use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};
use std::cell::RefCell;

use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pane {
    GexSettings,
    ProjectSettings,
    Export,
    WorkTogether,
    Find,
    Timeline,
    Profiler,
    Sprite,
    Commands,
    FindAssets,
    PictureSprite,
    JlbDocs,
}

impl Pane {
    pub const ALL: [Pane; 12] = [Pane::GexSettings, Pane::ProjectSettings, Pane::Export, Pane::WorkTogether, Pane::Find, Pane::Timeline, Pane::Profiler, Pane::Sprite, Pane::Commands, Pane::FindAssets, Pane::PictureSprite, Pane::JlbDocs];

    pub fn title(self) -> &'static str {
        match self {
            Pane::GexSettings => "GEX settings",
            Pane::ProjectSettings => "Project settings",
            Pane::Export => "Export game",
            Pane::WorkTogether => "Work together",
            Pane::Find => "Find in files",
            Pane::Timeline => "Timeline",
            Pane::Profiler => "Profiler",
            Pane::Sprite => "Sprite",
            Pane::Commands => "GEX Docs",
            Pane::JlbDocs => "JLB Docs",
            Pane::FindAssets => "Find assets online",
            Pane::PictureSprite => "Sprite settings",
        }
    }

    /// Its name among the tabs at the top of GEX (kept in the project's layout).
    pub fn key(self) -> String {
        match self {
            Pane::Commands => crate::workspace::COMMANDS_TAB.to_string(),
            p => format!("gex:pane:{}", p.title()),
        }
    }

    pub fn from_key(k: &str) -> Option<Pane> {
        Pane::ALL.into_iter().find(|p| p.key() == k)
    }

    /// The Timeline, Profiler and Sprite panel by their names (the layout's open tools).
    pub fn tool(name: &str) -> Option<Pane> {
        match name {
            "Timeline" => Some(Pane::Timeline),
            "Profiler" => Some(Pane::Profiler),
            "Sprite" => Some(Pane::Sprite),
            _ => None,
        }
    }

    /// The layout's name for the Timeline, Profiler and Sprite panel.
    pub fn tool_name(self) -> Option<&'static str> {
        matches!(self, Pane::Timeline | Pane::Profiler | Pane::Sprite).then(|| self.title())
    }

    /// Where a new window of this kind opens: the Timeline low on the left, the Profiler low on
    /// the right, the Sprite panel high on the right (over the view, clear of the panels); the
    /// rest in the middle.
    fn home(self, screen: Rect) -> Pos2 {
        let s = self.size();
        match self {
            Pane::Timeline => Pos2::new(screen.left() + 320.0, screen.bottom() - s.y - 60.0),
            Pane::Profiler => Pos2::new(screen.right() - 340.0 - s.x, screen.bottom() - s.y - 60.0),
            Pane::Sprite => Pos2::new(screen.right() - 340.0 - s.x, screen.top() + 90.0),
            _ => screen.center() - s / 2.0,
        }
    }

    fn size(self) -> Vec2 {
        match self {
            Pane::GexSettings => Vec2::new(480.0, 400.0),
            Pane::ProjectSettings => Vec2::new(600.0, 580.0),
            Pane::Export => Vec2::new(600.0, 440.0),
            Pane::WorkTogether => Vec2::new(470.0, 380.0),
            Pane::Find => Vec2::new(680.0, 380.0),
            Pane::Timeline => Vec2::new(640.0, 260.0),
            Pane::Profiler => Vec2::new(420.0, 260.0),
            Pane::Sprite => Vec2::new(720.0, 420.0),
            Pane::Commands => Vec2::new(720.0, 520.0),
            Pane::FindAssets => Vec2::new(780.0, 560.0),
            Pane::PictureSprite => Vec2::new(420.0, 520.0),
            Pane::JlbDocs => Vec2::new(760.0, 540.0),
        }
    }
}

/// Is this tab at the top of GEX a window's (not a blueprint)?
pub fn is_pane_tab(key: &str) -> bool {
    Pane::from_key(key).is_some()
}

struct Group {
    id: u64,
    tabs: Vec<Pane>,
    active: usize,
    /// Put the window here (once).
    place: Option<Pos2>,
    /// Bring it in front of the others.
    front: bool,
    /// A window just opened is measured once (its content laid out unseen), then opens at
    /// that size: None once that's done (or for one made by dragging a tab out).
    fit: Option<Option<Vec2>>,
}

struct Drag {
    pane: Pane,
    from: u64,
    /// The pointer's place in the window, for one that moves with it.
    grab: Vec2,
    /// It has left its row (so it's being carried somewhere, not reordered).
    out: bool,
}

#[derive(Default)]
struct Docks {
    groups: Vec<Group>,
    next: u64,
    /// The windows shown this frame (others closed).
    shown: Vec<Pane>,
    /// Each window's row of tabs, this frame and the last.
    strips: Vec<(u64, Rect)>,
    last_strips: Vec<(u64, Rect)>,
    /// The tabs at the top of GEX: the windows there, and where the row is.
    main_tabs: Vec<Pane>,
    main_strip: Option<Rect>,
    /// The window filling the area under the top tabs this frame.
    main_area: Option<(Pane, Rect)>,
    drag: Option<Drag>,
    /// Dropped on the top tabs: for the workspace to add.
    to_main: Vec<Pane>,
    /// Windows at the top of GEX asked for again: their tabs should show.
    wanted: Vec<Pane>,
    /// Closed from outside their own code (a tab's cross in another window's row, or at the top).
    closing: Vec<Pane>,
    /// The blueprint editing area: where new windows open, at most its size.
    bounds: Option<Rect>,
}

thread_local! {
    static D: RefCell<Docks> = RefCell::new(Docks::default());
}

fn with<R>(f: impl FnOnce(&mut Docks) -> R) -> R {
    D.with(|d| f(&mut d.borrow_mut()))
}

impl Docks {
    fn group_of(&self, p: Pane) -> Option<usize> {
        self.groups.iter().position(|g| g.tabs.contains(&p))
    }

    fn new_group(&mut self, tabs: Vec<Pane>, place: Option<Pos2>) -> u64 {
        self.next += 1;
        let id = self.next;
        self.groups.push(Group { id, tabs, active: 0, place, front: true, fit: None });
        id
    }

    /// Takes a window out of whatever holds it.
    fn take(&mut self, p: Pane) {
        for g in &mut self.groups {
            if let Some(i) = g.tabs.iter().position(|x| *x == p) {
                g.tabs.remove(i);
                if g.active >= i && g.active > 0 {
                    g.active -= 1;
                }
            }
        }
        self.groups.retain(|g| !g.tabs.is_empty());
    }
}

/// Where new windows go: the blueprint editing area (set every frame by the workspace).
pub fn set_bounds(r: Rect) {
    with(|d| d.bounds = Some(r));
}

/// Shows a window while `open`: in its own window, with others as tabs, or filling the area
/// under the tabs at the top. Closing its tab sets `open` to false.
pub fn show(ctx: &egui::Context, pane: Pane, open: &mut bool, add: impl FnOnce(&mut egui::Ui)) {
    if !*open {
        return;
    }
    let closed = with(|d| {
        if let Some(i) = d.closing.iter().position(|p| *p == pane) {
            d.closing.remove(i);
            return true;
        }
        d.shown.push(pane);
        false
    });
    if closed {
        *open = false;
        return;
    }
    // At the top of GEX: drawn into the area under the tabs when its tab is the one showing.
    let (main, area) = with(|d| (d.main_tabs.contains(&pane), d.main_area.filter(|(p, _)| *p == pane).map(|(_, r)| r)));
    if main {
        if let Some(r) = area {
            let mut ui = egui::Ui::new(ctx.clone(), egui::Id::new(("dock main", pane.title())), egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(r));
            ui.set_clip_rect(r);
            add(&mut ui);
        }
        return;
    }
    let state = with(|d| {
        let gi = match d.group_of(pane) {
            Some(i) => i,
            None => {
                let n = d.groups.len() as f32;
                let at = pane.home(ctx.content_rect()) + Vec2::splat(24.0 * (n % 6.0));
                d.new_group(vec![pane], Some(at));
                let g = d.groups.len() - 1;
                d.groups[g].fit = Some(None);
                g
            }
        };
        let bounds = d.bounds.unwrap_or(ctx.content_rect());
        let g = &mut d.groups[gi];
        g.active = g.active.min(g.tabs.len() - 1);
        (g.tabs[g.active] == pane).then(|| (g.id, g.tabs.clone(), g.active, g.fit, bounds))
    });
    // Another window's tab is showing in this one: that one draws it.
    let Some((gid, tabs, active, fit, bounds)) = state else { return };
    // Just opened: lay the content out unseen to find its size, then show it that size (as
    // big as it needs, no bigger than the blueprint area), in the area.
    let margin = Vec2::new(12.0, 46.0);
    if fit == Some(None) {
        let room = (bounds.size() - Vec2::splat(16.0)).max(Vec2::new(260.0, 120.0));
        let width = pane.size().x.min(room.x);
        let r = Rect::from_min_size(bounds.min, Vec2::new(width - margin.x, room.y - margin.y));
        let mut ui = egui::Ui::new(ctx.clone(), egui::Id::new(("dock measure", gid)), egui::UiBuilder::new().layer_id(egui::LayerId::new(egui::Order::Background, egui::Id::new("dock measure"))).max_rect(r).sizing_pass().invisible());
        add(&mut ui);
        let size = (ui.min_rect().size() + margin).max(Vec2::new(260.0, 120.0)).min(room);
        with(|d| {
            if let Some(g) = d.groups.iter_mut().find(|g| g.id == gid) {
                g.fit = Some(Some(size));
                // Placed in the area, where it was going to go if that fits.
                let at = g.place.unwrap_or(bounds.center() - size / 2.0);
                let lo = bounds.min + Vec2::splat(8.0);
                let hi = (bounds.max - size - Vec2::splat(8.0)).max(lo);
                g.place = Some(at.clamp(lo, hi));
            }
        });
        ctx.request_discard("measuring a new window");
        ctx.request_repaint();
        return;
    }
    let (place, front) = with(|d| {
        let g = d.groups.iter_mut().find(|g| g.id == gid).unwrap();
        (g.place.take(), std::mem::take(&mut g.front))
    });
    let fitted = fit.flatten();
    let win = egui::Id::new(("dock window", gid));
    let frame = egui::Frame::window(&ctx.global_style()).fill(crate::themes::palette().window.c()).stroke(Stroke::new(theme::edge_width(), theme::gray())).inner_margin(egui::Margin { left: 6, right: 6, top: 4, bottom: 6 }).corner_radius(0.0);
    let mut w = egui::Window::new(pane.title()).id(win).title_bar(false).frame(frame).resizable(true).default_size(fitted.map(|s| s - margin).unwrap_or(pane.size())).min_size([260.0, 120.0]).constrain(true);
    if let Some(p) = place {
        w = w.current_pos(p);
    }
    let shown = w.show(ctx, |ui| {
        let strip = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.add_space(4.0);
                let (mut rects, mut started) = (Vec::new(), None);
                for (i, p) in tabs.iter().enumerate() {
                    let out = theme::tab(ui, p.title(), i == active, true, false);
                    rects.push(out.resp.rect);
                    if out.close || out.resp.middle_clicked() {
                        if *p == pane {
                            *open = false;
                        } else {
                            with(|d| d.closing.push(*p));
                        }
                    } else if out.resp.clicked() || out.resp.drag_started() {
                        with(|d| {
                            if let Some(g) = d.groups.iter_mut().find(|g| g.id == gid) {
                                g.active = i;
                            }
                        });
                    }
                    if out.resp.drag_started() {
                        started = Some(i);
                        let at = ui.ctx().memory(|m| m.area_rect(win)).map(|r| r.min).unwrap_or(Pos2::ZERO);
                        let grab = ui.input(|i| i.pointer.press_origin()).map(|o| o - at).unwrap_or(Vec2::new(30.0, 12.0));
                        with(|d| d.drag = Some(Drag { pane: *p, from: gid, grab, out: false }));
                    }
                }
                // Reordered along its row while the pointer stays on it.
                let row = rects.iter().fold(Rect::NOTHING, |a, r| a.union(*r));
                let on_row = ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| row.expand2(Vec2::new(40.0, 14.0)).contains(p));
                let carried = with(|d| d.drag.as_ref().is_some_and(|x| x.out));
                if let (Some((a, b)), true) = (theme::tab_reorder(ui, &format!("dock {}", gid), &rects, started), on_row && !carried) {
                    with(|d| {
                        if let Some(g) = d.groups.iter_mut().find(|g| g.id == gid) {
                            g.tabs.swap(a, b);
                            g.active = if g.active == a { b } else if g.active == b { a } else { g.active };
                        }
                    });
                } else {
                    theme::flush_active_tab(ui);
                }
                // The row's free part takes the drop too.
                let free = ui.available_rect_before_wrap();
                row.union(Rect::from_min_max(Pos2::new(row.right(), row.top()), Pos2::new(free.right(), row.bottom())))
            })
            .inner;
        with(|d| d.strips.push((gid, strip)));
        // A line under the tabs, joining the showing one to the page.
        let y = strip.bottom();
        ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(theme::edge_width(), crate::themes::palette().tab_edge.c()));
        ui.add_space(4.0);
        theme::fade_in(ui);
        add(ui);
    });
    if let Some(s) = shown {
        if front {
            ctx.move_to_top(s.response.layer_id);
        }
    }
}

/// Keeps a window that's open but not drawn this frame (it isn't closed, and comes back where it was).
pub fn keep_hidden(p: Pane) {
    with(|d| d.shown.push(p));
}

/// Brings a window to the front (asked for again from a menu while it's open). One at the
/// top of GEX gets its tab picked by the workspace (see `wants_main`).
pub fn focus(p: Pane) {
    with(|d| {
        if d.main_tabs.contains(&p) {
            d.wanted.push(p);
        }
        if let Some(g) = d.groups.iter_mut().find(|g| g.tabs.contains(&p)) {
            g.active = g.tabs.iter().position(|x| *x == p).unwrap_or(0);
            g.front = true;
        }
    });
}

/// Opens a window as a tab at the top of GEX (or shows its tab there if it has one).
pub fn to_main(p: Pane) {
    with(|d| {
        if d.main_tabs.contains(&p) {
            d.wanted.push(p);
        } else {
            d.take(p);
            if !d.to_main.contains(&p) {
                d.to_main.push(p);
            }
        }
    });
}

/// Closes a window from outside its own code (its tab at the top of GEX was closed).
pub fn close(p: Pane) {
    with(|d| {
        if !d.closing.contains(&p) {
            d.closing.push(p);
        }
        d.take(p);
    });
}

/// The workspace says which windows are tabs at the top of GEX, and where that row is.
pub fn set_main(tabs: Vec<Pane>, strip: Rect) {
    with(|d| {
        for p in &tabs {
            d.take(*p);
        }
        d.main_tabs = tabs;
        d.main_strip = Some(strip);
    });
}

/// The window whose tab is showing at the top of GEX, and the area it fills.
pub fn set_main_area(p: Pane, r: Rect) {
    with(|d| d.main_area = Some((p, r)));
}

/// The windows at the top of GEX (open as long as their tab is there).
pub fn main_panes() -> Vec<Pane> {
    with(|d| d.main_tabs.clone())
}

/// Windows at the top of GEX asked for again since the last call.
pub fn take_wanted() -> Vec<Pane> {
    with(|d| std::mem::take(&mut d.wanted))
}

/// Windows dropped on the tabs at the top of GEX since the last call.
pub fn take_to_main() -> Vec<Pane> {
    with(|d| std::mem::take(&mut d.to_main))
}

/// A tab at the top of GEX was dragged down out of the row: it's a window again, carried
/// along until it's let go of.
pub fn float_from_main(ctx: &egui::Context, p: Pane) {
    let at = ctx.input(|i| i.pointer.latest_pos()).unwrap_or(Pos2::new(200.0, 120.0));
    let grab = Vec2::new(40.0, 14.0);
    with(|d| {
        d.main_tabs.retain(|x| *x != p);
        d.take(p);
        let id = d.new_group(vec![p], Some(at - grab));
        d.drag = Some(Drag { pane: p, from: id, grab, out: true });
    });
}

/// After every window this frame: closed windows leave their windows, and a tab being dragged
/// moves its window, shows where it would go, and lands when it's let go of.
pub fn end_frame(ctx: &egui::Context) {
    let (pos, down) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
    let mut ghost = None;
    with(|d| {
        // Windows not shown this frame were closed.
        let shown = std::mem::take(&mut d.shown);
        for g in &mut d.groups {
            let keep: Vec<Pane> = g.tabs.iter().copied().filter(|p| shown.contains(p)).collect();
            if keep.len() != g.tabs.len() {
                let showing = g.tabs.get(g.active).copied();
                g.tabs = keep;
                g.active = showing.and_then(|s| g.tabs.iter().position(|p| *p == s)).unwrap_or(0);
            }
        }
        d.groups.retain(|g| !g.tabs.is_empty());
        d.closing.retain(|p| shown.contains(p) || d.main_tabs.contains(p));
        d.last_strips = std::mem::take(&mut d.strips);
        d.main_area = None;
        let Some(drag) = d.drag.as_mut() else { return };
        let Some(pos) = pos else { return };
        let from = d.groups.iter().position(|g| g.id == drag.from);
        let Some(fi) = from else {
            d.drag = None;
            return;
        };
        let own = d.last_strips.iter().find(|(id, _)| *id == drag.from).map(|(_, r)| *r);
        if !drag.out && own.is_some_and(|r| !r.expand2(Vec2::new(40.0, 14.0)).contains(pos)) {
            drag.out = true;
        }
        let alone = d.groups[fi].tabs.len() == 1;
        let target = d.last_strips.iter().find(|(id, r)| *id != drag.from && r.contains(pos)).map(|(id, _)| *id);
        let on_main = d.main_strip.is_some_and(|r| r.contains(pos));
        if down {
            if drag.out {
                if alone {
                    // A window with one tab moves with it.
                    d.groups[fi].place = Some(pos - drag.grab);
                } else {
                    ghost = Some((drag.pane, pos));
                }
                let hint = target.and_then(|t| d.last_strips.iter().find(|(id, _)| *id == t).map(|(_, r)| *r)).or(if on_main { d.main_strip } else { None });
                if let Some(r) = hint {
                    ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("dock hint"))).rect_stroke(r.expand(2.0), 0.0, Stroke::new(2.0, theme::accent()), egui::StrokeKind::Outside);
                }
            }
            return;
        }
        // Let go of.
        let drag = d.drag.take().unwrap();
        if !drag.out {
            return;
        }
        if let Some(t) = target {
            d.take(drag.pane);
            if let Some(g) = d.groups.iter_mut().find(|g| g.id == t) {
                g.tabs.push(drag.pane);
                g.active = g.tabs.len() - 1;
                g.front = true;
            }
        } else if on_main {
            d.take(drag.pane);
            d.to_main.push(drag.pane);
        } else if !alone {
            d.take(drag.pane);
            d.new_group(vec![drag.pane], Some(pos - Vec2::new(40.0, 14.0)));
        }
    });
    if let Some((p, at)) = ghost {
        egui::Area::new(egui::Id::new("dock ghost")).order(egui::Order::Tooltip).fixed_pos(at - Vec2::new(40.0, 12.0)).interactable(false).show(ctx, |ui| {
            ui.set_opacity(0.85);
            theme::tab(ui, p.title(), true, false, false);
            theme::flush_active_tab(ui);
        });
        ctx.request_repaint();
    }
}
