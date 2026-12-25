#![allow(deprecated)] // glam 0.33 moved the camera helpers; the old names still work.
//! gex-render: draws a `RenderList` into an offscreen texture with wgpu. The editor
//! shows that texture in its viewport; the game player shows it full-window. 2D labels
//! are drawn here as pictures of their text, in layer order with the sprites; 3D labels
//! are left to the caller, who draws them with egui on top.
//!
//! 3D: sky → shadow map (the first directional light) → opaque meshes → sorted
//! transparent meshes → 3D lines. 2D: sprites in layer order, then 2D lines.

pub mod camera;
pub mod mesh;
pub mod loader;
pub use gex_assets::text;

use std::collections::HashMap;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use gex_assets::model::{ModelData, Texture as ModelTexture};
use gex_assets::Vfs;
use gex_core::glam::{Mat4, Vec3};
use gex_core::render::{Blend, LightKind, RenderList};
use gex_core::settings::Graphics;
use gex_core::ObjectId;
use wgpu::util::DeviceExt;

pub use camera::{Cameras, EditorCamera2D, EditorCamera3D, GameView};

mod setup;
mod resources;
mod gpu;
pub(crate) use gpu::*;

/// The viewport target holds sRGB-encoded values (the shaders encode), which is what
/// egui expects of the textures it shows.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Image assets: sampled as linear color.
const TEX_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const MAX_LIGHTS: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightU {
    pos: [f32; 4],
    dir: [f32; 4],
    color: [f32; 4],
    /// Spot softness, falloff, specular strength, own shadow bias (below 0 = project's).
    extra: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    vp3: [[f32; 4]; 4],
    vp2: [[f32; 4]; 4],
    inv_vp3: [[f32; 4]; 4],
    light_vp: [[f32; 4]; 4],
    light_vp1: [[f32; 4]; 4],
    shadow: [f32; 4],
    post: [f32; 4],
    eye: [f32; 4],
    ambient: [f32; 4],
    fog_color: [f32; 4],
    fog: [f32; 4],
    sky_top: [f32; 4],
    sky_horizon: [f32; 4],
    ground: [f32; 4],
    counts: [f32; 4],
    /// Exposure, specular on, normal maps on, lighting on.
    light_opts: [f32; 4],
    /// Shadow samples across (1-4), softness, bias, the sun's shadow strength.
    shadow_opts: [f32; 4],
    /// Exponential fog, fog density, sky brightness, tonemap (0 none, 1 aces, 2 reinhard, 3 filmic).
    fog_opts: [f32; 4],
    /// Brightness, contrast, saturation, gamma.
    grade0: [f32; 4],
    /// Tint.
    grade1: [f32; 4],
    /// Vignette, grain, fxaa on, color grading on.
    grade2: [f32; 4],
    /// Width, height, 1/width, 1/height of the picture.
    screen: [f32; 4],
    /// The full-screen shader's four values (POST_SHADER).
    user: [f32; 4],
    /// Material maps on, height maps on, height steps, reflections on.
    mat_opts: [f32; 4],
    lights: [LightU; MAX_LIGHTS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    model: [[f32; 4]; 4],
    color: [f32; 4],
    /// Texture rectangle: u0, v0, u1, v1 (meshes: offset and repeat).
    uv: [f32; 4],
    /// Meshes: specular, emissive, unlit, has a normal map.
    mat: [f32; 4],
    /// Meshes: glow color, rim strength.
    extra0: [f32; 4],
    /// Meshes: rim color, alpha cut.
    extra1: [f32; 4],
    /// Meshes: receives shadows, fogged, texture scroll x, y.
    extra2: [f32; 4],
    /// Meshes: metallic, roughness map strength, reflect, occlusion strength.
    pbr: [f32; 4],
    /// Meshes: height scale, reflection blur, map flags (see shaders.wgsl), unused.
    pbr2: [f32; 4],
}

impl Instance {
    fn flat(model: Mat4, color: [f32; 4], uv: [f32; 4]) -> Instance {
        Instance { model: model.to_cols_array_2d(), color, uv, ..Zeroable::zeroed() }
    }
}

const INSTANCE_ATTRS: [wgpu::VertexAttribute; 12] = wgpu::vertex_attr_array![
    3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4, 11 => Float32x4, 12 => Float32x4, 13 => Float32x4, 14 => Float32x4, 15 => Float32x4
];

/// Map flags in an instance's pbr2.z (as shaders.wgsl reads them).
const MAP_ROUGH: u32 = 1;
const MAP_METAL: u32 = 2;
const MAP_HEIGHT: u32 = 4;
const MAP_AO: u32 = 8;
const MAP_HEIGHT_INVERT: u32 = 16;
/// Roughness in green / metal in blue (a glTF model's own packed map).
const MAP_ROUGH_PACKED: u32 = 32;
const MAP_METAL_PACKED: u32 = 64;

/// What a mesh's material bind group is made of.
#[derive(Clone, PartialEq, Eq, Hash, Default)]
struct MatKey {
    texture: String,
    normal: String,
    lightmap: String,
    pixel: bool,
    /// Roughness, metal, height and occlusion maps ("" for none).
    maps: [String; 4],
    /// The sky picture reflections show ("" for none).
    sky: String,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LineVertex {
    pub pos: [f32; 3],
    pub color: [f32; 4],
    pub space: f32,
}

/// Extra lines to draw on top: grids, selection boxes, collider outlines.
#[derive(Default)]
pub struct Overlay {
    pub lines_3d: Vec<LineVertex>,
    pub lines_2d: Vec<LineVertex>,
    /// Sprites whose picture is still loading show as a faint box (the editor's view).
    pub placeholders: bool,
}

impl Overlay {
    pub fn line3(&mut self, a: Vec3, b: Vec3, c: [f32; 4]) {
        self.lines_3d.push(LineVertex { pos: a.into(), color: c, space: 0.0 });
        self.lines_3d.push(LineVertex { pos: b.into(), color: c, space: 0.0 });
    }
    pub fn line2(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 4]) {
        self.lines_2d.push(LineVertex { pos: [a[0], a[1], 0.0], color: c, space: 1.0 });
        self.lines_2d.push(LineVertex { pos: [b[0], b[1], 0.0], color: c, space: 1.0 });
    }
    /// The outline of a rectangle given by its four world corners.
    pub fn quad2(&mut self, p: [[f32; 2]; 4], c: [f32; 4]) {
        for k in 0..4 {
            self.line2(p[k], p[(k + 1) % 4], c);
        }
    }
}

struct GpuMesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    count: u32,
}

struct GpuPart {
    mesh: GpuMesh,
    texture: String,
    color: [f32; 4],
    /// The model's own maps (glTF), kept with the other data maps: normal, roughness+metal
    /// (packed), occlusion ("" for none).
    normal: String,
    metal_rough: String,
    occlusion: String,
}

struct GpuModel {
    parts: Vec<GpuPart>,
    data: Arc<ModelData>,
    /// Maps: the baked light atlas.
    lightmap: Option<Tex>,
}

/// What one render() did, for finding what makes a frame slow (the stutter log).
#[derive(Clone, Debug, Default)]
pub struct RenderStats {
    /// Time render() took on the CPU.
    pub ms: f32,
    /// Picture data sent to the graphics card.
    pub uploaded: u64,
    /// Pictures that became ready to draw.
    pub pictures: u32,
    /// Shaders built.
    pub shaders: u32,
    /// Text pictures made.
    pub texts: u32,
}

struct Tex {
    bind: wgpu::BindGroup,
    view: wgpu::TextureView,
    size: [u32; 2],
    /// Its size in video memory.
    bytes: u64,
    /// The frame it was last drawn in, for a 2D picture loaded in the background (those can be
    /// let go when video memory runs short, and come back when drawn again); NEVER for the rest.
    used: std::cell::Cell<u64>,
    /// How much of the texture the picture covers: less than 1 for a compressed picture
    /// padded out to whole 4×4 blocks (sprites scale their texture coordinates by it).
    uv_k: [f32; 2],
}

const NEVER: u64 = u64::MAX;

/// What a game's warm-up thread hands over.
enum Warm {
    Picture(String),
    /// Every picture has been sent.
    Listed,
    Shader(String, wgpu::RenderPipeline),
}
/// Video memory 2D pictures may take before the ones not drawn for a while are let go (and
/// most of which a game fills with its pictures as it starts). Phones and browsers get a
/// quarter: they share far less memory with everything else, and a phone stops an app that
/// takes too much.
const PICTURE_BUDGET: u64 = if cfg!(any(target_os = "android", target_os = "ios", target_arch = "wasm32")) { 256 << 20 } else { 1024 << 20 };

struct Target {
    color: wgpu::Texture,
    view: wgpu::TextureView,
    _depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    size: [u32; 2],
    /// The picture, for full-screen passes to read.
    color_bind: wgpu::BindGroup,
    /// A copy of the picture for the last pass (edge smoothing, color) to read.
    post_tex: wgpu::Texture,
    post: (wgpu::TextureView, wgpu::BindGroup),
    /// 2D light map, and bloom's two half-size buffers (each with a bind group to read it).
    light: (wgpu::TextureView, wgpu::BindGroup),
    bloom_a: (wgpu::TextureView, wgpu::BindGroup),
    bloom_b: (wgpu::TextureView, wgpu::BindGroup),
}

/// Which geometry a 3D draw uses.
#[derive(Clone)]
enum Geo {
    Prim(&'static str),
    /// Ground from a heightmap: (picture, detail).
    Terrain(String, u32),
    Part(String, usize),
    Skinned(ObjectId, String, usize),
}

/// Sprites drawn together: texture, pixel filtering, blend, first instance, count, custom
/// shader ("" for none).
type SpriteBatch = (String, bool, Blend, u32, u32, String);

/// A picture that's drawn into and kept (a Canvas2D or a surface).
struct Canvas {
    _color: wgpu::Texture,
    view: wgpu::TextureView,
    _depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    /// As a texture: smooth, pixel.
    tex: [Tex; 2],
    size: [u32; 2],
    globals: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
    /// Not filled yet (cleared the first time it's drawn into or shown).
    fresh: bool,
    seen: u64,
}

/// One canvas's drawing this frame.
struct CanvasJob {
    key: String,
    clear: Option<[f32; 4]>,
    batches: Vec<SpriteBatch>,
    lines: std::ops::Range<u32>,
}

/// Draws into a canvas that used a picture still being loaded, kept until it is. A canvas is
/// drawn into once (it keeps what it has), so what's skipped would be missing for good.
struct CanvasWait {
    /// The frame it started waiting in (it isn't waited for longer than CANVAS_WAIT frames).
    since: u64,
    draws: Vec<gex_core::render::CanvasDraw>,
}

const CANVAS_WAIT: u64 = 600;

fn is_canvas(key: &str) -> bool {
    key.starts_with("@canvas:") || key.starts_with("@surface:")
}

/// A label's text picture, kept while it's shown: the texture, its size and scale, and the
/// frame it was last used in.
struct TextTex {
    tex: Tex,
    /// The same picture, sampled pixel for pixel.
    tex_px: Tex,
    size: [u32; 2],
    scale: f32,
    pad: f32,
    used: u64,
}

struct Draw3 {
    /// In the view (off-screen draws still cast shadows).
    visible: bool,
    /// The model whose lightmap this uses ("" for none).
    lightmap: String,
    geo: Geo,
    texture: String,
    normal: String,
    /// Roughness, metal, height and occlusion maps.
    maps: [String; 4],
    shader: String,
    /// 3D pixel filtering (blocky texels).
    pixel: bool,
    blend: Blend,
    on_top: bool,
    inst: u32,
    two_sided: bool,
    transparent: bool,
    shadow: bool,
    depth: f32,
}

pub struct Renderer {
    canvases: HashMap<String, Canvas>,
    canvas_wait: HashMap<String, CanvasWait>,
    /// Full-screen shaders (graphics.post_shader), built once each.
    post_custom: HashMap<String, Result<wgpu::RenderPipeline, String>>,
    light2d_pipe: wgpu::RenderPipeline,
    multiply_pipe: wgpu::RenderPipeline,
    bright_pipe: wgpu::RenderPipeline,
    blur_h_pipe: wgpu::RenderPipeline,
    blur_v_pipe: wgpu::RenderPipeline,
    bloom_add_pipe: wgpu::RenderPipeline,
    final_pipe: wgpu::RenderPipeline,
    sprite_add_pipe: wgpu::RenderPipeline,
    sprite_mul_pipe: wgpu::RenderPipeline,
    add_pipe: wgpu::RenderPipeline,
    mul_pipe: wgpu::RenderPipeline,
    top_pipe: wgpu::RenderPipeline,
    globals_layout: wgpu::BindGroupLayout,
    shadow_samp: wgpu::Sampler,
    shadow_size: u32,
    nearest_repeat: wgpu::Sampler,
    /// Settings the GPU objects were made with: anisotropy, mipmaps, shadow map size.
    applied: (u32, bool, u32, bool, bool),
    /// Custom material shaders by file: the pipeline, or why it didn't build.
    custom: HashMap<String, Result<wgpu::RenderPipeline, String>>,
    /// Custom sprite shaders by file and blend.
    sprite_custom: HashMap<(String, Blend), Result<wgpu::RenderPipeline, String>>,
    /// Sprite shaders that read the picture under them (screen_texture): see reads_screen.
    screen_shaders: std::collections::HashSet<String>,
    /// How often each sprite shader's picture changes by itself (see sprite_shader_steps).
    shader_steps: HashMap<String, Option<u32>>,
    /// A game's warm-up (see start_warm): what it found, and the texture generation it's for.
    warm: Option<std::sync::mpsc::Receiver<Warm>>,
    warm_gen: u64,
    /// The warm-up has listed everything it'll ask for.
    warm_done: bool,
    /// The last render()'s counts.
    pub stats: RenderStats,
    /// Big 2D pictures are kept compressed (the graphics card can, and texture_compression).
    bc: bool,
    compress: Option<std::sync::Arc<loader::Compress>>,
    /// Uncompressed copies of compressed pictures, for 3D surfaces and the sky (whose texture
    /// coordinates wrap around, which the padding of a compressed picture would show in).
    whole: HashMap<String, Tex>,
    /// Videos' newest frames (see gex_core::video), by key.
    videos: HashMap<String, (Tex, wgpu::Texture)>,
    /// Fonts for 2D labels, and their text pictures by what they show.
    fonts: text::Fonts,
    texts: HashMap<String, TextTex>,
    frame_no: u64,
    mesh_pl: wgpu::PipelineLayout,
    mat_layout: wgpu::BindGroupLayout,
    /// (texture, normal map, lightmap's model, pixel filtering) → the bind group meshes draw with.
    materials: HashMap<MatKey, wgpu::BindGroup>,
    /// Terrain meshes by (heightmap, detail).
    terrains: HashMap<(String, u32), Option<GpuMesh>>,
    normals: HashMap<String, Result<Tex, String>>,
    flat_normal: Tex,
    glow: Tex,
    clamp: wgpu::Sampler,
    shadow_bg1: wgpu::BindGroup,
    shadow_globals1: wgpu::Buffer,
    clock: gex_core::time::Instant,
    mesh_pipe: wgpu::RenderPipeline,
    mesh_pipe_2s: wgpu::RenderPipeline,
    alpha_pipe: wgpu::RenderPipeline,
    shadow_pipe: wgpu::RenderPipeline,
    sky_pipe: wgpu::RenderPipeline,
    sprite_pipe: wgpu::RenderPipeline,
    line3_pipe: wgpu::RenderPipeline,
    line2_pipe: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
    shadow_globals: wgpu::Buffer,
    shadow_bg: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    tex_layout: wgpu::BindGroupLayout,
    linear: wgpu::Sampler,
    nearest: wgpu::Sampler,
    /// Pixel pictures with sprite_filter "sharp": crisp when enlarged, mipmapped when shrunk.
    sharp_samp: wgpu::Sampler,
    sharp: bool,
    meshes: HashMap<&'static str, GpuMesh>,
    quad: GpuMesh,
    models: HashMap<String, Result<GpuModel, String>>,
    skinned: HashMap<(ObjectId, String), Vec<wgpu::Buffer>>,
    /// Textures by path, smooth ones in [0] and pixel ones in [1]: the texture, or the
    /// reason it couldn't load.
    textures: [HashMap<String, Result<Tex, String>>; 2],
    /// 2D pictures being decoded on other threads, by filtering (as `textures`), and decoded
    /// ones waiting to be uploaded.
    loader: loader::Loader,
    loading: [HashMap<String, bool>; 2],
    decoded: std::collections::VecDeque<loader::Done>,
    /// The picture going up in bands: its key, texture, and the level and row it's at.
    uploading: Option<((String, bool), wgpu::Texture, usize, u32)>,
    /// Goes up on each reload, so pictures asked for before it are dropped.
    generation: u64,
    white_linear: Tex,
    /// White as plain values (an unset data map).
    white_data: Tex,
    white_nearest: Tex,
    missing: Tex,
    circle: Tex,
    instances: Option<wgpu::Buffer>,
    lines: Option<wgpu::Buffer>,
    target: Option<Target>,
    /// Smooth textures get mipmaps (a setting).
    mipmaps: bool,
    /// Asset problems not reported yet (the caller logs them once).
    pub problems: Vec<String>,
}

fn srgb_to_linear(c: [f32; 4]) -> [f32; 4] {
    let f = |x: f32| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
    [f(c[0]), f(c[1]), f(c[2]), c[3]]
}

fn lin3(c: [f32; 4]) -> [f32; 4] {
    let l = srgb_to_linear(c);
    [l[0], l[1], l[2], 1.0]
}

impl Renderer {
    /// Draws a frame. Returns true when the target texture was (re)created, so a texture
    /// registered with egui must be updated to the new view.
    #[allow(clippy::too_many_arguments)]
    pub fn render(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, size: [u32; 2], list: &RenderList, cams: &Cameras, overlay: &Overlay) -> bool {
        let t = gex_core::time::Instant::now();
        self.stats = RenderStats::default();
        let r = self.render_frame(device, queue, vfs, size, list, cams, overlay);
        self.stats.ms = t.elapsed().as_secs_f32() * 1000.0;
        r
    }

    #[allow(clippy::too_many_arguments)]
    fn render_frame(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, size: [u32; 2], list: &RenderList, cams: &Cameras, overlay: &Overlay) -> bool {
        let gs = &list.graphics;
        self.apply_settings(device, gs);
        let rs = gs.render_scale.clamp(0.25, 2.0);
        let size = [((size[0] as f32 * rs).round() as u32).max(1), ((size[1] as f32 * rs).round() as u32).max(1)];
        let new_target = self.ensure_target(device, size);
        let sprite_pixel = gs.sprite_filter != "smooth";
        let mesh_pixel = gs.texture_filter == "pixel";
        // Load what this frame needs: 2D pictures on other threads (see request_texture).
        self.frame_no += 1;
        self.let_go_of_pictures();
        for k in &list.canvases_freed {
            self.canvases.remove(k);
            self.canvas_wait.remove(k);
        }
        for c in &list.canvases {
            self.ensure_canvas(device, &c.key, c.size);
        }
        let now = self.frame_no;
        // A canvas not shown or drawn into for a minute (its object gone) goes.
        self.canvases.retain(|_, c| now - c.seen < 3600);
        self.upload_decoded(device, queue);
        if list.warm && self.warm_gen != self.generation {
            self.start_warm(device, vfs, sprite_pixel);
        } else if list.warm && self.warm_done {
            // Warmed up before (Play again in the editor): nothing more is coming.
            gex_core::loading::warm_listed();
        }
        self.take_warm(device, queue, vfs, sprite_pixel);
        // No decoding threads in a browser: some of the work each frame.
        if cfg!(target_arch = "wasm32") {
            self.loader.pump(std::time::Duration::from_millis(if self.loading[0].values().chain(self.loading[1].values()).any(|u| *u) { 40 } else { 8 }));
        }
        // Videos: their newest frames; and let go of finished ones.
        if !self.videos.is_empty() || list.sprites.iter().any(|s| s.texture.starts_with(gex_core::video::PREFIX)) {
            self.videos.retain(|k, _| gex_core::video::get(k).is_some());
            let keys: Vec<String> = list.sprites.iter().filter(|s| s.texture.starts_with(gex_core::video::PREFIX)).map(|s| s.texture.clone()).collect();
            for k in keys {
                self.update_video(device, queue, &k);
            }
        }
        let mut last: (&str, bool) = ("", false);
        for s in &list.sprites {
            let px = s.pixel.unwrap_or(sprite_pixel);
            if (s.texture.as_str(), px) != last {
                self.request_texture(device, queue, vfs, &s.texture, px, true);
                last = (s.texture.as_str(), px);
            }
            if !s.shader.is_empty() {
                self.ensure_sprite_shader(device, vfs, &s.shader, s.blend);
            }
        }
        for p in &list.preload {
            self.request_texture(device, queue, vfs, p, sprite_pixel, false);
        }
        // 2D labels become pictures of their text, drawn with the sprites (in layer order).
        let mut text_sprites: Vec<gex_core::render::Sprite> = Vec::new();
        if cams.draw_2d {
            // Picture pixels per world pixel: the view's zoom times the resolution.
            let zoom = (cams.view_proj_2d.x_axis.x * size[0] as f32 / 2.0).abs().max(1e-4);
            for l in &list.labels {
                if let Some(t) = self.text_sprite(device, queue, vfs, l, zoom) {
                    text_sprites.push(t);
                }
            }
        }
        // Text pictures not shown for a while go (text that changes often would pile up).
        let now = self.frame_no;
        // (Many at once, from text changing every frame: only the ones still showing stay.)
        let keep = if self.texts.len() > 256 { 2 } else { 120 };
        self.texts.retain(|_, t| now - t.used < keep);
        for l in &list.lights_2d {
            self.ensure_texture(device, queue, vfs, &l.texture, true);
        }
        if cams.draw_3d {
            for m in &list.meshes {
                self.ensure_texture(device, queue, vfs, &m.texture, false);
                self.ensure_normal(device, queue, vfs, &m.normal_map);
                if gs.material_maps {
                    for p in [&m.pbr.roughness_map, &m.pbr.metallic_map, &m.pbr.ao_map] {
                        self.ensure_normal(device, queue, vfs, p);
                    }
                }
                if gs.height_maps {
                    self.ensure_normal(device, queue, vfs, &m.pbr.height_map);
                }
                if is_terrain(&m.mesh) {
                    self.ensure_terrain(device, vfs, &m.heightmap, m.terrain_detail);
                }
                self.ensure_custom(device, vfs, &m.shader);
                if gex_assets::model::is_model(&m.mesh) {
                    self.ensure_model(device, queue, vfs, &m.mesh);
                }
            }
        }
        let env = list.environment.clone();
        let time = self.clock.elapsed().as_secs_f32();
        let sky_tex = env.as_ref().map(|e| e.sky_texture.clone()).unwrap_or_default();
        if cams.draw_3d && !sky_tex.is_empty() {
            self.ensure_texture(device, queue, vfs, &sky_tex, false);
            self.ensure_whole(device, queue, vfs, &sky_tex);
        }

        // ---- 3D draws ----
        let mut inst: Vec<Instance> = Vec::new();
        let mut draws: Vec<Draw3> = Vec::new();
        // The view's six planes, to skip what's off screen.
        let frustum = {
            let m = cams.view_proj_3d;
            let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
            [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2].map(|p| p / p.truncate().length().max(1e-6))
        };
        let in_view = |c: Vec3, r: f32| frustum.iter().all(|p| p.dot(c.extend(1.0)) > -r);
        // Camera-facing rotation for billboards.
        let fwd = (cams.focus - cams.eye).normalize_or(Vec3::NEG_Z);
        let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(fwd);
        let face_cam = Mat4::from_cols(right.extend(0.0), up.extend(0.0), (-fwd).extend(0.0), gex_core::glam::Vec4::W);
        if cams.draw_3d {
            for m in &list.meshes {
                let color = srgb_to_linear(m.color);
                let uv = [0.0, 0.0, m.uv_scale[0], m.uv_scale[1]];
                // (Copied only to turn a billboard to the camera.)
                let turned;
                let m = if m.billboard {
                    let (sc, _, t) = m.model.to_scale_rotation_translation();
                    turned = gex_core::render::MeshDraw { model: Mat4::from_translation(t) * face_cam * Mat4::from_scale(sc), ..m.clone() };
                    &turned
                } else {
                    m
                };
                let mat = [m.specular, m.emissive, m.unlit as i32 as f32, (!m.normal_map.is_empty()) as i32 as f32];
                let depth = m.model.w_axis.truncate().distance(cams.eye);
                if m.draw_distance > 0.0 && depth > m.draw_distance {
                    continue;
                }
                let uv = [m.uv_offset[0], m.uv_offset[1], uv[2], uv[3]];
                let ec = srgb_to_linear([m.emissive_color[0], m.emissive_color[1], m.emissive_color[2], 1.0]);
                let rc = srgb_to_linear([m.rim_color[0], m.rim_color[1], m.rim_color[2], 1.0]);
                let extra0 = [ec[0], ec[1], ec[2], m.rim];
                let extra1 = [rc[0], rc[1], rc[2], m.alpha_cut];
                let extra2 = [m.receive_shadows as i32 as f32, m.fog as i32 as f32, m.uv_scroll[0], m.uv_scroll[1]];
                let pixel = m.pixel.unwrap_or(mesh_pixel);
                let blend = m.blend_mode;
                // Material maps: only the ones set (and turned on in the settings) are used.
                let pb = &m.pbr;
                let use_map = |p: &str, on: bool| if on && !p.is_empty() { p.to_string() } else { String::new() };
                let own_maps = [
                    use_map(&pb.roughness_map, gs.material_maps),
                    use_map(&pb.metallic_map, gs.material_maps),
                    use_map(&pb.height_map, gs.height_maps),
                    use_map(&pb.ao_map, gs.material_maps),
                ];
                let pbr = [pb.metallic, pb.roughness_strength, pb.reflect, pb.ao_strength];
                let flags_of = |maps: &[String; 4], packed: u32| {
                    let mut f = packed;
                    for (k, bit) in [MAP_ROUGH, MAP_METAL, MAP_HEIGHT, MAP_AO].into_iter().enumerate() {
                        if !maps[k].is_empty() {
                            f |= bit;
                        }
                    }
                    if pb.height_invert {
                        f |= MAP_HEIGHT_INVERT;
                    }
                    f as f32
                };
                let pbr2_of = |flags: f32| [pb.height_scale, pb.reflect_blur, flags, 0.0];
                let on_top = m.on_top;
                let (scale, _, centre) = m.model.to_scale_rotation_translation();
                if gex_assets::model::is_model(&m.mesh) {
                    let Some(Ok(model)) = self.models.get(&m.mesh) else { continue };
                    let data = model.data.clone();
                    // Source models sit in their rest pose already: pose them only when the bones move.
                    let skinned = data.is_skinned() && (!data.rest_is_bind || !m.animation.is_empty() || m.pose.is_some());
                    let has_lm = model.lightmap.is_some();
                    let mut mat = mat;
                    if has_lm {
                        mat[3] += 2.0;
                    }
                    let bc = m.model.transform_point3((data.min + data.max) * 0.5);
                    let br = (data.max - data.min).length() * 0.5 * scale.max_element() * if skinned { 1.5 } else { 1.0 };
                    let visible = in_view(bc, br);
                    if skinned && visible {
                        // Pose on the CPU and upload this object's own vertices.
                        let anim = data.animation(&m.animation);
                        let joints = if let Some(p) = &m.pose {
                            p.to_vec()
                        } else if m.blend < 1.0 && !m.prev_animation.is_empty() {
                            data.pose_blend(data.animation(&m.prev_animation), m.prev_time, anim, m.anim_time, m.blend)
                        } else {
                            data.pose(anim, m.anim_time)
                        };
                        let key = (m.object, m.mesh.clone());
                        let bufs = self.skinned.entry(key).or_insert_with(|| {
                            data.parts
                                .iter()
                                .map(|p| {
                                    device.create_buffer(&wgpu::BufferDescriptor {
                                        label: Some("skinned"),
                                        size: (p.positions.len().max(1) * std::mem::size_of::<mesh::Vertex>()) as u64,
                                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                                        mapped_at_creation: false,
                                    })
                                })
                                .collect()
                        });
                        for (i, p) in data.parts.iter().enumerate() {
                            let (pos, nor) = data.skin(p, &joints);
                            let verts: Vec<mesh::Vertex> = (0..pos.len()).map(|k| mesh::Vertex { pos: pos[k].into(), normal: nor[k].into(), uv: p.uvs[k].into(), uv2: p.uvs2.get(k).copied().unwrap_or_default().into() }).collect();
                            if !verts.is_empty() {
                                queue.write_buffer(&bufs[i], 0, bytemuck::cast_slice(&verts));
                            }
                        }
                    }
                    let model = match self.models.get(&m.mesh) {
                        Some(Ok(model)) => model,
                        _ => continue,
                    };
                    for (i, part) in model.parts.iter().enumerate() {
                        let pc = srgb_to_linear(part.color);
                        let c = [color[0] * pc[0], color[1] * pc[1], color[2] * pc[2], color[3] * pc[3]];
                        let texture = if m.texture.is_empty() { part.texture.clone() } else { m.texture.clone() };
                        // The model's own maps fill in what the object doesn't set.
                        let own = pb.model_maps && gs.material_maps;
                        let mut maps = own_maps.clone();
                        let mut packed = 0;
                        if own && maps[0].is_empty() && !part.metal_rough.is_empty() {
                            maps[0] = part.metal_rough.clone();
                            packed |= MAP_ROUGH_PACKED;
                        }
                        if own && maps[1].is_empty() && !part.metal_rough.is_empty() {
                            maps[1] = part.metal_rough.clone();
                            packed |= MAP_METAL_PACKED;
                        }
                        if own && maps[3].is_empty() {
                            maps[3] = part.occlusion.clone();
                        }
                        let normal = if m.normal_map.is_empty() && pb.model_maps && !part.normal.is_empty() { part.normal.clone() } else { m.normal_map.clone() };
                        let mut mat = mat;
                        mat[3] = (!normal.is_empty()) as i32 as f32 + if has_lm { 2.0 } else { 0.0 };
                        let pbr2 = pbr2_of(flags_of(&maps, packed));
                        draws.push(Draw3 {
                            geo: if skinned { Geo::Skinned(m.object, m.mesh.clone(), i) } else { Geo::Part(m.mesh.clone(), i) },
                            lightmap: if has_lm { m.mesh.clone() } else { String::new() },
                            texture,
                            normal,
                            maps,
                            shader: m.shader.clone(),
                            pixel,
                            blend,
                            on_top,
                            inst: inst.len() as u32,
                            two_sided: m.two_sided.unwrap_or(data.two_sided),
                            transparent: c[3] < 0.999 || blend != Blend::Normal || on_top,
                            shadow: m.cast_shadows && !(skinned && !visible),
                            depth,
                            visible,
                        });
                        inst.push(Instance { model: m.model.to_cols_array_2d(), color: c, uv, mat, extra0, extra1, extra2, pbr, pbr2 });
                    }
                } else if is_terrain(&m.mesh) {
                    let key = (m.heightmap.clone(), m.terrain_detail.clamp(1, 1024));
                    // Spans -0.5..0.5 across and 0..1 up in its own space.
                    let c = m.model.transform_point3(Vec3::new(0.0, 0.5, 0.0));
                    let pbr2 = pbr2_of(flags_of(&own_maps, 0));
                    draws.push(Draw3 {
                        geo: Geo::Terrain(key.0, key.1),
                        lightmap: String::new(),
                        texture: m.texture.clone(),
                        normal: m.normal_map.clone(),
                        maps: own_maps.clone(),
                        shader: m.shader.clone(),
                        pixel,
                        blend,
                        on_top,
                        inst: inst.len() as u32,
                        two_sided: m.two_sided.unwrap_or(false),
                        transparent: color[3] < 0.999 || blend != Blend::Normal || on_top,
                        shadow: m.cast_shadows,
                        depth,
                        visible: in_view(c, 0.87 * scale.max_element()),
                    });
                    inst.push(Instance { model: m.model.to_cols_array_2d(), color, uv, mat, extra0, extra1, extra2, pbr, pbr2 });
                } else {
                    let prim = mesh::primitive(&m.mesh);
                    let radius = match prim {
                        "cube" => 0.87,
                        "sphere" => 0.5,
                        _ => 0.71,
                    } * scale.max_element();
                    draws.push(Draw3 {
                        geo: Geo::Prim(prim),
                        lightmap: String::new(),
                        texture: m.texture.clone(),
                        normal: m.normal_map.clone(),
                        maps: own_maps.clone(),
                        shader: m.shader.clone(),
                        pixel,
                        blend,
                        on_top,
                        inst: inst.len() as u32,
                        two_sided: m.two_sided.unwrap_or(prim == "plane" || prim == "quad"),
                        transparent: color[3] < 0.999 || blend != Blend::Normal || on_top,
                        shadow: m.cast_shadows,
                        depth,
                        visible: in_view(centre, radius),
                    });
                    let pbr2 = pbr2_of(flags_of(&own_maps, 0));
                    inst.push(Instance { model: m.model.to_cols_array_2d(), color, uv, mat, extra0, extra1, extra2, pbr, pbr2 });
                }
            }
            // Opaque front to back (less overdraw), transparent back to front, "on top" last.
            draws.sort_by(|a, b| a.on_top.cmp(&b.on_top).then(a.transparent.cmp(&b.transparent)).then(if a.transparent { b.depth.total_cmp(&a.depth) } else { a.depth.total_cmp(&b.depth) }));
        }

        // ---- lights, shadows, globals ----
        let mut lights = [LightU { pos: [0.0; 4], dir: [0.0; 4], color: [0.0; 4], extra: [0.0; 4] }; MAX_LIGHTS];
        let max_lights = (gs.max_lights as usize).min(MAX_LIGHTS);
        let ls = lights_in_order(&list.lights, cams.eye, max_lights);
        let mut n = 0;
        for l in ls.iter().take(max_lights) {
            let kind = match l.kind {
                LightKind::Directional => 0.0,
                LightKind::Point => 1.0,
                LightKind::Spot => 2.0,
            };
            lights[n] = LightU {
                pos: [l.pos.x, l.pos.y, l.pos.z, kind],
                dir: [l.dir.x, l.dir.y, l.dir.z, l.angle.clamp(1.0, 89.0).to_radians().cos()],
                color: [l.color[0], l.color[1], l.color[2], l.range],
                extra: [l.softness, l.falloff, l.specular, l.shadow_bias],
            };
            n += 1;
        }
        let default_sun = list.lights.is_empty();
        if default_sun {
            // No lights in the blueprint: a soft default so things are visible.
            lights[0] = LightU { pos: [0.0; 4], dir: Vec3::new(-0.4, -1.0, -0.6).normalize().extend(0.0).into(), color: [0.85, 0.85, 0.85, 10.0], extra: [0.1, 2.0, 1.0, -1.0] };
            n = 1;
        }
        let sun_light = ls.first().filter(|l| l.kind == LightKind::Directional && l.shadows && max_lights > 0);
        let sun = sun_light.map(|l| l.dir).or(if default_sun { Some(Vec3::new(-0.4, -1.0, -0.6).normalize()) } else { None });
        let shadows = gs.shadows && cams.draw_3d && sun.is_some() && draws.iter().any(|d| d.shadow);
        let shadow_size = self.shadow_size;
        // Two shadow cascades: a sharp one near the camera, a coarser one out to the shadow distance.
        let far = (env.as_ref().map(|e| e.shadow_distance).unwrap_or(40.0) * gs.shadow_distance_scale).clamp(2.0, 2000.0);
        let near = (far * env.as_ref().map(|e| e.shadow_split).unwrap_or(0.25)).max(1.0);
        let cascade = |reach: f32| -> Mat4 {
            let Some(dir) = sun else { return Mat4::IDENTITY };
            let dir = dir.normalize_or(Vec3::NEG_Y);
            let lup = if dir.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
            // A sphere around the part of the view this cascade covers.
            let centre = cams.eye + fwd * reach * 0.5;
            let radius = reach * 0.6 + 1.0;
            let texel = radius * 2.0 / shadow_size as f32;
            let view = Mat4::look_at_rh(centre - dir * (radius + 80.0), centre, lup);
            // Snap to shadow texels so edges don't shimmer as the camera moves.
            let c = view.transform_point3(centre);
            let snap = Vec3::new((c.x / texel).round() * texel - c.x, (c.y / texel).round() * texel - c.y, 0.0);
            Mat4::orthographic_rh(-radius, radius, -radius, radius, 0.1, radius * 2.0 + 160.0) * Mat4::from_translation(snap) * view
        };
        let light_vp = cascade(near);
        let light_vp1 = cascade(far);
        let (ambient, fog_color, fog, sky_top, sky_horizon, ground) = match &env {
            Some(e) => (
                [e.ambient[0], e.ambient[1], e.ambient[2], 1.0],
                lin3(e.fog_color),
                [e.fog_start, e.fog_end, if gs.fog && ((!e.fog_exp && e.fog_end > e.fog_start) || (e.fog_exp && e.fog_density > 0.0)) { 1.0 } else { 0.0 }, shadows as i32 as f32],
                lin3(e.sky_top),
                lin3(e.sky_horizon),
                lin3(e.ground),
            ),
            None => ([0.18, 0.18, 0.22, 1.0], [0.0; 4], [0.0, 0.0, 0.0, shadows as i32 as f32], [0.0; 4], [0.0; 4], [0.0; 4]),
        };
        let g = Globals {
            vp3: cams.view_proj_3d.to_cols_array_2d(),
            vp2: cams.view_proj_2d.to_cols_array_2d(),
            inv_vp3: cams.view_proj_3d.inverse().to_cols_array_2d(),
            light_vp: light_vp.to_cols_array_2d(),
            light_vp1: light_vp1.to_cols_array_2d(),
            shadow: [near * 0.9, far, shadows as i32 as f32, 0.0],
            post: [env.as_ref().map(|e| e.bloom).unwrap_or(0.0), env.as_ref().map(|e| e.bloom_threshold).unwrap_or(0.8), time, 0.0],
            eye: cams.eye.extend(1.0).into(),
            ambient,
            fog_color,
            fog,
            sky_top,
            sky_horizon,
            ground,
            counts: [n as f32, (!sky_tex.is_empty()) as i32 as f32, 1.0 / shadow_size as f32, 0.0],
            light_opts: [gs.exposure * env.as_ref().map(|e| e.exposure).unwrap_or(1.0), gs.specular as i32 as f32, gs.normal_maps as i32 as f32, gs.lighting as i32 as f32],
            shadow_opts: [
                if gs.shadow_softness <= 0.0 { 1.0 } else { (gs.shadow_taps() as f32).sqrt() },
                gs.shadow_softness,
                gs.shadow_bias,
                sun_light.map(|l| l.shadow_strength).unwrap_or(1.0),
            ],
            fog_opts: [
                env.as_ref().is_some_and(|e| e.fog_exp) as i32 as f32,
                env.as_ref().map(|e| e.fog_density).unwrap_or(0.0),
                env.as_ref().map(|e| e.sky_energy).unwrap_or(1.0),
                gs.tonemap_id() as f32,
            ],
            grade0: [
                gs.brightness,
                gs.contrast * env.as_ref().map(|e| e.contrast).unwrap_or(1.0),
                gs.saturation * env.as_ref().map(|e| e.saturation).unwrap_or(1.0),
                gs.gamma,
            ],
            grade1: {
                let et = env.as_ref().map(|e| e.tint).unwrap_or([1.0; 4]);
                [gs.tint[0] * et[0], gs.tint[1] * et[1], gs.tint[2] * et[2], 1.0]
            },
            grade2: [(gs.vignette + env.as_ref().map(|e| e.vignette).unwrap_or(0.0)).min(1.0), gs.grain, (gs.antialiasing == "fxaa") as i32 as f32, 0.0],
            screen: [size[0] as f32, size[1] as f32, 1.0 / size[0] as f32, 1.0 / size[1] as f32],
            user: list.post_values,
            mat_opts: [gs.material_maps as i32 as f32, gs.height_maps as i32 as f32, gs.height_quality.clamp(4, 64) as f32, gs.reflections as i32 as f32],
            lights,
        };
        let mut g = g;
        let env_neutral = env.as_ref().is_none_or(|e| e.contrast == 1.0 && e.saturation == 1.0 && e.tint == [1.0; 4] && e.vignette == 0.0);
        let grade = !(gs.color_neutral() && env_neutral);
        g.grade2[3] = grade as i32 as f32;
        let final_pass = grade || g.grade2[2] > 0.5;
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        queue.write_buffer(&self.shadow_globals, 0, bytemuck::bytes_of(&light_vp.to_cols_array_2d()));
        queue.write_buffer(&self.shadow_globals1, 0, bytemuck::bytes_of(&light_vp1.to_cols_array_2d()));

        // ---- sprites ----
        // Batches: (texture, pixel filtering, blend, first instance, count).
        let mut sprite_batches: Vec<SpriteBatch> = Vec::new();
        let mut light_batches: Vec<SpriteBatch> = Vec::new();
        let lit_2d = gs.lights_2d && cams.draw_2d && list.ambient_2d[..3].iter().any(|c| *c < 0.999);
        if cams.draw_2d {
            // What the view shows, in world pixels (for repeating backgrounds).
            let inv = cams.view_proj_2d.inverse();
            let (mut vis_lo, mut vis_hi) = (gex_core::glam::Vec2::splat(f32::MAX), gex_core::glam::Vec2::splat(f32::MIN));
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let p = inv.transform_point3(Vec3::new(x, y, 0.0)).truncate();
                vis_lo = vis_lo.min(p);
                vis_hi = vis_hi.max(p);
            }
            let cam_c = list.camera2d.map(|c| c.center).unwrap_or_default();
            // k: how much of the texture the picture covers, then 1 when the 2D light map darkens it.
            let push = |inst: &mut Vec<Instance>, batches: &mut Vec<SpriteBatch>, model: Mat4, color: [f32; 4], uv: [f32; 4], tex: &str, pixel: bool, blend: Blend, fx: ([f32; 4], [f32; 4], &str), k: [f32; 3]| {
                let start = inst.len() as u32;
                let mut i = Instance::flat(model, color, uv);
                i.mat = fx.0;
                i.extra0 = fx.1;
                i.extra1 = [1.0 - k[0], 1.0 - k[1], k[2], 0.0];
                // A canvas holds its colors premultiplied by alpha: the shader is told so.
                if is_canvas(tex) {
                    i.color[3] -= 2.0;
                }
                inst.push(i);
                match batches.last_mut() {
                    Some(b) if b.0 == tex && b.1 == pixel && b.2 == blend && b.5 == fx.2 => b.4 += 1,
                    _ => batches.push((tex.to_string(), pixel, blend, start, 1, fx.2.to_string())),
                }
            };
            // The sprites and the text pictures, merged in layer order (text after sprites of
            // the same layer).
            let mut merged: Vec<&gex_core::render::Sprite> = Vec::with_capacity(list.sprites.len() + text_sprites.len());
            {
                let (mut a, mut b) = (list.sprites.iter().peekable(), text_sprites.iter().peekable());
                loop {
                    match (a.peek(), b.peek()) {
                        (Some(x), Some(y)) => {
                            if x.layer <= y.layer {
                                merged.push(a.next().unwrap());
                            } else {
                                merged.push(b.next().unwrap());
                            }
                        }
                        (Some(_), None) => merged.push(a.next().unwrap()),
                        (None, Some(_)) => merged.push(b.next().unwrap()),
                        (None, None) => break,
                    }
                }
            }
            for s in merged {
                // Unit quad → sprite rectangle (optionally centered), then the object's transform.
                let off = (-s.pivot * s.size).extend(0.0);
                let local = Mat4::from_translation(off) * Mat4::from_scale(Vec3::new(s.size.x, s.size.y, 1.0));
                let pixel = s.pixel.unwrap_or(sprite_pixel);
                if !self.texture_ready(&s.texture, pixel) {
                    // Still loading: in the editor, a faint box where it goes.
                    if overlay.placeholders {
                        let model = s.model * local;
                        push(&mut inst, &mut sprite_batches, model, [0.5, 0.5, 0.55, 0.25], [0.0, 0.0, 1.0, 1.0], "", true, Blend::Normal, ([0.0; 4], [0.0; 4], ""), [1.0, 1.0, 0.0]);
                    }
                    continue;
                }
                let (tex_size, k) = { let t = self.tex(&s.texture, pixel); (t.size, t.uv_k) };
                // Lit sprites are darkened by the 2D light map as they're drawn (each in its own
                // place among the others, lit or not). (Multiply-blended ones darken what's
                // under them, which is lit already.)
                let k = [k[0], k[1], if lit_2d && s.lit && s.blend != Blend::Multiply { 1.0 } else { 0.0 }];
                let batches = &mut sprite_batches;
                let mut uv = region_uv(s.region, tex_size);
                if s.flip[0] {
                    uv.swap(0, 2);
                }
                if s.flip[1] {
                    uv.swap(1, 3);
                }
                // Parallax: far things (below 1) follow the camera part of the way.
                let shift = cam_c * (gex_core::glam::Vec2::ONE - s.parallax);
                let model = Mat4::from_translation(shift.extend(0.0)) * s.model * local;
                let color = srgb_to_linear(s.color);
                if s.repeat[0] || s.repeat[1] {
                    let (mut lo, mut hi) = (gex_core::glam::Vec2::splat(f32::MAX), gex_core::glam::Vec2::splat(f32::MIN));
                    for c in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(1.0, 1.0, 0.0)] {
                        let p = model.transform_point3(c).truncate();
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                    let size = (hi - lo).max(gex_core::glam::Vec2::splat(1.0));
                    let range = |axis: usize, on: bool| -> (i32, i32) {
                        if !on {
                            return (0, 0);
                        }
                        let a = ((vis_lo[axis] - hi[axis]) / size[axis]).ceil() as i32;
                        let b = ((vis_hi[axis] - lo[axis]) / size[axis]).floor() as i32;
                        (a.max(-200), b.min(200))
                    };
                    let (x0, x1) = range(0, s.repeat[0]);
                    let (y0, y1) = range(1, s.repeat[1]);
                    for ky in y0..=y1 {
                        for kx in x0..=x1 {
                            let t = Mat4::from_translation(Vec3::new(kx as f32 * size.x, ky as f32 * size.y, 0.0));
                            push(&mut inst, batches, t * model, color, uv, &s.texture, pixel, s.blend, (s.effects, s.values, &s.shader), k);
                        }
                    }
                } else {
                    // Off the screen: nothing to draw (big levels, tile maps).
                    let corners = [model.w_axis, model.w_axis + model.x_axis, model.w_axis + model.y_axis, model.w_axis + model.x_axis + model.y_axis];
                    let (mut lo, mut hi) = (gex_core::glam::Vec2::splat(f32::MAX), gex_core::glam::Vec2::splat(f32::MIN));
                    for c in corners {
                        let p = gex_core::glam::Vec2::new(c.x, c.y);
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                    if hi.x < vis_lo.x || hi.y < vis_lo.y || lo.x > vis_hi.x || lo.y > vis_hi.y {
                        continue;
                    }
                    if s.slice > 0.0 && !s.texture.is_empty() {
                        // Nine-slice: corners at the picture's own size, edges stretched one
                        // way, the middle both.
                        let (w, h) = (s.size.x, s.size.y);
                        let (rw, rh) = (tex_size[0] as f32 * (uv[2] - uv[0]).abs(), tex_size[1] as f32 * (uv[3] - uv[1]).abs());
                        let (lx, ly) = (s.slice.min(w.abs() / 2.0), s.slice.min(h.abs() / 2.0));
                        let (tx, ty) = (s.slice.min(rw / 2.0) / rw.max(1.0), s.slice.min(rh / 2.0) / rh.max(1.0));
                        let xs = [0.0, lx, w - lx, w];
                        let ys = [0.0, ly, h - ly, h];
                        let us = [0.0, tx, 1.0 - tx, 1.0];
                        let vs = [0.0, ty, 1.0 - ty, 1.0];
                        let base = Mat4::from_translation(shift.extend(0.0)) * s.model * Mat4::from_translation((-s.pivot * s.size).extend(0.0));
                        for r in 0..3 {
                            for c in 0..3 {
                                let (pw, ph) = (xs[c + 1] - xs[c], ys[r + 1] - ys[r]);
                                if pw.abs() < 1e-4 || ph.abs() < 1e-4 {
                                    continue;
                                }
                                let m = base * Mat4::from_translation(Vec3::new(xs[c], ys[r], 0.0)) * Mat4::from_scale(Vec3::new(pw, ph, 1.0));
                                let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
                                let part = [lerp(uv[0], uv[2], us[c]), lerp(uv[1], uv[3], vs[r]), lerp(uv[0], uv[2], us[c + 1]), lerp(uv[1], uv[3], vs[r + 1])];
                                push(&mut inst, batches, m, color, part, &s.texture, pixel, s.blend, (s.effects, s.values, &s.shader), k);
                            }
                        }
                        continue;
                    }
                    push(&mut inst, batches, model, color, uv, &s.texture, pixel, s.blend, (s.effects, s.values, &s.shader), k);
                }
            }
            if lit_2d {
                for l in &list.lights_2d {
                    let model = Mat4::from_translation(Vec3::new(l.pos.x - l.radius, l.pos.y - l.radius, 0.0)) * Mat4::from_scale(Vec3::new(l.radius * 2.0, l.radius * 2.0, 1.0));
                    let tex = if l.texture.is_empty() { "@glow" } else { l.texture.as_str() };
                    push(&mut inst, &mut light_batches, model, srgb_to_linear(l.color), [0.0, 0.0, 1.0, 1.0], tex, true, Blend::Add, ([0.0; 4], [0.0; 4], ""), [1.0, 1.0, 0.0]);
                }
            }
        }
        // ---- what's drawn into canvases, in their own pixels ----
        let mut canvas_jobs: Vec<CanvasJob> = Vec::new();
        let mut canvas_lines: Vec<(usize, Vec<([f32; 2], [f32; 2], [f32; 4])>)> = Vec::new();
        let canvas_draws = self.canvas_draws(device, queue, vfs, &list.canvases, sprite_pixel);
        for (c, last_try) in &canvas_draws {
            let Some(cv) = self.canvases.get(&c.key) else { continue };
            let clear = (c.clear || cv.fresh).then_some(c.clear_color);
            // What's not loaded yet (see CanvasWait).
            let (inst_from, mut missing) = (inst.len(), false);
            let mut cg = g;
            cg.vp2 = Mat4::orthographic_rh(0.0, cv.size[0] as f32, cv.size[1] as f32, 0.0, -1000.0, 1000.0).to_cols_array_2d();
            queue.write_buffer(&cv.globals, 0, bytemuck::bytes_of(&cg));
            let mut texts = Vec::new();
            for l in &c.labels {
                if let Some(t) = self.text_sprite(device, queue, vfs, l, l.model.x_axis.truncate().length().max(1e-4)) {
                    texts.push(t);
                }
            }
            let mut all: Vec<&gex_core::render::Sprite> = c.sprites.iter().chain(texts.iter()).collect();
            all.sort_by(|a, b| a.layer.total_cmp(&b.layer));
            let mut batches: Vec<SpriteBatch> = Vec::new();
            for s in all {
                let pixel = s.pixel.unwrap_or(sprite_pixel);
                self.request_texture(device, queue, vfs, &s.texture, pixel, true);
                if s.texture == c.key {
                    continue;
                }
                if !self.texture_ready(&s.texture, pixel) {
                    missing |= !s.texture.starts_with(gex_core::video::PREFIX);
                    continue;
                }
                let (tsize, k) = { let t = self.tex(&s.texture, pixel); (t.size, t.uv_k) };
                let mut uv = region_uv(s.region, tsize);
                if s.flip[0] {
                    uv.swap(0, 2);
                }
                if s.flip[1] {
                    uv.swap(1, 3);
                }
                let off = (-s.pivot * s.size).extend(0.0);
                let model = s.model * Mat4::from_translation(off) * Mat4::from_scale(Vec3::new(s.size.x, s.size.y, 1.0));
                let start = inst.len() as u32;
                let mut i = Instance::flat(model, srgb_to_linear(s.color), uv);
                i.mat = s.effects;
                i.extra0 = s.values;
                i.extra1 = [1.0 - k[0], 1.0 - k[1], 0.0, 0.0];
                if is_canvas(&s.texture) {
                    i.color[3] -= 2.0;
                }
                inst.push(i);
                match batches.last_mut() {
                    Some(b) if b.0 == s.texture && b.1 == pixel && b.2 == s.blend && b.5 == s.shader => b.4 += 1,
                    _ => batches.push((s.texture.clone(), pixel, s.blend, start, 1, s.shader.clone())),
                }
            }
            if missing && !last_try {
                // Drawn again, from its clear, once everything is loaded. Without a clear it's
                // left for then, so nothing is drawn twice or in the wrong order.
                let mut again = c.clone().into_owned();
                again.clear = clear.is_some();
                self.canvas_wait.insert(c.key.clone(), CanvasWait { since: now, draws: vec![again] });
                if clear.is_none() {
                    inst.truncate(inst_from);
                    continue;
                }
            }
            canvas_lines.push((canvas_jobs.len(), c.lines.clone()));
            canvas_jobs.push(CanvasJob { key: c.key.clone(), clear, batches, lines: 0..0 });
        }
        if !inst.is_empty() {
            upload(device, queue, &mut self.instances, bytemuck::cast_slice(&inst), wgpu::BufferUsages::VERTEX);
        }

        // ---- lines ----
        // 3D lines are clipped to the view here: some drivers (llvmpipe, at least) draw
        // lines that run far outside the view as huge filled shapes.
        let m = cams.view_proj_3d;
        let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
        let planes = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2];
        let mut lines: Vec<LineVertex> = Vec::with_capacity(overlay.lines_3d.len());
        'next: for pair in overlay.lines_3d.as_chunks::<2>().0 {
            let (a, b) = (Vec3::from(pair[0].pos).extend(1.0), Vec3::from(pair[1].pos).extend(1.0));
            let (mut t0, mut t1) = (0.0f32, 1.0f32);
            for p in &planes {
                let (da, db) = (p.dot(a), p.dot(b));
                if da < 0.0 && db < 0.0 {
                    continue 'next;
                }
                if da < 0.0 {
                    t0 = t0.max(da / (da - db));
                } else if db < 0.0 {
                    t1 = t1.min(da / (da - db));
                }
            }
            if t0 >= t1 {
                continue;
            }
            let (mut va, mut vb) = (pair[0], pair[1]);
            va.pos = a.lerp(b, t0).truncate().into();
            vb.pos = a.lerp(b, t1).truncate().into();
            lines.push(va);
            lines.push(vb);
        }
        let n3 = lines.len() as u32;
        for (a, b, c) in &list.lines_2d {
            lines.push(LineVertex { pos: [a[0], a[1], 0.0], color: *c, space: 1.0 });
            lines.push(LineVertex { pos: [b[0], b[1], 0.0], color: *c, space: 1.0 });
        }
        lines.extend_from_slice(&overlay.lines_2d);
        let n2 = lines.len() as u32 - n3;
        for (j, ls) in canvas_lines {
            let start = lines.len() as u32;
            for (a, b, c) in ls {
                lines.push(LineVertex { pos: [a[0], a[1], 0.0], color: c, space: 1.0 });
                lines.push(LineVertex { pos: [b[0], b[1], 0.0], color: c, space: 1.0 });
            }
            canvas_jobs[j].lines = start..lines.len() as u32;
        }
        if !lines.is_empty() {
            upload(device, queue, &mut self.lines, bytemuck::cast_slice(&lines), wgpu::BufferUsages::VERTEX);
        }

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("gex frame") });
        // Material bind groups for this frame's draws.
        let mat_key = |d: &Draw3| MatKey { texture: d.texture.clone(), normal: d.normal.clone(), lightmap: d.lightmap.clone(), pixel: d.pixel, maps: d.maps.clone(), sky: sky_tex.clone() };
        let keys: Vec<MatKey> = draws.iter().map(mat_key).collect();
        for k in &keys {
            self.material(device, queue, vfs, k);
        }
        // ---- shadow pass: two cascades side by side in one atlas ----
        if shadows {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gex shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipe);
            pass.set_vertex_buffer(1, self.instances.as_ref().unwrap().slice(..));
            for (k, bg) in [&self.shadow_bg, &self.shadow_bg1].into_iter().enumerate() {
                pass.set_viewport((k as u32 * shadow_size) as f32, 0.0, shadow_size as f32, shadow_size as f32, 0.0, 1.0);
                pass.set_bind_group(0, bg, &[]);
                for d in draws.iter().filter(|d| d.shadow && !d.transparent) {
                    if let Some((vb, ib, count)) = self.geo(&d.geo) {
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..count, 0, d.inst..d.inst + 1);
                    }
                }
            }
        }
        // ---- 2D light map: the ambient dark, with lights added in ----
        if lit_2d {
            let t = self.target.as_ref().unwrap();
            let a = list.ambient_2d;
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gex 2d lights"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.light.0,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: a[0] as f64, g: a[1] as f64, b: a[2] as f64, a: 1.0 }), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if !light_batches.is_empty() {
                pass.set_pipeline(&self.light2d_pipe);
                pass.set_bind_group(0, &self.globals_bg, &[]);
                pass.set_vertex_buffer(0, self.quad.vb.slice(..));
                pass.set_vertex_buffer(1, self.instances.as_ref().unwrap().slice(..));
                pass.set_index_buffer(self.quad.ib.slice(..), wgpu::IndexFormat::Uint32);
                for (tex, px, _, start, count, _) in &light_batches {
                    pass.set_bind_group(1, &self.tex(tex, *px).bind, &[]);
                    pass.draw_indexed(0..self.quad.count, 0, *start..start + count);
                }
            }
        }
        // ---- canvases: drawn into first, so the frame shows what they have now ----
        for job in &canvas_jobs {
            let Some(cv) = self.canvases.get(&job.key) else { continue };
            let load = match job.clear {
                // Kept premultiplied by alpha (see is_canvas).
                Some(c) => wgpu::LoadOp::Clear(wgpu::Color { r: (c[0] * c[3]) as f64, g: (c[1] * c[3]) as f64, b: (c[2] * c[3]) as f64, a: c[3] as f64 }),
                None => wgpu::LoadOp::Load,
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gex canvas"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &cv.view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &cv.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &cv.globals_bg, &[]);
            if !job.batches.is_empty() {
                self.draw_sprites(&mut pass, &job.batches);
            }
            if !job.lines.is_empty() {
                pass.set_pipeline(&self.line2_pipe);
                pass.set_vertex_buffer(0, self.lines.as_ref().unwrap().slice(..));
                pass.draw(job.lines.clone(), 0..1);
            }
        }
        for job in &canvas_jobs {
            if let Some(cv) = self.canvases.get_mut(&job.key) {
                cv.fresh = false;
            }
        }
        // ---- main pass ----
        // Sprites whose shader reads the picture under them (screen_texture) start a new pass,
        // after the picture so far is copied for them to read: the sprites are drawn in parts.
        let mut parts: Vec<std::ops::Range<usize>> = Vec::new();
        if cams.draw_2d {
            let mut from = 0;
            for (i, b) in sprite_batches.iter().enumerate() {
                if i > from && self.batch_reads_screen(b) && !self.batch_reads_screen(&sprite_batches[i - 1]) {
                    parts.push(from..i);
                    from = i;
                }
            }
            parts.push(from..sprite_batches.len());
        }
        let split = parts.len() > 1 || sprite_batches.first().is_some_and(|b| cams.draw_2d && self.batch_reads_screen(b));
        {
            let t = self.target.as_ref().unwrap();
            let lc = list.clear;
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gex"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: lc[0] as f64, g: lc[1] as f64, b: lc[2] as f64, a: lc[3] as f64 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: if split { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard } }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.globals_bg, &[]);
            if cams.draw_3d && env.is_some() && gs.sky {
                pass.set_pipeline(&self.sky_pipe);
                pass.set_bind_group(1, &self.tex_whole(&sky_tex).bind, &[]);
                pass.draw(0..3, 0..1);
            }
            if cams.draw_3d && !draws.is_empty() {
                pass.set_vertex_buffer(1, self.instances.as_ref().unwrap().slice(..));
                let mut current: Option<usize> = None;
                let customs: Vec<&str> = {
                    let mut v: Vec<&str> = draws.iter().map(|d| d.shader.as_str()).filter(|s| !s.is_empty()).collect();
                    v.sort();
                    v.dedup();
                    v
                };
                for d in draws.iter().filter(|d| d.visible) {
                    let custom = match self.custom.get(&d.shader) {
                        Some(Ok(p)) => Some((customs.iter().position(|c| *c == d.shader).unwrap_or(0), p)),
                        _ => None,
                    };
                    let which = match custom {
                        Some((k, _)) => 10 + k,
                        None if d.on_top => 5,
                        None if d.blend == Blend::Add => 3,
                        None if d.blend == Blend::Multiply => 4,
                        None if d.transparent => 2,
                        None if d.two_sided => 1,
                        None => 0,
                    };
                    if current != Some(which) {
                        pass.set_pipeline(match (which, custom) {
                            (_, Some((_, p))) => p,
                            (0, _) => &self.mesh_pipe,
                            (1, _) => &self.mesh_pipe_2s,
                            (3, _) => &self.add_pipe,
                            (4, _) => &self.mul_pipe,
                            (5, _) => &self.top_pipe,
                            _ => &self.alpha_pipe,
                        });
                        current = Some(which);
                    }
                    let Some((vb, ib, count)) = self.geo(&d.geo) else { continue };
                    let Some(mat) = self.materials.get(&mat_key(d)) else { continue };
                    pass.set_bind_group(1, mat, &[]);
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..count, 0, d.inst..d.inst + 1);
                }
            }
            if n3 > 0 && cams.draw_3d {
                pass.set_pipeline(&self.line3_pipe);
                pass.set_vertex_buffer(0, self.lines.as_ref().unwrap().slice(..));
                pass.draw(0..n3, 0..1);
            }
            // The light map over what's there before the sprites (the background, 3D): the
            // sprites light themselves as they're drawn.
            if lit_2d {
                pass.set_pipeline(&self.multiply_pipe);
                pass.set_bind_group(1, &t.light.1, &[]);
                pass.draw(0..3, 0..1);
            }
            let first_reads = sprite_batches.first().is_some_and(|b| self.batch_reads_screen(b));
            if cams.draw_2d && !sprite_batches.is_empty() && !first_reads {
                self.draw_sprites(&mut pass, &sprite_batches[parts[0].clone()]);
            }
            if n2 > 0 && !split {
                pass.set_pipeline(&self.line2_pipe);
                pass.set_vertex_buffer(0, self.lines.as_ref().unwrap().slice(..));
                pass.draw(n3..n3 + n2, 0..1);
            }
        }
        if split {
            let t = self.target.as_ref().unwrap();
            let first_reads = self.batch_reads_screen(&sprite_batches[0]);
            for (k, part) in parts.iter().enumerate() {
                if k == 0 && !first_reads {
                    continue;
                }
                enc.copy_texture_to_texture(t.color.as_image_copy(), t.post_tex.as_image_copy(), wgpu::Extent3d { width: t.size[0], height: t.size[1], depth_or_array_layers: 1 });
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("gex, sprites reading the screen"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &t.depth_view,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &self.globals_bg, &[]);
                self.draw_sprites(&mut pass, &sprite_batches[part.clone()]);
                if k + 1 == parts.len() && n2 > 0 {
                    pass.set_pipeline(&self.line2_pipe);
                    pass.set_vertex_buffer(0, self.lines.as_ref().unwrap().slice(..));
                    pass.draw(n3..n3 + n2, 0..1);
                }
            }
        }
        // ---- bloom: bright parts, blurred (more passes = wider), added back ----
        if gs.bloom && env.as_ref().is_some_and(|e| e.bloom > 0.0) {
            let t = self.target.as_ref().unwrap();
            let mut steps: Vec<(&wgpu::RenderPipeline, &wgpu::TextureView, &wgpu::BindGroup, bool)> = vec![(&self.bright_pipe, &t.bloom_a.0, &t.color_bind, false)];
            for _ in 0..gs.bloom_quality.clamp(1, 4) {
                steps.push((&self.blur_h_pipe, &t.bloom_b.0, &t.bloom_a.1, false));
                steps.push((&self.blur_v_pipe, &t.bloom_a.0, &t.bloom_b.1, false));
            }
            steps.push((&self.bloom_add_pipe, &t.view, &t.bloom_a.1, true));
            for (pipe, view, src, keep) in steps {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("gex bloom"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: if keep { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::BLACK) }, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(pipe);
                pass.set_bind_group(0, &self.globals_bg, &[]);
                pass.set_bind_group(1, src, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        // ---- last pass: edge smoothing (FXAA) and the color settings ----
        if final_pass {
            let t = self.target.as_ref().unwrap();
            enc.copy_texture_to_texture(t.color.as_image_copy(), t.post_tex.as_image_copy(), wgpu::Extent3d { width: t.size[0], height: t.size[1], depth_or_array_layers: 1 });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gex final"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.final_pipe);
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.set_bind_group(1, &t.post.1, &[]);
            pass.draw(0..3, 0..1);
        }
        // ---- the project's own full-screen shader, over the finished picture ----
        let post = gs.post_shader.0.clone();
        if !post.is_empty() {
            self.ensure_post_shader(device, vfs, &post);
            if let Some(Ok(pipe)) = self.post_custom.get(&post) {
                let t = self.target.as_ref().unwrap();
                enc.copy_texture_to_texture(t.color.as_image_copy(), t.post_tex.as_image_copy(), wgpu::Extent3d { width: t.size[0], height: t.size[1], depth_or_array_layers: 1 });
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("gex post shader"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(pipe);
                pass.set_bind_group(0, &self.globals_bg, &[]);
                pass.set_bind_group(1, &t.post.1, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        queue.submit([enc.finish()]);
        // Forget skinned buffers of objects that weren't drawn.
        let live: std::collections::HashSet<(ObjectId, String)> = list.meshes.iter().map(|m| (m.object, m.mesh.clone())).collect();
        self.skinned.retain(|k, _| live.contains(k));
        new_target
    }
}

/// The lights, those to use first when there are more than `most`.
fn lights_in_order(lights: &[gex_core::render::LightDraw], eye: Vec3, most: usize) -> Vec<&gex_core::render::LightDraw> {
    let mut ls: Vec<_> = lights.iter().collect();
    let sun = |l: &gex_core::render::LightDraw| l.kind == LightKind::Directional;
    // The shadow-casting sun goes first (the shader shadows light 0).
    ls.sort_by_key(|l| !(sun(l) && l.shadows));
    // More than can be used at once: the suns, then those that reach nearest the camera.
    if ls.len() > most {
        let far = |l: &gex_core::render::LightDraw| if sun(l) { f32::NEG_INFINITY } else { l.pos.distance(eye) - l.range };
        ls.sort_by(|a, b| (!(sun(a) && a.shadows)).cmp(&!(sun(b) && b.shadows)).then(far(a).total_cmp(&far(b))));
    }
    ls
}

#[cfg(test)]
mod tests {
    use egui_wgpu::wgpu;

    /// More lights than can be used: the sun and the ones nearest the camera are.
    #[test]
    fn the_nearest_lights_are_used() {
        use gex_core::render::{LightDraw, LightKind};
        let light = |kind, x: f32, shadows| LightDraw { kind, pos: super::Vec3::new(x, 0.0, 0.0), dir: super::Vec3::NEG_Y, color: [1.0; 3], range: 5.0, angle: 30.0, shadows, softness: 0.0, falloff: 2.0, specular: 1.0, shadow_strength: 1.0, shadow_bias: -1.0 };
        let mut all: Vec<_> = (0..40).map(|i| light(LightKind::Point, i as f32 * 10.0, false)).collect();
        all.push(light(LightKind::Directional, 0.0, true));
        let xs = |eye: f32, most: usize| super::lights_in_order(&all, super::Vec3::new(eye, 0.0, 0.0), most).iter().take(most.min(4)).map(|l| (l.kind, l.pos.x)).collect::<Vec<_>>();
        let (sun, at) = ((LightKind::Directional, 0.0), |x: f32| (LightKind::Point, x));
        assert_eq!(xs(391.0, 4), [sun, at(390.0), at(380.0), at(370.0)]);
        assert_eq!(xs(0.0, 4), [sun, at(0.0), at(10.0), at(20.0)]);
        assert_eq!(xs(391.0, 64), [sun, at(0.0), at(10.0), at(20.0)], "all fit: as they are");
    }

    /// The shaders parse and validate (a bad shader would otherwise only show when drawing).
    #[test]
    fn shaders_are_valid() {
        for (name, src) in [("shaders.wgsl", include_str!("shaders.wgsl")), ("shadow.wgsl", include_str!("shadow.wgsl"))] {
            let module = wgpu::naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}: {}", name, e.emit_to_string(src)));
            wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{}: {}", name, e.emit_to_string(src)));
        }
        // A custom material shader built on them.
        let src = super::custom_source("test.wgsl", "fn material(base: vec4<f32>, uv: vec2<f32>, world: vec3<f32>, normal: vec3<f32>, time: f32) -> vec4<f32> {\n    return base;\n}");
        let module = wgpu::naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("custom: {}", e.emit_to_string(&src)));
        wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all()).validate(&module).unwrap_or_else(|e| panic!("custom: {}", e.emit_to_string(&src)));
    }

    /// Browsers check shaders more strictly than wgpu does. Writes every kind of source GEX hands
    /// over into GEX_SHADERS_OUT, for .github/ci/shader-check.js to try in Chromium.
    #[test]
    #[ignore = "needs GEX_SHADERS_OUT"]
    fn write_shaders_for_a_browser() {
        use gex_core::shader_graph::{Graph, Kind, Link, Node, OPS, OUTPUT};
        let dir = std::path::PathBuf::from(std::env::var("GEX_SHADERS_OUT").unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        let source = |kind: Kind, user: &str| match kind {
            Kind::Sprite => super::gpu::sprite_source("t", user),
            Kind::Post => super::resources::post_source("t", user),
            Kind::Material => super::custom_source("t", user),
        };
        let mut all = vec![("shaders".to_string(), include_str!("shaders.wgsl").to_string()), ("shadow".into(), include_str!("shadow.wgsl").into())];
        // Hand-written ones that read a texture inside an if.
        let ifs = "    if (uv.x > 0.5) {\n        return TEX;\n    }\n    return base;\n}";
        let sprite = "fn sprite(base: vec4<f32>, uv: vec2<f32>, world: vec2<f32>, time: f32, values: vec4<f32>) -> vec4<f32> {\n";
        all.push(("sprite-if".into(), source(Kind::Sprite, &format!("{sprite}{}", ifs.replace("TEX", "sprite_texture(uv)")))));
        all.push(("sprite-screen".into(), source(Kind::Sprite, &format!("{sprite}{}", ifs.replace("TEX", "screen_texture(screen_uv_here())")))));
        all.push(("material-if".into(), source(Kind::Material, &format!("fn material(base: vec4<f32>, uv: vec2<f32>, world: vec3<f32>, normal: vec3<f32>, time: f32) -> vec4<f32> {{\n{}", ifs.replace("TEX", "textureSample(tex, samp, uv)")))));
        for kind in Kind::ALL {
            for op in OPS.iter().filter(|o| o.name != OUTPUT) {
                let mut g = Graph::new(kind);
                g.links.clear();
                g.nodes.push(Node { id: 3, op: op.name.into(), ..Default::default() });
                g.links.push(Link { from: 3, out: 0, to: 2, input: 0 });
                for i in 0..op.inputs.len() {
                    g.links.push(Link { from: 1, out: 0, to: 3, input: i });
                }
                all.push((format!("{kind:?}-{}", op.name), source(kind, &g.to_wgsl().unwrap())));
            }
        }
        for (name, src) in all {
            std::fs::write(dir.join(name.replace(|c: char| !c.is_alphanumeric() && c != '-', "_") + ".wgsl"), src).unwrap();
        }
    }

    /// Sprite shaders can read where they are on screen and (when they use it) what's under them.
    #[test]
    fn sprite_shaders_reading_the_screen_build() {
        let plain = "fn sprite(base: vec4<f32>, uv: vec2<f32>, world: vec2<f32>, time: f32, values: vec4<f32>) -> vec4<f32> {\n    return base * screen_uv_here().x;\n}";
        let screen = "fn sprite(base: vec4<f32>, uv: vec2<f32>, world: vec2<f32>, time: f32, values: vec4<f32>) -> vec4<f32> {\n    return screen_texture(screen_uv_here() + vec2<f32>(0.01, 0.0));\n}";
        assert!(!super::gpu::reads_screen(plain) && super::gpu::reads_screen(screen));
        for user in [plain, screen] {
            let src = super::gpu::sprite_source("t.wgsl", user);
            let module = wgpu::naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("sprite: {}", e.emit_to_string(&src)));
            wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all()).validate(&module).unwrap_or_else(|e| panic!("sprite: {}", e.emit_to_string(&src)));
        }
    }

    #[test]
    fn every_node_shader_box_makes_valid_wgsl() {
        use gex_core::shader_graph::{Graph, Kind, Link, Node, OPS, OUTPUT};
        for kind in Kind::ALL {
            for op in OPS.iter().filter(|o| o.name != OUTPUT) {
                for out in 0..op.outputs.len() {
                    // The box with its inputs left as they are, into the output; and every
                    // input wired from a color (so "any" boxes work on colors too).
                    for wired in [false, true] {
                        let mut g = Graph::new(kind);
                        g.links.clear();
                        g.nodes.push(Node { id: 3, op: op.name.into(), ..Default::default() });
                        g.links.push(Link { from: 3, out, to: 2, input: 0 });
                        if wired {
                            for i in 0..op.inputs.len() {
                                g.links.push(Link { from: 1, out: 0, to: 3, input: i });
                            }
                            // A material's emission and normal from the box too.
                            g.links.push(Link { from: 3, out, to: 2, input: 1 });
                            g.links.push(Link { from: 3, out, to: 2, input: 2 });
                        }
                        let user = g.to_wgsl().unwrap();
                        let src = match kind {
                            Kind::Sprite => super::gpu::sprite_source("t.jshader", &user),
                            Kind::Post => super::resources::post_source("t.jshader", &user),
                            Kind::Material => super::custom_source("t.jshader", &user),
                        };
                        let what = format!("{:?} {} output {} wired {}", kind, op.name, out, wired);
                        let module = wgpu::naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}: {}\n{}", what, e.emit_to_string(&src), user));
                        wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all()).validate(&module).unwrap_or_else(|e| panic!("{}: {}\n{}", what, e.emit_to_string(&src), user));
                    }
                }
            }
        }
    }
}
