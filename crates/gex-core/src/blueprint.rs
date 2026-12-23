//! Blueprint files (`.jblueprint`, RON text). A blueprint is a saved object tree; any object in it can
//! be an instance of another blueprint file, with its own overrides on top. A blueprint whose
//! root is an instance is an inherited blueprint ("Goblin extends Enemy").

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::object::{Object, ObjectId, ObjectKind, Transform};
use glam::Vec3;
use crate::tree::BlueprintTree;
use crate::variant::Variant;

pub const BLUEPRINT_EXT: &str = "jblueprint";
/// 2: Sprite2D's centered and pivot_x / pivot_y (and Canvas2D's pivot) became the origin.
///
/// 3: an instance (and an object inside one) writes only the transform parts set on it
/// (`placed`), so the rest follow the instanced blueprint. Before, its whole transform was
/// written: read now as the parts that differ from the instanced blueprint.
///
/// The format is frozen: every file any GEX ever wrote keeps loading, and means the same.
/// A change that would read an old file differently gets a new number and converts older
/// files on load (as format 2 does); testdata/blueprints holds files of each format, and
/// tests check they still load as they should.
pub const FORMAT: u32 = 3;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BlueprintFile {
    pub format: u32,
    pub root: ObjectDesc,
}

/// One object as written in a blueprint file. Only what differs from the defaults (or, for
/// an instance, from the instanced blueprint) is written.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjectDesc {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<ObjectKind>,
    /// This object is an instance of that blueprint file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    /// For an instance: the transform parts set on it (see Placed).
    #[serde(skip_serializing_if = "Placed::is_empty")]
    pub placed: Placed,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, Variant>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ObjectDesc>,
    /// For instances: changes to objects inside the instanced blueprint, by path from this object
    /// ("Hitbox", "Arm/Hand"), including children added under them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, ObjectOverride>,
    /// From a file before format 2: its transform keeps the origin the object already has
    /// (see upgrade_origins).
    #[serde(skip)]
    pub keep_origin: bool,
    /// From a file before format 2, a Sprite2D: how far upgrade_origins moved its origin. Its
    /// picture's own origin (sprite settings) placed it instead, when it had one.
    #[serde(skip)]
    pub picture_shift: Option<(f32, f32)>,
}

/// Changes to one object inside an instanced blueprint.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjectOverride {
    /// (Files before format 3: the whole transform. See Placed.)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    #[serde(skip_serializing_if = "Placed::is_empty")]
    pub placed: Placed,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, Variant>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ObjectDesc>,
    /// See ObjectDesc::keep_origin.
    #[serde(skip)]
    pub keep_origin: bool,
}

impl ObjectOverride {
    fn is_empty(&self) -> bool {
        self.transform.is_none() && self.placed.is_empty() && self.visible.is_none() && self.props.is_empty() && self.scripts.is_empty() && self.groups.is_empty() && self.children.is_empty()
    }
}

/// An instance's transform parts that were set on it; the others follow the instanced
/// blueprint, so changing its scale there changes every instance that didn't set one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Placed {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Vec3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<Vec3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<Vec3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<Vec3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_rotation: Option<Vec3>,
}

/// The names Object::overridden gives the transform parts and visibility (properties go by
/// their own names).
pub const POSITION: &str = "@position";
pub const ROTATION: &str = "@rotation";
pub const SCALE: &str = "@scale";
pub const ORIGIN: &str = "@origin";
pub const ORIGIN_ROTATION: &str = "@origin_rotation";
pub const VISIBLE: &str = "@visible";

/// A transform's parts by their override names.
fn parts(t: &mut Transform) -> [(&'static str, &mut Vec3); 5] {
    [(POSITION, &mut t.position), (ROTATION, &mut t.rotation), (SCALE, &mut t.scale), (ORIGIN, &mut t.origin), (ORIGIN_ROTATION, &mut t.origin_rotation)]
}

impl Placed {
    pub fn is_empty(&self) -> bool {
        *self == Placed::default()
    }
    fn slots(&mut self) -> [&mut Option<Vec3>; 5] {
        [&mut self.position, &mut self.rotation, &mut self.scale, &mut self.origin, &mut self.origin_rotation]
    }
    /// Sets these parts on an object, as set on it.
    fn apply(mut self, n: &mut Object) {
        let mut t = n.transform;
        for ((key, part), slot) in parts(&mut t).into_iter().zip(self.slots()) {
            if let Some(v) = *slot {
                *part = v;
                n.overridden.insert(key.to_string());
            }
        }
        n.transform = t;
    }
    /// The parts of an object's transform to write: those set on it, and any that differ from
    /// the instanced blueprint's.
    fn of(n: &Object, base: &Transform) -> Placed {
        let mut out = Placed::default();
        let (mut now, mut was) = (n.transform, *base);
        for (((key, v), (_, b)), slot) in parts(&mut now).into_iter().zip(parts(&mut was)).zip(out.slots()) {
            if n.overridden.contains(key) || *v != *b {
                *slot = Some(*v);
            }
        }
        out
    }
}

/// A whole transform from a file before format 3, on an instance: the parts that differ from
/// the instanced blueprint are set on it (all were written then, set or not).
fn adopt_transform(n: &mut Object, t: Transform, keep_origin: bool) {
    let mut placed = Placed::default();
    let (mut old, mut base) = (t, n.transform);
    for (((key, v), (_, b)), slot) in parts(&mut old).into_iter().zip(parts(&mut base)).zip(placed.slots()) {
        if *v != *b && !(keep_origin && key == ORIGIN) {
            *slot = Some(*v);
        }
    }
    placed.apply(n);
}

/// Reads blueprint files by `res://` path, for instancing.
pub type BlueprintReader<'a> = &'a dyn Fn(&str) -> Result<String, String>;

#[derive(Debug)]
pub struct BlueprintError(pub String);
impl std::fmt::Display for BlueprintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for BlueprintError {}

/// Read blueprints by their text, and how long those texts are together.
type Kept = (std::collections::HashMap<String, std::rc::Rc<BlueprintFile>>, usize);

thread_local! {
    static KEPT: std::cell::RefCell<Kept> = std::cell::RefCell::new(Default::default());
}

/// Lets go of the blueprints this thread kept.
pub fn forget_kept() {
    KEPT.with(|k| *k.borrow_mut() = Default::default());
}

/// `parse`, kept: placing the same blueprint again (SPAWN in a loop) reads its text from the
/// file as before, but a text read before isn't worked through again. Only exactly the same
/// text counts; the kept ones are dropped past a few megabytes.
fn parse_cached(text: &str) -> Result<std::rc::Rc<BlueprintFile>, BlueprintError> {
    use std::collections::HashMap;
    use std::rc::Rc;
    if let Some(f) = KEPT.with(|k| k.borrow().0.get(text).cloned()) {
        return Ok(f);
    }
    let f = Rc::new(parse(text)?);
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if k.1 + text.len() > 8 << 20 {
            *k = (HashMap::new(), 0);
        }
        k.1 += text.len();
        k.0.insert(text.to_string(), f.clone());
    });
    Ok(f)
}

pub fn parse(text: &str) -> Result<BlueprintFile, BlueprintError> {
    let mut file: BlueprintFile = ron::from_str(text).map_err(|e| BlueprintError(format!("blueprint file: {}", e)))?;
    // Made by a newer GEX: opening it here (and saving it) could lose what that version added.
    if file.format > FORMAT {
        return Err(BlueprintError(format!("this blueprint was made by a newer version of GEX (blueprint format {}, this GEX reads up to {}): update GEX to open it", file.format, FORMAT)));
    }
    if file.format < 2 {
        upgrade_origins(&mut file.root);
    }
    file.format = FORMAT;
    Ok(file)
}

/// Files from before format 2: a Sprite2D was centered (by default) on pivot_x / pivot_y (a
/// fraction of its size, 0.5 by default), a Canvas2D on its pivot (0 by default), and 2D
/// collision shapes (Collider2D, Body2D) on their middle. They're all origins now, in pixels
/// from the top-left corner; nothing moves.
fn upgrade_origins(d: &mut ObjectDesc) {
    fn size(p: &BTreeMap<String, Variant>, d: f64) -> (f64, f64) {
        (p.get("width").and_then(|v| v.as_f64()).unwrap_or(d), p.get("height").and_then(|v| v.as_f64()).unwrap_or(d))
    }
    let pivot = |p: &BTreeMap<String, Variant>, d: f64| (p.get("pivot_x").and_then(|v| v.as_f64()).unwrap_or(d), p.get("pivot_y").and_then(|v| v.as_f64()).unwrap_or(d));
    let shift = match (d.instance.is_none(), d.kind) {
        (true, Some(ObjectKind::Sprite2D)) => {
            let centered = d.props.get("centered").is_none_or(|v| v.as_bool());
            let (w, h) = size(&d.props, 32.0);
            let (px, py) = pivot(&d.props, 0.5);
            centered.then_some(((px * w) as f32, (py * h) as f32))
        }
        (true, Some(ObjectKind::Canvas2D)) => {
            let (w, h) = size(&d.props, 256.0);
            let (px, py) = pivot(&d.props, 0.0);
            Some(((px * w) as f32, (py * h) as f32))
        }
        (true, Some(ObjectKind::Collider2D)) => {
            let (w, h) = size(&d.props, 32.0);
            Some(((w / 2.0) as f32, (h / 2.0) as f32))
        }
        (true, Some(ObjectKind::Body2D)) => {
            let circle = matches!(d.props.get("shape").and_then(|v| v.as_str()), Some("circle" | "ball"));
            let r = d.props.get("radius").and_then(|v| v.as_f64()).unwrap_or(16.0);
            let (w, h) = size(&d.props, 32.0);
            Some(if circle { (r as f32, r as f32) } else { ((w / 2.0) as f32, (h / 2.0) as f32) })
        }
        _ => None,
    };
    // An instance's transform (and changes to objects inside it): the instanced file says
    // where their origins are.
    d.keep_origin = d.instance.is_some();
    if d.instance.is_none() && d.kind == Some(ObjectKind::Sprite2D) {
        d.picture_shift = Some(shift.unwrap_or((0.0, 0.0)));
    }
    if d.instance.is_none() && matches!(d.kind, Some(ObjectKind::Sprite2D)) && shift.is_none() {
        // A sprite that wasn't centered: its top-left corner at its position.
        d.transform.get_or_insert_with(Transform::default);
    }
    if let Some((x, y)) = shift {
        // (Written out even when it's 0, 0: new objects of these kinds start with another origin.)
        let t = d.transform.get_or_insert_with(Transform::default);
        t.origin.x += x;
        t.origin.y += y;
    }
    for k in ["centered", "pivot_x", "pivot_y"] {
        d.props.remove(k);
    }
    for c in &mut d.children {
        upgrade_origins(c);
    }
    for ov in d.overrides.values_mut() {
        ov.keep_origin = true;
        for k in ["centered", "pivot_x", "pivot_y"] {
            ov.props.remove(k);
        }
        for c in &mut ov.children {
            upgrade_origins(c);
        }
    }
}

pub fn to_text(file: &BlueprintFile) -> String {
    let cfg = ron::ser::PrettyConfig::new().struct_names(false).indentor("  ".to_string());
    ron::ser::to_string_pretty(file, cfg).expect("blueprints always serialize")
}

/// Takes out everything in a blueprint file that uses files that are gone: instances of a deleted
/// blueprint, attached scripts, and properties pointing at them. True if anything changed.
pub fn remove_refs(file: &mut BlueprintFile, gone: &dyn Fn(&str) -> bool) -> bool {
    fn props(p: &mut BTreeMap<String, Variant>, gone: &dyn Fn(&str) -> bool) -> bool {
        let n = p.len();
        p.retain(|_, v| !matches!(v, Variant::Res(r) | Variant::Text(r) if r.contains("://") && gone(r)));
        p.len() != n
    }
    fn kids(c: &mut Vec<ObjectDesc>, gone: &dyn Fn(&str) -> bool) -> bool {
        let n = c.len();
        c.retain(|d| !d.instance.as_deref().is_some_and(gone));
        let mut changed = c.len() != n;
        for d in c {
            changed |= object(d, gone);
        }
        changed
    }
    fn scripts(s: &mut Vec<String>, gone: &dyn Fn(&str) -> bool) -> bool {
        let n = s.len();
        s.retain(|x| !gone(x));
        s.len() != n
    }
    fn object(d: &mut ObjectDesc, gone: &dyn Fn(&str) -> bool) -> bool {
        let mut changed = props(&mut d.props, gone) | scripts(&mut d.scripts, gone) | kids(&mut d.children, gone);
        for o in d.overrides.values_mut() {
            changed |= props(&mut o.props, gone) | scripts(&mut o.scripts, gone) | kids(&mut o.children, gone);
        }
        changed
    }
    object(&mut file.root, gone)
}

/// Builds a whole tree from blueprint text.
pub fn load(text: &str, read: BlueprintReader) -> Result<BlueprintTree, BlueprintError> {
    let file = parse(text)?;
    let mut tree = BlueprintTree::new();
    let mut stack = Vec::new();
    build(&mut tree, None, &file.root, read, &mut stack)?;
    // Uids from paths, so every computer that loads this file names its objects alike.
    for id in tree.walk() {
        let p = tree.path_of(id);
        tree.objects[id].uid = crate::object::path_uid(&p);
    }
    Ok(tree)
}

/// Builds the blueprint at `path` under `parent` in an existing tree (the blueprint is
/// instanced: its root remembers the path and its insides are saved by reference).
pub fn instance(tree: &mut BlueprintTree, parent: Option<ObjectId>, path: &str, read: BlueprintReader) -> Result<ObjectId, BlueprintError> {
    let desc = ObjectDesc { instance: Some(path.to_string()), ..Default::default() };
    build(tree, parent, &desc, read, &mut Vec::new())
}

fn build(tree: &mut BlueprintTree, parent: Option<ObjectId>, d: &ObjectDesc, read: BlueprintReader, stack: &mut Vec<String>) -> Result<ObjectId, BlueprintError> {
    build_in(tree, parent, d, read, stack, false)
}

/// `unique`: the caller knows no sibling has this object's name yet (so adding it doesn't
/// look through them all, which made loading thousands of siblings slow down by the square).
fn build_in(tree: &mut BlueprintTree, parent: Option<ObjectId>, d: &ObjectDesc, read: BlueprintReader, stack: &mut Vec<String>, unique: bool) -> Result<ObjectId, BlueprintError> {
    let id = match &d.instance {
        Some(path) => {
            if stack.contains(path) {
                return Err(BlueprintError(format!("{} ends up containing itself ({})", path, stack.join(" -> "))));
            }
            let text = read(path).map_err(|e| BlueprintError(format!("couldn't read {}: {}", path, e)))?;
            let file = parse_cached(&text).map_err(|e| BlueprintError(format!("{}: {}", path, e)))?;
            stack.push(path.clone());
            let id = build(tree, parent, &file.root, read, stack)?;
            stack.pop();
            // Everything inside comes from the instanced file.
            let mut inside = Vec::new();
            tree.walk_from(id, &mut inside);
            for n in inside.into_iter().skip(1) {
                tree.objects[n].from_instance = true;
            }
            let n = &mut tree.objects[id];
            n.instance_of = Some(path.clone());
            if !d.name.is_empty() {
                n.name = d.name.clone();
            }
            id
        }
        None => {
            let kind = d.kind.unwrap_or(ObjectKind::Object);
            let name = if d.name.is_empty() { kind.name().to_string() } else { d.name.clone() };
            if unique {
                tree.add_unique(parent, Object::new(name, kind))
            } else {
                tree.add(parent, Object::new(name, kind))
            }
        }
    };
    let n = &mut tree.objects[id];
    let inst = d.instance.is_some();
    if let Some(mut t) = d.transform {
        if inst {
            adopt_transform(n, t, d.keep_origin);
        } else {
            if d.keep_origin {
                t.origin = n.transform.origin;
            }
            n.transform = t;
        }
    }
    if inst {
        d.placed.apply(n);
    }
    if let Some(v) = d.visible {
        n.visible = v;
        if inst {
            n.overridden.insert(VISIBLE.into());
        }
    }
    for (k, v) in &d.props {
        n.props.insert(k.clone(), v.clone());
        if inst {
            n.overridden.insert(k.clone());
        }
    }
    for s in &d.scripts {
        if !n.scripts.contains(s) {
            n.scripts.push(s.clone());
        }
    }
    for g in &d.groups {
        if !n.groups.contains(g) {
            n.groups.push(g.clone());
        }
    }
    // A sprite from before format 2 showing a picture with sprite settings was placed by the
    // picture's origin (pixels from a frame's top-left), not by being centered.
    if let Some((sx, sy)) = d.picture_shift {
        let tex = tree.objects[id].text("texture").to_string();
        if !tex.is_empty() {
            if let Some(p) = read(&crate::render::PictureSettings::file_for(&tex)).ok().and_then(|t| crate::render::PictureSettings::parse(&t)) {
                let o = &mut tree.objects[id].transform.origin;
                o.x += p.origin[0] - sx;
                o.y += p.origin[1] - sy;
            }
        }
    }
    // Children of a new object only sit beside each other, so their names are known here.
    let mut names = (tree.objects[id].children.is_empty() && d.children.len() > 16).then(std::collections::HashSet::<String>::new);
    for c in &d.children {
        let unique = match &names {
            Some(set) if c.instance.is_none() => {
                let name = if c.name.is_empty() { c.kind.unwrap_or(ObjectKind::Object).name() } else { c.name.as_str() };
                !set.contains(name)
            }
            _ => false,
        };
        let cid = build_in(tree, Some(id), c, read, stack, unique)?;
        if let Some(set) = &mut names {
            set.insert(tree.objects[cid].name.clone());
        }
    }
    for (path, ov) in &d.overrides {
        // An object the instanced blueprint no longer has: its changes are dropped.
        let Some(target) = tree.find_path(Some(id), path) else { continue };
        let n = &mut tree.objects[target];
        if let Some(t) = ov.transform {
            adopt_transform(n, t, ov.keep_origin);
        }
        ov.placed.apply(n);
        if let Some(v) = ov.visible {
            n.visible = v;
            n.overridden.insert(VISIBLE.into());
        }
        for (k, v) in &ov.props {
            n.props.insert(k.clone(), v.clone());
            n.overridden.insert(k.clone());
        }
        for s in &ov.scripts {
            if !n.scripts.contains(s) {
                n.scripts.push(s.clone());
            }
        }
        for g in &ov.groups {
            if !n.groups.contains(g) {
                n.groups.push(g.clone());
            }
        }
        for c in &ov.children {
            build(tree, Some(target), c, read, stack)?;
        }
    }
    Ok(id)
}

/// The path from `root` down to `id` ("Arm/Hand").
fn rel_path(tree: &BlueprintTree, root: ObjectId, id: ObjectId) -> String {
    let mut parts = Vec::new();
    let mut cur = id;
    while cur != root {
        parts.push(tree.objects[cur].name.clone());
        match tree.objects[cur].parent {
            Some(p) => cur = p,
            None => break,
        }
    }
    parts.reverse();
    parts.join("/")
}

/// Differences between an object and the same object in the instanced blueprint.
fn diff(n: &Object, base: &Object) -> ObjectOverride {
    ObjectOverride {
        transform: None,
        placed: Placed::of(n, &base.transform),
        visible: (n.visible != base.visible || n.overridden.contains(VISIBLE)).then_some(n.visible),
        props: n.props.iter().filter(|(k, v)| base.props.get(k) != Some(*v) || n.overridden.contains(*k)).map(|(k, v)| (k.clone(), v.clone())).collect(),
        scripts: n.scripts.iter().filter(|s| !base.scripts.contains(s)).cloned().collect(),
        groups: n.groups.iter().filter(|g| !base.groups.contains(g)).cloned().collect(),
        children: Vec::new(),
        keep_origin: false,
    }
}

/// Turns a tree back into blueprint text. Instanced blueprints are written as references with
/// only the overrides, so editing the instanced file updates every use of it.
pub fn save(tree: &BlueprintTree, read: BlueprintReader) -> Result<String, BlueprintError> {
    let root = tree.root.ok_or_else(|| BlueprintError("the blueprint is empty".into()))?;
    let file = BlueprintFile { format: FORMAT, root: describe(tree, root, read)? };
    Ok(to_text(&file))
}

pub fn describe(tree: &BlueprintTree, id: ObjectId, read: BlueprintReader) -> Result<ObjectDesc, BlueprintError> {
    let n = &tree.objects[id];
    let mut d = ObjectDesc { name: n.name.clone(), ..Default::default() };
    // What this object would be without anything written here.
    let base: Object = match &n.instance_of {
        Some(path) => {
            d.instance = Some(path.clone());
            let mut t = BlueprintTree::new();
            let r = instance(&mut t, None, path, read)?;
            t.objects[r].clone()
        }
        None => {
            d.kind = Some(n.kind);
            Object::new(n.name.clone(), n.kind)
        }
    };
    let inst = n.instance_of.is_some();
    if inst {
        d.placed = Placed::of(n, &base.transform);
    } else if n.transform != base.transform {
        d.transform = Some(n.transform);
    }
    if n.visible != base.visible || (inst && n.overridden.contains(VISIBLE)) {
        d.visible = Some(n.visible);
    }
    for (k, v) in &n.props {
        if base.props.get(k) != Some(v) || (inst && n.overridden.contains(k)) {
            d.props.insert(k.clone(), v.clone());
        }
    }
    d.scripts = n.scripts.iter().filter(|s| !base.scripts.contains(s)).cloned().collect();
    d.groups = n.groups.iter().filter(|g| !base.groups.contains(g)).cloned().collect();
    for c in &n.children {
        if !tree.objects[*c].from_instance {
            d.children.push(describe(tree, *c, read)?);
        }
    }
    if let Some(path) = &n.instance_of {
        // Changes inside the instance, and children added under its objects.
        let mut bt = BlueprintTree::new();
        let br = instance(&mut bt, None, path, read)?;
        let mut stack: Vec<ObjectId> = n.children.iter().copied().filter(|c| tree.objects[*c].from_instance).collect();
        while let Some(x) = stack.pop() {
            let xn = &tree.objects[x];
            let rel = rel_path(tree, id, x);
            let mut ov = match bt.find_path(Some(br), &rel) {
                Some(b) => diff(xn, &bt.objects[b]),
                None => ObjectOverride::default(),
            };
            for c in &xn.children {
                if tree.objects[*c].from_instance {
                    stack.push(*c);
                } else {
                    ov.children.push(describe(tree, *c, read)?);
                }
            }
            if !ov.is_empty() {
                d.overrides.insert(rel, ov);
            }
        }
    }
    Ok(d)
}

/// A blueprint file holding a single object of this kind (for "New blueprint").
pub fn new_blueprint_text(name: &str, kind: ObjectKind) -> String {
    to_text(&BlueprintFile { format: FORMAT, root: ObjectDesc { name: name.into(), kind: Some(kind), ..Default::default() } })
}
