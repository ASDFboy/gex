//! Areas for collisions and COLLIDING (AreaCache, kept through an event) and which objects touch.

use super::*;

/// A collider's box in world space: [left, top, right, bottom].
/// Something that reports touches without being a physics body (Collider2D / Collider3D), or a
/// body seen as an area so colliders notice it.
/// COLLIDING's areas (every collider, body and solid thing), kept while one event runs on many
/// objects (on_step on 1500 objects asking COLLIDING was 1500 times all the areas). Only scripts
/// run meanwhile, and what they move is marked (`moved`: self.x and the like, SET, MOVE), so
/// just those areas are worked out again; anything that adds, removes or re-parents objects
/// changes the tree's rev, which starts over. Outside an event (`on` false) nothing is kept.
#[derive(Default)]
pub(crate) struct AreaCache {
    pub(super) on: bool,
    pub(super) rev: u64,
    pub(super) areas: Option<Vec<Area>>,
    pub(super) moved: Vec<ObjectId>,
    /// Which area each object that can move has (solid things' come from physics).
    pub(super) moving: HashMap<ObjectId, usize>,
    /// Areas by place, in squares of CELL; ones too big for that are in `big`.
    pub(super) grid: HashMap<(i32, i32), Vec<usize>, jlb::value::FastHash>,
    pub(super) big: Vec<usize>,
    /// The squares' size: about twice a typical area's (small things crowded together are
    /// then looked through a few at a time, not hundreds).
    pub(super) cell: f32,
}

/// Squares' size limits.
const CELL_MIN: f32 = 32.0;
const CELL_MAX: f32 = 256.0;

/// A set of touches (a quick hash: ids are already well spread).
pub(crate) type Touches = HashSet<Touch, jlb::value::FastHash>;

impl AreaCache {
    pub(super) fn build(&mut self, areas: Vec<Area>, rev: u64) {
        self.moving = areas.iter().enumerate().filter(|(_, a)| !a.solid).map(|(i, a)| (a.src, i)).collect();
        self.areas = Some(areas);
        self.rev = rev;
        self.moved.clear();
        self.grid.clear();
        self.big.clear();
        let mut sizes: Vec<f32> = self.areas.iter().flatten().map(|a| a.shape.bounds()).map(|b| (b[2] - b[0]).abs().max((b[3] - b[1]).abs())).filter(|s| s.is_finite()).collect();
        self.cell = if sizes.is_empty() {
            CELL_MAX
        } else {
            let mid = sizes.len() / 2;
            let typical = *sizes.select_nth_unstable_by(mid, f32::total_cmp).1;
            (typical * 2.0).clamp(CELL_MIN, CELL_MAX).log2().ceil().exp2()
        };
        for i in 0..self.areas.as_ref().map_or(0, |a| a.len()) {
            self.place(i);
        }
    }

    pub(super) fn cells(&self, b: [f32; 4]) -> Option<(std::ops::RangeInclusive<i32>, std::ops::RangeInclusive<i32>)> {
        let c = |v: f32| (v / self.cell).floor().clamp(-1e6, 1e6) as i32;
        let (x, y) = (c(b[0])..=c(b[2]), c(b[1])..=c(b[3]));
        let n = (*x.end() - *x.start() + 1) as i64 * (*y.end() - *y.start() + 1) as i64;
        (n <= 64 && b.iter().all(|v| v.is_finite())).then_some((x, y))
    }

    /// Files area `i` under the squares it covers now (a moved one may also stay under its old
    /// squares; `near` only finds candidates, the shapes decide).
    pub(super) fn place(&mut self, i: usize) {
        let Some(b) = self.areas.as_ref().map(|a| a[i].shape.bounds()) else { return };
        match self.cells(b) {
            Some((xs, ys)) => {
                for x in xs {
                    for y in ys.clone() {
                        let cell = self.grid.entry((x, y)).or_default();
                        if !cell.contains(&i) {
                            cell.push(i);
                        }
                    }
                }
            }
            None if !self.big.contains(&i) => self.big.push(i),
            None => {}
        }
    }

    /// The areas that may overlap `b`.
    pub(super) fn near(&self, b: [f32; 4]) -> Vec<usize> {
        let mut out = self.big.clone();
        match self.cells(b) {
            Some((xs, ys)) => {
                for x in xs {
                    for y in ys.clone() {
                        if let Some(cell) = self.grid.get(&(x, y)) {
                            out.extend_from_slice(cell);
                        }
                    }
                }
            }
            None => out.extend(0..self.areas.as_ref().map_or(0, |a| a.len())),
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Something a script did moved or changed this object (and so what's under it).
    pub(crate) fn moved(&mut self, id: ObjectId) {
        if self.on && self.areas.is_some() {
            self.moved.push(id);
        }
    }
}

#[derive(Clone)]
pub(crate) struct Area {
    pub(super) owner: ObjectId,
    /// The collider, body or solid thing it comes from.
    pub(super) src: ObjectId,
    pub(super) body: bool,
    /// Something solid (a solid tile row, a solid sprite): it's touched, but doesn't touch
    /// other solid things.
    pub(super) solid: bool,
    pub(super) groups: (u32, u32),
    pub(super) shape: AreaShape,
}

#[derive(Clone)]
pub(super) enum AreaShape {
    Rect([f32; 4]),
    /// A turned 2D box: middle, half size, angle (radians).
    Turned(glam::Vec2, glam::Vec2, f32),
    Box(glam::Vec3, glam::Vec3),
    Ball(glam::Vec3, f32),
    /// A ramp tile: middle, half size, angle, and its slant's corners around the middle (unturned).
    Ramp(glam::Vec2, glam::Vec2, f32, [glam::Vec2; 3]),
    /// Any other 2D shape (circle, capsule, polygon), checked exactly, with its box on the ground.
    Exact2(p2::math::Pose, p2::shape::SharedShape, [f32; 4]),
    /// Any other 3D shape (capsule, cylinder), with its box on the ground.
    Exact3(p3::math::Pose, p3::shape::SharedShape, [f32; 4]),
}

use rapier2d::parry as p2;
use rapier3d::parry as p3;

impl AreaShape {
    fn exact2(pose: p2::math::Pose, shape: p2::shape::SharedShape) -> AreaShape {
        let b = shape.compute_aabb(&pose);
        AreaShape::Exact2(pose, shape, [b.mins.x, b.mins.y, b.maxs.x, b.maxs.y])
    }

    fn exact3(pose: p3::math::Pose, shape: p3::shape::SharedShape) -> AreaShape {
        let b = shape.compute_aabb(&pose);
        AreaShape::Exact3(pose, shape, [b.mins.x, b.mins.y, b.maxs.x, b.maxs.y])
    }

    /// A 2D shape as parry sees it (None: a 3D one).
    fn as_parry2(&self) -> Option<(p2::math::Pose, p2::shape::SharedShape)> {
        use p2::{math::{Pose, Vector}, shape::SharedShape};
        Some(match self {
            AreaShape::Rect(r) => (Pose::from_translation(Vector::new(r[0] + r[2], r[1] + r[3]) / 2.0), SharedShape::cuboid((r[2] - r[0]) / 2.0, (r[3] - r[1]) / 2.0)),
            AreaShape::Turned(c, h, a) => (Pose::new(Vector::new(c.x, c.y), *a), SharedShape::cuboid(h.x, h.y)),
            AreaShape::Ramp(c, _, a, p) => (Pose::new(Vector::new(c.x, c.y), *a), SharedShape::triangle(Vector::new(p[0].x, p[0].y), Vector::new(p[1].x, p[1].y), Vector::new(p[2].x, p[2].y))),
            AreaShape::Exact2(pose, sh, _) => (*pose, sh.clone()),
            _ => return None,
        })
    }

    /// A 3D shape as parry sees it (None: a 2D one).
    fn as_parry3(&self) -> Option<(p3::math::Pose, p3::shape::SharedShape)> {
        use p3::{math::{Pose, Vector}, shape::SharedShape};
        Some(match self {
            AreaShape::Box(lo, hi) => {
                let (c, h) = ((*lo + *hi) / 2.0, (*hi - *lo) / 2.0);
                (Pose::from_translation(Vector::new(c.x, c.y, c.z)), SharedShape::cuboid(h.x, h.y, h.z))
            }
            AreaShape::Ball(c, r) => (Pose::from_translation(Vector::new(c.x, c.y, c.z)), SharedShape::ball(*r)),
            AreaShape::Exact3(pose, sh, _) => (*pose, sh.clone()),
            _ => return None,
        })
    }
}

/// A Collider2D's or Body2D's circle, capsule or polygon as it is in the world (turned, scaled
/// and flipped with it); None for a box (that's `turned_area`).
fn exact_area_2d(tree: &BlueprintTree, n: &gex_core::Object, id: ObjectId) -> Option<AreaShape> {
    use gex_core::shapes::Shape2;
    use p2::{math::{Pose, Vector}, shape::SharedShape};
    let m = tree.shape_matrix(id);
    let (sx, sy) = (m.x_axis.truncate().length(), m.y_axis.truncate().length());
    let c = m.w_axis.truncate().truncate();
    let angle = m.x_axis.y.atan2(m.x_axis.x);
    let at = Pose::new(Vector::new(c.x, c.y), angle);
    match gex_core::shapes::shape2(n)? {
        Shape2::Box(_) => None,
        // (Scaled by its bigger scale, as physics does.)
        Shape2::Circle(r) => Some(AreaShape::exact2(at, SharedShape::ball(r * sx.max(sy)))),
        Shape2::Capsule(half, r) => Some(AreaShape::exact2(at, SharedShape::capsule_y(half * sy, r * sx.max(sy)))),
        Shape2::Polygon(p) => {
            // Its triangles in the world (the matrix turns, scales and flips them).
            let w = |q: glam::Vec2| {
                let q = m.transform_point3(q.extend(0.0));
                Vector::new(q.x, q.y)
            };
            let parts: Vec<_> = gex_core::shapes::triangles(&p).into_iter().map(|t| (Pose::IDENTITY, SharedShape::triangle(w(t[0]), w(t[1]), w(t[2])))).collect();
            if parts.is_empty() {
                return None;
            }
            Some(AreaShape::exact2(Pose::IDENTITY, SharedShape::compound(parts)))
        }
    }
}

impl AreaShape {
    /// Its box on the ground (x, y from and to; 3D ones by their x and y).
    pub(super) fn bounds(&self) -> [f32; 4] {
        match *self {
            AreaShape::Rect(r) => r,
            AreaShape::Turned(c, h, _) | AreaShape::Ramp(c, h, _, _) => {
                let r = h.length();
                [c.x - r, c.y - r, c.x + r, c.y + r]
            }
            AreaShape::Box(lo, hi) => [lo.x, lo.y, hi.x, hi.y],
            AreaShape::Ball(c, r) => [c.x - r, c.y - r, c.x + r, c.y + r],
            AreaShape::Exact2(_, _, b) | AreaShape::Exact3(_, _, b) => b,
        }
    }

    pub(super) fn overlaps(&self, o: &AreaShape) -> bool {
        use AreaShape::*;
        let box_ball = |lo: glam::Vec3, hi: glam::Vec3, c: glam::Vec3, r: f32| c.clamp(lo, hi).distance_squared(c) < r * r;
        // A 2D box as (middle, half size, angle).
        let as_turned = |s: &AreaShape| match s {
            Rect(r) => Some((glam::Vec2::new(r[0] + r[2], r[1] + r[3]) / 2.0, glam::Vec2::new(r[2] - r[0], r[3] - r[1]) / 2.0, 0.0)),
            Turned(c, h, a) => Some((*c, *h, *a)),
            _ => None,
        };
        // Two turned boxes, by separating axes (their four edge directions).
        let turned = |(ca, ha, aa): (glam::Vec2, glam::Vec2, f32), (cb, hb, ab): (glam::Vec2, glam::Vec2, f32)| {
            // Neither turned: the same sums the axes below make (cos 0 is 1, sin 0 is 0), without
            // working out sines and cosines.
            if aa == 0.0 && ab == 0.0 && ha.is_finite() && hb.is_finite() {
                let d = cb - ca;
                return d.x.abs() < ha.x + hb.x && d.y.abs() < ha.y + hb.y;
            }
            let (xa, ya) = (glam::Vec2::from_angle(aa), glam::Vec2::from_angle(aa).perp());
            let (xb, yb) = (glam::Vec2::from_angle(ab), glam::Vec2::from_angle(ab).perp());
            let d = cb - ca;
            [xa, ya, xb, yb].iter().all(|ax| {
                let ra = ha.x * xa.dot(*ax).abs() + ha.y * ya.dot(*ax).abs();
                let rb = hb.x * xb.dot(*ax).abs() + hb.y * yb.dot(*ax).abs();
                d.dot(*ax).abs() < ra + rb
            })
        };
        // Corners in the world, for a ramp against a box or another ramp (separating axes: the
        // edges' normals).
        let corners = |s: &AreaShape| -> Option<Vec<glam::Vec2>> {
            match s {
                Ramp(c, _, a, pts) => Some(pts.iter().map(|p| *c + glam::Vec2::from_angle(*a).rotate(*p)).collect()),
                _ => as_turned(s).map(|(c, h, a)| [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|(x, y)| c + glam::Vec2::from_angle(a).rotate(h * glam::Vec2::new(*x, *y))).collect()),
            }
        };
        let polygons = |a: &[glam::Vec2], b: &[glam::Vec2]| {
            let edges = |p: &[glam::Vec2]| (0..p.len()).map(|i| (p[(i + 1) % p.len()] - p[i]).perp()).collect::<Vec<_>>();
            edges(a).into_iter().chain(edges(b)).all(|ax| {
                let span = |p: &[glam::Vec2]| p.iter().fold((f32::MAX, f32::MIN), |(lo, hi), q| (lo.min(q.dot(ax)), hi.max(q.dot(ax))));
                let ((al, ah), (bl, bh)) = (span(a), span(b));
                al < bh && bl < ah
            })
        };
        match (self, o) {
            (Exact2(..), _) | (_, Exact2(..)) => match (self.as_parry2(), o.as_parry2()) {
                (Some((pa, sa)), Some((pb, sb))) => p2::query::intersection_test(&pa, &*sa, &pb, &*sb).is_ok_and(|i| i.intersecting),
                _ => false,
            },
            (Exact3(..), _) | (_, Exact3(..)) => match (self.as_parry3(), o.as_parry3()) {
                (Some((pa, sa)), Some((pb, sb))) => p3::query::intersection_test(&pa, &*sa, &pb, &*sb).is_ok_and(|i| i.intersecting),
                _ => false,
            },
            (Ramp(..), Rect(_) | Turned(..) | Ramp(..)) | (Rect(_) | Turned(..), Ramp(..)) => match (corners(self), corners(o)) {
                (Some(a), Some(b)) => polygons(&a, &b),
                _ => false,
            },
            (Rect(a), Rect(b)) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3],
            (Turned(..), Rect(_) | Turned(..)) | (Rect(_), Turned(..)) => match (as_turned(self), as_turned(o)) {
                (Some(a), Some(b)) => turned(a, b),
                _ => false,
            },
            (Box(al, ah), Box(bl, bh)) => al.cmplt(*bh).all() && bl.cmplt(*ah).all(),
            (Ball(a, ra), Ball(b, rb)) => a.distance(*b) < ra + rb,
            (Box(l, h), Ball(c, r)) | (Ball(c, r), Box(l, h)) => box_ball(*l, *h, *c, *r),
            _ => false,
        }
    }
}

/// A 2D collider's or body's box as it is in the world: turned and scaled with it.
pub(super) fn turned_area(tree: &BlueprintTree, id: ObjectId) -> AreaShape {
    let n = &tree.objects[id];
    let m = tree.shape_matrix(id);
    let (sx, sy) = (m.x_axis.truncate().length(), m.y_axis.truncate().length());
    let half = glam::Vec2::new(n.num("width", 32.0) as f32 * sx, n.num("height", 32.0) as f32 * sy) / 2.0;
    AreaShape::Turned(m.w_axis.truncate().truncate(), half, m.x_axis.y.atan2(m.x_axis.x))
}

pub(super) fn collect_areas(tree: &BlueprintTree, layers: &crate::physics::Layers, has_scripts: &impl Fn(ObjectId) -> bool) -> Vec<Area> {
    tree.of_kinds(&[ObjectKind::Collider2D, ObjectKind::Collider3D, ObjectKind::Body2D, ObjectKind::Body3D]).iter().filter_map(|&id| area_of(tree, layers, has_scripts, id)).collect()
}

/// One collider's or body's area as it is now (None: not a collider or body).
pub(super) fn area_of(tree: &BlueprintTree, layers: &crate::physics::Layers, has_scripts: &impl Fn(ObjectId) -> bool, id: ObjectId) -> Option<Area> {
    let n = tree.get(id)?;
    // (Hidden or shown: being hidden doesn't stop anything colliding.)
    if !matches!(n.kind, ObjectKind::Collider2D | ObjectKind::Collider3D | ObjectKind::Body2D | ObjectKind::Body3D) {
        return None;
    }
    let body = matches!(n.kind, ObjectKind::Body2D | ObjectKind::Body3D);
    // A collider speaks for its parent, unless it has scripts itself.
    let owner = match n.parent {
        Some(p) if !body && !has_scripts(id) => p,
        _ => id,
    };
    let groups = layers.of(tree, id);
    let shape = match n.kind {
        ObjectKind::Collider2D | ObjectKind::Body2D => exact_area_2d(tree, n, id).unwrap_or_else(|| turned_area(tree, id)),
        _ => {
            let m = tree.global_matrix(id);
            let (scale, rot, pos) = m.to_scale_rotation_translation();
            let r = n.num("radius", 0.5) as f32 * scale.abs().max_element();
            let h = n.num("height", 1.0) as f32 * scale.y.abs();
            let at = || p3::math::Pose::from_parts(p3::math::Vector::new(pos.x, pos.y, pos.z), rot);
            if matches!(n.text("shape"), "sphere" | "ball") {
                AreaShape::Ball(pos, r)
            } else if n.kind == ObjectKind::Collider3D && n.text("shape") == "capsule" {
                AreaShape::exact3(at(), p3::shape::SharedShape::capsule_y((h / 2.0 - r).max(0.0), r))
            } else if n.kind == ObjectKind::Collider3D && n.text("shape") == "cylinder" {
                AreaShape::exact3(at(), p3::shape::SharedShape::cylinder(h / 2.0, r))
            } else {
                let half = glam::Vec3::new(n.num("width", 1.0) as f32, n.num("height", 1.0) as f32, n.num("depth", 1.0) as f32) / 2.0;
                // Turned: its own box, checked exactly. (Straight, or by quarter turns, the box
                // around it is the same box and quicker.)
                let r3 = glam::Mat3::from_quat(rot);
                let straight = [r3.x_axis, r3.y_axis, r3.z_axis].iter().all(|a| a.abs().max_element() > 0.99999);
                if !straight {
                    let h = half * scale.abs();
                    return Some(Area { owner, src: id, body, solid: false, groups, shape: AreaShape::exact3(at(), p3::shape::SharedShape::cuboid(h.x, h.y, h.z)) });
                }
                let (mut lo, mut hi) = (glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN));
                for k in 0..8 {
                    let c = glam::Vec3::new(if k & 1 == 0 { -half.x } else { half.x }, if k & 2 == 0 { -half.y } else { half.y }, if k & 4 == 0 { -half.z } else { half.z });
                    let p = m.transform_point3(c);
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                AreaShape::Box(lo, hi)
            }
        }
    };
    Some(Area { owner, src: id, body, solid: false, groups, shape })
}

/// Solid tiles and solid sprites as areas, so colliders and bodies notice touching them.
pub(super) fn solid_areas(st: &WorldState) -> Vec<Area> {
    st.physics
        .statics_2d
        .iter()
        .filter(|b| st.tree.contains(b.owner))
        .map(|b| {
            // Turned walls as turned boxes (a circle by the box around it).
            let shape = if b.ramp != 0 {
                AreaShape::Ramp(b.center, b.half, b.angle, b.ramp_corners())
            } else if b.circle || b.angle == 0.0 {
                let (lo, hi) = (b.center - b.half, b.center + b.half);
                AreaShape::Rect([lo.x, lo.y, hi.x, hi.y])
            } else {
                AreaShape::Turned(b.center, b.half, b.angle)
            };
            Area { owner: b.owner, src: b.owner, body: false, solid: true, groups: st.physics.layers.of(&st.tree, b.owner), shape }
        })
        .collect()
}

/// Which object a touch is reported for: a collider (or a part without scripts) speaks for
/// its parent when the parent has scripts; bodies speak for themselves.
pub(super) fn report_owner(tree: &BlueprintTree, id: ObjectId, has_scripts: &impl Fn(ObjectId) -> bool) -> ObjectId {
    match tree.get(id) {
        Some(n) if !has_scripts(id) => match n.parent {
            Some(p) if has_scripts(p) && n.kind != ObjectKind::Body2D && n.kind != ObjectKind::Body3D => p,
            _ => id,
        },
        _ => id,
    }
}

/// One touch: (owner, part, other). The owner is the object whose scripts hear about it, the
/// part is what of it touched (itself, or a child collider, body or solid sprite that speaks
/// for it), the other is the owner on the other side.
pub(crate) type Touch = (ObjectId, ObjectId, ObjectId);

/// Everything touching right now, both ways round: physics bodies in contact, colliders and
/// bodies overlapping each other, and anything overlapping something solid (solid tiles and
/// sprites). With `only`, just the touches of that object or of a part of something (for
/// COLLIDING, as things are at this moment, not as they were at the last physics step).
pub(crate) fn touching_pairs(st: &WorldState, only: Option<ObjectId>, has_scripts: impl Fn(ObjectId) -> bool) -> Touches {
    let tree = &st.tree;
    let mut now = Touches::default();
    let mut add = |a: ObjectId, pa: ObjectId, b: ObjectId, pb: ObjectId| {
        if a != b && only.is_none_or(|o| o == a || o == b || o == pa || o == pb) {
            now.insert((a, pa, b));
            now.insert((b, pb, a));
        }
    };
    for (a, b) in st.physics.touching() {
        add(report_owner(tree, a, &has_scripts), a, report_owner(tree, b, &has_scripts), b);
    }
    let meets = |a: &Area, b: &Area| {
        if a.owner == b.owner || (a.body && b.body) || (a.solid && b.solid) {
            return false;
        }
        // An object's own solid parts (a tile map drawing a player) don't count against it.
        if (b.solid && tree.is_ancestor(a.owner, b.owner)) || (a.solid && tree.is_ancestor(b.owner, a.owner)) {
            return false;
        }
        crate::physics::Layers::meet(a.groups, b.groups) && a.shape.overlaps(&b.shape)
    };
    // COLLIDING during an event: the kept areas (see AreaCache), looked up by place.
    let mut cache = st.area_cache.borrow_mut();
    if let (Some(o), true) = (only, cache.on) {
        if cache.areas.is_none() || cache.rev != tree.rev {
            let mut a = collect_areas(tree, &st.physics.layers, &has_scripts);
            a.extend(solid_areas(st));
            cache.build(a, tree.rev);
        }
        // What scripts moved since, worked out again.
        for id in std::mem::take(&mut cache.moved) {
            let mut under = Vec::new();
            tree.walk_from(id, &mut under);
            for d in under {
                if let Some(i) = cache.moving.get(&d).copied() {
                    if let Some(fresh) = area_of(tree, &st.physics.layers, &has_scripts, d) {
                        cache.areas.as_mut().expect("built")[i] = fresh;
                        cache.place(i);
                    }
                }
            }
        }
        // The asking object's areas (and what's inside it) fresh, as it may have just moved.
        let mut under = Vec::new();
        tree.walk_from(o, &mut under);
        let fresh: Vec<Area> = under.iter().filter_map(|d| area_of(tree, &st.physics.layers, &has_scripts, *d)).collect();
        let replaced: Vec<usize> = under.iter().filter_map(|d| cache.moving.get(d).copied()).collect();
        let areas = cache.areas.as_ref().expect("built");
        for a in fresh.iter().filter(|a| a.owner == o || a.src == o) {
            for i in cache.near(a.shape.bounds()) {
                if !replaced.contains(&i) && meets(a, &areas[i]) {
                    add(a.owner, a.src, areas[i].owner, areas[i].src);
                }
            }
            for b in fresh.iter() {
                if !std::ptr::eq(a, b) && meets(a, b) {
                    add(a.owner, a.src, b.owner, b.src);
                }
            }
        }
        return now;
    }
    drop(cache);
    let mut areas = collect_areas(tree, &st.physics.layers, &has_scripts);
    areas.extend(solid_areas(st));
    // Only the object's own areas need checking against the rest.
    let mine: Vec<usize> = match only {
        Some(o) => (0..areas.len()).filter(|i| areas[*i].owner == o || areas[*i].src == o).collect(),
        None => (0..areas.len()).collect(),
    };
    if only.is_none() {
        // Every pair, found by sweeping along x (pairs whose boxes can't meet are never
        // looked at: 5,000 colliders were 12.5 million checks a physics step). Each pair is
        // still checked with the lower index first, as before.
        let bounds: Vec<[f32; 4]> = areas
            .iter()
            .map(|a| {
                let b = a.shape.bounds();
                [b[0].min(b[2]), b[1].min(b[3]), b[0].max(b[2]), b[1].max(b[3])]
            })
            .collect();
        let (mut order, odd): (Vec<usize>, Vec<usize>) = (0..areas.len()).partition(|i| bounds[*i].iter().all(|v| v.is_finite()));
        order.sort_unstable_by(|a, b| bounds[*a][0].total_cmp(&bounds[*b][0]));
        let mut check = |i: usize, j: usize| {
            let (i, j) = (i.min(j), i.max(j));
            if meets(&areas[i], &areas[j]) {
                add(areas[i].owner, areas[i].src, areas[j].owner, areas[j].src);
            }
        };
        for (k, &i) in order.iter().enumerate() {
            let b = bounds[i];
            for &j in &order[k + 1..] {
                let c = bounds[j];
                if c[0] > b[2] {
                    break;
                }
                if c[1] <= b[3] && b[1] <= c[3] {
                    check(i, j);
                }
            }
        }
        // Areas with no usable box (not a number, endless) against everything.
        for &i in &odd {
            for j in 0..areas.len() {
                if j != i && (!odd.contains(&j) || j > i) {
                    check(i, j);
                }
            }
        }
        return now;
    }
    for &i in &mine {
        for j in 0..areas.len() {
            if i == j {
                continue;
            }
            if meets(&areas[i], &areas[j]) {
                add(areas[i].owner, areas[i].src, areas[j].owner, areas[j].src);
            }
        }
    }
    now
}

pub fn aabb(tree: &BlueprintTree, id: ObjectId) -> [f32; 4] {
    let n = &tree.objects[id];
    // Its box from its middle (its origin says where that is from its position).
    let m = tree.shape_matrix(id);
    let (w, h) = (n.num("width", 32.0) as f32 / 2.0, n.num("height", 32.0) as f32 / 2.0);
    let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (x, y) in [(-w, -h), (w, -h), (w, h), (-w, h)] {
        let p = m.transform_point3(gex_core::glam::Vec3::new(x, y, 0.0));
        r[0] = r[0].min(p.x);
        r[1] = r[1].min(p.y);
        r[2] = r[2].max(p.x);
        r[3] = r[3].max(p.y);
    }
    r
}

/// The first Collider2D (or Collider3D, `three`) along a line, for RAYCAST when a script asks
/// for colliders. As with touches, a collider without scripts speaks for its parent.
pub(crate) fn raycast_colliders(st: &WorldState, from: glam::Vec3, dir: glam::Vec3, max: f32, ignore: Option<ObjectId>, mask: u32, three: bool) -> Option<crate::physics::RayHit> {
    let dir = dir.normalize_or_zero();
    if dir == glam::Vec3::ZERO {
        return None;
    }
    let tree = &st.tree;
    let has_scripts = |o: ObjectId| tree.get(o).is_some_and(|n| !n.scripts.is_empty());
    let kind = if three { ObjectKind::Collider3D } else { ObjectKind::Collider2D };
    let mut best: Option<crate::physics::RayHit> = None;
    for &id in tree.of_kinds(&[kind]).iter() {
        if tree.objects[id].kind != kind {
            continue;
        }
        let Some(a) = area_of(tree, &st.physics.layers, &has_scripts, id) else { continue };
        if a.groups.0 & mask == 0 || ignore.is_some_and(|i| i == a.owner || i == a.src) {
            continue;
        }
        let max = best.as_ref().map_or(max, |b| b.distance);
        let hit = if three {
            a.shape.as_parry3().and_then(|(pose, s)| s.cast_ray_and_get_normal(&pose, &p3::query::Ray::new(p3::math::Vector::new(from.x, from.y, from.z), p3::math::Vector::new(dir.x, dir.y, dir.z)), max, true)).map(|h| (h.time_of_impact, glam::Vec3::new(h.normal.x, h.normal.y, h.normal.z)))
        } else {
            a.shape.as_parry2().and_then(|(pose, s)| s.cast_ray_and_get_normal(&pose, &p2::query::Ray::new(p2::math::Vector::new(from.x, from.y), p2::math::Vector::new(dir.x, dir.y)), max, true)).map(|h| (h.time_of_impact, glam::Vec3::new(h.normal.x, h.normal.y, 0.0)))
        };
        if let Some((distance, normal)) = hit {
            best = Some(crate::physics::RayHit { object: a.owner, point: from + dir * distance, normal, distance });
        }
    }
    best
}
