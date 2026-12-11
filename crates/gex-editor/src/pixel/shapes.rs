//! Pixel shapes for the drawing tools: lines, rectangles, ellipses, flood fill.

/// Pixels of a line (Bresenham).
pub(super) fn line(a: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    let (mut x, mut y) = a;
    let (dx, dy) = ((b.0 - x).abs(), -(b.1 - y).abs());
    let (sx, sy) = (if x < b.0 { 1 } else { -1 }, if y < b.1 { 1 } else { -1 });
    let mut err = dx + dy;
    let mut out = Vec::new();
    loop {
        out.push((x, y));
        if (x, y) == b {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    out
}

pub(super) fn rect_points(a: (i32, i32), b: (i32, i32), filled: bool) -> Vec<(i32, i32)> {
    let (x0, x1, y0, y1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
    let mut out = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            if filled || x == x0 || x == x1 || y == y0 || y == y1 {
                out.push((x, y));
            }
        }
    }
    out
}

pub(super) fn ellipse_points(a: (i32, i32), b: (i32, i32), filled: bool) -> Vec<(i32, i32)> {
    let (x0, x1, y0, y1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
    let (cx, cy) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
    let (rx, ry) = ((x1 - x0) as f32 / 2.0 + 0.5, (y1 - y0) as f32 / 2.0 + 0.5);
    let inside = |x: i32, y: i32| {
        let (u, v) = ((x as f32 - cx) / rx, (y as f32 - cy) / ry);
        u * u + v * v <= 1.0
    };
    let mut out = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            if inside(x, y) && (filled || !inside(x - 1, y) || !inside(x + 1, y) || !inside(x, y - 1) || !inside(x, y + 1)) {
                out.push((x, y));
            }
        }
    }
    out
}

/// The pixels a flood fill from `at` reaches (same color, side by side), or every pixel of
/// that color with `all`.
pub(super) fn fill_points(px: &[u8], w: u32, h: u32, at: (i32, i32), all: bool) -> Vec<(i32, i32)> {
    let idx = |x: i32, y: i32| ((y as u32 * w + x as u32) * 4) as usize;
    if at.0 < 0 || at.1 < 0 || at.0 >= w as i32 || at.1 >= h as i32 {
        return Vec::new();
    }
    let i = idx(at.0, at.1);
    let target = [px[i], px[i + 1], px[i + 2], px[i + 3]];
    let same = |x: i32, y: i32| {
        let i = idx(x, y);
        let p = [px[i], px[i + 1], px[i + 2], px[i + 3]];
        // Every fully clear pixel counts as the same, whatever color it once had.
        p == target || (p[3] == 0 && target[3] == 0)
    };
    let mut out = Vec::new();
    if all {
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if same(x, y) {
                    out.push((x, y));
                }
            }
        }
        return out;
    }
    let mut seen = vec![false; (w * h) as usize];
    let mut stack = vec![at];
    while let Some((x, y)) = stack.pop() {
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            continue;
        }
        let k = (y as u32 * w + x as u32) as usize;
        if seen[k] || !same(x, y) {
            continue;
        }
        seen[k] = true;
        out.push((x, y));
        stack.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
    }
    out
}

/// Pixel-perfect strokes: a corner pixel of an L (three in a row turning) is dropped.
pub(super) fn is_corner(a: (i32, i32), b: (i32, i32), c: (i32, i32)) -> bool {
    let side = |p: (i32, i32), q: (i32, i32)| (p.0 - q.0).abs() + (p.1 - q.1).abs() == 1;
    side(a, b) && side(b, c) && (a.0 - c.0).abs() == 1 && (a.1 - c.1).abs() == 1
}
