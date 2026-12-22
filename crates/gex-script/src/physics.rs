//! Physics for Body2D / Body3D objects, with rapier. The object tree stays the source of
//! truth: before each step, bodies are made, removed or teleported to match their objects;
//! after it, dynamic bodies write their position and velocity back.
//!
//! 2D works in pixels (y down) in the tree and in metres inside rapier (50 px = 1 m).

use gex_core::settings::PhysicsSettings;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};
use gex_core::{ObjectId, ObjectKind, BlueprintTree, Variant};

pub const PIXELS_PER_METRE: f32 = 50.0;

/// Collision layers by name. An object's `layer` names what it is ("player", "enemies"; empty
/// means "default"), and its `mask` what it bumps into (empty means everything). Names get a
/// bit each the first time they're seen (up to 32).
#[derive(Debug)]
pub struct Layers {
    names: std::cell::RefCell<Vec<String>>,
}

impl Default for Layers {
    fn default() -> Self {
        Layers { names: std::cell::RefCell::new(vec!["default".to_string()]) }
    }
}

impl Layers {
    fn bit(&self, name: &str) -> u32 {
        let mut names = self.names.borrow_mut();
        let i = match names.iter().position(|n| n == name) {
            Some(i) => i,
            None if names.len() < 32 => {
                names.push(name.to_string());
                names.len() - 1
            }
            None => 31,
        };
        1 << i
    }

    /// The bits for a list like "player, enemies". Empty: `empty`. "all" / "none" work too.
    pub fn bits(&self, spec: &str, empty: u32) -> u32 {
        let mut out = 0;
        let mut any = false;
        for part in spec.split([',', ' ', ';']).map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()) {
            any = true;
            match part.as_str() {
                "all" | "everything" => out |= u32::MAX,
                "none" | "nothing" => {}
                p => out |= self.bit(p),
            }
        }
        if any {
            out
        } else {
            empty
        }
    }

    /// An object's (what it is, what it collides with).
    pub fn of(&self, tree: &BlueprintTree, id: ObjectId) -> (u32, u32) {
        let n = &tree.objects[id];
        (self.bits(n.text("layer"), 1), self.bits(n.text("mask"), u32::MAX))
    }

    /// Whether two (layer, mask) pairs touch: each has to be in the other's mask.
    pub fn meet(a: (u32, u32), b: (u32, u32)) -> bool {
        a.0 & b.1 != 0 && b.0 & a.1 != 0
    }
}

fn groups2(g: (u32, u32)) -> rapier2d::prelude::InteractionGroups {
    use rapier2d::prelude::*;
    InteractionGroups::new(Group::from_bits_retain(g.0), Group::from_bits_retain(g.1), InteractionTestMode::And)
}
fn groups3(g: (u32, u32)) -> rapier3d::prelude::InteractionGroups {
    use rapier3d::prelude::*;
    InteractionGroups::new(Group::from_bits_retain(g.0), Group::from_bits_retain(g.1), InteractionTestMode::And)
}

/// A static shape that isn't a body of its own (tilemap tiles, solid sprites): world-space 2D box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StaticBox2 {
    pub owner: ObjectId,
    pub center: Vec2,
    pub half: Vec2,
    /// Turned this far (radians; tiles: 0).
    pub angle: f32,
    /// A circle of radius `half.x` instead of a box.
    pub circle: bool,
    /// A ramp tile: the half of the box below its slant, which goes up to the right (1) or
    /// down to the right (-1); 0: the whole box.
    pub ramp: i8,
    /// A one-way platform: solid only to what comes down onto it from above.
    pub one_way: bool,
}

impl StaticBox2 {
    /// A ramp's three corners around its middle (y down), before turning.
    pub fn ramp_corners(&self) -> [Vec2; 3] {
        let h = self.half;
        if self.ramp > 0 {
            [Vec2::new(-h.x, h.y), Vec2::new(h.x, h.y), Vec2::new(h.x, -h.y)]
        } else {
            [Vec2::new(-h.x, -h.y), Vec2::new(-h.x, h.y), Vec2::new(h.x, h.y)]
        }
    }
}

/// A static triangle mesh in world space (Mesh3D objects with collision on): owner, vertices, triangles.
pub type StaticMesh = (ObjectId, Arc<Vec<Vec3>>, Arc<Vec<[u32; 3]>>);

pub struct RayHit {
    pub object: ObjectId,
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

fn num(tree: &BlueprintTree, id: ObjectId, k: &str, d: f64) -> f32 {
    tree.objects[id].num(k, d) as f32
}

/// Everything about a body that, when changed, means building it again.
fn shape_key(tree: &BlueprintTree, id: ObjectId, scale: Vec3, settings: &PhysicsSettings) -> String {
    let n = &tree.objects[id];
    // Rounded: a turned object's scale comes back out of its matrix with noise in the last
    // digits, and that must not count as a new shape (the body would be rebuilt every step).
    let r = |v: f32| (v * 1000.0).round() / 1000.0;
    let (o, ro) = (n.transform.origin, n.transform.origin_rotation);
    let mut s = format!("{:?}|{}|{:?}|{:?}", [r(scale.x), r(scale.y), r(scale.z)], settings.sleeping, [o.x, o.y, o.z], [ro.x, ro.y, ro.z]);
    for k in SHAPE_PROPS {
        s.push_str(&format!("|{:?}", n.props.get(k)));
    }
    s
}

/// shape_key and params_key, kept per body: written out again only when something they're
/// made from is different (compared where it is, as the text would compare), not for every
/// body at every step.
#[derive(Default)]
pub(crate) struct KeyMemo {
    shape: HashMap<ObjectId, (([u32; 3], [u32; 3], [u32; 3], bool), Kept, Rc<str>)>,
    params: HashMap<ObjectId, ((u32, u32, bool), Kept, Rc<str>)>,
}

/// The properties a key was made from, and where they sit among the object's properties
/// (valid while its names are the same: then they're read by place, not looked up by name).
struct Kept {
    values: Vec<Option<Variant>>,
    names_ver: u64,
    places: Vec<Option<usize>>,
}

impl Kept {
    fn of(n: &gex_core::Object, keys: &[&str]) -> Kept {
        let places: Vec<Option<usize>> = keys.iter().map(|k| n.props.place(k)).collect();
        Kept { values: places.iter().map(|i| i.map(|i| n.props.at(i).clone())).collect(), names_ver: n.props.names_ver(), places }
    }

    fn same(&self, n: &gex_core::Object, keys: &[&str]) -> bool {
        if n.props.names_ver() == self.names_ver {
            self.places.iter().zip(&self.values).all(|(i, v)| same_text(i.map(|i| n.props.at(i)), v.as_ref()))
        } else {
            same_props(n, keys, &self.values)
        }
    }
}

const SHAPE_PROPS: [&str; 12] = ["body", "shape", "width", "height", "depth", "radius", "density", "mass", "can_sleep", "layer", "mask", "one_way"];
const PARAM_PROPS: [&str; 11] = ["gravity_scale", "friction", "bounce", "linear_damping", "angular_damping", "ccd", "enabled", "fixed_rotation", "lock_x", "lock_y", "lock_z"];

/// Whether two values write out the same with {:?} (as the keys do).
fn same_text(a: Option<&Variant>, b: Option<&Variant>) -> bool {
    match (a, b) {
        (Some(Variant::Num(x)), Some(Variant::Num(y))) => x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()),
        (Some(x @ (Variant::Text(_) | Variant::Res(_) | Variant::Bool(_) | Variant::Null)), Some(y)) => x == y,
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
        (x, y) => format!("{:?}", x) == format!("{:?}", y),
    }
}

fn same_props(n: &gex_core::Object, keys: &[&str], kept: &[Option<Variant>]) -> bool {
    keys.iter().zip(kept).all(|(k, v)| same_text(n.props.get(k), v.as_ref()))
}

impl KeyMemo {
    fn shape(&mut self, tree: &BlueprintTree, id: ObjectId, scale: Vec3, settings: &PhysicsSettings) -> Rc<str> {
        let n = &tree.objects[id];
        let (o, ro) = (n.transform.origin, n.transform.origin_rotation);
        // (Rounded as shape_key rounds; whole bits compare as the text does: -0 and 0 differ.)
        let r = |v: f32| ((v * 1000.0).round() / 1000.0).to_bits();
        let nan = |v: f32| if v.is_nan() { f32::NAN.to_bits() } else { v.to_bits() };
        let src = ([r(scale.x), r(scale.y), r(scale.z)].map(|b| nan(f32::from_bits(b))), o.to_array().map(nan), ro.to_array().map(nan), settings.sleeping);
        if let Some((s, kept, k)) = self.shape.get(&id) {
            if *s == src && kept.same(n, &SHAPE_PROPS) {
                return k.clone();
            }
        }
        let k: Rc<str> = shape_key(tree, id, scale, settings).into();
        self.shape.insert(id, (src, Kept::of(n, &SHAPE_PROPS), k.clone()));
        k
    }

    fn params(&mut self, tree: &BlueprintTree, id: ObjectId, settings: &PhysicsSettings) -> Rc<str> {
        let n = &tree.objects[id];
        let nan = |v: f32| if v.is_nan() { f32::NAN.to_bits() } else { v.to_bits() };
        let src = (nan(settings.linear_damping), nan(settings.angular_damping), settings.ccd);
        if let Some((s, kept, k)) = self.params.get(&id) {
            if *s == src && kept.same(n, &PARAM_PROPS) {
                return k.clone();
            }
        }
        let k: Rc<str> = params_key(tree, id, settings).into();
        self.params.insert(id, (src, Kept::of(n, &PARAM_PROPS), k.clone()));
        k
    }

    fn forget(&mut self, alive: &HashSet<ObjectId>) {
        if self.shape.len() > alive.len() || self.params.len() > alive.len() {
            self.shape.retain(|k, _| alive.contains(k));
            self.params.retain(|k, _| alive.contains(k));
        }
    }
}

/// The body settings that change in place (no rebuild), as one comparable text.
fn params_key(tree: &BlueprintTree, id: ObjectId, settings: &PhysicsSettings) -> String {
    let n = &tree.objects[id];
    let mut s = format!("{}|{}|{}", settings.linear_damping, settings.angular_damping, settings.ccd);
    for k in PARAM_PROPS {
        s.push_str(&format!("|{:?}", n.props.get(k)));
    }
    s
}

/// A body's own settings, worked out with the project's.
struct BodyParams {
    gravity_scale: f32,
    friction: f32,
    bounce: f32,
    linear_damping: f32,
    angular_damping: f32,
    ccd: bool,
    enabled: bool,
    fixed_rotation: bool,
    lock: [bool; 3],
}

impl BodyParams {
    fn of(tree: &BlueprintTree, id: ObjectId, s: &PhysicsSettings) -> BodyParams {
        let n = &tree.objects[id];
        let b = |k: &str| n.prop(k).is_some_and(|v| v.as_bool());
        BodyParams {
            gravity_scale: num(tree, id, "gravity_scale", 1.0),
            friction: num(tree, id, "friction", 0.5).max(0.0),
            bounce: num(tree, id, "bounce", 0.0).max(0.0),
            linear_damping: num(tree, id, "linear_damping", 0.0).max(0.0) + s.linear_damping,
            angular_damping: num(tree, id, "angular_damping", 0.0).max(0.0) + s.angular_damping,
            ccd: match n.text("ccd") {
                "on" => true,
                "off" => false,
                _ => s.ccd,
            },
            enabled: n.prop("enabled").is_none_or(|v| v.as_bool()),
            fixed_rotation: b("fixed_rotation"),
            lock: [b("lock_x"), b("lock_y"), b("lock_z")],
        }
    }
}

fn can_sleep(tree: &BlueprintTree, id: ObjectId, s: &PhysicsSettings) -> bool {
    s.sleeping && tree.objects[id].prop("can_sleep").is_none_or(|v| v.as_bool())
}

/// A 3D body's spin settings (degrees per second) as an angular velocity (radians).
fn spin3(tree: &BlueprintTree, id: ObjectId) -> Vec3 {
    Vec3::new(num(tree, id, "spin_x", 0.0), num(tree, id, "spin_y", 0.0), num(tree, id, "spin_z", 0.0)) * (std::f32::consts::PI / 180.0)
}

fn parent_matrix(tree: &BlueprintTree, id: ObjectId) -> Mat4 {
    tree.objects[id].parent.map(|p| tree.global_matrix(p)).unwrap_or(Mat4::IDENTITY)
}

// ---------------------------------------------------------------- 2D

mod d2 {
    pub use rapier2d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
    pub use rapier2d::prelude::*;
}

struct Entry2 {
    body: d2::RigidBodyHandle,
    collider: d2::ColliderHandle,
    key: String,
    params: String,
    spin: f32,
    /// Where the object was last seen or put (what a script would have to change to move it).
    pos: Vec2,
    angle: f32,
    vel: Vec2,
    /// Where the body was before the last step: what's shown glides from here to where it is.
    from: (Vec2, f32),
}

pub struct World2 {
    world: d2::PhysicsWorld,
    bodies: HashMap<ObjectId, Entry2>,
    owners: HashMap<d2::ColliderHandle, ObjectId>,
    statics: Vec<d2::ColliderHandle>,
    statics_key: Vec<StaticBox2>,
    controller: d2::KinematicCharacterController,
    /// One-way platforms (bodies and tiles): solid only from above.
    one_way: HashSet<d2::ColliderHandle>,
    /// Bodies' joints (`joint`...): what they were made from, the joint, and the fixed point
    /// in the world one is held by (no `joint_to`).
    joints: HashMap<ObjectId, (String, d2::ImpulseJointHandle, Option<d2::RigidBodyHandle>)>,
    memo: KeyMemo,
}

/// Lets contacts with a one-way platform through unless they push the other thing up out of
/// its top (y grows downward, so "up" is -y in the platform's own frame).
struct OneWay<'a>(&'a HashSet<d2::ColliderHandle>);

impl d2::PhysicsHooks for OneWay<'_> {
    fn modify_solver_contacts(&self, c: &mut d2::ContactModificationContext) {
        // rapier compares the normal in collider1's OWN frame, so the platform's
        // world up (its own -y) is turned into that frame; a turned falling body
        // must not change which side lets it through.
        let (plat, flip) = if self.0.contains(&c.collider1) {
            (c.collider1, 1.0)
        } else if self.0.contains(&c.collider2) {
            (c.collider2, -1.0)
        } else {
            return;
        };
        let up = c.colliders[plat].position().rotation * d2::Vector::new(0.0, -1.0) * flip;
        let local = c.colliders[c.collider1].position().rotation.inverse() * up;
        // (About 45° either way still counts as landing on it.)
        c.update_as_oneway_platform(local, 0.8);
    }
}

fn pose2(tree: &BlueprintTree, id: ObjectId) -> (Vec2, f32, Vec3) {
    let m = tree.global_matrix(id);
    let (scale, rot, pos) = m.to_scale_rotation_translation();
    (pos.truncate(), rot.to_euler(EulerRot::YXZ).2, scale.abs())
}

impl World2 {
    fn new(settings: &PhysicsSettings) -> World2 {
        let world = d2::PhysicsWorld::new();
        let controller = d2::KinematicCharacterController { up: d2::Vector::new(0.0, -1.0), offset: d2::CharacterLength::Absolute(0.01), ..Default::default() };
        let mut w = World2 { world, bodies: HashMap::new(), owners: HashMap::new(), statics: Vec::new(), statics_key: Vec::new(), controller, one_way: HashSet::new(), joints: HashMap::new(), memo: KeyMemo::default() };
        w.configure(settings);
        w
    }

    /// Applies the project's physics settings (cheap; done every step so scripts can change them).
    fn configure(&mut self, s: &PhysicsSettings) {
        self.world.gravity = d2::Vector::new(s.gravity_2d[0], s.gravity_2d[1]) / PIXELS_PER_METRE;
        let ip = &mut self.world.integration_parameters;
        ip.dt = 1.0 / s.tick_rate.clamp(10.0, 480.0);
        ip.num_solver_iterations = s.solver_iterations.max(1) as usize;
        ip.max_ccd_substeps = s.ccd_substeps.max(1) as usize;
        ip.contact_softness.natural_frequency = s.contact_stiffness.max(1.0);
        let c = &mut self.controller;
        c.max_slope_climb_angle = s.max_slope.to_radians();
        c.min_slope_slide_angle = s.max_slope.to_radians();
        c.snap_to_ground = if s.snap_to_ground > 0.0 { Some(d2::CharacterLength::Absolute(s.snap_to_ground)) } else { None };
        c.autostep = if s.step_height > 0.0 {
            Some(d2::CharacterAutostep { max_height: d2::CharacterLength::Absolute(s.step_height), min_width: d2::CharacterLength::Absolute(0.05), include_dynamic_bodies: false })
        } else {
            None
        };
    }

    fn apply_params(&mut self, id: ObjectId, p: &BodyParams) {
        let Some(e) = self.bodies.get(&id) else { return };
        let b = &mut self.world.bodies[e.body];
        b.set_gravity_scale(p.gravity_scale, true);
        b.set_linear_damping(p.linear_damping);
        b.set_angular_damping(p.angular_damping);
        b.enable_ccd(p.ccd);
        b.set_enabled(p.enabled);
        b.lock_rotations(p.fixed_rotation, true);
        b.set_enabled_translations(!p.lock[0], !p.lock[1], true);
        if let Some(c) = self.world.colliders.get_mut(e.collider) {
            c.set_friction(p.friction);
            c.set_restitution(p.bounce);
        }
    }

    fn build(&mut self, tree: &BlueprintTree, id: ObjectId, key: String, layers: &Layers, settings: &PhysicsSettings) {
        let n = &tree.objects[id];
        let (pos, angle, scale) = pose2(tree, id);
        let p = pos / PIXELS_PER_METRE;
        let builder = match n.text("body") {
            "static" => d2::RigidBodyBuilder::fixed(),
            "kinematic" => d2::RigidBodyBuilder::kinematic_position_based(),
            _ => d2::RigidBodyBuilder::dynamic(),
        };
        let vel = Vec2::new(num(tree, id, "vx", 0.0), num(tree, id, "vy", 0.0));
        let mut builder = builder
            .translation(d2::Vector::new(p.x, p.y))
            .rotation(angle)
            .linvel(d2::Vector::new(vel.x, vel.y) / PIXELS_PER_METRE)
            .angvel(num(tree, id, "spin", 0.0).to_radians())
            .can_sleep(can_sleep(tree, id, settings));
        if n.prop("fixed_rotation").is_some_and(|v| v.as_bool()) {
            builder = builder.lock_rotations();
        }
        let (w, h) = (num(tree, id, "width", 32.0) * scale.x / PIXELS_PER_METRE, num(tree, id, "height", 32.0) * scale.y / PIXELS_PER_METRE);
        let r = num(tree, id, "radius", 16.0) * scale.x.max(scale.y) / PIXELS_PER_METRE;
        let col = match n.text("shape") {
            "circle" | "ball" => d2::ColliderBuilder::ball(r),
            "capsule" => d2::ColliderBuilder::capsule_y((h / 2.0 - r).max(0.001), r),
            _ => d2::ColliderBuilder::cuboid(w / 2.0, h / 2.0),
        }
        // The body is at its origin point: its shape's middle is half its box from its
        // top-left corner, and the origin is measured from that corner.
        .position({
            let ro = -n.transform.origin_rotation.z.to_radians();
            let off = (gex_core::render::shape_half(n) - n.transform.origin.truncate()) * scale.truncate() / PIXELS_PER_METRE;
            let off = Vec2::from_angle(ro).rotate(off);
            d2::Pose::new(d2::Vector::new(off.x, off.y), ro)
        })
        .collision_groups(groups2(layers.of(tree, id)));
        let mass = num(tree, id, "mass", 0.0);
        let col = if mass > 0.0 { col.mass(mass) } else { col.density(num(tree, id, "density", 1.0).max(0.001)) };
        let one_way = n.prop("one_way").is_some_and(|v| v.as_bool());
        let col = if one_way { col.active_hooks(d2::ActiveHooks::MODIFY_SOLVER_CONTACTS) } else { col };
        let (body, collider) = self.world.insert(builder, col);
        self.owners.insert(collider, id);
        if one_way {
            self.one_way.insert(collider);
        }
        let spin = num(tree, id, "spin", 0.0);
        self.bodies.insert(id, Entry2 { body, collider, key, params: params_key(tree, id, settings), pos, angle, vel, spin, from: (pos, angle) });
        self.apply_params(id, &BodyParams::of(tree, id, settings));
    }

    fn remove(&mut self, id: ObjectId) {
        if let Some(e) = self.bodies.remove(&id) {
            self.owners.remove(&e.collider);
            self.one_way.remove(&e.collider);
            self.world.remove_body(e.body);
        }
    }

    fn set_statics(&mut self, boxes: &[StaticBox2]) {
        // (Compared as they are: these come every step, and can be thousands of tiles.)
        if boxes == self.statics_key.as_slice() {
            return;
        }
        self.statics_key = boxes.to_vec();
        for c in self.statics.drain(..) {
            self.owners.remove(&c);
            self.one_way.remove(&c);
            self.world.remove_collider(c);
        }
        for b in boxes {
            let shape = if b.ramp != 0 {
                let pts = b.ramp_corners().map(|p| d2::Vector::new(p.x, p.y) / PIXELS_PER_METRE);
                // (A convex polygon, not rapier's triangle: bodies fell through or got pushed
                // out the wrong side of that.)
                d2::ColliderBuilder::convex_hull(&pts).unwrap_or_else(|| d2::ColliderBuilder::cuboid(b.half.x / PIXELS_PER_METRE, b.half.y / PIXELS_PER_METRE))
            } else if b.circle { d2::ColliderBuilder::ball(b.half.x / PIXELS_PER_METRE) } else { d2::ColliderBuilder::cuboid(b.half.x / PIXELS_PER_METRE, b.half.y / PIXELS_PER_METRE) };
            let c = shape
                .translation(d2::Vector::new(b.center.x, b.center.y) / PIXELS_PER_METRE)
                .rotation(b.angle)
                .collision_groups(groups2((1, u32::MAX)))
                .friction(0.5);
            let c = if b.one_way { c.active_hooks(d2::ActiveHooks::MODIFY_SOLVER_CONTACTS) } else { c };
            let h = self.world.insert_collider(c, None);
            if b.one_way {
                self.one_way.insert(h);
            }
            self.owners.insert(h, b.owner);
            self.statics.push(h);
        }
    }

    /// Makes the physics match the tree.
    fn sync(&mut self, tree: &BlueprintTree, ids: &[ObjectId], layers: &Layers, settings: &PhysicsSettings) {
        self.configure(settings);
        let alive: HashSet<ObjectId> = ids.iter().copied().collect();
        let gone: Vec<ObjectId> = self.bodies.keys().filter(|k| !alive.contains(k)).copied().collect();
        for g in gone {
            self.remove(g);
        }
        self.memo.forget(&alive);
        for &id in ids {
            let (pos, angle, scale) = pose2(tree, id);
            let key = self.memo.shape(tree, id, scale, settings);
            if self.bodies.get(&id).is_some_and(|e| *e.key != *key) {
                self.remove(id);
            }
            if !self.bodies.contains_key(&id) {
                self.build(tree, id, key.to_string(), layers, settings);
                continue;
            }
            let params = self.memo.params(tree, id, settings);
            if *self.bodies[&id].params != *params {
                self.apply_params(id, &BodyParams::of(tree, id, settings));
                self.bodies.get_mut(&id).unwrap().params = params.to_string();
            }
            let Some(e) = self.bodies.get(&id) else { continue };
            if pos.distance(e.pos) > 0.01 + pos.length() * 1e-5 || (angle - e.angle).abs() > 1e-4 {
                self.moved_by_script(id, pos, angle);
            }
            let Some(e) = self.bodies.get_mut(&id) else { continue };
            let b = &mut self.world.bodies[e.body];
            let vel = Vec2::new(num(tree, id, "vx", 0.0), num(tree, id, "vy", 0.0));
            if vel.distance(e.vel) > 1e-3 && b.is_dynamic() {
                b.set_linvel(d2::Vector::new(vel.x, vel.y) / PIXELS_PER_METRE, true);
                e.vel = vel;
            }
            let spin = num(tree, id, "spin", 0.0);
            if (spin - e.spin).abs() > 1e-3 + e.spin.abs() * 1e-4 && b.is_dynamic() {
                b.set_angvel(spin.to_radians(), true);
                e.spin = spin;
            }
        }
        self.sync_joints(tree, ids);
    }

    /// Makes, remakes or drops bodies' joints to match their `joint` properties. The joint
    /// point (`joint_x`, `joint_y` from the body's middle, where it is when the joint is made)
    /// is where it's held: a hinge turns around it, a weld holds there, a spring or rope pulls
    /// the body's middle toward it. It's fixed in the world, or to `joint_to`'s body.
    fn sync_joints(&mut self, tree: &BlueprintTree, ids: &[ObjectId]) {
        let mut want: HashMap<ObjectId, String> = HashMap::new();
        for &id in ids {
            let n = &tree.objects[id];
            let kind = n.text("joint");
            if kind.is_empty() || kind == "none" || !self.bodies.contains_key(&id) {
                continue;
            }
            let to = match n.text("joint_to") {
                "" => None,
                path => tree.find_path(Some(id), path).or_else(|| tree.find_named(path)).filter(|t| *t != id && self.bodies.contains_key(t)),
            };
            let mut key = format!("{kind}|{:?}|{:?}|{:?}", self.bodies[&id].body, to.map(|t| self.bodies[&t].body), to);
            for k in ["joint_x", "joint_y", "joint_length", "joint_stiffness", "joint_damping"] {
                key.push_str(&format!("|{:?}", n.props.get(k)));
            }
            want.insert(id, key);
        }
        let stale: Vec<ObjectId> = self.joints.iter().filter(|(id, j)| want.get(id) != Some(&j.0)).map(|(id, _)| *id).collect();
        for id in stale {
            let (_, h, anchor) = self.joints.remove(&id).unwrap();
            self.world.remove_impulse_joint(h);
            if let Some(a) = anchor {
                self.world.remove_body(a);
            }
        }
        for (id, key) in want {
            if self.joints.contains_key(&id) {
                continue;
            }
            let n = &tree.objects[id];
            let e = &self.bodies[&id];
            let b1 = e.body;
            let pose1 = *self.world.bodies[b1].position();
            let mid = self.world.colliders.get(e.collider).and_then(|c| c.position_wrt_parent().map(|p| p.translation)).unwrap_or(d2::Vector::ZERO);
            let off = d2::Vector::new(num(tree, id, "joint_x", 0.0), num(tree, id, "joint_y", 0.0)) / PIXELS_PER_METRE;
            let point = pose1 * (mid + off);
            let to = match n.text("joint_to") {
                "" => None,
                path => tree.find_path(Some(id), path).or_else(|| tree.find_named(path)).filter(|t| *t != id).and_then(|t| self.bodies.get(&t)).map(|t| t.body),
            };
            let (b2, anchor) = match to {
                Some(b) => (b, None),
                None => {
                    let a = self.world.insert_body(d2::RigidBodyBuilder::fixed().translation(point));
                    (a, Some(a))
                }
            };
            let pose2 = *self.world.bodies[b2].position();
            let (a1, a2) = (pose1.inverse() * point, pose2.inverse() * point);
            let len = num(tree, id, "joint_length", 0.0) / PIXELS_PER_METRE;
            let len = if len > 0.0 { len } else { off.length() };
            let handle = match n.text("joint") {
                "spring" => self.world.insert_impulse_joint(b1, b2, d2::SpringJointBuilder::new(len, num(tree, id, "joint_stiffness", 20.0), num(tree, id, "joint_damping", 0.5)).local_anchor1(mid).local_anchor2(a2)),
                "rope" => self.world.insert_impulse_joint(b1, b2, d2::RopeJointBuilder::new(len).local_anchor1(mid).local_anchor2(a2)),
                "weld" => {
                    let turn = pose1.rotation.angle() - pose2.rotation.angle();
                    self.world.insert_impulse_joint(b1, b2, d2::FixedJointBuilder::new().local_frame1(d2::Pose::new(a1, 0.0)).local_frame2(d2::Pose::new(a2, turn)).contacts_enabled(false))
                }
                _ => self.world.insert_impulse_joint(b1, b2, d2::RevoluteJointBuilder::new().local_anchor1(a1).local_anchor2(a2).contacts_enabled(false)),
            };
            self.joints.insert(id, (key, handle, anchor));
        }
    }

    /// A script (or the editor) changed a body's object. A dynamic body nudged a short way is
    /// pushed there, stopping and sliding at what's in the way, so walking it into a wall
    /// doesn't put it through the wall; a jump further than its own size is a teleport.
    fn moved_by_script(&mut self, id: ObjectId, pos: Vec2, angle: f32) {
        let Some(e) = self.bodies.get(&id) else { return };
        let (body, collider, seen, seen_angle) = (e.body, e.collider, e.pos, e.angle);
        let b = &self.world.bodies[body];
        let cur = *b.position();
        let (kinematic, dynamic) = (b.is_kinematic(), b.is_dynamic());
        let delta = (pos - seen) / PIXELS_PER_METRE;
        let size = self.world.colliders.get(collider).map(|c| c.compute_aabb().extents().length()).unwrap_or(1.0);
        let turned = cur.rotation.angle() + (angle - seen_angle);
        let mut new_pose = d2::Pose::new(d2::Vector::new(pos.x, pos.y) / PIXELS_PER_METRE, angle);
        let mut nudged = false;
        if dynamic && delta.length() <= size {
            if let Some(col) = self.world.colliders.get(collider) {
                let filter = d2::QueryFilter::default().exclude_rigid_body(body).exclude_sensors().groups(col.collision_groups());
                let qp = self.world.query_pipeline_with_filter(filter);
                let plain = d2::KinematicCharacterController {
                    offset: d2::CharacterLength::Absolute(0.01),
                    snap_to_ground: None,
                    autostep: None,
                    max_slope_climb_angle: std::f32::consts::PI,
                    min_slope_slide_angle: std::f32::consts::PI,
                    ..Default::default()
                };
                let m = plain.move_shape(self.world.integration_parameters.dt, &qp, col.shape(), &cur, d2::Vector::new(delta.x, delta.y), |_| {});
                new_pose = d2::Pose::new(cur.translation + m.translation, turned);
                nudged = true;
            }
        }
        let b = &mut self.world.bodies[body];
        if kinematic {
            b.set_next_kinematic_position(new_pose);
        } else {
            b.set_position(new_pose, true);
        }
        let e = self.bodies.get_mut(&id).unwrap();
        let moved = Vec2::new(new_pose.translation.x - cur.translation.x, new_pose.translation.y - cur.translation.y) * PIXELS_PER_METRE;
        e.from = if nudged { (e.from.0 + moved, e.from.1 + (angle - seen_angle)) } else { (pos, angle) };
        e.pos = pos;
        e.angle = angle;
    }

    /// Puts a body's object where the body is (world pixels, radians).
    fn place(tree: &mut BlueprintTree, id: ObjectId, pos: Vec2, angle: f32) {
        let pm = parent_matrix(tree, id);
        let local = pm.inverse().transform_point3(pos.extend(0.0));
        let parent_angle = pm.to_scale_rotation_translation().1.to_euler(EulerRot::YXZ).2;
        let n = &mut tree.objects[id];
        n.transform.position.x = local.x;
        n.transform.position.y = local.y;
        // (The body turns with the origin's own turn; the object's rotation is without it.)
        n.transform.rotation.z = (angle - parent_angle).to_degrees() - n.transform.origin_rotation.z;
    }

    fn body_pose(b: &d2::RigidBody) -> (Vec2, f32) {
        let t = b.translation() * PIXELS_PER_METRE;
        (Vec2::new(t.x, t.y), b.rotation().angle())
    }

    fn step(&mut self, tree: &mut BlueprintTree) {
        for e in self.bodies.values_mut() {
            e.from = Self::body_pose(&self.world.bodies[e.body]);
        }
        if self.one_way.is_empty() {
            self.world.step();
        } else {
            self.world.step_with_events(&OneWay(&self.one_way), &());
        }
        let floor: HashSet<ObjectId> = self.floor_contacts();
        for (id, e) in self.bodies.iter_mut() {
            let b = &self.world.bodies[e.body];
            if !b.is_dynamic() {
                continue;
            }
            let (pos, angle) = Self::body_pose(b);
            let v = b.linvel() * PIXELS_PER_METRE;
            Self::place(tree, *id, pos, angle);
            let n = &mut tree.objects[*id];
            n.props.insert("vx".into(), Variant::Num(v.x as f64));
            n.props.insert("vy".into(), Variant::Num(v.y as f64));
            let spin = b.angvel().to_degrees();
            n.props.insert("spin".into(), Variant::Num(spin as f64));
            n.props.insert("on_floor".into(), Variant::Bool(floor.contains(id)));
            e.pos = pos;
            e.angle = angle;
            e.vel = Vec2::new(v.x, v.y);
            e.spin = spin;
        }
    }

    /// Between physics steps: shows each moving body part of the way (`alpha`, 0..1) from
    /// where it was before the last step to where it is, so motion is smooth at any frame rate.
    fn present(&mut self, tree: &mut BlueprintTree, alpha: f32) {
        for (id, e) in self.bodies.iter_mut() {
            let b = &self.world.bodies[e.body];
            if !b.is_dynamic() || b.is_sleeping() || !tree.contains(*id) {
                continue;
            }
            let (pos, angle) = Self::body_pose(b);
            let mut turn = (angle - e.from.1) % std::f32::consts::TAU;
            if turn.abs() > std::f32::consts::PI {
                turn -= std::f32::consts::TAU * turn.signum();
            }
            let (p, a) = (e.from.0.lerp(pos, alpha), e.from.1 + turn * alpha);
            Self::place(tree, *id, p, a);
            e.pos = p;
            e.angle = a;
        }
    }

    /// Bodies resting on something (a contact whose normal points against gravity).
    fn floor_contacts(&self) -> HashSet<ObjectId> {
        let g = Vec2::new(self.world.gravity.x, self.world.gravity.y).normalize_or(Vec2::Y);
        let mut out = HashSet::new();
        for pair in self.world.contact_pairs() {
            if !pair.has_any_active_contact() {
                continue;
            }
            for m in pair.manifolds() {
                if m.points.is_empty() {
                    continue;
                }
                let n = Vec2::new(m.data.normal.x, m.data.normal.y);
                // The normal points from collider1 to collider2.
                if n.dot(g) > 0.6 {
                    if let Some(id) = self.owners.get(&pair.collider1) {
                        out.insert(*id);
                    }
                } else if n.dot(g) < -0.6 {
                    if let Some(id) = self.owners.get(&pair.collider2) {
                        out.insert(*id);
                    }
                }
            }
        }
        out
    }

    fn touching(&self, out: &mut Vec<(ObjectId, ObjectId)>) {
        for pair in self.world.contact_pairs() {
            if pair.has_any_active_contact() {
                if let (Some(a), Some(b)) = (self.owners.get(&pair.collider1), self.owners.get(&pair.collider2)) {
                    if a != b {
                        out.push((*a, *b));
                    }
                }
            }
        }
    }

    /// Moves a kinematic body, sliding along what it hits. Gives the new world position
    /// and whether it ended up on the floor.
    fn move_body(&mut self, id: ObjectId, delta: Vec2) -> Option<(Vec2, bool)> {
        let e = self.bodies.get_mut(&id)?;
        let col = self.world.colliders.get(e.collider)?;
        let d = d2::Vector::new(delta.x, delta.y) / PIXELS_PER_METRE;
        // From where earlier MOVEs since the last physics step take it (the body itself only
        // gets there in that step), so every MOVE counts.
        let b = &self.world.bodies[e.body];
        let pose = if b.is_kinematic() { *b.next_position() } else { *b.position() };
        // One-way platforms only stop it coming down onto them from above.
        let feet = col.shape().compute_aabb(&pose).maxs.y;
        let one_way = &self.one_way;
        let from_above = |h: d2::ColliderHandle, c: &d2::Collider| !one_way.contains(&h) || (d.y >= 0.0 && feet <= c.compute_aabb().mins.y + 0.02);
        let filter = d2::QueryFilter::default().exclude_rigid_body(e.body).exclude_sensors().groups(col.collision_groups()).predicate(&from_above);
        let qp = self.world.query_pipeline_with_filter(filter);
        let mut hits = Vec::new();
        let m = self.controller.move_shape(self.world.integration_parameters.dt, &qp, col.shape(), &pose, d, |c| hits.push(c));
        // What it walked into gets pushed (a crate slides instead of acting like a wall).
        if !hits.is_empty() {
            let (shape, mass, dt) = (col.shared_shape().clone(), col.mass().max(1.0), self.world.integration_parameters.dt);
            let filter = d2::QueryFilter::default().exclude_rigid_body(e.body).exclude_sensors();
            let w = &mut self.world;
            let mut qm = w.broad_phase.as_query_pipeline_mut(w.narrow_phase.query_dispatcher(), &mut w.bodies, &mut w.colliders, filter);
            self.controller.solve_character_collision_impulses(dt, &mut qm, &*shape, mass, &hits);
        }
        let new_t = pose.translation + m.translation;
        let new_pose = d2::Pose::new(new_t, pose.rotation.angle());
        let b = &mut self.world.bodies[e.body];
        if b.is_kinematic() {
            b.set_next_kinematic_position(new_pose);
        } else {
            b.set_position(new_pose, true);
        }
        let p = Vec2::new(new_t.x, new_t.y) * PIXELS_PER_METRE;
        e.pos = p;
        Some((p, m.grounded))
    }

    fn impulse(&mut self, id: ObjectId, v: Vec2) {
        if let Some(e) = self.bodies.get(&id) {
            let b = &mut self.world.bodies[e.body];
            let m = b.mass();
            b.apply_impulse(d2::Vector::new(v.x, v.y) / PIXELS_PER_METRE * m, true);
        }
    }

    fn raycast(&self, from: Vec2, dir: Vec2, max: f32, ignore: Option<ObjectId>, mask: u32) -> Option<RayHit> {
        let dir = dir.normalize_or_zero();
        if dir == Vec2::ZERO {
            return None;
        }
        let ray = d2::Ray::new(d2::Vector::new(from.x, from.y) / PIXELS_PER_METRE, d2::Vector::new(dir.x, dir.y));
        let mut filter = d2::QueryFilter::default().exclude_sensors().groups(groups2((u32::MAX, mask)));
        if let Some(e) = ignore.and_then(|i| self.bodies.get(&i)) {
            filter = filter.exclude_rigid_body(e.body);
        }
        let (h, hit) = self.world.cast_ray_and_get_normal(&ray, max / PIXELS_PER_METRE, true, filter)?;
        let p = ray.point_at(hit.time_of_impact) * PIXELS_PER_METRE;
        Some(RayHit {
            object: *self.owners.get(&h)?,
            point: Vec3::new(p.x, p.y, 0.0),
            normal: Vec3::new(hit.normal.x, hit.normal.y, 0.0),
            distance: hit.time_of_impact * PIXELS_PER_METRE,
        })
    }
}

// ---------------------------------------------------------------- 3D

mod d3 {
    pub use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
    pub use rapier3d::prelude::*;
}

struct Entry3 {
    body: d3::RigidBodyHandle,
    collider: d3::ColliderHandle,
    key: String,
    params: String,
    spin: Vec3,
    /// Where the object was last seen or put (what a script would have to change to move it).
    pos: Vec3,
    rot: Quat,
    vel: Vec3,
    /// Where the body was before the last step: what's shown glides from here to where it is.
    from: (Vec3, Quat),
}

/// A skinned model gone limp: a body per bone, held together at the joints.
struct Ragdoll {
    /// For each joint: the body it follows, and where the joint sits on that body.
    follow: Vec<(d3::RigidBodyHandle, Mat4)>,
    bodies: Vec<d3::RigidBodyHandle>,
    inverse_bind: Vec<Mat4>,
}

pub struct World3 {
    ragdolls: HashMap<ObjectId, Ragdoll>,
    /// Static triangle meshes by object: which vertex list they were made from, and the collider.
    static_meshes: HashMap<ObjectId, (usize, d3::ColliderHandle)>,
    world: d3::PhysicsWorld,
    bodies: HashMap<ObjectId, Entry3>,
    owners: HashMap<d3::ColliderHandle, ObjectId>,
    statics: Vec<d3::ColliderHandle>,
    statics_key: Vec<StaticBox3>,
    controller: d3::KinematicCharacterController,
    /// Bodies' joints, as in 2D.
    joints: HashMap<ObjectId, (String, d3::ImpulseJointHandle, Option<d3::RigidBodyHandle>)>,
    memo: KeyMemo,
}

fn pose3(tree: &BlueprintTree, id: ObjectId) -> (Vec3, Quat, Vec3) {
    let (s, r, t) = tree.global_matrix(id).to_scale_rotation_translation();
    (t, r, s.abs())
}

/// A static mesh-less box for 3D (map brushes and the like).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StaticBox3 {
    pub owner: ObjectId,
    pub center: Vec3,
    pub half: Vec3,
}

impl World3 {
    fn new(settings: &PhysicsSettings) -> World3 {
        let world = d3::PhysicsWorld::new();
        let controller = d3::KinematicCharacterController { offset: d3::CharacterLength::Absolute(0.01), ..Default::default() };
        let mut w = World3 { ragdolls: HashMap::new(), static_meshes: HashMap::new(), world, bodies: HashMap::new(), owners: HashMap::new(), statics: Vec::new(), statics_key: Vec::new(), controller, joints: HashMap::new(), memo: KeyMemo::default() };
        w.configure(settings);
        w
    }

    fn configure(&mut self, s: &PhysicsSettings) {
        self.world.gravity = d3::Vector::new(s.gravity_3d[0], s.gravity_3d[1], s.gravity_3d[2]);
        let ip = &mut self.world.integration_parameters;
        ip.dt = 1.0 / s.tick_rate.clamp(10.0, 480.0);
        ip.num_solver_iterations = s.solver_iterations.max(1) as usize;
        ip.max_ccd_substeps = s.ccd_substeps.max(1) as usize;
        let c = &mut self.controller;
        c.max_slope_climb_angle = s.max_slope.to_radians();
        c.min_slope_slide_angle = s.max_slope.to_radians();
        c.snap_to_ground = if s.snap_to_ground > 0.0 { Some(d3::CharacterLength::Absolute(s.snap_to_ground)) } else { None };
        c.autostep = if s.step_height > 0.0 {
            Some(d3::CharacterAutostep { max_height: d3::CharacterLength::Absolute(s.step_height), min_width: d3::CharacterLength::Absolute(0.05), include_dynamic_bodies: false })
        } else {
            None
        };
    }

    fn apply_params(&mut self, id: ObjectId, p: &BodyParams) {
        let Some(e) = self.bodies.get(&id) else { return };
        let b = &mut self.world.bodies[e.body];
        b.set_gravity_scale(p.gravity_scale, true);
        b.set_linear_damping(p.linear_damping);
        b.set_angular_damping(p.angular_damping);
        b.enable_ccd(p.ccd);
        b.set_enabled(p.enabled);
        b.lock_rotations(p.fixed_rotation, true);
        b.set_enabled_translations(!p.lock[0], !p.lock[1], !p.lock[2], true);
        if let Some(c) = self.world.colliders.get_mut(e.collider) {
            c.set_friction(p.friction);
            c.set_restitution(p.bounce);
        }
    }

    fn build(&mut self, tree: &BlueprintTree, id: ObjectId, key: String, layers: &Layers, hulls: &HashMap<ObjectId, (String, Arc<Vec<Vec3>>)>, settings: &PhysicsSettings) {
        let n = &tree.objects[id];
        let (pos, rot, scale) = pose3(tree, id);
        let builder = match n.text("body") {
            "static" => d3::RigidBodyBuilder::fixed(),
            "kinematic" => d3::RigidBodyBuilder::kinematic_position_based(),
            _ => d3::RigidBodyBuilder::dynamic(),
        };
        let vel = Vec3::new(num(tree, id, "vx", 0.0), num(tree, id, "vy", 0.0), num(tree, id, "vz", 0.0));
        let mut builder = builder
            .pose(d3::Pose::from_parts(pos, rot))
            .linvel(vel)
            .angvel(spin3(tree, id))
            .can_sleep(can_sleep(tree, id, settings));
        if n.prop("fixed_rotation").is_some_and(|v| v.as_bool()) {
            builder = builder.lock_rotations();
        }
        let half = Vec3::new(num(tree, id, "width", 1.0), num(tree, id, "height", 1.0), num(tree, id, "depth", 1.0)) * scale / 2.0;
        let r = num(tree, id, "radius", 0.5) * scale.max_element();
        let col = match n.text("shape") {
            "sphere" | "ball" => d3::ColliderBuilder::ball(r),
            "capsule" => d3::ColliderBuilder::capsule_y((half.y - r).max(0.001), r),
            "hull" | "model" => {
                let pts: Vec<Vec3> = hulls.get(&id).map(|h| h.1.iter().map(|p| *p * scale).collect()).unwrap_or_default();
                d3::ColliderBuilder::convex_hull(&pts).unwrap_or_else(|| d3::ColliderBuilder::cuboid(half.x, half.y, half.z))
            }
            _ => d3::ColliderBuilder::cuboid(half.x, half.y, half.z),
        }
        // Its shape sits with its origin point at the body (3D shapes are measured from their middle).
        .position({
            let ro = n.transform.origin_quat().inverse();
            d3::Pose::from_parts(ro * (-n.transform.origin * scale), ro)
        })
        .collision_groups(groups3(layers.of(tree, id)));
        let mass = num(tree, id, "mass", 0.0);
        let col = if mass > 0.0 { col.mass(mass) } else { col.density(num(tree, id, "density", 1.0).max(0.001)) };
        let (body, collider) = self.world.insert(builder, col);
        self.owners.insert(collider, id);
        self.bodies.insert(id, Entry3 { body, collider, key, params: params_key(tree, id, settings), pos, rot, vel, spin: spin3(tree, id), from: (pos, rot) });
        self.apply_params(id, &BodyParams::of(tree, id, settings));
    }

    fn remove(&mut self, id: ObjectId) {
        if let Some(e) = self.bodies.remove(&id) {
            self.owners.remove(&e.collider);
            self.world.remove_body(e.body);
        }
    }

    fn set_statics(&mut self, boxes: &[StaticBox3], meshes: &[StaticMesh]) {
        if boxes != self.statics_key.as_slice() {
            self.statics_key = boxes.to_vec();
            for c in self.statics.drain(..) {
                self.owners.remove(&c);
                self.world.remove_collider(c);
            }
            for b in boxes {
                let c = d3::ColliderBuilder::cuboid(b.half.x, b.half.y, b.half.z).translation(b.center).collision_groups(groups3((1, u32::MAX)));
                let h = self.world.insert_collider(c, None);
                self.owners.insert(h, b.owner);
                self.statics.push(h);
            }
        }
        // Meshes one by one, so a moving door doesn't rebuild the whole map.
        let live: HashSet<ObjectId> = meshes.iter().map(|m| m.0).collect();
        let gone: Vec<ObjectId> = self.static_meshes.keys().filter(|k| !live.contains(k)).copied().collect();
        for g in gone {
            if let Some((_, h)) = self.static_meshes.remove(&g) {
                self.owners.remove(&h);
                self.world.remove_collider(h);
            }
        }
        for (owner, v, i) in meshes {
            let ptr = Arc::as_ptr(v) as usize;
            if self.static_meshes.get(owner).is_some_and(|(p, _)| *p == ptr) {
                continue;
            }
            if let Some((_, h)) = self.static_meshes.remove(owner) {
                self.owners.remove(&h);
                self.world.remove_collider(h);
            }
            if let Ok(c) = d3::ColliderBuilder::trimesh(v.to_vec(), i.to_vec()) {
                let h = self.world.insert_collider(c.collision_groups(groups3((1, u32::MAX))), None);
                self.owners.insert(h, *owner);
                self.static_meshes.insert(*owner, (ptr, h));
            }
        }
    }

    fn sync(&mut self, tree: &BlueprintTree, ids: &[ObjectId], layers: &Layers, hulls: &HashMap<ObjectId, (String, Arc<Vec<Vec3>>)>, settings: &PhysicsSettings) {
        self.configure(settings);
        let alive: HashSet<ObjectId> = ids.iter().copied().collect();
        let gone: Vec<ObjectId> = self.bodies.keys().filter(|k| !alive.contains(k)).copied().collect();
        for g in gone {
            self.remove(g);
        }
        self.memo.forget(&alive);
        for &id in ids {
            let (pos, rot, scale) = pose3(tree, id);
            let base = self.memo.shape(tree, id, scale, settings);
            let hull = hulls.get(&id).map_or("", |h| h.0.as_str());
            if self.bodies.get(&id).is_some_and(|e| e.key.len() != base.len() + hull.len() || !e.key.starts_with(&*base) || !e.key.ends_with(hull)) {
                self.remove(id);
            }
            if !self.bodies.contains_key(&id) {
                self.build(tree, id, format!("{}{}", base, hull), layers, hulls, settings);
                continue;
            }
            let params = self.memo.params(tree, id, settings);
            if *self.bodies[&id].params != *params {
                self.apply_params(id, &BodyParams::of(tree, id, settings));
                self.bodies.get_mut(&id).unwrap().params = params.to_string();
            }
            let Some(e) = self.bodies.get(&id) else { continue };
            if pos.distance(e.pos) > 2e-4 + pos.length() * 1e-5 || rot.angle_between(e.rot) > 2e-3 {
                self.moved_by_script(id, pos, rot);
            }
            let Some(e) = self.bodies.get_mut(&id) else { continue };
            let b = &mut self.world.bodies[e.body];
            let vel = Vec3::new(num(tree, id, "vx", 0.0), num(tree, id, "vy", 0.0), num(tree, id, "vz", 0.0));
            if vel.distance(e.vel) > 1e-4 + e.vel.length() * 1e-5 && b.is_dynamic() {
                b.set_linvel(vel, true);
                e.vel = vel;
            }
            let spin = spin3(tree, id);
            if spin.distance(e.spin) > 1e-3 + e.spin.length() * 1e-4 && b.is_dynamic() {
                b.set_angvel(spin, true);
                e.spin = spin;
            }
        }
        self.sync_joints(tree, ids);
    }

    /// Bodies' joints, as in 2D (World2::sync_joints), in metres; a hinge turns around
    /// `joint_axis` (the body's own x, y or z) and a ball turns every way around the point.
    fn sync_joints(&mut self, tree: &BlueprintTree, ids: &[ObjectId]) {
        let target = |id: ObjectId, bodies: &HashMap<ObjectId, Entry3>| match tree.objects[id].text("joint_to") {
            "" => None,
            path => tree.find_path(Some(id), path).or_else(|| tree.find_named(path)).filter(|t| *t != id && bodies.contains_key(t)),
        };
        let mut want: HashMap<ObjectId, String> = HashMap::new();
        for &id in ids {
            let n = &tree.objects[id];
            let kind = n.text("joint");
            if kind.is_empty() || kind == "none" || !self.bodies.contains_key(&id) {
                continue;
            }
            let to = target(id, &self.bodies);
            let mut key = format!("{kind}|{:?}|{:?}|{:?}", self.bodies[&id].body, to.map(|t| self.bodies[&t].body), to);
            for k in ["joint_x", "joint_y", "joint_z", "joint_axis", "joint_length", "joint_stiffness", "joint_damping"] {
                key.push_str(&format!("|{:?}", n.props.get(k)));
            }
            want.insert(id, key);
        }
        let stale: Vec<ObjectId> = self.joints.iter().filter(|(id, j)| want.get(id) != Some(&j.0)).map(|(id, _)| *id).collect();
        for id in stale {
            let (_, h, anchor) = self.joints.remove(&id).unwrap();
            self.world.remove_impulse_joint(h);
            if let Some(a) = anchor {
                self.world.remove_body(a);
            }
        }
        for (id, key) in want {
            if self.joints.contains_key(&id) {
                continue;
            }
            let n = &tree.objects[id];
            let e = &self.bodies[&id];
            let b1 = e.body;
            let pose1 = *self.world.bodies[b1].position();
            let mid = self.world.colliders.get(e.collider).and_then(|c| c.position_wrt_parent().map(|p| p.translation)).unwrap_or(Vec3::ZERO);
            let off = Vec3::new(num(tree, id, "joint_x", 0.0), num(tree, id, "joint_y", 0.0), num(tree, id, "joint_z", 0.0));
            let point = pose1 * (mid + off);
            let (b2, anchor) = match target(id, &self.bodies) {
                Some(t) => (self.bodies[&t].body, None),
                None => {
                    let a = self.world.insert_body(d3::RigidBodyBuilder::fixed().translation(point));
                    (a, Some(a))
                }
            };
            let pose2 = *self.world.bodies[b2].position();
            let (a1, a2) = (pose1.inverse() * point, pose2.inverse() * point);
            let len = num(tree, id, "joint_length", 0.0);
            let len = if len > 0.0 { len } else { off.length() };
            let joint: d3::GenericJoint = match n.text("joint") {
                "spring" => d3::SpringJointBuilder::new(len, num(tree, id, "joint_stiffness", 20.0), num(tree, id, "joint_damping", 0.5)).local_anchor1(mid).local_anchor2(a2).into(),
                "rope" => d3::RopeJointBuilder::new(len).local_anchor1(mid).local_anchor2(a2).into(),
                "ball" => d3::SphericalJointBuilder::new().local_anchor1(a1).local_anchor2(a2).contacts_enabled(false).into(),
                "weld" => {
                    let turn = pose2.rotation.inverse() * pose1.rotation;
                    d3::FixedJointBuilder::new().local_frame1(d3::Pose::from_parts(a1, Quat::IDENTITY)).local_frame2(d3::Pose::from_parts(a2, turn)).contacts_enabled(false).into()
                }
                _ => {
                    let axis = match n.text("joint_axis") {
                        "x" => Vec3::X,
                        "z" => Vec3::Z,
                        _ => Vec3::Y,
                    };
                    let world_axis = pose1.rotation * axis;
                    d3::GenericJointBuilder::new(d3::JointAxesMask::LOCKED_REVOLUTE_AXES)
                        .local_anchor1(a1)
                        .local_anchor2(a2)
                        .local_axis1(axis)
                        .local_axis2(pose2.rotation.inverse() * world_axis)
                        .contacts_enabled(false)
                        .build()
                }
            };
            let handle = self.world.insert_impulse_joint(b1, b2, joint);
            self.joints.insert(id, (key, handle, anchor));
        }
    }

    /// A script (or the editor) changed a body's object: see the 2D one.
    fn moved_by_script(&mut self, id: ObjectId, pos: Vec3, rot: Quat) {
        let Some(e) = self.bodies.get(&id) else { return };
        let (body, collider, seen, seen_rot) = (e.body, e.collider, e.pos, e.rot);
        let b = &self.world.bodies[body];
        let cur = *b.position();
        let (kinematic, dynamic) = (b.is_kinematic(), b.is_dynamic());
        let delta = pos - seen;
        let size = self.world.colliders.get(collider).map(|c| c.compute_aabb().extents().length()).unwrap_or(1.0);
        let turned = (rot * seen_rot.inverse() * cur.rotation).normalize();
        let mut new_pose = d3::Pose::from_parts(pos, rot);
        let mut nudged = false;
        if dynamic && delta.length() <= size {
            if let Some(col) = self.world.colliders.get(collider) {
                let filter = d3::QueryFilter::default().exclude_rigid_body(body).exclude_sensors().groups(col.collision_groups());
                let qp = self.world.query_pipeline_with_filter(filter);
                let plain = d3::KinematicCharacterController {
                    offset: d3::CharacterLength::Absolute(0.01),
                    snap_to_ground: None,
                    autostep: None,
                    max_slope_climb_angle: std::f32::consts::PI,
                    min_slope_slide_angle: std::f32::consts::PI,
                    ..Default::default()
                };
                let m = plain.move_shape(self.world.integration_parameters.dt, &qp, col.shape(), &cur, delta, |_| {});
                new_pose = d3::Pose::from_parts(cur.translation + m.translation, turned);
                nudged = true;
            }
        }
        let b = &mut self.world.bodies[body];
        if kinematic {
            b.set_next_kinematic_position(new_pose);
        } else {
            b.set_position(new_pose, true);
        }
        let e = self.bodies.get_mut(&id).unwrap();
        let moved = new_pose.translation - cur.translation;
        e.from = if nudged { (e.from.0 + moved, (rot * seen_rot.inverse() * e.from.1).normalize()) } else { (pos, rot) };
        e.pos = pos;
        e.rot = rot;
    }

    /// Puts a body's object where the body is (world space).
    fn place(tree: &mut BlueprintTree, id: ObjectId, pos: Vec3, rot: Quat) {
        let pm = parent_matrix(tree, id);
        let local = pm.inverse() * Mat4::from_rotation_translation(rot, pos);
        let (_, lr, lt) = local.to_scale_rotation_translation();
        let n = &mut tree.objects[id];
        let lr = lr * n.transform.origin_quat().inverse();
        let (y, x, z) = lr.to_euler(EulerRot::YXZ);
        n.transform.position = lt;
        n.transform.rotation = Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees());
    }

    fn step(&mut self, tree: &mut BlueprintTree) {
        for e in self.bodies.values_mut() {
            let b = &self.world.bodies[e.body];
            e.from = (b.translation(), *b.rotation());
        }
        self.world.step();
        let floor = self.floor_contacts();
        for (id, e) in self.bodies.iter_mut() {
            let b = &self.world.bodies[e.body];
            if !b.is_dynamic() {
                continue;
            }
            let pos = b.translation();
            let rot = *b.rotation();
            let v = b.linvel();
            Self::place(tree, *id, pos, rot);
            let n = &mut tree.objects[*id];
            n.props.insert("vx".into(), Variant::Num(v.x as f64));
            n.props.insert("vy".into(), Variant::Num(v.y as f64));
            n.props.insert("vz".into(), Variant::Num(v.z as f64));
            let w = b.angvel();
            for (k, a) in [("spin_x", w.x), ("spin_y", w.y), ("spin_z", w.z)] {
                n.props.insert(k.into(), Variant::Num(a.to_degrees() as f64));
            }
            n.props.insert("on_floor".into(), Variant::Bool(floor.contains(id)));
            // What the object now says (after the trip through degrees), so only a real
            // change by a script counts as one.
            let (p, r, _) = pose3(tree, *id);
            e.pos = p;
            e.rot = r;
            e.vel = v;
            e.spin = w;
        }
    }

    /// Between physics steps: see the 2D one.
    fn present(&mut self, tree: &mut BlueprintTree, alpha: f32) {
        for (id, e) in self.bodies.iter_mut() {
            let b = &self.world.bodies[e.body];
            if !b.is_dynamic() || b.is_sleeping() || !tree.contains(*id) {
                continue;
            }
            Self::place(tree, *id, e.from.0.lerp(b.translation(), alpha), e.from.1.slerp(*b.rotation(), alpha));
            let (p, r, _) = pose3(tree, *id);
            e.pos = p;
            e.rot = r;
        }
    }

    /// Turns a posed skeleton into physics bodies. `joints` are each joint's world transform
    /// now, `parents` the skeleton's parent links, `inverse_bind` its bind matrices.
    fn make_ragdoll(&mut self, id: ObjectId, joints: &[Mat4], parents: &[Option<usize>], inverse_bind: &[Mat4], groups: (u32, u32), velocity: Vec3) {
        self.remove_ragdoll(id);
        let n = joints.len();
        let pos: Vec<Vec3> = joints.iter().map(|m| m.w_axis.truncate()).collect();
        let mut children = vec![Vec::new(); n];
        for (i, p) in parents.iter().enumerate() {
            if let Some(p) = p.filter(|p| *p < n) {
                children[p].push(i);
            }
        }
        // A bone gets a body when it reaches far enough to its child; tiny ones ride along.
        let mut body_of: Vec<Option<d3::RigidBodyHandle>> = vec![None; n];
        let mut bodies = Vec::new();
        let mut body_pose: HashMap<d3::RigidBodyHandle, Mat4> = HashMap::new();
        for i in 0..n {
            // The farthest child sets the bone's length and direction.
            let tip = children[i].iter().map(|c| pos[*c]).max_by(|a, b| a.distance(pos[i]).total_cmp(&b.distance(pos[i])));
            let Some(tip) = tip else { continue };
            let len = tip.distance(pos[i]);
            if len < 0.05 {
                continue;
            }
            let dir = (tip - pos[i]) / len;
            let rot = Quat::from_rotation_arc(Vec3::Y, dir);
            let centre = (pos[i] + tip) * 0.5;
            let r = (len * 0.22).clamp(0.025, 0.12);
            let half = (len * 0.5 - r).max(0.01);
            let body = d3::RigidBodyBuilder::dynamic().pose(d3::Pose::from_parts(centre, rot)).linvel(velocity).linear_damping(0.1).angular_damping(0.6);
            let col = d3::ColliderBuilder::capsule_y(half, r).density(900.0).friction(0.7).collision_groups(groups3(groups));
            let (h, c) = self.world.insert(body, col);
            self.owners.insert(c, id);
            body_of[i] = Some(h);
            bodies.push(h);
            body_pose.insert(h, Mat4::from_rotation_translation(rot, centre));
        }
        if bodies.is_empty() {
            return;
        }
        // Which body each joint follows: its own, else its nearest ancestor's (else the first).
        let mut follow_body = vec![bodies[0]; n];
        for i in 0..n {
            let mut k = Some(i);
            while let Some(j) = k {
                if let Some(b) = body_of[j] {
                    follow_body[i] = b;
                    break;
                }
                k = parents[j];
            }
            if k.is_none() {
                // A root without a body: the nearest child body.
                if let Some(b) = children[i].iter().find_map(|c| body_of[*c]) {
                    follow_body[i] = b;
                }
            }
        }
        // Ball joints where a bone's body meets its parent's.
        for i in 0..n {
            let Some(b) = body_of[i] else { continue };
            let mut k = parents[i];
            let parent_body = loop {
                match k {
                    Some(j) if body_of[j].is_some() => break body_of[j],
                    Some(j) => k = parents[j],
                    None => break None,
                }
            };
            let Some(pb) = parent_body else { continue };
            let a1 = body_pose[&pb].inverse().transform_point3(pos[i]);
            let a2 = body_pose[&b].inverse().transform_point3(pos[i]);
            let joint = d3::SphericalJointBuilder::new().local_anchor1(a1).local_anchor2(a2).contacts_enabled(false);
            self.world.insert_impulse_joint(pb, b, joint);
        }
        let follow = (0..n).map(|i| (follow_body[i], body_pose[&follow_body[i]].inverse() * joints[i])).collect();
        self.ragdolls.insert(id, Ragdoll { follow, bodies, inverse_bind: inverse_bind.to_vec() });
    }

    fn remove_ragdoll(&mut self, id: ObjectId) {
        if let Some(r) = self.ragdolls.remove(&id) {
            for b in r.bodies {
                self.world.remove_body(b);
            }
            self.owners.retain(|_, o| *o != id);
        }
    }

    /// A ragdoll's joint matrices now, in the space of its object (`object_world`).
    fn ragdoll_pose(&self, id: ObjectId, object_world: Mat4) -> Option<Vec<Mat4>> {
        let r = self.ragdolls.get(&id)?;
        let inv = object_world.inverse();
        Some(
            r.follow
                .iter()
                .zip(&r.inverse_bind)
                .map(|((b, off), ib)| {
                    let body = &self.world.bodies[*b];
                    inv * Mat4::from_rotation_translation(*body.rotation(), body.translation()) * *off * *ib
                })
                .collect(),
        )
    }

    fn floor_contacts(&self) -> HashSet<ObjectId> {
        let g = self.world.gravity.normalize_or(Vec3::NEG_Y);
        let mut out = HashSet::new();
        for pair in self.world.contact_pairs() {
            if !pair.has_any_active_contact() {
                continue;
            }
            for m in pair.manifolds() {
                if m.points.is_empty() {
                    continue;
                }
                let n = m.data.normal;
                if n.dot(g) > 0.6 {
                    if let Some(id) = self.owners.get(&pair.collider1) {
                        out.insert(*id);
                    }
                } else if n.dot(g) < -0.6 {
                    if let Some(id) = self.owners.get(&pair.collider2) {
                        out.insert(*id);
                    }
                }
            }
        }
        out
    }

    fn touching(&self, out: &mut Vec<(ObjectId, ObjectId)>) {
        for pair in self.world.contact_pairs() {
            if pair.has_any_active_contact() {
                if let (Some(a), Some(b)) = (self.owners.get(&pair.collider1), self.owners.get(&pair.collider2)) {
                    if a != b {
                        out.push((*a, *b));
                    }
                }
            }
        }
    }

    fn move_body(&mut self, id: ObjectId, delta: Vec3) -> Option<(Vec3, bool)> {
        let e = self.bodies.get_mut(&id)?;
        let col = self.world.colliders.get(e.collider)?;
        let filter = d3::QueryFilter::default().exclude_rigid_body(e.body).exclude_sensors().groups(col.collision_groups());
        let qp = self.world.query_pipeline_with_filter(filter);
        // (From where earlier MOVEs since the last step take it: see the 2D one.)
        let b = &self.world.bodies[e.body];
        let pose = if b.is_kinematic() { *b.next_position() } else { *b.position() };
        let mut hits = Vec::new();
        let m = self.controller.move_shape(self.world.integration_parameters.dt, &qp, col.shape(), &pose, delta, |c| hits.push(c));
        // What it walked into gets pushed (a crate slides instead of acting like a wall).
        if !hits.is_empty() {
            let (shape, mass, dt) = (col.shared_shape().clone(), col.mass().max(1.0), self.world.integration_parameters.dt);
            let filter = d3::QueryFilter::default().exclude_rigid_body(e.body).exclude_sensors();
            let w = &mut self.world;
            let mut qm = w.broad_phase.as_query_pipeline_mut(w.narrow_phase.query_dispatcher(), &mut w.bodies, &mut w.colliders, filter);
            self.controller.solve_character_collision_impulses(dt, &mut qm, &*shape, mass, &hits);
        }
        let new_t = pose.translation + m.translation;
        let new_pose = d3::Pose::from_parts(new_t, pose.rotation);
        let b = &mut self.world.bodies[e.body];
        if b.is_kinematic() {
            b.set_next_kinematic_position(new_pose);
        } else {
            b.set_position(new_pose, true);
        }
        e.pos = new_t;
        Some((new_t, m.grounded))
    }

    fn impulse(&mut self, id: ObjectId, v: Vec3) {
        if let Some(e) = self.bodies.get(&id) {
            let b = &mut self.world.bodies[e.body];
            let m = b.mass();
            b.apply_impulse(v * m, true);
        }
        if let Some(r) = self.ragdolls.get(&id) {
            for h in &r.bodies {
                let b = &mut self.world.bodies[*h];
                let m = b.mass();
                b.apply_impulse(v * m, true);
            }
        }
    }

    fn raycast(&self, from: Vec3, dir: Vec3, max: f32, ignore: Option<ObjectId>, mask: u32) -> Option<RayHit> {
        let dir = dir.normalize_or_zero();
        if dir == Vec3::ZERO {
            return None;
        }
        let ray = d3::Ray::new(from, dir);
        let mut filter = d3::QueryFilter::default().exclude_sensors().groups(groups3((u32::MAX, mask)));
        if let Some(e) = ignore.and_then(|i| self.bodies.get(&i)) {
            filter = filter.exclude_rigid_body(e.body);
        }
        let (h, hit) = self.world.cast_ray_and_get_normal(&ray, max, true, filter)?;
        Some(RayHit { object: *self.owners.get(&h)?, point: ray.point_at(hit.time_of_impact), normal: hit.normal, distance: hit.time_of_impact })
    }
}

// ---------------------------------------------------------------- both

#[derive(Default)]
pub struct Physics {
    w2: Option<World2>,
    w3: Option<World3>,
    /// The project's physics settings (scripts change them with SET_PHYSICS).
    pub settings: PhysicsSettings,
    /// Extra static shapes from tilemaps and maps (set before each step).
    pub statics_2d: Vec<StaticBox2>,
    pub statics_3d: Vec<StaticBox3>,
    pub meshes_3d: Vec<StaticMesh>,
    pub layers: Layers,
    /// Points for Body3D "hull" shapes (from their model), in the body's own space: key, points.
    pub hulls: HashMap<ObjectId, (String, Arc<Vec<Vec3>>)>,
    /// A step has run: before that there are no bodies to look for (see `look_early`).
    pub stepped: bool,
    early: Option<Box<Early>>,
}

/// The world as RAYCAST sees it before the first physics step (in on_create): made from the
/// objects as they are, only for looking, and thrown away at that step.
struct Early {
    physics: Physics,
    rev: u64,
    looks: u32,
}

/// Looks that bring the early world up to date with every object first; after so many, only
/// objects coming and going do (a thousand objects each looking around in on_create).
const EARLY_LOOKS: u32 = 200;

impl Physics {
    /// Whether the early world is to be brought up to date (or made) before looking.
    pub fn early_wanted(&mut self, rev: u64) -> bool {
        match &mut self.early {
            Some(e) => {
                e.looks += 1;
                if e.looks > EARLY_LOOKS && e.rev == rev {
                    return false;
                }
                // (What solid things were made from is kept with them.)
                self.hulls = std::mem::take(&mut e.physics.hulls);
                true
            }
            None => true,
        }
    }

    /// Makes (or brings up to date) the early world from the tree and the solid things just
    /// worked out into this one, which stays as it was: with nothing in it.
    pub fn look_early(&mut self, tree: &BlueprintTree) {
        let mut e = self.early.take().unwrap_or_else(|| Box::new(Early { physics: Physics::new(self.settings.clone()), rev: 0, looks: 0 }));
        let p = &mut e.physics;
        p.statics_2d = std::mem::take(&mut self.statics_2d);
        p.meshes_3d = std::mem::take(&mut self.meshes_3d);
        p.statics_3d = self.statics_3d.clone();
        p.hulls = std::mem::take(&mut self.hulls);
        p.sync(tree);
        if let Some(w) = &mut p.w2 {
            w.world.detect_collisions(&(), &());
        }
        if let Some(w) = &mut p.w3 {
            w.world.detect_collisions(&(), &());
        }
        e.rev = tree.rev;
        self.early = Some(e);
    }

    /// The world to look in now: the early one before the first step.
    pub fn seen(&self) -> &Physics {
        match &self.early {
            Some(e) if !self.stepped => &e.physics,
            _ => self,
        }
    }

    pub fn new(settings: PhysicsSettings) -> Physics {
        Physics { settings, ..Default::default() }
    }

    /// Matches bodies to the tree (making them the first time they're seen).
    pub fn sync(&mut self, tree: &BlueprintTree) {
        let mut b2 = Vec::new();
        let mut b3 = Vec::new();
        for &id in tree.of_kinds(&[ObjectKind::Body2D, ObjectKind::Body3D]).iter() {
            match tree.objects[id].kind {
                ObjectKind::Body2D => b2.push(id),
                ObjectKind::Body3D => b3.push(id),
                _ => {}
            }
        }
        if !b2.is_empty() || !self.statics_2d.is_empty() || self.w2.is_some() {
            let s = &self.settings;
            let w = self.w2.get_or_insert_with(|| World2::new(s));
            w.set_statics(&self.statics_2d);
            w.sync(tree, &b2, &self.layers, s);
        }
        if !b3.is_empty() || !self.statics_3d.is_empty() || !self.meshes_3d.is_empty() || self.w3.is_some() {
            let s = &self.settings;
            let w = self.w3.get_or_insert_with(|| World3::new(s));
            w.set_statics(&self.statics_3d, &self.meshes_3d);
            w.sync(tree, &b3, &self.layers, &self.hulls, s);
            let gone: Vec<ObjectId> = w.ragdolls.keys().filter(|id| !tree.contains(**id)).copied().collect();
            for g in gone {
                w.remove_ragdoll(g);
            }
        }
    }

    /// One fixed step (1/60 s).
    pub fn step(&mut self, tree: &mut BlueprintTree) {
        self.stepped = true;
        self.early = None;
        self.sync(tree);
        if let Some(w) = &mut self.w2 {
            w.step(tree);
        }
        if let Some(w) = &mut self.w3 {
            w.step(tree);
        }
    }

    /// After the frame's steps: shows moving bodies `alpha` (0..1) of the way into the step
    /// that's still to come, so motion is smooth whatever the frame rate.
    pub fn present(&mut self, tree: &mut BlueprintTree, alpha: f32) {
        let alpha = alpha.clamp(0.0, 1.0);
        if let Some(w) = &mut self.w2 {
            w.present(tree, alpha);
        }
        if let Some(w) = &mut self.w3 {
            w.present(tree, alpha);
        }
    }

    /// Pairs of objects whose bodies touch now (both orders are not included).
    pub fn touching(&self) -> Vec<(ObjectId, ObjectId)> {
        let mut out = Vec::new();
        if let Some(w) = &self.w2 {
            w.touching(&mut out);
        }
        if let Some(w) = &self.w3 {
            w.touching(&mut out);
        }
        out
    }

    /// Moves a body by `delta` (2D: pixels; 3D: metres), stopping and sliding at walls.
    /// Updates the object, and gives whether it's on the floor afterwards.
    pub fn move_object(&mut self, tree: &mut BlueprintTree, id: ObjectId, delta: Vec3) -> Result<bool, String> {
        let kind = tree.objects[id].kind;
        if !matches!(kind, ObjectKind::Body2D | ObjectKind::Body3D) {
            // Not a body: just move it.
            tree.objects[id].transform.position += delta;
            return Ok(false);
        }
        self.sync(tree);
        let pm = parent_matrix(tree, id);
        let (world_pos, grounded) = if kind == ObjectKind::Body2D {
            let w = self.w2.as_mut().ok_or("no 2D physics")?;
            let (p, g) = w.move_body(id, delta.truncate()).ok_or("that body isn't in the physics world")?;
            (p.extend(tree.global_matrix(id).w_axis.z), g)
        } else {
            let w = self.w3.as_mut().ok_or("no 3D physics")?;
            w.move_body(id, delta).ok_or("that body isn't in the physics world")?
        };
        let local = pm.inverse().transform_point3(world_pos);
        let n = &mut tree.objects[id];
        if kind == ObjectKind::Body2D {
            n.transform.position.x = local.x;
            n.transform.position.y = local.y;
        } else {
            n.transform.position = local;
        }
        n.props.insert("on_floor".into(), Variant::Bool(grounded));
        Ok(grounded)
    }

    pub fn impulse(&mut self, tree: &BlueprintTree, id: ObjectId, v: Vec3) {
        self.sync(tree);
        match tree.objects[id].kind {
            ObjectKind::Body2D => {
                if let Some(w) = &mut self.w2 {
                    w.impulse(id, v.truncate());
                }
            }
            _ => {
                if let Some(w) = &mut self.w3 {
                    w.impulse(id, v);
                }
            }
        }
    }

    /// Makes a skinned model's object a ragdoll (see World3::make_ragdoll).
    #[allow(clippy::too_many_arguments)]
    pub fn ragdoll(&mut self, tree: &BlueprintTree, id: ObjectId, joints: &[Mat4], parents: &[Option<usize>], inverse_bind: &[Mat4], velocity: Vec3) {
        let groups = self.layers.of(tree, id);
        let s = &self.settings;
        let w = self.w3.get_or_insert_with(|| World3::new(s));
        w.make_ragdoll(id, joints, parents, inverse_bind, groups, velocity);
    }

    pub fn end_ragdoll(&mut self, id: ObjectId) {
        if let Some(w) = &mut self.w3 {
            w.remove_ragdoll(id);
        }
    }

    pub fn is_ragdoll(&self, id: ObjectId) -> bool {
        self.w3.as_ref().is_some_and(|w| w.ragdolls.contains_key(&id))
    }

    /// Joint matrices for every ragdoll whose object still exists.
    pub fn ragdoll_poses(&self, tree: &BlueprintTree) -> Vec<(ObjectId, Vec<Mat4>)> {
        let Some(w) = &self.w3 else { return Vec::new() };
        w.ragdolls.keys().filter(|id| tree.contains(**id)).filter_map(|id| w.ragdoll_pose(*id, tree.global_matrix(*id)).map(|p| (*id, p))).collect()
    }

    pub fn raycast_2d(&self, from: Vec2, dir: Vec2, max: f32, ignore: Option<ObjectId>, mask: u32) -> Option<RayHit> {
        self.w2.as_ref()?.raycast(from, dir, max, ignore, mask)
    }

    pub fn raycast_3d(&self, from: Vec3, dir: Vec3, max: f32, ignore: Option<ObjectId>, mask: u32) -> Option<RayHit> {
        self.w3.as_ref()?.raycast(from, dir, max, ignore, mask)
    }
}
