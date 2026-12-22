//! Undo steps, adding and removing objects, instancing, selection, copy and paste.

use super::*;

impl EditorState {
    /// Call before changing the tree. Changes to the same thing within a second share one
    /// undo step (so dragging a value is one step).
    pub fn will_change(&mut self, what: &str) {
        if self.playing.is_some() {
            return;
        }
        crate::timeline::end_preview(self);
        // Inside a drag: its one step already holds the tree from before.
        match &self.open_change {
            Some((w, _)) if w == what => return,
            Some(_) => self.end_change(false),
            None => {}
        }
        self.mark_overrides();
        self.mark_pending = true;
        crate::undo_steps::blueprint_changed();
        let now = Instant::now();
        let merge = self.last_change.as_ref().is_some_and(|(w, t)| w == what && now.duration_since(*t).as_secs_f32() < 1.0);
        if !merge {
            self.undo.push(self.tree.clone());
            let keep = crate::view_tools::prefs().undo_steps.max(1) as usize;
            while self.undo.len() > keep {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.last_change = Some((what.to_string(), now));
    }

    /// A drag starts: one undo step for all of it, however long it takes (`end_change` at the end).
    pub fn begin_change(&mut self, what: &str) {
        if self.playing.is_some() {
            return;
        }
        crate::timeline::end_preview(self);
        self.end_change(false);
        self.mark_overrides();
        self.mark_pending = true;
        let redo = std::mem::take(&mut self.redo);
        self.undo.push(self.tree.clone());
        let keep = crate::view_tools::prefs().undo_steps.max(1) as usize;
        while self.undo.len() > keep {
            self.undo.remove(0);
        }
        self.last_change = None;
        self.open_change = Some((what.to_string(), redo));
    }

    /// The drag ended. `nothing_changed`: it was only a click, so its step goes and redo is as it was.
    pub fn end_change(&mut self, nothing_changed: bool) {
        if let Some((_, redo)) = self.open_change.take() {
            if nothing_changed {
                self.undo.pop();
                self.redo = redo;
            } else {
                crate::undo_steps::blueprint_changed();
            }
        }
        self.last_change = None;
    }

    pub fn undo(&mut self) {
        // While playing, the blueprint being edited isn't what's shown.
        if self.playing.is_some() {
            return;
        }
        crate::timeline::end_preview(self);
        self.end_change(false);
        self.mark_overrides();
        self.mark_pending = false;
        if let Some(t) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.tree, t));
            self.fix_selection();
            self.last_change = None;
        }
    }
    pub fn redo(&mut self) {
        if self.playing.is_some() {
            return;
        }
        crate::timeline::end_preview(self);
        self.end_change(false);
        self.mark_overrides();
        self.mark_pending = false;
        if let Some(t) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.tree, t));
            self.fix_selection();
            self.last_change = None;
        }
    }
    pub(super) fn fix_selection(&mut self) {
        let tree = &self.tree;
        self.selection.retain(|s| tree.contains(*s));
        if self.selected.is_some_and(|s| !self.tree.contains(s)) {
            self.selected = self.tree.root;
        }
    }

    // ---------- objects ----------

    /// Adds an object from the "+ Object" menu: at the top of the blueprint, in the middle of the view.
    /// Colliders are the exception: they go on the selected object, fitted to it.
    pub fn add_object(&mut self, kind: gex_core::ObjectKind) -> ObjectId {
        use gex_core::ObjectKind as K;
        let on_selected = matches!(kind, K::Collider2D | K::Collider3D) && self.selected.is_some_and(|s| Some(s) != self.tree.root && !matches!(self.tree.objects[s].kind, K::Collider2D | K::Collider3D));
        let parent = if on_selected { self.selected } else { self.tree.root };
        self.add_child(parent, kind)
    }

    /// Adds an object under a parent. Under the blueprint's root it appears in the middle of the view;
    /// under anything else it sits on its parent.
    pub fn add_child(&mut self, parent: Option<ObjectId>, kind: gex_core::ObjectKind) -> ObjectId {
        self.will_change("add");
        let mut n = gex_core::Object::new(kind.name(), kind);
        let root = self.tree.root;
        let mut parent = parent.or(root);
        // New objects start at 0,0 of what they're put in.
        if kind.is_ui() {
            parent = parent.filter(|s| self.tree.objects[*s].kind.is_ui()).or(root);
        } else if let (gex_core::ObjectKind::Collider2D, Some(p)) = (kind, parent) {
            // A collider starts the size of what it's on.
            let pn = &self.tree.objects[p];
            for k in ["width", "height"] {
                if let Some(v) = pn.prop(k).and_then(gex_core::Variant::as_f64) {
                    n.props.insert(k.into(), gex_core::Variant::Num(v));
                }
            }
            // (A circle or capsule as wide as it, when switched to one.)
            if let (Some(w), Some(h)) = (pn.prop("width").and_then(gex_core::Variant::as_f64), pn.prop("height").and_then(gex_core::Variant::as_f64)) {
                n.props.insert("radius".into(), gex_core::Variant::Num(w.min(h).abs() / 2.0));
            }
        }
        let id = self.tree.add(parent, n);
        self.select(Some(id));
        id
    }

    /// Places a blueprint in this one: in the selected object, or beside it when that's itself
    /// a placed blueprint (so placing several in a row puts them next to each other).
    pub fn instance_blueprint(&mut self, res: &str) -> Option<ObjectId> {
        let on = self.selected.filter(|s| self.tree.contains(*s));
        let parent = on.map(|s| self.instance_owner(s).and_then(|o| self.tree.objects[o].parent).unwrap_or(s));
        self.instance_blueprint_in(res, parent)
    }

    /// Places a blueprint under `parent` (None: the root).
    pub fn instance_blueprint_in(&mut self, res: &str, parent: Option<ObjectId>) -> Option<ObjectId> {
        if let Some(e) = self.would_contain_itself(res) {
            self.log(LogKind::Error, e);
            return None;
        }
        self.will_change("instance");
        let parent = parent.or(self.tree.root);
        let reader = |p: &str| self.project.read_text(p);
        let mut tree = std::mem::take(&mut self.tree);
        let r = blueprint::instance(&mut tree, parent, res, &reader);
        self.tree = tree;
        match r {
            Ok(id) => {
                // Named after the blueprint it's an instance of ("enemy", "enemy2"...).
                let stem = res.rsplit('/').next().unwrap_or(res).trim_end_matches(".jblueprint").to_string();
                let taken: Vec<String> = self.tree.objects[id].parent.map(|p| self.tree.objects[p].children.iter().filter(|c| **c != id).map(|c| self.tree.objects[*c].name.clone()).collect()).unwrap_or_default();
                let name = std::iter::once(stem.clone()).chain((2..).map(|i| format!("{}{}", stem, i))).find(|n| !taken.contains(n)).unwrap_or(stem);
                self.tree.objects[id].name = name;
                self.select(Some(id));
                Some(id)
            }
            Err(e) => {
                self.log(LogKind::Error, e.0);
                None
            }
        }
    }

    /// Why blueprint `res` can't be placed in the one being edited: it is that one, or holds it
    /// somewhere (neither would open again). None: it can.
    pub(crate) fn would_contain_itself(&self, res: &str) -> Option<String> {
        let me = self.blueprint_res.as_deref()?;
        if res == me {
            return Some("a blueprint can't contain itself".into());
        }
        fn inside(d: &blueprint::ObjectDesc, out: &mut Vec<String>) {
            out.extend(d.instance.clone());
            d.children.iter().chain(d.overrides.values().flat_map(|o| &o.children)).for_each(|c| inside(c, out));
        }
        let mut seen: Vec<(String, Option<usize>)> = vec![(res.to_string(), None)];
        let mut at = 0;
        while at < seen.len() {
            let r = seen[at].0.clone();
            let mut found = Vec::new();
            if let Some(f) = self.project.read_text(&r).ok().and_then(|t| blueprint::parse(&t).ok()) {
                inside(&f.root, &mut found);
            }
            // (Open in another tab: with its unsaved changes too.)
            if let Some(d) = self.docs.iter().find(|d| d.blueprint_res.as_deref() == Some(r.as_str())) {
                found.extend(d.tree.objects.iter().filter_map(|(_, n)| n.instance_of.clone()));
            }
            for f in found {
                if f == me {
                    let short = |r: &str| r.rsplit('/').next().unwrap_or(r).trim_end_matches(".jblueprint").to_string();
                    let mut way = vec![short(&r)];
                    let mut i = seen[at].1;
                    while let Some(k) = i {
                        way.push(short(&seen[k].0));
                        i = seen[k].1;
                    }
                    way.reverse();
                    return Some(format!("{} can't go in {}: it has {} in it already ({} -> {})", short(res), short(me), short(me), way.join(" -> "), short(me)));
                }
                if !seen.iter().any(|(s, _)| *s == f) {
                    seen.push((f, Some(at)));
                }
            }
            at += 1;
        }
        None
    }

    /// Saves a branch as its own blueprint file, then puts an instance of that file where the
    /// branch was (so the branch can be reused in other blueprints and stays in sync).
    pub fn save_branch_as_blueprint(&mut self, id: ObjectId) -> Option<String> {
        let n = self.tree.get(id)?;
        if n.parent.is_none() {
            self.status = "the root is this whole blueprint already: pick an object in it".into();
            return None;
        }
        if n.from_instance {
            self.status = "this object belongs to an instanced blueprint; open that blueprint to change it".into();
            return None;
        }
        let slug: String = n.name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
        let slug = if slug.trim_matches('_').is_empty() { "branch".to_string() } else { slug };
        // (A name no other blueprint has.)
        let res = crate::files::free_name(&self.project, "res://blueprints", &format!("{}.jblueprint", slug))?;
        // The branch on its own, with its root at the origin.
        let mut sub = BlueprintTree::new();
        let root = sub.copy_subtree(&self.tree, id, None);
        sub.objects[root].transform = Default::default();
        sub.objects[root].parent = None;
        let saved = blueprint::save(&sub, &self.reader());
        let text = match saved {
            Ok(t) => t,
            Err(e) => {
                self.log(LogKind::Error, e.0);
                return None;
            }
        };
        let path = self.project.res_to_path(&res)?;
        if let Some(d) = path.parent() {
            let _ = gex_core::disk::create_dir_all(d);
        }
        if let Err(e) = gex_core::disk::write(&path, text) {
            self.log(LogKind::Error, format!("{}: {}", path.display(), e));
            return None;
        }
        self.will_change("branch to blueprint");
        let (name, transform, visible, parent) = {
            let n = &self.tree.objects[id];
            (n.name.clone(), n.transform, n.visible, n.parent)
        };
        let index = parent.and_then(|p| self.tree.objects[p].children.iter().position(|c| *c == id));
        let reader = |p: &str| self.project.read_text(p);
        let mut tree = std::mem::take(&mut self.tree);
        let made = blueprint::instance(&mut tree, parent, &res, &reader);
        self.tree = tree;
        match made {
            Ok(new_id) => {
                self.tree.remove(id);
                let n = &mut self.tree.objects[new_id];
                n.name = name;
                n.transform = transform;
                n.visible = visible;
                if let (Some(p), Some(i)) = (parent, index) {
                    self.tree.reparent(new_id, p, Some(i));
                } else if parent.is_none() {
                    self.tree.root = Some(new_id);
                }
                self.select(Some(new_id));
                self.log(LogKind::Info, format!("saved the branch as {}", res));
                Some(res)
            }
            Err(e) => {
                self.log(LogKind::Error, e.0);
                None
            }
        }
    }

    /// Turns an instance into ordinary objects of this blueprint (it stops following its file).
    pub fn make_local(&mut self, id: ObjectId) {
        if self.tree.get(id).is_none_or(|n| n.instance_of.is_none()) {
            return;
        }
        self.will_change("make local");
        self.tree.objects[id].instance_of = None;
        let mut all = vec![id];
        while let Some(n) = all.pop() {
            let object = &mut self.tree.objects[n];
            object.from_instance = false;
            // (A blueprint placed inside it stays one, following its own file.)
            if object.instance_of.is_none() {
                all.extend(object.children.iter().copied());
            }
        }
    }

    /// Selects just this object.
    pub fn select(&mut self, id: Option<ObjectId>) {
        self.selected = id;
        self.selection = id.into_iter().collect();
    }

    /// Selects every object in the blueprint (but its root).
    pub fn select_all(&mut self) {
        let root = self.tree.root;
        self.selection = self.tree.walk().into_iter().filter(|i| Some(*i) != root).collect();
        self.selected = self.selection.first().copied();
    }

    /// Renames an object (not one inside an instance: those names are its blueprint's).
    pub fn rename_object(&mut self, id: ObjectId, name: &str) {
        let name = name.trim();
        if !self.tree.contains(id) || name.is_empty() || name.contains('/') || self.tree.objects[id].from_instance || self.tree.objects[id].name == name {
            return;
        }
        self.will_change(&format!("name {:?}", id));
        self.tree.objects[id].name = name.to_string();
        self.own_name(id);
    }

    /// Objects side by side have names of their own (scripts find them by path): one just given
    /// a name that's taken gets a free one like it.
    pub fn own_name(&mut self, id: ObjectId) {
        if !self.tree.contains(id) {
            return;
        }
        let own = self.tree.free_name(id);
        let n = &mut self.tree.objects[id];
        if own != n.name {
            self.status = format!("there's already a {} beside it, so it's called {}", n.name, own);
            n.name = own;
        }
    }

    /// Copies the selected objects (for Ctrl+V / Edit → Paste); gives the text for the clipboard.
    pub fn copy_selected(&mut self) -> Option<String> {
        let t = self.copy_text()?;
        self.clipboard = t.clone();
        self.status = format!("copied {}", crate::theme::count(self.selected_roots().len(), "object"));
        Some(t)
    }

    /// Adds or removes an object from the selection (Ctrl+click).
    pub fn toggle_select(&mut self, id: ObjectId) {
        if let Some(i) = self.selection.iter().position(|s| *s == id) {
            self.selection.remove(i);
            if self.selected == Some(id) {
                self.selected = self.selection.last().copied();
            }
        } else {
            self.selection.push(id);
            self.selected = Some(id);
        }
    }

    /// Several objects selected: what an edit in Properties changed on the main one (`main`,
    /// compared with `before`) is set on the others too: each changed transform number, Visible,
    /// and each changed property the other object has. Names, added or removed properties,
    /// scripts and groups stay each object's own.
    pub fn edit_like(&mut self, main: ObjectId, before: &gex_core::Object, others: &[ObjectId]) {
        let Some(after) = self.tree.get(main).cloned() else { return };
        let (t0, t1) = (before.transform, after.transform);
        let parts = |t: &gex_core::Transform| [t.position, t.rotation, t.scale, t.origin, t.origin_rotation];
        let (p0, p1) = (parts(&t0), parts(&t1));
        let changed: Vec<(String, gex_core::Variant)> = after.props.iter().filter(|(k, v)| before.props.get(k).is_some_and(|b| b != *v)).map(|(k, v)| (k.clone(), v.clone())).collect();
        let visible = (before.visible != after.visible).then_some(after.visible);
        if p0 == p1 && changed.is_empty() && visible.is_none() {
            return;
        }
        // Another autotile setup: each map picks its own tiles again, instead of getting the
        // main one's.
        let autotile = changed.iter().any(|(k, _)| k == "autotile" || k == "terrains");
        for &o in others {
            if o == main || !self.tree.contains(o) {
                continue;
            }
            let n = &mut self.tree.objects[o];
            let old = autotile.then(|| gex_core::autotile::Terrains::of_object(n));
            let mut mine = parts(&n.transform);
            for (i, part) in mine.iter_mut().enumerate() {
                for c in 0..3 {
                    if p0[i][c] != p1[i][c] {
                        part[c] = p1[i][c];
                    }
                }
            }
            let t = &mut n.transform;
            [t.position, t.rotation, t.scale, t.origin, t.origin_rotation] = mine;
            if let Some(v) = visible {
                n.visible = v;
            }
            for (k, v) in changed.iter().filter(|(k, _)| !autotile || k != "tiles") {
                if let Some(slot) = n.props.get_mut(k) {
                    *slot = v.clone();
                }
            }
            if let (Some(old), Some(gex_core::Variant::Text(tiles))) = (old, n.props.get("tiles")) {
                let mut grid = gex_core::tiles::parse(tiles);
                gex_core::autotile::Terrains::of_object(n).retile_all(&mut grid, &old, None);
                n.props.insert("tiles".into(), gex_core::Variant::Text(grid.to_text()));
            }
        }
        self.tree.rev += 1;
    }

    /// Moves objects under `to`, in order, at a place among its children (None: last), each
    /// keeping where it is in the world (the Hierarchy's drag and drop).
    pub fn move_objects(&mut self, moving: &[ObjectId], to: ObjectId, at: Option<usize>) {
        let mut index = at;
        for &m in moving {
            if !self.tree.contains(m) {
                continue;
            }
            let world = self.tree.global_matrix(m);
            // Taking it out first moves the later places among the same parent up one.
            if let (Some(i), Some(p)) = (index, self.tree.objects[m].parent) {
                if p == to && self.tree.objects[p].children.iter().position(|c| *c == m).is_some_and(|old| old < i) {
                    index = Some(i - 1);
                }
            }
            if self.tree.reparent(m, to, index) {
                let local = self.tree.global_matrix(to).inverse() * world;
                self.tree.objects[m].transform.set_from_matrix(local);
                index = index.map(|i| i + 1);
            }
        }
    }

    /// Whether it, or an object it's inside, has a view switch on (hidden or locked in the view).
    pub fn view_flag(&self, id: ObjectId, key: &str) -> bool {
        std::iter::successors(Some(id), |i| self.tree.get(*i).and_then(|n| n.parent)).any(|i| self.tree.get(i).is_some_and(|n| n.prop(key).is_some_and(|v| v.as_bool())))
    }

    pub fn is_selected(&self, id: ObjectId) -> bool {
        self.selected == Some(id) || self.selection.contains(&id)
    }

    /// The selected objects that still exist, without any whose parent is also selected.
    pub fn selected_roots(&self) -> Vec<ObjectId> {
        let tree = &self.tree;
        let mut all: Vec<ObjectId> = self.selection.iter().copied().chain(self.selected).filter(|i| tree.contains(*i)).collect();
        all.sort();
        all.dedup();
        let set = all.clone();
        all.into_iter().filter(|i| !set.iter().any(|o| o != i && tree.is_ancestor(*o, *i))).collect()
    }

    pub fn delete_selected(&mut self) {
        let ids = self.selected_roots();
        if ids.is_empty() {
            return;
        }
        if ids.iter().any(|i| Some(*i) == self.tree.root) {
            self.status = "the root object can't be deleted".into();
            return;
        }
        if ids.iter().any(|i| self.tree.objects[*i].from_instance) {
            self.status = "objects inside an instanced blueprint can't be deleted here (hide them, or edit that blueprint)".into();
            return;
        }
        self.will_change("delete");
        let parent = self.tree.objects[ids[0]].parent;
        for id in ids {
            self.tree.remove(id);
        }
        self.select(parent);
    }

    pub fn duplicate_selected(&mut self) {
        let ids = self.selected_roots();
        if ids.is_empty() || ids.iter().any(|i| self.tree.objects[*i].parent.is_none()) {
            return;
        }
        self.will_change("duplicate");
        let copy = self.tree.clone();
        let mut new = Vec::new();
        for id in ids {
            let parent = self.tree.objects[id].parent;
            new.push(self.tree.copy_subtree(&copy, id, parent));
        }
        self.selected = new.last().copied();
        self.selection = new;
    }

    /// The selected objects as text (for the clipboard): a list of blueprint-file object entries.
    pub fn copy_text(&self) -> Option<String> {
        let ids = self.selected_roots();
        if ids.is_empty() {
            return None;
        }
        let read = self.reader();
        let descs: Vec<blueprint::ObjectDesc> = ids.iter().filter_map(|i| blueprint::describe(&self.tree, *i, &read).ok()).collect();
        ron::ser::to_string_pretty(&descs, ron::ser::PrettyConfig::new().struct_names(false)).ok()
    }

    fn desc_contains_me(&self, d: &blueprint::ObjectDesc) -> Option<String> {
        d.instance.as_deref().and_then(|i| self.would_contain_itself(i)).or_else(|| d.children.iter().find_map(|c| self.desc_contains_me(c)))
    }

    /// Pastes objects copied with `copy_text` (here or from another blueprint) next to the selection.
    pub fn paste_text(&mut self, text: &str) -> bool {
        let Ok(descs) = ron::from_str::<Vec<blueprint::ObjectDesc>>(text) else { return false };
        if descs.is_empty() || self.playing.is_some() {
            return false;
        }
        for d in &descs {
            if let Some(e) = self.desc_contains_me(d) {
                self.log(LogKind::Error, e);
                return false;
            }
        }
        self.will_change("paste");
        let parent = self.selected.and_then(|s| self.tree.objects.get(s).and_then(|n| n.parent)).or(self.tree.root);
        let file = blueprint::BlueprintFile { format: blueprint::FORMAT, root: blueprint::ObjectDesc { name: "Paste".into(), kind: Some(gex_core::ObjectKind::Object), children: descs, ..Default::default() } };
        let Ok(tmp) = blueprint::load(&blueprint::to_text(&file), &self.reader()) else { return false };
        let troot = tmp.root.unwrap();
        let mut new = Vec::new();
        for c in tmp.objects[troot].children.clone() {
            new.push(self.tree.copy_subtree(&tmp, c, parent));
        }
        self.selected = new.last().copied();
        self.selection = new;
        true
    }

}

#[cfg(test)]
mod several_selected_tests {
    use super::*;
    use gex_core::Variant;

    /// Two buttons and a label selected: changing the button's width and y in Properties
    /// changes the other button too; the label (no width) only gets the y.
    #[test]
    fn properties_change_every_selected_object() {
        let dir = std::env::temp_dir().join(format!("gex-multi-edit-{}", std::process::id()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        crate::templates::create_demo(&dir).unwrap();
        let mut st = EditorState::new(gex_core::project::Project::open(&dir).unwrap());
        st.open_blueprint("res://blueprints/menu.jblueprint");
        let id = |st: &EditorState, p: &str| st.tree.find_path(None, p).unwrap();
        let (coins, world, title) = (id(&st, "Menu/Coins"), id(&st, "Menu/World"), id(&st, "Menu/Title"));
        let (world_x, title_w) = (st.tree.objects[world].transform.position.x, st.tree.objects[title].props.get("width").cloned());
        st.select(Some(world));
        st.toggle_select(title);
        st.toggle_select(coins);
        assert_eq!(st.selected, Some(coins));
        let before = st.tree.objects[coins].clone();
        st.will_change("edit");
        st.tree.objects[coins].props.insert("height".into(), Variant::Num(60.0));
        st.tree.objects[coins].transform.position.y = 99.0;
        let others: Vec<ObjectId> = st.selection.iter().copied().filter(|o| *o != coins).collect();
        st.edit_like(coins, &before, &others);
        assert_eq!(st.tree.objects[world].props.get("height"), Some(&Variant::Num(60.0)));
        assert_eq!(st.tree.objects[world].transform.position.y, 99.0);
        assert_eq!(st.tree.objects[world].transform.position.x, world_x, "only what changed");
        assert_eq!(st.tree.objects[title].transform.position.y, 99.0);
        assert!(!st.tree.objects[title].props.contains_key("height"), "a property it doesn't have isn't added");
        assert_eq!(st.tree.objects[title].props.get("width").cloned(), title_w);
        // Dragged in the Hierarchy to before Title: both move there, in order, and stay put.
        let root = st.tree.root.unwrap();
        let name = |st: &EditorState| st.tree.objects[root].children.iter().map(|c| st.tree.objects[*c].name.clone()).collect::<Vec<_>>().join(",");
        assert_eq!(name(&st), "Box,Title,Coins,Platformer,World,Fps,Best");
        st.move_objects(&[world, coins], root, Some(1));
        assert_eq!(name(&st), "Box,World,Coins,Title,Platformer,Fps,Best");
        st.move_objects(&[world], root, Some(7));
        assert_eq!(name(&st), "Box,Coins,Title,Platformer,Fps,Best,World", "after the last one");
        assert_eq!(st.tree.objects[world].transform.position.y, 99.0);
        st.undo();
        // One undo step takes it all back.
        st.undo();
        assert_eq!(st.tree.objects[world].props.get("height"), Some(&Variant::Num(44.0)));
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
