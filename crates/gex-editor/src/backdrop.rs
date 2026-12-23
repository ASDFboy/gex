//! Theme effects the graphics card draws (see egui_wgpu::Backdrop in GEX's copy): real blur of
//! what's behind a surface, and themes' own WGSL shaders. Only the part of the window a surface
//! covers is copied and worked on, so the cost follows the size of what's blurred.
//!
//! Blur is a dual Kawase blur: halved a few times, then doubled back, each step a handful of
//! texture reads (cheap even for big radii).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use eframe::egui::{Color32, Rect};
use egui_wgpu::wgpu;
use wgpu::util::DeviceExt as _;

const COMMON: &str = r#"diagnostic(off, derivative_uniformity);
struct U {
    rect: vec4<f32>,
    src_size: vec2<f32>,
    dst_size: vec2<f32>,
    corners: vec4<f32>,
    tint: vec4<f32>,
    misc: vec4<f32>,
    region: vec4<f32>,
};
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;
@group(0) @binding(2) var<uniform> u: U;

struct VO {
    @builtin(position) pos: vec4<f32>,
    @location(0) px: vec2<f32>,
};

@vertex fn vs(@builtin(vertex_index) i: u32) -> VO {
    var c = array<vec2<f32>, 6>(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0));
    let p = mix(u.rect.xy, u.rect.zw, c[i]);
    var o: VO;
    o.pos = vec4(p / u.dst_size * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    o.px = p;
    return o;
}

fn tap(p: vec2<f32>) -> vec4<f32> {
    let q = clamp(p, u.region.xy + 0.5, u.region.zw - 0.5);
    return textureSampleLevel(t, s, q / u.src_size, 0.0);
}

// How much of a pixel is inside the rounded rectangle (corners: nw, ne, se, sw).
fn inside(p: vec2<f32>) -> f32 {
    let c = (u.rect.xy + u.rect.zw) * 0.5;
    let h = (u.rect.zw - u.rect.xy) * 0.5;
    let d = p - c;
    var r = u.corners.x;
    if (d.x > 0.0 && d.y < 0.0) { r = u.corners.y; }
    if (d.x > 0.0 && d.y > 0.0) { r = u.corners.z; }
    if (d.x < 0.0 && d.y > 0.0) { r = u.corners.w; }
    r = min(r, min(h.x, h.y));
    let q = abs(d) - h + vec2(r);
    let dist = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
    return clamp(0.5 - dist, 0.0, 1.0);
}
"#;

const BLUR: &str = r#"
@fragment fn down(v: VO) -> @location(0) vec4<f32> {
    let c = v.px * 2.0;
    let o = u.misc.x;
    var sum = tap(c) * 4.0;
    sum += tap(c + vec2(-o, -o)) + tap(c + vec2(o, o)) + tap(c + vec2(o, -o)) + tap(c + vec2(-o, o));
    return sum / 8.0;
}

@fragment fn up(v: VO) -> @location(0) vec4<f32> {
    let c = v.px * 0.5;
    let o = u.misc.x;
    var sum = tap(c + vec2(-2.0 * o, 0.0)) + tap(c + vec2(2.0 * o, 0.0)) + tap(c + vec2(0.0, -2.0 * o)) + tap(c + vec2(0.0, 2.0 * o));
    sum += (tap(c + vec2(-o, o)) + tap(c + vec2(o, o)) + tap(c + vec2(-o, -o)) + tap(c + vec2(o, -o))) * 2.0;
    return sum / 12.0;
}

@fragment fn comp(v: VO) -> @location(0) vec4<f32> {
    var col = tap(v.px * u.misc.w);
    let l = dot(col.rgb, vec3(0.299, 0.587, 0.114));
    let rgb = mix(vec3(l), col.rgb, u.misc.y);
    let tinted = u.tint.rgb + rgb * (1.0 - u.tint.a);
    let a = inside(v.px) * u.misc.z;
    return vec4(tinted * a, a);
}
"#;

/// What a theme's shader gets, before its own code.
const PRELUDE: &str = r#"diagnostic(off, derivative_uniformity);
struct Gex {
    rect: vec4<f32>,
    screen: vec2<f32>,
    time: f32,
    state: f32,
    params: vec4<f32>,
    base: vec4<f32>,
    corners: vec4<f32>,
    misc: vec4<f32>,
};
@group(0) @binding(0) var gex_backdrop_texture: texture_2d<f32>;
@group(0) @binding(1) var gex_sampler: sampler;
@group(0) @binding(2) var<uniform> gex: Gex;

// What's behind the surface at uv (0..1 across it).
fn backdrop(uv: vec2<f32>) -> vec4<f32> {
    let p = clamp(mix(gex.rect.xy, gex.rect.zw, uv), vec2(0.5), gex.screen - 0.5);
    return textureSampleLevel(gex_backdrop_texture, gex_sampler, p / gex.screen, 0.0);
}
fn hovered() -> bool { return (u32(gex.state) & 1u) != 0u; }
fn pressed() -> bool { return (u32(gex.state) & 2u) != 0u; }
fn picked() -> bool { return (u32(gex.state) & 4u) != 0u; }
"#;

const CUSTOM_MAIN: &str = r#"
struct GexVO {
    @builtin(position) pos: vec4<f32>,
    @location(0) px: vec2<f32>,
};

@vertex fn gex_vs(@builtin(vertex_index) i: u32) -> GexVO {
    var c = array<vec2<f32>, 6>(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0));
    let p = mix(gex.rect.xy, gex.rect.zw, c[i]);
    var o: GexVO;
    o.pos = vec4(p / gex.screen * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    o.px = p;
    return o;
}

fn gex_inside(p: vec2<f32>) -> f32 {
    let c = (gex.rect.xy + gex.rect.zw) * 0.5;
    let h = (gex.rect.zw - gex.rect.xy) * 0.5;
    let d = p - c;
    var r = gex.corners.x;
    if (d.x > 0.0 && d.y < 0.0) { r = gex.corners.y; }
    if (d.x > 0.0 && d.y > 0.0) { r = gex.corners.z; }
    if (d.x < 0.0 && d.y > 0.0) { r = gex.corners.w; }
    r = min(r, min(h.x, h.y));
    let q = abs(d) - h + vec2(r);
    let dist = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
    return clamp(0.5 - dist, 0.0, 1.0);
}

@fragment fn gex_fs(v: GexVO) -> @location(0) vec4<f32> {
    let size = gex.rect.zw - gex.rect.xy;
    let uv = (v.px - gex.rect.xy) / size;
    let c = effect(uv, size / gex.misc.y);
    let a = clamp(c.a, 0.0, 1.0) * gex_inside(v.px) * gex.misc.x;
    return vec4(c.rgb * a, a);
}
"#;

/// The whole shader for a theme's code.
fn compose(user: &str) -> String {
    format!("{}\n{}\n{}", PRELUDE, user, CUSTOM_MAIN)
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Shader files read lately (checked again every second) and their problems.
struct Files {
    read: HashMap<std::path::PathBuf, (gex_core::time::Instant, Option<Arc<str>>)>,
    checked: HashMap<u64, Result<(), String>>,
    problems: HashMap<std::path::PathBuf, String>,
}

static FILES: Mutex<Option<Files>> = Mutex::new(None);

/// A theme shader's code, if it reads and checks out (problems: see `problem`).
pub fn shader_source(path: &std::path::Path) -> Option<Arc<str>> {
    let mut g = FILES.lock().unwrap();
    let f = g.get_or_insert_with(|| Files { read: HashMap::new(), checked: HashMap::new(), problems: HashMap::new() });
    let now = gex_core::time::Instant::now();
    let fresh = f.read.get(path).filter(|(t, _)| now.duration_since(*t).as_secs_f32() < 1.0).map(|(_, s)| s.clone());
    let src = match fresh {
        Some(s) => s,
        None => {
            let s: Option<Arc<str>> = gex_core::disk::read_to_string(path).ok().map(Arc::from);
            f.read.insert(path.to_path_buf(), (now, s.clone()));
            s
        }
    };
    let Some(src) = src else {
        f.problems.insert(path.to_path_buf(), "The file can't be read.".into());
        return None;
    };
    let ok = f.checked.entry(hash(&src)).or_insert_with(|| check(&src)).clone();
    match ok {
        Ok(()) => {
            f.problems.remove(path);
            Some(src)
        }
        Err(e) => {
            f.problems.insert(path.to_path_buf(), e);
            None
        }
    }
}

/// What's wrong with a theme shader, if anything.
pub fn problem(path: &std::path::Path) -> Option<String> {
    FILES.lock().unwrap().as_ref().and_then(|f| f.problems.get(path).cloned())
}

/// Checks a theme's shader code before the graphics card sees it.
fn check(user: &str) -> Result<(), String> {
    if !user.contains("fn effect") {
        return Err("It needs a function: fn effect(uv: vec2<f32>, size: vec2<f32>) -> vec4<f32>".into());
    }
    let full = compose(user);
    let module = naga::front::wgsl::parse_str(&full).map_err(|e| {
        let prelude_lines = PRELUDE.lines().count() + 1;
        let msg = e.emit_to_string(&full);
        // Line numbers as in the theme's own file.
        e.location(&full).map(|l| format!("Line {}: {}", (l.line_number as usize).saturating_sub(prelude_lines), e.message())).unwrap_or(msg)
    })?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).map_err(|e| format!("{}", e.into_inner()))?;
    Ok(())
}

// ---------- the graphics card's side ----------

struct Res {
    format: wgpu::TextureFormat,
    sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    pipe_layout: wgpu::PipelineLayout,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    comp: wgpu::RenderPipeline,
    /// Halved copies of the window (1/2, 1/4...), for blurring.
    levels: Vec<(wgpu::Texture, wgpu::TextureView)>,
    size: [u32; 2],
    custom: HashMap<u64, wgpu::RenderPipeline>,
}

const LEVELS: usize = 5;

fn pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, module: &wgpu::ShaderModule, vs: &str, fs: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("gex theme"),
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: Some(vs), buffers: &[], compilation_options: Default::default() },
        fragment: Some(wgpu::FragmentState { module, entry_point: Some(fs), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })], compilation_options: Default::default() }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

impl Res {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Res {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("gex theme"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gex theme"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
            ],
        });
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("gex theme"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("gex blur"), source: wgpu::ShaderSource::Wgsl(format!("{}{}", COMMON, BLUR).into()) });
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        Res {
            format,
            down: pipeline(device, &pipe_layout, &module, "vs", "down", format, None),
            up: pipeline(device, &pipe_layout, &module, "vs", "up", format, None),
            comp: pipeline(device, &pipe_layout, &module, "vs", "comp", format, over),
            sampler,
            layout,
            pipe_layout,
            levels: Vec::new(),
            size: [0, 0],
            custom: HashMap::new(),
        }
    }

    fn ensure_levels(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        if self.size == size && !self.levels.is_empty() {
            return;
        }
        self.size = size;
        self.levels = (1..=LEVELS)
            .map(|k| {
                let t = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("gex blur level"),
                    size: wgpu::Extent3d { width: (size[0] >> k).max(1), height: (size[1] >> k).max(1), depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                });
                let v = t.create_view(&Default::default());
                (t, v)
            })
            .collect();
    }

    fn bind(&self, device: &wgpu::Device, view: &wgpu::TextureView, uniform: &[f32]) -> wgpu::BindGroup {
        let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("gex theme"), contents: bytemuck_cast(uniform), usage: wgpu::BufferUsages::UNIFORM });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gex theme"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: buf.as_entire_binding() },
            ],
        })
    }
}

fn bytemuck_cast(f: &[f32]) -> &[u8] {
    // f32 has no padding and any bit pattern is a valid u8.
    unsafe { std::slice::from_raw_parts(f.as_ptr() as *const u8, std::mem::size_of_val(f)) }
}

/// Runs one full-rectangle pass into `target`, scissored to `scissor` (px).
fn pass(encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, pipe: &wgpu::RenderPipeline, bind: &wgpu::BindGroup, scissor: [u32; 4], size: [f32; 2]) {
    // (Kept inside the target: rounding outwards can go a pixel past it.)
    let (w, h) = (size[0] as u32, size[1] as u32);
    let (x, y) = (scissor[0].min(w), scissor[1].min(h));
    let (sw, sh) = (scissor[2].min(w - x), scissor[3].min(h - y));
    if sw == 0 || sh == 0 {
        return;
    }
    let mut p = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("gex theme"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }, depth_slice: None })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    p.set_scissor_rect(x, y, sw, sh);
    p.set_pipeline(pipe);
    p.set_bind_group(0, bind, &[]);
    p.draw(0..6, 0..1);
}

fn res<'a>(resources: &'a mut egui_wgpu::CallbackResources, device: &wgpu::Device, format: wgpu::TextureFormat) -> &'a mut Res {
    let stale = resources.get::<Res>().is_none_or(|r| r.format != format);
    if stale {
        resources.insert(Res::new(device, format));
    }
    resources.get_mut::<Res>().expect("inserted above")
}

/// A rectangle in pixels, cut to the screen: [x0, y0, x1, y1].
fn px(r: Rect, ppp: f32, screen: [u32; 2]) -> [f32; 4] {
    [(r.min.x * ppp).max(0.0), (r.min.y * ppp).max(0.0), (r.max.x * ppp).min(screen[0] as f32), (r.max.y * ppp).min(screen[1] as f32)]
}

fn scissor(r: [f32; 4]) -> [u32; 4] {
    let (x0, y0) = (r[0].floor().max(0.0) as u32, r[1].floor().max(0.0) as u32);
    let (x1, y1) = (r[2].ceil().max(0.0) as u32, r[3].ceil().max(0.0) as u32);
    [x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)]
}

/// A color for a target that stores linear light (formats ending in Srgb).
fn to_target(c: [f32; 4], srgb: bool) -> [f32; 4] {
    if !srgb || c[3] <= 0.0 {
        return c;
    }
    let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let a = c[3];
    [lin(c[0] / a) * a, lin(c[1] / a) * a, lin(c[2] / a) * a, a]
}

/// "What's behind, blurred".
pub struct Blur {
    pub rect: Rect,
    /// nw, ne, se, sw (points).
    pub corners: [f32; 4],
    pub radius: f32,
    /// Premultiplied.
    pub tint: [f32; 4],
    pub saturation: f32,
    pub opacity: f32,
}

impl egui_wgpu::BackdropTrait for Blur {
    fn reach(&self) -> f32 {
        self.radius * 2.0 + 4.0
    }

    fn draw(&self, cx: egui_wgpu::BackdropContext<'_>) {
        let egui_wgpu::BackdropContext { info, device, encoder, backdrop, target, format, resources, .. } = cx;
        let ppp = info.pixels_per_point;
        let screen = info.screen_size_px;
        let srgb = format.is_srgb();
        let clip = px(info.clip_rect, ppp, screen);
        let body = px(self.rect, ppp, screen);
        if body[2] <= body[0] || body[3] <= body[1] || clip[2] <= clip[0] || clip[3] <= clip[1] {
            return;
        }
        let radius = (self.radius * ppp).max(1.0);
        let n = ((radius / 1.5).log2().ceil() as usize).clamp(1, LEVELS);
        let offset = (radius / (1 << n) as f32).clamp(0.5, 3.0);
        // (Only this much of the window was copied: see egui_wgpu's painter.)
        let reach = px(self.rect.expand(self.reach()).intersect(info.clip_rect.expand(self.reach())), ppp, screen);
        let r = res(resources, device, format);
        r.ensure_levels(device, screen);
        let enc = encoder;
        let scale = |a: [f32; 4], k: u32| {
            let d = (1u32 << k) as f32;
            [(a[0] / d).floor(), (a[1] / d).floor(), (a[2] / d).ceil(), (a[3] / d).ceil()]
        };
        let size_of = |k: usize| -> [f32; 2] { if k == 0 { [screen[0] as f32, screen[1] as f32] } else { [((screen[0] >> k).max(1)) as f32, ((screen[1] >> k).max(1)) as f32] } };
        let uniform = |rect: [f32; 4], src: [f32; 2], dst: [f32; 2], region: [f32; 4], misc: [f32; 4], corners: [f32; 4], tint: [f32; 4]| -> Vec<f32> {
            let mut v = Vec::with_capacity(28);
            v.extend_from_slice(&rect);
            v.extend_from_slice(&src);
            v.extend_from_slice(&dst);
            v.extend_from_slice(&corners);
            v.extend_from_slice(&tint);
            v.extend_from_slice(&misc);
            v.extend_from_slice(&region);
            v
        };
        // Down: 0 (the copy) -> 1 -> ... -> n.
        for k in 1..=n {
            let dst_rect = scale(reach, k as u32);
            let src_region = scale(reach, k as u32 - 1);
            let src_view = if k == 1 { backdrop } else { &r.levels[k - 2].1 };
            let u = uniform(dst_rect, size_of(k - 1), size_of(k), src_region, [offset, 0.0, 0.0, 0.0], [0.0; 4], [0.0; 4]);
            let b = r.bind(device, src_view, &u);
            pass(enc, &r.levels[k - 1].1, &r.down, &b, scissor(dst_rect), size_of(k));
        }
        // Up: n -> ... -> 1.
        for k in (1..n).rev() {
            let dst_rect = scale(reach, k as u32);
            let src_region = scale(reach, k as u32 + 1);
            let u = uniform(dst_rect, size_of(k + 1), size_of(k), src_region, [offset, 0.0, 0.0, 0.0], [0.0; 4], [0.0; 4]);
            let b = r.bind(device, &r.levels[k].1, &u);
            pass(enc, &r.levels[k - 1].1, &r.up, &b, scissor(dst_rect), size_of(k));
        }
        // Over the surface, rounded, tinted.
        let corners = self.corners.map(|c| c * ppp);
        let u = uniform(body, size_of(1), size_of(0), scale(reach, 1), [0.0, self.saturation, self.opacity, 0.5], corners, to_target(self.tint, srgb));
        let b = r.bind(device, &r.levels[0].1, &u);
        let s = [body[0].max(clip[0]), body[1].max(clip[1]), body[2].min(clip[2]), body[3].min(clip[3])];
        if s[2] > s[0] && s[3] > s[1] {
            pass(enc, target, &r.comp, &b, scissor(s), size_of(0));
        }
    }
}

/// A theme's own shader.
pub struct Custom {
    pub rect: Rect,
    pub corners: [f32; 4],
    pub source: Arc<str>,
    pub params: [f32; 4],
    pub time: f32,
    pub flags: u32,
    pub opacity: f32,
    /// The surface's own color (premultiplied).
    pub base: [u8; 4],
}

impl egui_wgpu::BackdropTrait for Custom {
    fn draw(&self, cx: egui_wgpu::BackdropContext<'_>) {
        let egui_wgpu::BackdropContext { info, device, encoder, backdrop, target, format, resources, .. } = cx;
        let ppp = info.pixels_per_point;
        let screen = info.screen_size_px;
        let clip = px(info.clip_rect, ppp, screen);
        let body = px(self.rect, ppp, screen);
        let s = [body[0].max(clip[0]), body[1].max(clip[1]), body[2].min(clip[2]), body[3].min(clip[3])];
        if s[2] <= s[0] || s[3] <= s[1] {
            return;
        }
        let key = hash(&self.source);
        let r = res(resources, device, format);
        if !r.custom.contains_key(&key) {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("gex theme shader"), source: wgpu::ShaderSource::Wgsl(compose(&self.source).into()) });
            let p = pipeline(device, &r.pipe_layout, &module, "gex_vs", "gex_fs", r.format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING));
            r.custom.insert(key, p);
        }
        let base = Color32::from_rgba_premultiplied(self.base[0], self.base[1], self.base[2], self.base[3]).to_normalized_gamma_f32();
        let mut u: Vec<f32> = Vec::with_capacity(28);
        u.extend_from_slice(&[self.rect.min.x * ppp, self.rect.min.y * ppp, self.rect.max.x * ppp, self.rect.max.y * ppp]);
        u.extend_from_slice(&[screen[0] as f32, screen[1] as f32, self.time, (self.flags >> 8) as f32]);
        u.extend_from_slice(&self.params);
        u.extend_from_slice(&base);
        u.extend_from_slice(&self.corners.map(|c| c * ppp));
        u.extend_from_slice(&[self.opacity, ppp, 0.0, 0.0]);
        let b = r.bind(device, backdrop, &u);
        let pipe = r.custom.get(&key).expect("made above");
        pass(encoder, target, pipe, &b, scissor(s), [screen[0] as f32, screen[1] as f32]);
    }
}
