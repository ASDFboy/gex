//! Small helpers for the graphics card: samplers, pipelines, shadow maps, uploads.

use super::*;

pub(crate) fn make_linear(device: &wgpu::Device, anisotropy: u32) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        // Anisotropic filtering needs linear filtering everywhere, and 1, 2, 4, 8 or 16.
        anisotropy_clamp: anisotropy.clamp(1, 16).next_power_of_two().min(16) as u16,
        ..Default::default()
    })
}

/// Blocky 3D textures that still repeat across surfaces.
/// A project's sprite shader (its fn sprite(...)) as a pipeline for one blend. Free of the
/// renderer so the warm-up thread can build them too.
pub(crate) fn build_sprite_pipeline(device: &wgpu::Device, globals_layout: &wgpu::BindGroupLayout, tex_layout: &wgpu::BindGroupLayout, path: &str, user: &str, blend: Blend) -> Result<wgpu::RenderPipeline, String> {
    let screen = reads_screen(user);
    let src = sprite_source(path, user);
    let module = wgpu::naga::front::wgsl::parse_str(&src).map_err(|e| e.emit_to_string(&src))?;
    wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all())
        .validate(&module)
        .map_err(|e| e.emit_to_string(&src))?;
    let sm = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(path), source: wgpu::ShaderSource::Wgsl(src.into()) });
    let groups = [Some(globals_layout), Some(tex_layout), Some(tex_layout), Some(tex_layout)];
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("gex sprite shader"),
        // (The texture, then the 2D light map, then for screen_texture the picture so far:
        // tex_layout all.)
        bind_group_layouts: &groups[..if screen { 4 } else { 3 }],
        immediate_size: 0,
    });
    let sprite_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2];
    let bufs = [
        Some(wgpu::VertexBufferLayout { array_stride: 16, step_mode: wgpu::VertexStepMode::Vertex, attributes: &sprite_attrs }),
        Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Instance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &INSTANCE_ATTRS }),
    ];
    let (state, fs) = match blend {
        Blend::Normal => (wgpu::BlendState::ALPHA_BLENDING, "fs_sprite_custom"),
        Blend::Add => (
            wgpu::BlendState {
                color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            },
            "fs_sprite_custom",
        ),
        Blend::Multiply => (
            wgpu::BlendState {
                color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
                alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            },
            "fs_sprite_custom_mul",
        ),
    };
    let targets = [Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: Some(state), write_mask: wgpu::ColorWrites::ALL })];
    Ok(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(path),
        layout: Some(&layout),
        vertex: wgpu::VertexState { module: &sm, entry_point: Some("vs_sprite"), compilation_options: Default::default(), buffers: &bufs },
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH_FORMAT, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default() }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState { module: &sm, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets }),
        multiview_mask: None,
        cache: None,
    }))
}

/// The warm-up's work (see Renderer::start_warm): lists the project's pictures (as many as fit
/// in `room`) and builds its sprite shaders, handing them over through `tx`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn warm_up(root: std::path::PathBuf, device: wgpu::Device, globals: wgpu::BindGroupLayout, tex: wgpu::BindGroupLayout, mips: bool, packed: bool, mut room: u64, tx: std::sync::mpsc::Sender<Warm>) {
    let (mut pictures, mut shaders) = (Vec::new(), Vec::new());
    let mut stack = vec![(root, String::from("res://"))];
    while let Some((dir, res)) = stack.pop() {
        let Ok(rd) = gex_core::fs::read_dir(&dir) else { continue };
        let mut names: Vec<_> = rd;
        names.sort_by_key(|e| e.file_name());
        for e in names {
            let name = e.file_name().to_string_lossy().to_string();
            // Hidden folders (.git, .gex, .trash) and builds aren't the game's.
            if name.starts_with('.') || name == "target" {
                continue;
            }
            let r = format!("{}{}", res, name);
            if e.is_dir() {
                stack.push((e.path(), r + "/"));
            } else if gex_assets::image_load::is_image(&r) {
                pictures.push((r, e.path()));
            } else if name.ends_with(".wgsl") {
                shaders.push((r, e.path()));
            }
        }
    }
    for (r, path) in pictures {
        let Some([w, h]) = gex_assets::image_load::file_image_size(&path) else { continue };
        let mut bytes = w as u64 * h as u64 * 4 * if mips { 4 } else { 3 } / 3;
        // Kept compressed: a quarter of that.
        if packed && w as u64 * h as u64 >= 256 * 256 {
            bytes /= 4;
        }
        if bytes <= room {
            room -= bytes;
            if tx.send(Warm::Picture(r)).is_err() {
                return;
            }
        }
    }
    // (Listed: the renderer tells the game once it has asked for them all.)
    let _ = tx.send(Warm::Listed);
    for (r, path) in shaders {
        let Ok(src) = gex_core::fs::read_to_string(&path) else { continue };
        // (Shaders that read the screen are built when first drawn, so the renderer knows them.)
        if src.contains("fn sprite(") && !reads_screen(&src) {
            if let Ok(p) = build_sprite_pipeline(&device, &globals, &tex, &r, &src, Blend::Normal) {
                if tx.send(Warm::Shader(r, p)).is_err() {
                    return;
                }
            }
        }
    }
}

pub(crate) fn make_nearest_repeat(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    })
}

/// The shadow atlas (two cascades of `size` side by side) and the globals bind group that reads it.
pub(crate) fn make_shadow_map(device: &wgpu::Device, size: u32, layout: &wgpu::BindGroupLayout, globals: &wgpu::Buffer, samp: &wgpu::Sampler) -> (wgpu::TextureView, wgpu::BindGroup, u32) {
    let max = device.limits().max_texture_dimension_2d.min(8192);
    let size = size.clamp(64, max / 2);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow map"),
        size: wgpu::Extent3d { width: size * 2, height: size, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("globals"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(samp) },
        ],
    });
    (view, bg, size)
}

/// A custom material shader's whole source: GEX's shaders, the user's material() and the
/// fragment entry that uses it.
pub(crate) fn custom_source(path: &str, user: &str) -> String {
    // A node shader's material gives its color, light of its own and surface direction at once.
    if user.contains("fn material_full(") {
        return format!(
            "{}\n// ---- {} ----\n{}\n\n@fragment\nfn fs_custom(o0: MeshOut) -> @location(0) vec4<f32> {{\n    var o = with_parallax(o0);\n    let base = textureSample(tex, samp, o.uv) * o.color;\n    let nm = textureSample(normal_tex, samp, o.uv);\n    let lm = textureSample(lightmap_tex, samp, o.uv2);\n    let m = material_full(base, o.uv, o.world, normalize(o.normal), g.post.z);\n    if (m.color.a < 0.01) {{\n        discard;\n    }}\n    o.normal = m.normal;\n    let lit = shade(o, m.color, nm, lm);\n    return encode(finish3(vec4<f32>(lit.rgb + m.emission, lit.a)));\n}}\n",
            include_str!("shaders.wgsl"),
            path,
            user
        );
    }
    format!(
        "{}\n// ---- {} ----\n{}\n\n@fragment\nfn fs_custom(o0: MeshOut) -> @location(0) vec4<f32> {{\n    let o = with_parallax(o0);\n    var base = textureSample(tex, samp, o.uv) * o.color;\n    let nm = textureSample(normal_tex, samp, o.uv);\n    let lm = textureSample(lightmap_tex, samp, o.uv2);\n    base = material(base, o.uv, o.world, normalize(o.normal), g.post.z);\n    if (base.a < 0.01) {{\n        discard;\n    }}\n    return encode(finish3(shade(o, base, nm, lm)));\n}}\n",
        include_str!("shaders.wgsl"),
        path,
        user
    )
}

/// A Mesh3D whose mesh is "terrain" (ground from its heightmap).
pub fn is_terrain(mesh: &str) -> bool {
    mesh.eq_ignore_ascii_case("terrain")
}

pub(crate) fn upload_mesh(device: &wgpu::Device, m: &mesh::MeshData) -> GpuMesh {
    let verts: &[u8] = if m.vertices.is_empty() { &[0u8; 32] } else { bytemuck::cast_slice(&m.vertices) };
    let idx: &[u8] = if m.indices.is_empty() { &[0u8; 4] } else { bytemuck::cast_slice(&m.indices) };
    GpuMesh {
        vb: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: verts, usage: wgpu::BufferUsages::VERTEX }),
        ib: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: idx, usage: wgpu::BufferUsages::INDEX }),
        count: m.indices.len() as u32,
    }
}

/// Writes `data` into a growable buffer.
pub(crate) fn upload(device: &wgpu::Device, queue: &wgpu::Queue, buf: &mut Option<wgpu::Buffer>, data: &[u8], usage: wgpu::BufferUsages) {
    let need = data.len() as u64;
    if buf.as_ref().is_none_or(|b| b.size() < need) {
        let size = need.next_power_of_two().max(4096);
        *buf = Some(device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
    }
    queue.write_buffer(buf.as_ref().unwrap(), 0, data);
}

/// The texture rectangle for a sprite region.
pub(crate) fn region_uv(r: gex_core::render::Region, tex: [u32; 2]) -> [f32; 4] {
    use gex_core::render::Region;
    match r {
        Region::Whole => [0.0, 0.0, 1.0, 1.0],
        Region::Frame { h: 0 | 1, v: 0 | 1, .. } => [0.0, 0.0, 1.0, 1.0],
        Region::Frame { h, v, frame } => {
            let f = frame % (h * v).max(1);
            let (c, r) = ((f % h) as f32, (f / h) as f32);
            let (ex, ey) = (hair(tex[0] as f32 / h as f32) / tex[0].max(1) as f32, hair(tex[1] as f32 / v as f32) / tex[1].max(1) as f32);
            [c / h as f32 + ex, r / v as f32 + ey, (c + 1.0) / h as f32 - ex, (r + 1.0) / v as f32 - ey]
        }
        Region::Tile { w, h, id } => {
            let (tw, th) = (tex[0].max(1) as f32, tex[1].max(1) as f32);
            let cols = (tw / w.max(1.0)).floor().max(1.0) as u32;
            let (c, r) = ((id % cols) as f32, (id / cols) as f32);
            let e = HAIR;
            [(c * w + e) / tw, (r * h + e) / th, ((c + 1.0) * w - e) / tw, ((r + 1.0) * h - e) / th]
        }
        Region::Rect { x, y, w, h } => {
            let (tw, th) = (tex[0].max(1) as f32, tex[1].max(1) as f32);
            let (ex, ey) = (hair(w), hair(h));
            [(x + ex) / tw, (y + ey) / th, (x + w - ex) / tw, (y + h - ey) / th]
        }
    }
}

/// A part of a picture (a frame, a tile, a region) is read this many of its pixels inside its
/// edges, so its neighbours don't show as a line when an edge falls on the middle of a screen pixel.
const HAIR: f32 = 0.01;

/// HAIR for a part `size` pixels long (less for one under a tenth of a pixel, backwards for a flipped one).
fn hair(size: f32) -> f32 {
    (size * 0.1).clamp(-HAIR, HAIR)
}

#[cfg(test)]
mod tests {
    use gex_core::render::Region;

    /// The middle of a screen pixel right on a frame's edge must read the frame, not its neighbour
    /// (a brown line flickering above bobbing pickups in Full Metal Dungeon).
    #[test]
    fn parts_of_a_picture_stay_inside_their_edges() {
        let tex = [128, 152];
        for (r, edges) in [
            (Region::Frame { h: 16, v: 19, frame: 43 }, [88.0, 16.0, 96.0, 24.0]),
            (Region::Tile { w: 8.0, h: 8.0, id: 43 }, [88.0, 16.0, 96.0, 24.0]),
            (Region::Rect { x: 88.0, y: 16.0, w: 8.0, h: 8.0 }, [88.0, 16.0, 96.0, 24.0]),
        ] {
            let uv = super::region_uv(r, tex);
            let px = [uv[0] * 128.0, uv[1] * 152.0, uv[2] * 128.0, uv[3] * 152.0];
            assert!(px[0] > edges[0] && px[1] > edges[1] && px[2] < edges[2] && px[3] < edges[3], "{px:?}");
            assert!(px.iter().zip(edges).all(|(a, b)| (a - b).abs() < 0.02), "{px:?}");
        }
        assert_eq!(super::region_uv(Region::Whole, tex), [0.0, 0.0, 1.0, 1.0]);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn make_tex(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, w: u32, h: u32, rgba: &[u8], mips: bool, format: wgpu::TextureFormat) -> Tex {
    make_tex_levels(device, queue, layout, sampler, &loader::decoded(w, h, rgba.to_vec(), mips), format)
}

/// A texture from a picture and its mip levels.
pub(crate) fn make_tex_levels(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, d: &loader::Decoded, format: wgpu::TextureFormat) -> Tex {
    let [w, h] = d.padded;
    let levels = d.levels.len() as u32;
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let (mut cw, mut ch) = (w, h);
    for (level, data) in d.levels.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: level as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cw * 4), rows_per_image: Some(ch) },
            wgpu::Extent3d { width: cw, height: ch, depth_or_array_layers: 1 },
        );
        cw = (cw / 2).max(1);
        ch = (ch / 2).max(1);
    }
    let view = tex.create_view(&Default::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    });
    let bytes = d.levels.iter().map(|l| l.len() as u64).sum();
    Tex { bind, view, size: [d.w, d.h], bytes, used: std::cell::Cell::new(NEVER), uv_k: d.uv_k() }
}

/// A custom sprite shader's whole WGSL: GEX's shaders, the user's fn sprite, and its fragment entry points.
pub(crate) fn sprite_source(path: &str, user: &str) -> String {
    // screen_uv_here() is where the pixel is on the screen; screen_texture(uv) reads what has
    // been drawn so far (bound only for shaders that use it: see reads_screen).
    let screen = if reads_screen(user) {
        "@group(3) @binding(0) var screen_tex: texture_2d<f32>;\n@group(3) @binding(1) var screen_samp: sampler;\n\n// What has been drawn under this sprite so far (screen colors), anywhere on the screen.\nfn screen_texture(uv: vec2<f32>) -> vec4<f32> {\n    return textureSampleLevel(screen_tex, screen_samp, uv, 0.0);\n}\n"
    } else {
        ""
    };
    format!(
        "{}\nvar<private> sprite_screen: vec2<f32>;\n\n// Where this pixel is on the screen (0, 0 the top-left, 1, 1 the bottom-right).\nfn screen_uv_here() -> vec2<f32> {{\n    return sprite_screen;\n}}\n{}\n// ---- {} ----\n{}\n\n@fragment\nfn fs_sprite_custom(o: SpriteOut) -> @location(0) vec4<f32> {{\n    sprite_screen = screen_uv(o.ndc);\n    let c = clamp(sprite(sprite_base(o), o.uv, o.world, g.post.z, o.values), vec4<f32>(0.0), vec4<f32>(1.0));\n    if (c.a < 0.004) {{\n        discard;\n    }}\n    return sprite_light(o, c);\n}}\n\n@fragment\nfn fs_sprite_custom_mul(o: SpriteOut) -> @location(0) vec4<f32> {{\n    sprite_screen = screen_uv(o.ndc);\n    let c = clamp(sprite(sprite_base(o), o.uv, o.world, g.post.z, o.values), vec4<f32>(0.0), vec4<f32>(1.0));\n    return vec4<f32>(c.rgb * c.a, c.a);\n}}\n",
        include_str!("shaders.wgsl"),
        screen,
        path,
        user
    )
}

/// A sprite shader that reads what's under it (screen_texture): the picture is copied before
/// it's drawn, and it gets that copy as a fourth bind group.
pub(crate) fn reads_screen(user: &str) -> bool {
    user.contains("screen_texture")
}

/// How many times a second a sprite shader's picture changes by itself: 0 when its code never uses
/// the time, what a comment `steps_per_second: 12` in it says, or None (all the time).
pub(crate) fn sprite_shader_steps(user: &str) -> Option<u32> {
    // The code without its comments (WGSL's /* */ nest), and the comments.
    let (mut code, mut notes) = (String::new(), String::new());
    let mut rest = user;
    let mut deep = 0;
    while let Some(c) = rest.chars().next() {
        if deep == 0 && rest.starts_with("//") {
            let end = rest.find('\n').unwrap_or(rest.len());
            notes.push_str(&rest[..end]);
            notes.push('\n');
            rest = &rest[end..];
            continue;
        }
        let two = rest.get(..2).unwrap_or("");
        if two == "/*" || (deep > 0 && two == "*/") {
            deep = if two == "/*" { deep + 1 } else { deep - 1 };
            code.push(' ');
            notes.push('\n');
            rest = &rest[2..];
            continue;
        }
        if deep > 0 { notes.push(c) } else { code.push(c) }
        rest = &rest[c.len_utf8()..];
    }
    if let Some((_, said)) = notes.split_once("steps_per_second:") {
        let n: String = said.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
        return n.parse().ok().filter(|n| *n > 0);
    }
    // The time is sprite's fourth input, whatever it's called; `g` holds it too (GEX's own globals).
    let inputs = code.split_once("fn sprite(")?.1.split_once(')')?.0.to_string();
    let time = inputs.split(',').nth(3)?.split(':').next()?.trim().to_string();
    let code = code.replacen(&inputs, "", 1);
    let uses = code.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| w == time || w == "g");
    if uses { None } else { Some(0) }
}

#[cfg(test)]
mod shader_step_tests {
    use super::sprite_shader_steps;

    #[test]
    fn sprite_shaders_say_when_they_move() {
        let with = |body: &str| format!("// By the time you read this\nfn sprite(base: vec4<f32>, uv: vec2<f32>, world: vec2<f32>, t: f32, values: vec4<f32>) -> vec4<f32> {{\n{body}\n}}");
        assert_eq!(sprite_shader_steps(&with("return base; // t")), Some(0), "never uses the time");
        assert_eq!(sprite_shader_steps(&with("/* t /* t */ t */ return base * values.x;")), Some(0));
        assert_eq!(sprite_shader_steps(&with("return base * sin(t);")), None, "moves all the time");
        assert_eq!(sprite_shader_steps(&with("return base * g.post.z;")), None, "GEX's own time");
        assert_eq!(sprite_shader_steps(&with("// steps_per_second: 12\nreturn base * floor(t * 12.0);")), Some(12));
        assert_eq!(sprite_shader_steps(&with("// steps_per_second: lots\nreturn base * t;")), None);
        assert_eq!(sprite_shader_steps("not a shader"), None);
    }
}
