//! Terrain: ground shaped by a heightmap picture (white highest), as a grid of triangles.
//! Made once per picture and detail and kept, for drawing, collision and HEIGHT_AT.
//!
//! In its own space the ground spans -0.5..0.5 across (x and z) and 0..1 up (y): a Mesh3D's
//! scale makes it any size.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use glam::{Vec2, Vec3};

use crate::vfs::Vfs;

pub struct Terrain {
    /// Squares along each side.
    pub detail: u32,
    /// (detail + 1)² heights, 0..1, row by row from -z to +z.
    pub heights: Vec<f32>,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub indices: Vec<u32>,
}

impl Terrain {
    /// The height (0..1) at a point of the ground's own space (x and z from -0.5 to 0.5),
    /// between the grid's points.
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let n = self.detail as f32;
        let (gx, gz) = (((x + 0.5) * n).clamp(0.0, n), ((z + 0.5) * n).clamp(0.0, n));
        let (x0, z0) = (gx.floor().min(n - 1.0).max(0.0), gz.floor().min(n - 1.0).max(0.0));
        let (fx, fz) = (gx - x0, gz - z0);
        let w = self.detail as usize + 1;
        let h = |i: f32, j: f32| self.heights[j as usize * w + i as usize];
        let a = h(x0, z0) + (h(x0 + 1.0, z0) - h(x0, z0)) * fx;
        let b = h(x0, z0 + 1.0) + (h(x0 + 1.0, z0 + 1.0) - h(x0, z0 + 1.0)) * fx;
        a + (b - a) * fz
    }
}

/// The heights of a picture at `detail` squares a side (a picture's brightness, smoothly
/// between its pixels); flat with no picture.
pub fn heights(img: Option<&crate::Rgba>, detail: u32) -> Vec<f32> {
    let w = detail as usize + 1;
    let Some(img) = img.filter(|i| i.width > 0 && i.height > 0) else { return vec![0.0; w * w] };
    let lum = |x: u32, y: u32| {
        let i = ((y.min(img.height - 1) * img.width + x.min(img.width - 1)) * 4) as usize;
        let p = &img.pixels[i..i + 3];
        (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.0
    };
    let mut out = Vec::with_capacity(w * w);
    for j in 0..w {
        for i in 0..w {
            let u = i as f32 / detail as f32 * (img.width - 1) as f32;
            let v = j as f32 / detail as f32 * (img.height - 1) as f32;
            let (x0, y0) = (u.floor() as u32, v.floor() as u32);
            let (fx, fy) = (u - x0 as f32, v - y0 as f32);
            let a = lum(x0, y0) + (lum(x0 + 1, y0) - lum(x0, y0)) * fx;
            let b = lum(x0, y0 + 1) + (lum(x0 + 1, y0 + 1) - lum(x0, y0 + 1)) * fx;
            out.push(a + (b - a) * fy);
        }
    }
    out
}

/// The grid of triangles over those heights.
pub fn build(heights: Vec<f32>, detail: u32) -> Terrain {
    let n = detail.max(1);
    let w = n as usize + 1;
    let at = |i: usize, j: usize| Vec3::new(i as f32 / n as f32 - 0.5, heights[j * w + i], j as f32 / n as f32 - 0.5);
    let mut positions = Vec::with_capacity(w * w);
    let mut normals = Vec::with_capacity(w * w);
    let mut uvs = Vec::with_capacity(w * w);
    for j in 0..w {
        for i in 0..w {
            positions.push(at(i, j));
            uvs.push(Vec2::new(i as f32 / n as f32, j as f32 / n as f32));
            // From the neighbours on each side (in the ground's own space: the scale is applied
            // to normals by the renderer).
            let (l, r) = (at(i.saturating_sub(1), j), at((i + 1).min(w - 1), j));
            let (d, u) = (at(i, j.saturating_sub(1)), at(i, (j + 1).min(w - 1)));
            normals.push((u - d).cross(r - l).normalize_or(Vec3::Y));
        }
    }
    let mut indices = Vec::with_capacity(n as usize * n as usize * 6);
    for j in 0..n {
        for i in 0..n {
            let a = j * w as u32 + i;
            let b = a + 1;
            let c = a + w as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    Terrain { detail: n, heights, positions, normals, uvs, indices }
}

static CACHE: OnceLock<Mutex<HashMap<(String, u32), Arc<Terrain>>>> = OnceLock::new();

/// The terrain for a heightmap at a detail, made once.
pub fn cached(vfs: &Vfs, heightmap: &str, detail: u32) -> Result<Arc<Terrain>, String> {
    let detail = detail.clamp(1, 1024);
    let key = (heightmap.to_string(), detail);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(t) = cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&key) {
        return Ok(t.clone());
    }
    let img = if heightmap.is_empty() { None } else { Some(crate::load_image(vfs, heightmap)?) };
    let t = Arc::new(build(heights(img.as_ref(), detail), detail));
    cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key, t.clone());
    Ok(t)
}

/// Forgets made terrains (after files change).
pub fn clear_cache() {
    if let Some(c) = CACHE.get() {
        c.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_follow_the_picture() {
        // A 2×1 picture: black on the left, white on the right.
        let img = crate::Rgba { width: 2, height: 1, pixels: vec![0, 0, 0, 255, 255, 255, 255, 255] };
        let t = build(heights(Some(&img), 4), 4);
        assert_eq!(t.positions.len(), 25);
        assert_eq!(t.indices.len(), 4 * 4 * 6);
        assert!(t.height_at(-0.5, 0.0) < 0.01 && (t.height_at(0.5, 0.0) - 1.0).abs() < 0.01);
        assert!((t.height_at(0.0, 0.0) - 0.5).abs() < 0.01, "halfway between");
        // Slopes up toward +x: the normals lean back toward -x.
        assert!(t.normals[12].x < 0.0 && t.normals[12].y > 0.0);
        let flat = build(heights(None, 2), 2);
        assert!(flat.heights.iter().all(|h| *h == 0.0) && flat.normals.iter().all(|n| *n == Vec3::Y));
    }
}
