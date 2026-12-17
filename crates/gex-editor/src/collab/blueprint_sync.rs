//! Working together: blueprints kept in step property by property.

use super::*;

// ------------------------------------------------------------------ blueprints, property by property

/// One object as shared: where it is in the tree, and its own data (not its children).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub(crate) parent: u64,
    pub(crate) depth: u32,
    /// Its children, in order.
    pub(crate) kids: Vec<u64>,
    pub(crate) name: String,
    pub(crate) kind: ObjectKind,
    pub(crate) pos: [f32; 3],
    pub(crate) rot: [f32; 3],
    pub(crate) scale: [f32; 3],
    pub(crate) visible: bool,
    pub(crate) props: BTreeMap<String, Variant>,
    pub(crate) scripts: Vec<String>,
    pub(crate) groups: Vec<String>,
    pub(crate) inst: (Option<String>, bool),
}

impl Entry {
    pub(crate) fn blank(kind: ObjectKind) -> Entry {
        Entry { parent: 0, depth: 0, kids: Vec::new(), name: String::new(), kind, pos: [0.0; 3], rot: [0.0; 3], scale: [1.0; 3], visible: true, props: BTreeMap::new(), scripts: Vec::new(), groups: Vec::new(), inst: (None, false) }
    }
}

pub(crate) type Flat = HashMap<u64, Entry>;

/// What changed about one object: only the parts that changed (None = unchanged). A new
/// object has every part; `gone` removes it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub(crate) struct Patch {
    pub(crate) uid: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) gone: bool,
    /// Its parent and depth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) place: Option<(u64, u32)>,
    /// Its children's order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) kids: Option<Vec<u64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) kind: Option<ObjectKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pos: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) rot: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) scale: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) visible: Option<bool>,
    /// Properties set (Some) or removed (None).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) props: Vec<(String, Option<Variant>)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) scripts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) groups: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) inst: Option<(Option<String>, bool)>,
}

impl Patch {
    pub(crate) fn full(uid: u64, e: &Entry) -> Patch {
        Patch {
            uid,
            gone: false,
            place: Some((e.parent, e.depth)),
            kids: Some(e.kids.clone()),
            name: Some(e.name.clone()),
            kind: Some(e.kind),
            pos: Some(e.pos),
            rot: Some(e.rot),
            scale: Some(e.scale),
            visible: Some(e.visible),
            props: e.props.iter().map(|(k, v)| (k.clone(), Some(v.clone()))).collect(),
            scripts: Some(e.scripts.clone()),
            groups: Some(e.groups.clone()),
            inst: Some(e.inst.clone()),
        }
    }

    pub(crate) fn between(uid: u64, old: Option<&Entry>, new: &Entry) -> Option<Patch> {
        let Some(o) = old else { return Some(Patch::full(uid, new)) };
        if o == new {
            return None;
        }
        let mut p = Patch { uid, ..Default::default() };
        if o.parent != new.parent {
            p.place = Some((new.parent, new.depth));
        }
        if o.kids != new.kids {
            p.kids = Some(new.kids.clone());
        }
        if o.name != new.name {
            p.name = Some(new.name.clone());
        }
        if o.kind != new.kind {
            p.kind = Some(new.kind);
        }
        if o.pos != new.pos {
            p.pos = Some(new.pos);
        }
        if o.rot != new.rot {
            p.rot = Some(new.rot);
        }
        if o.scale != new.scale {
            p.scale = Some(new.scale);
        }
        if o.visible != new.visible {
            p.visible = Some(new.visible);
        }
        if o.props != new.props {
            for (k, v) in &new.props {
                if o.props.get(k) != Some(v) {
                    p.props.push((k.clone(), Some(v.clone())));
                }
            }
            for k in o.props.keys().filter(|k| !new.props.contains_key(*k)) {
                p.props.push((k.clone(), None));
            }
        }
        if o.scripts != new.scripts {
            p.scripts = Some(new.scripts.clone());
        }
        if o.groups != new.groups {
            p.groups = Some(new.groups.clone());
        }
        if o.inst != new.inst {
            p.inst = Some(new.inst.clone());
        }
        Some(p)
    }

    /// The parts it changes, by name (to know which incoming changes are older than ours).
    pub(crate) fn fields(&self) -> Vec<String> {
        let mut f = Vec::new();
        for (on, n) in [
            (self.place.is_some(), "place"),
            (self.kids.is_some(), "kids"),
            (self.name.is_some(), "name"),
            (self.kind.is_some(), "kind"),
            (self.pos.is_some(), "pos"),
            (self.rot.is_some(), "rot"),
            (self.scale.is_some(), "scale"),
            (self.visible.is_some(), "visible"),
            (self.scripts.is_some(), "scripts"),
            (self.groups.is_some(), "groups"),
            (self.inst.is_some(), "inst"),
        ] {
            if on {
                f.push(n.to_string());
            }
        }
        f.extend(self.props.iter().map(|(k, _)| format!("p:{}", k)));
        f
    }

    /// Without the parts `skip` names.
    pub(crate) fn without(mut self, skip: &dyn Fn(&str) -> bool) -> Patch {
        if skip("place") {
            self.place = None;
        }
        if skip("kids") {
            self.kids = None;
        }
        if skip("name") {
            self.name = None;
        }
        if skip("kind") {
            self.kind = None;
        }
        if skip("pos") {
            self.pos = None;
        }
        if skip("rot") {
            self.rot = None;
        }
        if skip("scale") {
            self.scale = None;
        }
        if skip("visible") {
            self.visible = None;
        }
        if skip("scripts") {
            self.scripts = None;
        }
        if skip("groups") {
            self.groups = None;
        }
        if skip("inst") {
            self.inst = None;
        }
        self.props.retain(|(k, _)| !skip(&format!("p:{}", k)));
        self
    }

    pub(crate) fn is_new(&self) -> bool {
        self.place.is_some() && self.name.is_some() && self.kind.is_some()
    }

    pub(crate) fn is_empty(&self) -> bool {
        !self.gone && self.fields().is_empty()
    }

    pub(crate) fn to_entry(&self, e: &mut Entry) {
        if let Some((p, d)) = self.place {
            (e.parent, e.depth) = (p, d);
        }
        if let Some(k) = &self.kids {
            e.kids = k.clone();
        }
        if let Some(v) = &self.name {
            e.name = v.clone();
        }
        if let Some(v) = self.kind {
            e.kind = v;
        }
        if let Some(v) = self.pos {
            e.pos = v;
        }
        if let Some(v) = self.rot {
            e.rot = v;
        }
        if let Some(v) = self.scale {
            e.scale = v;
        }
        if let Some(v) = self.visible {
            e.visible = v;
        }
        for (k, v) in &self.props {
            match v {
                Some(v) => e.props.insert(k.clone(), v.clone()),
                None => e.props.remove(k),
            };
        }
        if let Some(v) = &self.scripts {
            e.scripts = v.clone();
        }
        if let Some(v) = &self.groups {
            e.groups = v.clone();
        }
        if let Some(v) = &self.inst {
            e.inst = v.clone();
        }
    }

    pub(crate) fn to_object(&self, o: &mut Object) {
        if let Some(v) = self.pos {
            o.transform.position = v.into();
        }
        if let Some(v) = self.rot {
            o.transform.rotation = v.into();
        }
        if let Some(v) = self.scale {
            o.transform.scale = v.into();
        }
        if let Some(v) = &self.name {
            o.name = v.clone();
        }
        if let Some(v) = self.kind {
            o.kind = v;
        }
        if let Some(v) = self.visible {
            o.visible = v;
        }
        for (k, v) in &self.props {
            match v {
                Some(v) => o.props.insert(k.clone(), v.clone()),
                None => o.props.remove(k),
            };
        }
        if let Some(v) = &self.scripts {
            o.scripts = v.clone();
        }
        if let Some(v) = &self.groups {
            o.groups = v.clone();
        }
        if let Some((i, f)) = &self.inst {
            o.instance_of = i.clone();
            o.from_instance = *f;
        }
    }
}

/// Copies (duplicate, paste) start with the uid of what they copied: later ones get their own,
/// the same way on every computer.
pub(crate) fn fix_uids(tree: &mut BlueprintTree) {
    let mut seen = HashSet::with_capacity(tree.objects.len());
    for id in tree.walk() {
        let mut u = tree.objects[id].uid;
        if u == 0 {
            u = gex_core::object::path_uid(&tree.path_of(id));
        }
        let mut k = 0u64;
        while !seen.insert(u) {
            k += 1;
            u = gex_core::object::splitmix(u.wrapping_add(k)) | 1;
        }
        tree.objects[id].uid = u;
    }
}

pub(crate) fn entry_of(tree: &BlueprintTree, id: ObjectId, depth: u32) -> Entry {
    let o = &tree.objects[id];
    let parent = o.parent.map(|p| tree.objects[p].uid).unwrap_or(0);
    let t = &o.transform;
    Entry {
        parent,
        depth,
        kids: o.children.iter().map(|c| tree.objects[*c].uid).collect(),
        name: o.name.clone(),
        kind: o.kind,
        pos: t.position.into(),
        rot: t.rotation.into(),
        scale: t.scale.into(),
        visible: o.visible,
        props: o.props.clone().into(),
        scripts: o.scripts.clone(),
        groups: o.groups.clone(),
        inst: (o.instance_of.clone(), o.from_instance),
    }
}

pub(crate) fn flat(tree: &BlueprintTree) -> Flat {
    let mut out = HashMap::with_capacity(tree.objects.len());
    let Some(root) = tree.root else { return out };
    let mut stack = vec![(root, 0u32)];
    while let Some((id, d)) = stack.pop() {
        out.insert(tree.objects[id].uid, entry_of(tree, id, d));
        for c in tree.objects[id].children.iter().rev() {
            stack.push((*c, d + 1));
        }
    }
    out
}

pub(crate) fn diff(old: &Flat, new: &Flat) -> Vec<Patch> {
    let mut out: Vec<Patch> = new.iter().filter_map(|(u, e)| Patch::between(*u, old.get(u), e)).collect();
    out.extend(old.keys().filter(|u| !new.contains_key(*u)).map(|u| Patch { uid: *u, gone: true, ..Default::default() }));
    out
}

/// A patch on the shared state; false when it can't apply (a change to an object that's gone,
/// or a new one whose parent is).
pub(crate) fn patch_flat(f: &mut Flat, p: &Patch) -> bool {
    if p.gone {
        return f.remove(&p.uid).is_some();
    }
    if let Some(e) = f.get_mut(&p.uid) {
        p.to_entry(e);
        return true;
    }
    let Some((parent, _)) = p.place else { return false };
    if !p.is_new() || (parent != 0 && !f.contains_key(&parent)) {
        return false;
    }
    let mut e = Entry::blank(p.kind.unwrap());
    p.to_entry(&mut e);
    f.insert(p.uid, e);
    true
}

/// Makes a tree follow patches: removals, then additions and moves, parents first.
pub(crate) fn patch_tree(tree: &mut BlueprintTree, patches: &[Patch]) {
    if patches.is_empty() {
        return;
    }
    let mut map: HashMap<u64, ObjectId> = tree.objects.iter().map(|(id, o)| (o.uid, id)).collect();
    for p in patches.iter().filter(|p| p.gone) {
        if let Some(id) = map.get(&p.uid).copied().filter(|i| tree.contains(*i) && Some(*i) != tree.root) {
            tree.remove(id);
        }
    }
    let mut up: Vec<&Patch> = patches.iter().filter(|p| !p.gone).collect();
    up.sort_by_key(|p| p.place.map(|(_, d)| d).unwrap_or(0));
    for p in &up {
        let id = match map.get(&p.uid).copied().filter(|i| tree.contains(*i)) {
            Some(id) => id,
            None if !p.is_new() => continue,
            None => {
                let (parent, _) = p.place.unwrap();
                let (name, kind) = (p.name.clone().unwrap(), p.kind.unwrap());
                let id = if parent == 0 {
                    match tree.root {
                        Some(r) => r,
                        None => tree.add(None, Object::new(name, kind)),
                    }
                } else {
                    let Some(par) = map.get(&parent).copied().filter(|i| tree.contains(*i)) else { continue };
                    tree.add(Some(par), Object::new(name, kind))
                };
                tree.objects[id].uid = p.uid;
                map.insert(p.uid, id);
                id
            }
        };
        // Moved under another parent (where among its children comes from the parent's order).
        if let Some((parent, _)) = p.place {
            if let Some(par) = map.get(&parent).copied().filter(|i| parent != 0 && tree.contains(*i)) {
                if tree.objects[id].parent != Some(par) {
                    let name = tree.objects[id].name.clone();
                    tree.reparent(id, par, None);
                    tree.objects[id].name = name;
                }
            }
        }
        p.to_object(&mut tree.objects[id]);
    }
    // Children's order: the ones listed in the listed order, then any others as they were.
    for p in up {
        let (Some(kids), Some(id)) = (&p.kids, map.get(&p.uid).copied().filter(|i| tree.contains(*i))) else { continue };
        let now = tree.objects[id].children.clone();
        let mut order: Vec<ObjectId> = kids.iter().filter_map(|u| map.get(u).copied()).filter(|c| now.contains(c)).collect();
        let listed: HashSet<ObjectId> = order.iter().copied().collect();
        order.extend(now.iter().copied().filter(|c| !listed.contains(c)));
        tree.objects[id].children = order;
    }
}

/// The shared state's objects by path (to recognise objects loaded from disk on both sides).
pub(crate) fn paths(f: &Flat) -> HashMap<String, u64> {
    fn path(u: u64, f: &Flat, memo: &mut HashMap<u64, String>, depth: u32) -> String {
        if let Some(p) = memo.get(&u) {
            return p.clone();
        }
        let Some(e) = f.get(&u) else { return String::new() };
        let p = if e.parent == 0 || depth > 512 { e.name.clone() } else { format!("{}/{}", path(e.parent, f, memo, depth + 1), e.name) };
        memo.insert(u, p.clone());
        p
    }
    let mut memo = HashMap::with_capacity(f.len());
    f.keys().map(|u| (path(*u, f, &mut memo, 0), *u)).collect()
}

/// Each listed object's children's order, as it is in the tree.
pub(crate) fn kids_now(tree: &BlueprintTree, uids: &HashSet<u64>) -> Vec<(u64, Vec<u64>)> {
    tree.objects.iter().filter(|(_, o)| uids.contains(&o.uid)).map(|(_, o)| (o.uid, o.children.iter().map(|c| tree.objects[*c].uid).collect())).collect()
}

/// The objects whose children a set of patches may have changed: themselves, their parents
/// (new, moved), and the parents of removed ones.
pub(crate) fn touched_parents(patches: &[Patch], flat: &Flat) -> HashSet<u64> {
    let mut out = HashSet::new();
    for p in patches {
        if p.kids.is_some() {
            out.insert(p.uid);
        }
        if let Some((par, _)) = p.place {
            out.insert(par);
        }
        if let Some(e) = flat.get(&p.uid) {
            out.insert(e.parent);
        }
    }
    out.remove(&0);
    out
}

pub(crate) struct Bp {
    /// The shared state, as last sent or received.
    pub(crate) flat: Flat,
    /// Joined: parts of objects changed here that the host hasn't passed back yet (others'
    /// changes to them are older, and are skipped).
    pub(crate) pending: HashMap<(u64, String), u32>,
    /// Joined: the host's state arrived.
    pub(crate) ready: bool,
}
