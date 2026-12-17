//! 2D collision shapes of Collider2D and Body2D (box, circle, capsule, polygon), measured from
//! the shape's middle in its own space (before scale and turning): what hit tests, collision
//! areas and the collider outlines share.

use crate::{Object, ObjectKind};
use glam::Vec2;

#[derive(Clone, Debug, PartialEq)]
pub enum Shape2 {
    /// Half its size.
    Box(Vec2),
    Circle(f32),
    /// Standing up: its straight part's half length and its radius (its height is
    /// 2 * (half + radius)).
    Capsule(f32, f32),
    /// A polygon's corners around the middle, in order (may be concave).
    Polygon(Vec<Vec2>),
}

/// A Collider2D's or Body2D's shape (None for other objects). A Body2D's capsule is as its
/// physics makes it (`height` tall, `radius` round); a Body2D has no polygon.
pub fn shape2(n: &Object) -> Option<Shape2> {
    let (w, h) = (n.num("width", 32.0) as f32, n.num("height", 32.0) as f32);
    let r = n.num("radius", 16.0) as f32;
    match (n.kind, n.text("shape")) {
        (ObjectKind::Collider2D | ObjectKind::Body2D, "circle" | "ball") => Some(Shape2::Circle(r.abs())),
        (ObjectKind::Collider2D | ObjectKind::Body2D, "capsule") => Some(Shape2::Capsule((h.abs() / 2.0 - r.abs()).max(0.0), r.abs())),
        (ObjectKind::Collider2D, "polygon") => Some(Shape2::Polygon(polygon(n.text("points"), w, h))),
        (ObjectKind::Collider2D | ObjectKind::Body2D, _) => Some(Shape2::Box(Vec2::new(w, h) / 2.0)),
        _ => None,
    }
}

/// The size of the box a Collider2D's shape is measured in (its origin is from this box's
/// top-left corner).
pub fn collider_box(n: &Object) -> Vec2 {
    let (w, h) = (n.num("width", 32.0) as f32, n.num("height", 32.0) as f32);
    let r = n.num("radius", 16.0) as f32;
    match n.text("shape") {
        "circle" | "ball" => Vec2::splat(r * 2.0),
        // (Never shorter than it is round: then it's a circle.)
        "capsule" => Vec2::new(r * 2.0, h.abs().max(r.abs() * 2.0)),
        _ => Vec2::new(w, h),
    }
}

/// Numbers in a points list ("0,0 32,0 16,32"; commas, spaces or semicolons between), in pairs.
pub fn parse_points(s: &str) -> Vec<Vec2> {
    let nums: Vec<f32> = s.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| !t.is_empty()).filter_map(|t| t.parse().ok()).filter(|v: &f32| v.is_finite()).collect();
    nums.as_chunks::<2>().0.iter().map(|p| Vec2::new(p[0], p[1])).collect()
}

/// A polygon collider's corners around its middle: `points` are pixels from the top-left of
/// its width x height box. Fewer than 3 points (or all in a line): a triangle filling the box.
pub fn polygon(points: &str, w: f32, h: f32) -> Vec<Vec2> {
    let mid = Vec2::new(w, h) / 2.0;
    let mut p = parse_points(points);
    p.dedup();
    if p.len() > 1 && p[0] == p[p.len() - 1] {
        p.pop();
    }
    if p.len() < 3 || area(&p).abs() < 1e-3 {
        p = vec![Vec2::new(w / 2.0, 0.0), Vec2::new(w, h), Vec2::new(0.0, h)];
    }
    p.into_iter().map(|q| q - mid).collect()
}

/// A polygon's signed area (positive when its corners go clockwise on screen, y down).
pub fn area(p: &[Vec2]) -> f32 {
    (0..p.len()).map(|i| p[i].perp_dot(p[(i + 1) % p.len()])).sum::<f32>() / 2.0
}

/// A polygon cut into triangles (ear clipping; any simple polygon, either way round).
pub fn triangles(p: &[Vec2]) -> Vec<[Vec2; 3]> {
    let mut idx: Vec<usize> = (0..p.len()).collect();
    if area(p) < 0.0 {
        idx.reverse();
    }
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < p.len() * p.len() {
        guard += 1;
        let n = idx.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (p[idx[(i + n - 1) % n]], p[idx[i]], p[idx[(i + 1) % n]]);
            if (b - a).perp_dot(c - b) <= 0.0 {
                return false;
            }
            !idx.iter().any(|&j| {
                let q = p[j];
                q != a && q != b && q != c && (b - a).perp_dot(q - a) >= 0.0 && (c - b).perp_dot(q - b) >= 0.0 && (a - c).perp_dot(q - c) >= 0.0
            })
        });
        match ear {
            Some(i) => {
                out.push([p[idx[(i + n - 1) % n]], p[idx[i]], p[idx[(i + 1) % n]]]);
                idx.remove(i);
            }
            // Crossing edges: fan out the rest rather than lose it.
            None => break,
        }
    }
    for i in 1..idx.len().saturating_sub(1) {
        out.push([p[idx[0]], p[idx[i]], p[idx[i + 1]]]);
    }
    out
}

impl Shape2 {
    /// Whether a point (from the middle, in the shape's own space) is on it.
    pub fn contains(&self, q: Vec2) -> bool {
        match self {
            Shape2::Box(h) => q.x.abs() <= h.x && q.y.abs() <= h.y,
            Shape2::Circle(r) => q.length() <= *r,
            Shape2::Capsule(half, r) => Vec2::new(q.x, q.y - q.y.clamp(-half, *half)).length() <= *r,
            Shape2::Polygon(p) => {
                // Even-odd crossings.
                let mut inside = false;
                for i in 0..p.len() {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                        inside = !inside;
                    }
                }
                inside
            }
        }
    }

    /// Its box around the middle (low corner, high corner).
    pub fn bounds(&self) -> (Vec2, Vec2) {
        match self {
            Shape2::Box(h) => (-*h, *h),
            Shape2::Circle(r) => (Vec2::splat(-r), Vec2::splat(*r)),
            Shape2::Capsule(half, r) => (Vec2::new(-r, -half - r), Vec2::new(*r, half + r)),
            Shape2::Polygon(p) => p.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), q| (lo.min(*q), hi.max(*q))),
        }
    }

    /// Its outline as a closed loop around the middle (for drawing).
    pub fn outline(&self) -> Vec<Vec2> {
        const SEG: usize = 32;
        match self {
            Shape2::Box(h) => vec![Vec2::new(-h.x, -h.y), Vec2::new(h.x, -h.y), Vec2::new(h.x, h.y), Vec2::new(-h.x, h.y)],
            Shape2::Circle(r) => (0..SEG).map(|i| Vec2::from_angle(i as f32 / SEG as f32 * std::f32::consts::TAU) * *r).collect(),
            Shape2::Capsule(half, r) => {
                let arc = |from: f32, y: f32| (0..=SEG / 2).map(move |i| Vec2::new(0.0, y) + Vec2::from_angle(from + i as f32 / (SEG / 2) as f32 * std::f32::consts::PI) * *r);
                // Bottom half circle (y down), then the top one.
                arc(0.0, *half).chain(arc(std::f32::consts::PI, -half)).collect()
            }
            Shape2::Polygon(p) => p.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_and_default_triangle() {
        assert_eq!(parse_points("0,0 32,0; 16 32"), vec![Vec2::ZERO, Vec2::new(32.0, 0.0), Vec2::new(16.0, 32.0)]);
        // Too few points: a triangle filling the box, around the middle.
        assert_eq!(polygon("1,2", 32.0, 32.0), vec![Vec2::new(0.0, -16.0), Vec2::new(16.0, 16.0), Vec2::new(-16.0, 16.0)]);
    }

    #[test]
    fn a_circle_collider_keeps_its_origin_by_radius() {
        let mut n = Object::new("C", ObjectKind::Collider2D);
        n.props.insert("shape".into(), crate::Variant::Text("circle".into()));
        n.keep_origin_on_resize("width", 64.0);
        assert_eq!(n.transform.origin, glam::Vec3::new(16.0, 16.0, 0.0), "width doesn't size a circle");
        n.keep_origin_on_resize("radius", 32.0);
        assert_eq!(n.transform.origin, glam::Vec3::new(32.0, 32.0, 0.0));
        n.props.insert("radius".into(), crate::Variant::Num(32.0));
        assert_eq!(crate::render::shape_half(&n), Vec2::splat(32.0));
    }

    #[test]
    fn a_short_capsule_is_measured_by_its_real_size() {
        let mut n = Object::new("C", ObjectKind::Collider2D);
        n.props.insert("shape".into(), crate::Variant::Text("capsule".into()));
        n.props.insert("height".into(), crate::Variant::Num(10.0));
        n.props.insert("radius".into(), crate::Variant::Num(16.0));
        let (lo, hi) = shape2(&n).unwrap().bounds();
        assert_eq!(collider_box(&n), hi - lo, "its box is the shape's box, not 10 tall");
    }

    #[test]
    fn contains_each_shape() {
        assert!(Shape2::Circle(10.0).contains(Vec2::new(6.0, 6.0)) && !Shape2::Circle(10.0).contains(Vec2::new(8.0, 8.0)));
        let cap = Shape2::Capsule(10.0, 5.0);
        assert!(cap.contains(Vec2::new(0.0, 14.0)) && cap.contains(Vec2::new(4.0, 0.0)) && !cap.contains(Vec2::new(4.0, 14.0)));
        // An L (concave): the notch isn't on it.
        let l = Shape2::Polygon(vec![Vec2::ZERO, Vec2::new(20.0, 0.0), Vec2::new(20.0, 10.0), Vec2::new(10.0, 10.0), Vec2::new(10.0, 20.0), Vec2::new(0.0, 20.0)]);
        assert!(l.contains(Vec2::new(5.0, 15.0)) && !l.contains(Vec2::new(15.0, 15.0)));
    }

    #[test]
    fn concave_polygon_triangles_cover_it_exactly() {
        let l = [Vec2::ZERO, Vec2::new(20.0, 0.0), Vec2::new(20.0, 10.0), Vec2::new(10.0, 10.0), Vec2::new(10.0, 20.0), Vec2::new(0.0, 20.0)];
        for p in [l.to_vec(), l.iter().rev().copied().collect()] {
            let t = triangles(&p);
            assert_eq!(t.len(), 4);
            assert!((t.iter().map(|t| area(t).abs()).sum::<f32>() - 300.0).abs() < 1e-3);
        }
    }
}
