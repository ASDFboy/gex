//! What's been set on instances. An instance (and each object inside one) follows its
//! blueprint in everything that hasn't been set on it; what has been set stays until it's
//! reset (the ↺ buttons in Properties). Object::overridden holds what's set: changes made in
//! the editor are marked here by comparing the tree with the undo step from before them.

use super::*;
use gex_core::blueprint::{ORIGIN, ORIGIN_ROTATION, POSITION, ROTATION, SCALE, VISIBLE};

/// A transform's part by its override name.
fn part(t: &gex_core::Transform, key: &str) -> Option<gex_core::glam::Vec3> {
    Some(match key {
        POSITION => t.position,
        ROTATION => t.rotation,
        SCALE => t.scale,
        ORIGIN => t.origin,
        ORIGIN_ROTATION => t.origin_rotation,
        _ => return None,
    })
}

fn set_part(t: &mut gex_core::Transform, key: &str, v: gex_core::glam::Vec3) {
    match key {
        POSITION => t.position = v,
        ROTATION => t.rotation = v,
        SCALE => t.scale = v,
        ORIGIN => t.origin = v,
        ORIGIN_ROTATION => t.origin_rotation = v,
        _ => {}
    }
}

const PARTS: [&str; 5] = [POSITION, ROTATION, SCALE, ORIGIN, ORIGIN_ROTATION];

impl EditorState {
    /// The instance an object belongs to in this blueprint (itself, for an instance's root).
    pub fn instance_owner(&self, id: ObjectId) -> Option<ObjectId> {
        let mut cur = Some(id);
        while let Some(c) = cur {
            let n = self.tree.get(c)?;
            if n.instance_of.is_some() && !n.from_instance {
                return Some(c);
            }
            if !n.from_instance {
                return None;
            }
            cur = n.parent;
        }
        None
    }

    /// The object as its instanced blueprint has it now (the file as saved): what Reset puts
    /// back. None for an object that isn't part of an instance.
    pub fn instance_base(&self, id: ObjectId) -> Option<gex_core::Object> {
        let owner = self.instance_owner(id)?;
        let path = self.tree.objects[owner].instance_of.clone()?;
        let mut cache = self.base_cache.borrow_mut();
        let fresh = cache.get(&path).is_some_and(|(t, _)| t.elapsed().as_secs_f32() < 1.0);
        if !fresh {
            let mut t = BlueprintTree::new();
            let read = self.reader();
            blueprint::instance(&mut t, None, &path, &read).ok()?;
            cache.insert(path.clone(), (Instant::now(), t));
        }
        let (_, bt) = cache.get(&path)?;
        let root = bt.root?;
        // The same object by its path inside the instance.
        let rel = {
            let mut parts = Vec::new();
            let mut cur = id;
            while cur != owner {
                parts.push(self.tree.objects[cur].name.clone());
                cur = self.tree.objects[cur].parent?;
            }
            parts.reverse();
            parts.join("/")
        };
        let b = if rel.is_empty() { root } else { bt.find_path(Some(root), &rel)? };
        Some(bt.objects[b].clone())
    }

    /// Whether this part of an instance was set on it (or differs from its blueprint anyway):
    /// it gets a ↺ to go back to the blueprint's.
    pub fn is_set_on_instance(&self, id: ObjectId, key: &str) -> bool {
        let Some(n) = self.tree.get(id) else { return false };
        if self.instance_owner(id).is_none() {
            return false;
        }
        if n.overridden.contains(key) {
            return true;
        }
        let Some(base) = self.instance_base(id) else { return false };
        match (part(&n.transform, key), part(&base.transform, key)) {
            (Some(x), Some(y)) => x != y,
            _ if key == VISIBLE => n.visible != base.visible,
            _ => base.props.contains_key(key) && base.props.get(key) != n.props.get(key),
        }
    }

    /// Puts the blueprint's value back on an instance (one undo step), and it follows the
    /// blueprint again.
    pub fn reset_to_blueprint(&mut self, id: ObjectId, key: &str) {
        let Some(base) = self.instance_base(id) else { return };
        self.will_change(&format!("reset {:?} {}", id, key));
        let n = &mut self.tree.objects[id];
        if let Some(v) = part(&base.transform, key) {
            set_part(&mut n.transform, key, v);
        } else if key == VISIBLE {
            n.visible = base.visible;
        } else {
            match base.props.get(key) {
                Some(v) => n.props.insert(key.to_string(), v.clone()),
                None => n.props.remove(key),
            };
        }
        n.overridden.remove(key);
        // (Not marked as set again: the change is over.)
        self.mark_pending = false;
        self.last_change = None;
    }

    /// Marks what was changed on instances since the undo step from before the change.
    pub fn mark_overrides(&mut self) {
        if !self.mark_pending {
            return;
        }
        if self.open_change.is_none() {
            self.mark_pending = false;
        }
        let Some(before) = self.undo.last() else { return };
        let ids: Vec<ObjectId> = self.tree.objects.iter().filter(|(_, n)| n.from_instance || n.instance_of.is_some()).map(|(id, _)| id).collect();
        for id in ids {
            if self.instance_owner(id).is_none() {
                continue;
            }
            let Some(old) = before.get(id) else { continue };
            let n = &self.tree.objects[id];
            let mut set: Vec<String> = Vec::new();
            for key in PARTS {
                if part(&n.transform, key) != part(&old.transform, key) {
                    set.push(key.to_string());
                }
            }
            if n.visible != old.visible {
                set.push(VISIBLE.to_string());
            }
            for (k, v) in &n.props {
                if old.props.get(k) != Some(v) {
                    set.push(k.clone());
                }
            }
            let n = &mut self.tree.objects[id];
            for k in set {
                n.overridden.insert(k);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The arena has an instance of the player. Changing the player's scale and saving changes
    /// the arena's player; a scale set on the arena's player stays (with a Reset that puts the
    /// blueprint's back).
    #[test]
    fn instances_follow_their_blueprint_and_reset() {
        let dir = std::env::temp_dir().join(format!("gex-overrides-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        crate::templates::create_demo(&dir).unwrap();
        let bp = dir.join("blueprints");
        gex_core::disk::write(bp.join("player.jblueprint"), "(format: 3, root: (name: \"player\", kind: Some(Object2D), transform: Some((position: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0), scale: (0.5, 0.5, 1.0))), props: {\"movement_speed\": Num(0.9)}))").unwrap();
        gex_core::disk::write(bp.join("arena.jblueprint"), "(format: 3, root: (name: \"arena\", kind: Some(Object2D), children: [(name: \"player\", instance: Some(\"res://blueprints/player.jblueprint\"), placed: (position: Some((320.0, 180.0, 0.0))))]))").unwrap();
        let mut st = EditorState::new(gex_core::project::Project::open(&dir).unwrap());
        st.open_blueprint("res://blueprints/arena.jblueprint");
        let arena_player = |st: &EditorState| st.tree.find_path(None, "arena/player").unwrap();
        // The player's blueprint, in another tab: scale 0.25, saved.
        st.open_blueprint("res://blueprints/player.jblueprint");
        let root = st.tree.root.unwrap();
        st.will_change("scale");
        st.tree.objects[root].transform.scale = gex_core::glam::Vec3::new(0.25, 0.25, 1.0);
        st.save_blueprint();
        st.open_blueprint("res://blueprints/arena.jblueprint");
        let p = arena_player(&st);
        assert_eq!(st.tree.objects[p].transform.scale.x, 0.25, "the arena's player follows the blueprint");
        assert!(st.is_set_on_instance(p, gex_core::blueprint::POSITION));
        assert!(!st.is_set_on_instance(p, gex_core::blueprint::SCALE));
        // Scaled in the arena: set on it, kept when the blueprint changes.
        st.will_change("scale");
        st.tree.objects[p].transform.scale = gex_core::glam::Vec3::new(2.0, 2.0, 1.0);
        st.will_change("speed");
        st.tree.objects[p].props.insert("movement_speed".into(), gex_core::Variant::Num(1.5));
        st.mark_overrides();
        assert!(st.is_set_on_instance(p, gex_core::blueprint::SCALE));
        st.save_blueprint();
        let text = gex_core::disk::read_to_string(bp.join("arena.jblueprint")).unwrap();
        assert!(text.contains("scale") && text.contains("movement_speed"), "{}", text);
        st.open_blueprint("res://blueprints/player.jblueprint");
        let root = st.tree.root.unwrap();
        st.will_change("scale");
        st.tree.objects[root].transform.scale = gex_core::glam::Vec3::new(3.0, 3.0, 1.0);
        st.tree.objects[root].props.insert("movement_speed".into(), gex_core::Variant::Num(5.0));
        st.save_blueprint();
        st.open_blueprint("res://blueprints/arena.jblueprint");
        let p = arena_player(&st);
        assert_eq!(st.tree.objects[p].transform.scale.x, 2.0);
        assert_eq!(st.tree.objects[p].props["movement_speed"], gex_core::Variant::Num(1.5));
        // Reset: the blueprint's again, and it follows from then on.
        st.base_cache.borrow_mut().clear();
        st.reset_to_blueprint(p, gex_core::blueprint::SCALE);
        assert_eq!(st.tree.objects[p].transform.scale.x, 3.0);
        assert!(!st.is_set_on_instance(p, gex_core::blueprint::SCALE));
        st.save_blueprint();
        let text = gex_core::disk::read_to_string(bp.join("arena.jblueprint")).unwrap();
        assert!(!text.contains("scale"), "{}", text);
        // Undo puts the scale back as it was, set on it.
        st.undo();
        assert_eq!(st.tree.objects[arena_player(&st)].transform.scale.x, 2.0);
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
