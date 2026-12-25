//! Making the renderer: its pipelines, layouts, samplers and the things every frame shares.

use super::*;

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Renderer {
        gex_core::loading::renderer_started();
        crate::loader::MAX_SIDE.store(device.limits().max_texture_dimension_2d, std::sync::atomic::Ordering::Relaxed);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gex shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gex shadow"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into()),
        });
        let uniform = |size: u64, label: &str| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
        };
        let globals = uniform(std::mem::size_of::<Globals>() as u64, "globals");
        let shadow_globals = uniform(64, "shadow globals");
        let shadow_globals1 = uniform(64, "shadow globals, far");
        let buffer_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[
                buffer_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("shadow globals"), entries: &[buffer_entry(0)] });
        let shadow_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shadow_size = Graphics::default().shadow_resolution;
        let (shadow_view, globals_bg, shadow_size) = make_shadow_map(device, shadow_size, &globals_layout, &globals, &shadow_samp);
        let shadow_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow globals"),
            layout: &shadow_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: shadow_globals.as_entire_binding() }],
        });
        let shadow_bg1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow globals, far"),
            layout: &shadow_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: shadow_globals1.as_entire_binding() }],
        });
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        // Sprites: their texture, then the 2D light map (both tex_layout).
        let sprite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gex sprites"),
            bind_group_layouts: &[Some(&globals_layout), Some(&tex_layout), Some(&tex_layout)],
            immediate_size: 0,
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gex"),
            bind_group_layouts: &[Some(&globals_layout), Some(&tex_layout)],
            immediate_size: 0,
        });
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let mat_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material"),
            entries: &[
                tex_entry(0),
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                tex_entry(2),
                tex_entry(3),
                tex_entry(4),
                tex_entry(5),
                tex_entry(6),
                tex_entry(7),
                tex_entry(8),
            ],
        });
        let mesh_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gex meshes"),
            bind_group_layouts: &[Some(&globals_layout), Some(&mat_layout)],
            immediate_size: 0,
        });
        let line_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gex lines"),
            bind_group_layouts: &[Some(&globals_layout)],
            immediate_size: 0,
        });
        let shadow_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gex shadow"),
            bind_group_layouts: &[Some(&shadow_layout)],
            immediate_size: 0,
        });

        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Instance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRS,
        };
        let mesh_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 10 => Float32x2];
        let mesh_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<mesh::Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &mesh_attrs,
        };
        let sprite_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2];
        let sprite_layout = wgpu::VertexBufferLayout { array_stride: 16, step_mode: wgpu::VertexStepMode::Vertex, attributes: &sprite_attrs };
        let line_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32];
        let line_vlayout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LineVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &line_attrs,
        };

        let blend = Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL });
        let depth = |write: bool, cmp: wgpu::CompareFunction| {
            Some(wgpu::DepthStencilState { format: DEPTH_FORMAT, depth_write_enabled: Some(write), depth_compare: Some(cmp), stencil: Default::default(), bias: Default::default() })
        };
        #[allow(clippy::too_many_arguments)]
        let pipe = |label: &str,
                    module: &wgpu::ShaderModule,
                    layout: &wgpu::PipelineLayout,
                    vs: &str,
                    fs: Option<&str>,
                    buffers: &[Option<wgpu::VertexBufferLayout>],
                    topology: wgpu::PrimitiveTopology,
                    cull: Option<wgpu::Face>,
                    ds: Option<wgpu::DepthStencilState>| {
            let targets = [blend.clone()];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState { module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState { topology, cull_mode: cull, ..Default::default() },
                depth_stencil: ds,
                multisample: Default::default(),
                fragment: fs.map(|fs| wgpu::FragmentState { module, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets }),
                multiview_mask: None,
                cache: None,
            })
        };
        let tri = wgpu::PrimitiveTopology::TriangleList;
        let lines = wgpu::PrimitiveTopology::LineList;
        let mesh_bufs = [Some(mesh_layout.clone()), Some(instance_layout.clone())];
        let less = wgpu::CompareFunction::Less;
        let mesh_pipe = pipe("meshes", &shader, &mesh_pl, "vs_mesh", Some("fs_mesh"), &mesh_bufs, tri, Some(wgpu::Face::Back), depth(true, less));
        let mesh_pipe_2s = pipe("meshes, two-sided", &shader, &mesh_pl, "vs_mesh", Some("fs_mesh"), &mesh_bufs, tri, None, depth(true, less));
        let alpha_pipe = pipe("transparent meshes", &shader, &mesh_pl, "vs_mesh", Some("fs_mesh_alpha"), &mesh_bufs, tri, None, depth(false, less));
        let shadow_pipe = pipe("shadows", &shadow_shader, &shadow_pl, "vs_shadow", None, &mesh_bufs, tri, None, depth(true, wgpu::CompareFunction::LessEqual));
        let sky_pipe = pipe("sky", &shader, &layout, "vs_sky", Some("fs_sky"), &[], tri, None, depth(false, wgpu::CompareFunction::Always));
        let sprite_pipe = pipe("sprites", &shader, &sprite_pl, "vs_sprite", Some("fs_sprite"), &[Some(sprite_layout.clone()), Some(instance_layout.clone())], tri, None, depth(false, wgpu::CompareFunction::Always));
        let line3_pipe = pipe("lines 3d", &shader, &line_layout, "vs_line", Some("fs_line"), &[Some(line_vlayout.clone())], lines, None, depth(false, wgpu::CompareFunction::LessEqual));
        let line2_pipe = pipe("lines 2d", &shader, &line_layout, "vs_line", Some("fs_line"), &[Some(line_vlayout)], lines, None, depth(false, wgpu::CompareFunction::Always));
        // Full-screen passes and blends of their own.
        let pipe_l = |pl: &wgpu::PipelineLayout, label: &str, vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout>], blend: Option<wgpu::BlendState>, ds: Option<wgpu::DepthStencilState>| {
            let targets = [Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend, write_mask: wgpu::ColorWrites::ALL })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState { topology: tri, ..Default::default() },
                depth_stencil: ds,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipe_b = |label: &str, vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout>], blend: Option<wgpu::BlendState>, ds: Option<wgpu::DepthStencilState>| pipe_l(&layout, label, vs, fs, buffers, blend, ds);
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        let multiply = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::Zero, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        let add_alpha = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        let mesh_b = |label: &str, fs: &str, blend: wgpu::BlendState, cmp: wgpu::CompareFunction, cull: Option<wgpu::Face>| {
            let targets = [Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&mesh_pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_mesh"), compilation_options: Default::default(), buffers: &mesh_bufs },
                primitive: wgpu::PrimitiveState { topology: tri, cull_mode: cull, ..Default::default() },
                depth_stencil: depth(false, cmp),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets }),
                multiview_mask: None,
                cache: None,
            })
        };
        let mul_pre = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        // Added and multiplied surfaces show their front only (both sides would count twice).
        let add_pipe = mesh_b("meshes, add", "fs_mesh_alpha", add_alpha, less, Some(wgpu::Face::Back));
        let mul_pipe = mesh_b("meshes, multiply", "fs_mesh_mul", mul_pre, less, Some(wgpu::Face::Back));
        let top_pipe = mesh_b("meshes, on top", "fs_mesh_alpha", wgpu::BlendState::ALPHA_BLENDING, wgpu::CompareFunction::Always, Some(wgpu::Face::Back));
        let sprite_bufs = [Some(sprite_layout.clone()), Some(instance_layout.clone())];
        let sprite_add_pipe = pipe_l(&sprite_pl, "sprites, add", "vs_sprite", "fs_sprite", &sprite_bufs, Some(add_alpha), depth(false, wgpu::CompareFunction::Always));
        let sprite_mul_pipe = pipe_l(&sprite_pl, "sprites, multiply", "vs_sprite", "fs_sprite_mul", &sprite_bufs, Some(mul_pre), depth(false, wgpu::CompareFunction::Always));
        let final_pipe = pipe_b("final", "vs_sky", "fs_final", &[], None, None);
        let light2d_pipe = pipe_b("2d lights", "vs_sprite", "fs_light2d", &[Some(sprite_layout.clone()), Some(instance_layout.clone())], Some(add_alpha), None);
        let multiply_pipe = pipe_b("2d light map", "vs_sky", "fs_copy", &[], Some(multiply), depth(false, wgpu::CompareFunction::Always));
        let bright_pipe = pipe_b("bloom bright", "vs_sky", "fs_bright", &[], None, None);
        let blur_h_pipe = pipe_b("bloom blur h", "vs_sky", "fs_blur_h", &[], None, None);
        let blur_v_pipe = pipe_b("bloom blur v", "vs_sky", "fs_blur_v", &[], None, None);
        let bloom_add_pipe = pipe_b("bloom add", "vs_sky", "fs_bloom_add", &[], Some(add), None);

        let linear = make_linear(device, Graphics::default().anisotropy);
        let nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let nearest_repeat = make_nearest_repeat(device);
        let sharp_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let mut meshes = HashMap::new();
        meshes.insert("cube", upload_mesh(device, &mesh::cube()));
        meshes.insert("plane", upload_mesh(device, &mesh::plane()));
        meshes.insert("quad", upload_mesh(device, &mesh::quad()));
        meshes.insert("sphere", upload_mesh(device, &mesh::sphere(16, 24)));
        let quad_v: [f32; 16] = [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 1.0];
        let quad = GpuMesh {
            vb: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("quad"), contents: bytemuck::cast_slice(&quad_v), usage: wgpu::BufferUsages::VERTEX }),
            ib: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("quad"), contents: bytemuck::cast_slice(&[0u32, 1, 2, 0, 2, 3]), usage: wgpu::BufferUsages::INDEX }),
            count: 6,
        };
        let mut check = Vec::new();
        for y in 0..8 {
            for x in 0..8 {
                check.extend_from_slice(if (x + y) % 2 == 0 { &[255, 0, 255, 255] } else { &[20, 20, 20, 255] });
            }
        }
        let mut disc = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64 {
            for x in 0..64 {
                let d = ((x as f32 - 31.5).powi(2) + (y as f32 - 31.5).powi(2)).sqrt();
                let a = ((32.0 - d) * 1.5).clamp(0.0, 1.0);
                disc.extend_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
            }
        }
        let white_linear = make_tex(device, queue, &tex_layout, &linear, 1, 1, &[255; 4], false, TEX_FORMAT);
        let white_nearest = make_tex(device, queue, &tex_layout, &nearest, 1, 1, &[255; 4], false, TEX_FORMAT);
        let missing = make_tex(device, queue, &tex_layout, &nearest, 8, 8, &check, false, TEX_FORMAT);
        let circle = make_tex(device, queue, &tex_layout, &linear, 64, 64, &disc, false, TEX_FORMAT);
        // A soft round glow (2D lights, 3D particles).
        let mut soft = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64 {
            for x in 0..64 {
                let d = (((x as f32 - 31.5).powi(2) + (y as f32 - 31.5).powi(2)).sqrt() / 32.0).min(1.0);
                let a = (1.0 - d) * (1.0 - d);
                soft.extend_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
            }
        }
        let glow = make_tex(device, queue, &tex_layout, &linear, 64, 64, &soft, false, TEX_FORMAT);
        let white_data = make_tex(device, queue, &tex_layout, &linear, 1, 1, &[255; 4], false, wgpu::TextureFormat::Rgba8Unorm);
        let flat_normal = make_tex(device, queue, &tex_layout, &linear, 1, 1, &[128, 128, 255, 255], false, wgpu::TextureFormat::Rgba8Unorm);
        let clamp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Renderer {
            light2d_pipe,
            multiply_pipe,
            bright_pipe,
            blur_h_pipe,
            blur_v_pipe,
            bloom_add_pipe,
            final_pipe,
            sprite_add_pipe,
            sprite_mul_pipe,
            add_pipe,
            mul_pipe,
            top_pipe,
            globals_layout,
            shadow_samp,
            shadow_size,
            nearest_repeat,
            applied: (Graphics::default().anisotropy, Graphics::default().mipmaps, shadow_size, Graphics::default().sprite_filter == "sharp", false),
            custom: HashMap::new(),
            mesh_pl,
            mat_layout,
            materials: HashMap::new(),
            terrains: HashMap::new(),
            normals: HashMap::new(),
            flat_normal,
            glow,
            clamp,
            shadow_bg1,
            shadow_globals1,
            clock: gex_core::time::Instant::now(),
            mesh_pipe,
            mesh_pipe_2s,
            alpha_pipe,
            shadow_pipe,
            sky_pipe,
            sprite_pipe,
            line3_pipe,
            line2_pipe,
            globals,
            globals_bg,
            shadow_globals,
            shadow_bg,
            shadow_view,
            tex_layout,
            linear,
            nearest,
            sharp_samp,
            sharp: Graphics::default().sprite_filter == "sharp",
            meshes,
            quad,
            models: HashMap::new(),
            skinned: HashMap::new(),
            textures: [HashMap::new(), HashMap::new()],
            loader: loader::Loader::new(),
            loading: [HashMap::new(), HashMap::new()],
            decoded: std::collections::VecDeque::new(),
            uploading: None,
            generation: 0,
            white_linear,
            white_data,
            white_nearest,
            missing,
            circle,
            instances: None,
            lines: None,
            target: None,
            mipmaps: true,
            problems: Vec::new(),
            sprite_custom: HashMap::new(),
            screen_shaders: Default::default(),
            shader_steps: Default::default(),
            warm: None,
            warm_gen: u64::MAX,
            warm_done: false,
            stats: RenderStats::default(),
            bc: device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
            compress: None,
            whole: HashMap::new(),
            videos: HashMap::new(),
            fonts: text::Fonts::default(),
            texts: HashMap::new(),
            frame_no: 0,
            canvases: HashMap::new(),
            canvas_wait: HashMap::new(),
            post_custom: HashMap::new(),
        }
    }
}
