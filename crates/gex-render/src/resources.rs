//! What frames are drawn with: textures (loaded in the background), materials, models, shaders, text, canvases and the target.

use super::*;

impl Renderer {
    /// Forgets loaded textures and models (after files change on disk).
    pub fn reload_textures(&mut self) {
        self.whole.clear();
        self.textures[0].clear();
        self.textures[1].clear();
        self.loading[0].clear();
        self.loading[1].clear();
        self.decoded.clear();
        self.uploading = None;
        self.loader.clear();
        self.loader.reset_backlog();
        self.warm = None;
        gex_core::loading::forget();
        self.generation += 1;
        self.texts.clear();
        self.fonts = text::Fonts::default();
        self.sprite_custom.clear();
        self.screen_shaders.clear();
        self.shader_steps.clear();
        self.post_custom.clear();
        self.materials.clear();
        self.terrains.clear();
        gex_assets::terrain::clear_cache();
        self.normals.clear();
        self.custom.clear();
        self.models.clear();
        self.skinned.clear();
        gex_assets::model::clear_cache();
    }

    /// The sampler pictures loaded for pixel (or smooth) drawing use.
    pub(crate) fn sampler_for(&self, pixel: bool) -> &wgpu::Sampler {
        match (pixel, self.sharp) {
            (false, _) => &self.linear,
            (true, true) => &self.sharp_samp,
            (true, false) => &self.nearest,
        }
    }

    /// Whether those pictures get smaller copies for being drawn shrunk.
    pub(crate) fn mips_for(&self, pixel: bool) -> bool {
        if pixel { self.sharp } else { self.mipmaps }
    }

    /// Loads (once) the texture at an asset path. Pixel textures use nearest filtering.
    pub(crate) fn ensure_texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, path: &str, pixel: bool) {
        if path.is_empty() || path.starts_with('@') || self.textures[pixel as usize].contains_key(path) {
            return;
        }
        let sampler = self.sampler_for(pixel);
        let mips = self.mips_for(pixel);
        let t = gex_assets::load_image(vfs, path).map(|img| make_tex_levels(device, queue, &self.tex_layout, sampler, &loader::decoded(img.width, img.height, img.pixels, mips), TEX_FORMAT));
        if let Err(e) = &t {
            self.problems.push(format!("texture {}: {}", path, e));
        }
        if self.loading[pixel as usize].remove(path).is_some() {
            gex_core::loading::ready();
        }
        self.textures[pixel as usize].insert(path.to_string(), t);
    }

    /// Asks for a 2D picture without waiting for it: decoded on another thread and uploaded
    /// when it's ready (a sprite whose picture isn't ready yet isn't drawn). `urgent`: it's
    /// needed now; otherwise it's a preload, after everything needed now.
    pub fn request_texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, path: &str, pixel: bool, urgent: bool) {
        let i = pixel as usize;
        if path.is_empty() || path.starts_with('@') || self.textures[i].contains_key(path) {
            return;
        }
        if let Some(was_urgent) = self.loading[i].get_mut(path) {
            if urgent && !*was_urgent {
                *was_urgent = true;
                self.loader.hurry(&(path.to_string(), pixel));
            }
            return;
        }
        // .vmt materials point at another file (through the Vfs): loaded here, as before.
        if path.to_ascii_lowercase().ends_with(".vmt") {
            self.ensure_texture(device, queue, vfs, path, pixel);
            return;
        }
        let src = match vfs.disk_file(path) {
            Some(p) => loader::Src::File(p),
            None => match vfs.read(path) {
                Ok(b) => loader::Src::Bytes(b),
                Err(e) => {
                    self.problems.push(format!("texture {}: {}", path, e));
                    self.textures[i].insert(path.to_string(), Err(e));
                    return;
                }
            },
        };
        let job = loader::Job { key: (path.to_string(), pixel), path: path.to_string(), src, mips: self.mips_for(pixel), generation: self.generation, urgent, compress: self.compress.clone() };
        self.loader.ask(job, urgent);
        self.loading[i].insert(path.to_string(), urgent);
        gex_core::loading::asked();
    }

    /// When a game starts, every picture in the project is got ready in the background (as many
    /// as fit in most of PICTURE_BUDGET), and its sprite shaders are built: menus and things
    /// shown later then appear at once, with no pause and nothing popping in, like GameMaker's
    /// texture pages. Sizes are read from the files' headers and shaders built on a thread of
    /// its own, so the game doesn't wait for any of it.
    pub(crate) fn start_warm(&mut self, device: &wgpu::Device, vfs: &Vfs, sprite_pixel: bool) {
        self.warm_gen = self.generation;
        let (tx, rx) = std::sync::mpsc::channel();
        self.warm = Some(rx);
        self.warm_done = false;
        let held: u64 = self.textures.iter().flat_map(|m| m.values()).filter_map(|t| t.as_ref().ok()).map(|t| t.bytes).sum();
        let room = (PICTURE_BUDGET * 3 / 4).saturating_sub(held);
        let mips = self.mips_for(sprite_pixel);
        let packed = self.compress.is_some();
        let root = vfs.project_dir.clone();
        let (device, globals, tex) = (device.clone(), self.globals_layout.clone(), self.tex_layout.clone());
        let work = move || warm_up(root, device, globals, tex, mips, packed, room, tx);
        // Where there are no threads (a browser) it's done now; the files are in memory there.
        if cfg!(target_arch = "wasm32") {
            work();
        } else {
            let _ = std::thread::Builder::new().name("warm-up".into()).spawn(work);
        }
    }

    /// Takes what the warm-up found: pictures to preload, shaders built.
    pub(crate) fn take_warm(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, sprite_pixel: bool) {
        let Some(rx) = &self.warm else { return };
        let got: Vec<Warm> = rx.try_iter().collect();
        for w in got {
            match w {
                Warm::Picture(p) => self.request_texture(device, queue, vfs, &p, sprite_pixel, false),
                Warm::Listed => {
                    self.warm_done = true;
                    gex_core::loading::warm_listed();
                }
                Warm::Shader(p, pipe) => {
                    self.sprite_custom.entry((p, Blend::Normal)).or_insert(Ok(pipe));
                }
            }
        }
    }

    /// Nothing will change the picture by itself: no pictures on their way, no warm-up or
    /// video going (idle_fps waits only then).
    pub fn settled(&self) -> bool {
        !self.loading() && self.uploading.is_none() && (self.warm.is_none() || self.warm_done) && self.videos.is_empty()
    }

    /// Whether a sprite shader's picture is all there at `fps` frames a second while nothing else
    /// changes: it doesn't use the time, or says how often it steps (see `sprite_shader_steps`).
    pub fn shader_rests(&self, path: &str, fps: u32) -> bool {
        matches!(self.shader_steps.get(path), Some(Some(n)) if *n <= fps)
    }

    /// Pictures are still on their way (the caller should draw again soon).
    pub fn loading(&self) -> bool {
        !self.loading[0].is_empty() || !self.loading[1].is_empty() || !self.decoded.is_empty()
    }

    /// Whether a 2D picture can be drawn now (loaded, or failed: then it shows as missing).
    pub(crate) fn texture_ready(&self, path: &str, pixel: bool) -> bool {
        if path.starts_with(gex_core::video::PREFIX) {
            return self.videos.contains_key(path);
        }
        path.is_empty() || path.starts_with('@') || !self.loading[pixel as usize].contains_key(path)
    }

    /// Puts a video's newest frame (if there's a new one) into its texture.
    pub(crate) fn update_video(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, key: &str) {
        let Some(shared) = gex_core::video::get(key) else { return };
        let Some(f) = shared.frame.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() else { return };
        let max = device.limits().max_texture_dimension_2d;
        if f.w == 0 || f.h == 0 || f.w > max || f.h > max || f.rgba.len() < f.w as usize * f.h as usize * 4 {
            return;
        }
        let fits = self.videos.get(key).is_some_and(|v| v.0.size == [f.w, f.h]);
        if !fits {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("video"),
                size: wgpu::Extent3d { width: f.w, height: f.h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: TEX_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = t.create_view(&Default::default());
            // Smooth, like any video player (a video's pixels aren't pixel art).
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.tex_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.clamp) }],
            });
            let tex = Tex { bind, view, size: [f.w, f.h], bytes: f.w as u64 * f.h as u64 * 4, used: std::cell::Cell::new(NEVER), uv_k: [1.0, 1.0] };
            self.videos.insert(key.to_string(), (tex, t));
        }
        let t = &self.videos[key].1;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &f.rgba[..f.w as usize * f.h as usize * 4],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(f.w * 4), rows_per_image: Some(f.h) },
            wgpu::Extent3d { width: f.w, height: f.h, depth_or_array_layers: 1 },
        );
        self.stats.uploaded += f.rgba.len() as u64;
    }

    /// The next decoded picture leaves the line (its memory no longer counts as waiting).
    pub(crate) fn decoded_done(&mut self) {
        if let Some(d) = self.decoded.pop_front() {
            self.loader.handed_back(d.bytes);
        }
    }

    /// Uploads pictures the loader finished, about 8 MB a frame (more while something on screen
    /// waits for one): a big one goes up in bands of rows over a few frames (it's drawn once
    /// it's all there), so no frame stalls on it. Pictures needed now go before preloads.
    pub(crate) fn upload_decoded(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        while let Ok(d) = self.loader.done.try_recv() {
            self.decoded.push_back(d);
        }
        let urgent = |r: &Self, d: &loader::Done| r.loading[d.key.1 as usize].get(&d.key.0).copied().unwrap_or(false);
        let mut budget: usize = if self.decoded.iter().any(|d| urgent(self, d)) { 24 << 20 } else { 8 << 20 };
        while budget > 0 {
            // Not in the middle of one: a picture something is waiting for goes first.
            if self.uploading.is_none() {
                if let Some(i) = self.decoded.iter().position(|d| urgent(self, d)) {
                    if i > 0 {
                        let d = self.decoded.remove(i).unwrap();
                        self.decoded.push_front(d);
                    }
                }
            }
            let Some(d) = self.decoded.front_mut() else { break };
            if d.generation != self.generation {
                self.decoded_done();
                continue;
            }
            let (path, pixel) = (d.key.0.clone(), d.key.1);
            let i = pixel as usize;
            if !self.loading[i].contains_key(&path) {
                // Loaded meanwhile some other way (a 3D texture waits for its picture).
                self.decoded_done();
                self.uploading = None;
                continue;
            }
            let dec = match &d.result {
                Ok(dec) => dec,
                Err(e) => {
                    self.problems.push(format!("texture {}: {}", path, e));
                    let e = e.clone();
                    self.decoded_done();
                    if self.loading[i].remove(&path).is_some() {
                        gex_core::loading::ready();
                    }
                    self.textures[i].insert(path, Err(e));
                    continue;
                }
            };
            // The texture, made on its first band.
            if self.uploading.as_ref().is_none_or(|u| u.0 != d.key) {
                let t = device.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d { width: dec.padded[0], height: dec.padded[1], depth_or_array_layers: 1 },
                    mip_level_count: dec.levels.len() as u32,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: if dec.bc7 { wgpu::TextureFormat::Bc7RgbaUnormSrgb } else { TEX_FORMAT },
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                self.uploading = Some((d.key.clone(), t, 0, 0));
            }
            let u = self.uploading.as_mut().unwrap();
            // Bands of rows of each level in turn, until the budget's used.
            while budget > 0 && u.2 < dec.levels.len() {
                let (lw, lh) = ((dec.padded[0] >> u.2).max(1), (dec.padded[1] >> u.2).max(1));
                // Rows of pixels, or of 4×4 blocks (16 bytes each) for a compressed picture.
                let (row, lh, px_rows, w_copy) = if dec.bc7 { (lw.div_ceil(4) as usize * 16, lh.div_ceil(4), 4, lw.div_ceil(4) * 4) } else { (lw as usize * 4, lh, 1, lw) };
                let rows = ((budget / row).max(1) as u32).min(lh - u.3);
                let data = &dec.levels[u.2][u.3 as usize * row..(u.3 + rows) as usize * row];
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo { texture: &u.1, mip_level: u.2 as u32, origin: wgpu::Origin3d { x: 0, y: u.3 * px_rows, z: 0 }, aspect: wgpu::TextureAspect::All },
                    data,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: Some(rows) },
                    wgpu::Extent3d { width: w_copy, height: rows * px_rows, depth_or_array_layers: 1 },
                );
                budget = budget.saturating_sub(data.len());
                self.stats.uploaded += data.len() as u64;
                u.3 += rows;
                if u.3 >= lh {
                    u.2 += 1;
                    u.3 = 0;
                }
            }
            if u.2 < dec.levels.len() {
                break;
            }
            // All there: ready to draw.
            let (_, tex, _, _) = self.uploading.take().unwrap();
            let size = [dec.w, dec.h];
            let bytes: u64 = dec.levels.iter().map(|l| l.len() as u64).sum();
            let uv_k = dec.uv_k();
            self.decoded_done();
            let view = tex.create_view(&Default::default());
            let sampler = self.sampler_for(pixel);
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.tex_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
                ],
            });
            if self.loading[i].remove(&path).is_some() {
                gex_core::loading::ready();
            }
            self.stats.pictures += 1;
            self.textures[i].insert(path, Ok(Tex { bind, view, size, bytes, used: std::cell::Cell::new(self.frame_no), uv_k }));
        }
    }

    /// A normal, roughness, metal, height or occlusion map (stored as plain values, not as
    /// colors).
    pub(crate) fn ensure_normal(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, path: &str) {
        if path.is_empty() || self.normals.contains_key(path) {
            return;
        }
        let t = gex_assets::load_image(vfs, path).map(|img| make_tex(device, queue, &self.tex_layout, &self.linear, img.width, img.height, &img.pixels, true, wgpu::TextureFormat::Rgba8Unorm));
        if let Err(e) = &t {
            self.problems.push(format!("map {}: {}", path, e));
        }
        self.normals.insert(path.to_string(), t);
    }

    /// The bind group a mesh draws with: its texture and normal map.
    /// A compressed (padded) picture used on a 3D surface or as the sky: an uncompressed copy.
    pub(crate) fn ensure_whole(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, path: &str) {
        let padded = self.textures[0].get(path).is_some_and(|t| t.as_ref().is_ok_and(|t| t.uv_k != [1.0, 1.0]));
        if padded && !self.whole.contains_key(path) {
            if let Ok(img) = gex_assets::load_image(vfs, path) {
                let t = make_tex_levels(device, queue, &self.tex_layout, &self.linear, &loader::decoded(img.width, img.height, img.pixels, self.mipmaps), TEX_FORMAT);
                self.whole.insert(path.to_string(), t);
            }
        }
    }

    /// A smooth texture for 3D (the uncompressed copy, for a compressed picture).
    pub(crate) fn tex_whole(&self, path: &str) -> &Tex {
        match self.whole.get(path) {
            Some(t) if self.textures[0].get(path).is_some_and(|t| t.as_ref().is_ok_and(|t| t.uv_k != [1.0, 1.0])) => t,
            _ => self.tex(path, false),
        }
    }

    pub(crate) fn material(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, key: &MatKey) {
        if self.materials.contains_key(key) {
            return;
        }
        self.ensure_whole(device, queue, vfs, &key.texture);
        let base = &self.tex_whole(&key.texture).view;
        let nor = match self.normals.get(&key.normal) {
            Some(Ok(t)) => &t.view,
            _ => &self.flat_normal.view,
        };
        let lm = match self.models.get(&key.lightmap) {
            Some(Ok(GpuModel { lightmap: Some(t), .. })) => &t.view,
            _ => &self.white_linear.view,
        };
        let data = |p: &str| match self.normals.get(p) {
            Some(Ok(t)) => &t.view,
            _ => &self.white_data.view,
        };
        let sky = if key.sky.is_empty() { &self.white_linear.view } else { &self.tex_whole(&key.sky).view };
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("material"),
            layout: &self.mat_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(base) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(if key.pixel { &self.nearest_repeat } else { &self.linear }) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(nor) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(lm) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(data(&key.maps[0])) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(data(&key.maps[1])) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(data(&key.maps[2])) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(data(&key.maps[3])) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(sky) },
            ],
        });
        self.materials.insert(key.clone(), bg);
    }

    /// The ground a heightmap describes, at a detail (made once).
    pub(crate) fn ensure_terrain(&mut self, device: &wgpu::Device, vfs: &Vfs, heightmap: &str, detail: u32) {
        let key = (heightmap.to_string(), detail);
        if self.terrains.contains_key(&key) {
            return;
        }
        let m = match gex_assets::terrain::cached(vfs, heightmap, detail) {
            Ok(t) => {
                let vertices = (0..t.positions.len())
                    .map(|k| mesh::Vertex { pos: t.positions[k].into(), normal: t.normals[k].into(), uv: t.uvs[k].into(), uv2: [0.0, 0.0] })
                    .collect();
                Some(upload_mesh(device, &mesh::MeshData { vertices, indices: t.indices.clone() }))
            }
            Err(e) => {
                self.problems.push(format!("terrain {}: {}", heightmap, e));
                None
            }
        };
        self.terrains.insert(key, m);
    }

    /// A custom material shader's pipeline (built once; errors are reported, not fatal).
    pub(crate) fn ensure_custom(&mut self, device: &wgpu::Device, vfs: &Vfs, path: &str) {
        if path.is_empty() || self.custom.contains_key(path) {
            return;
        }
        let r = (|| -> Result<wgpu::RenderPipeline, String> {
            let user = shader_text(vfs, path)?;
            let src = custom_source(path, &user);
            // Check it first: a bad shader handed to the GPU would stop the program.
            let module = wgpu::naga::front::wgsl::parse_str(&src).map_err(|e| e.emit_to_string(&src))?;
            wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all())
                .validate(&module)
                .map_err(|e| e.emit_to_string(&src))?;
            let sm = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(path), source: wgpu::ShaderSource::Wgsl(src.into()) });
            let instance_attrs = INSTANCE_ATTRS;
            let mesh_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 10 => Float32x2];
            let bufs = [
                Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<mesh::Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &mesh_attrs }),
                Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Instance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &instance_attrs }),
            ];
            let targets = [Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })];
            Ok(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(path),
                layout: Some(&self.mesh_pl),
                vertex: wgpu::VertexState { module: &sm, entry_point: Some("vs_mesh"), compilation_options: Default::default(), buffers: &bufs },
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH_FORMAT, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &sm, entry_point: Some("fs_custom"), compilation_options: Default::default(), targets: &targets }),
                multiview_mask: None,
                cache: None,
            }))
        })();
        if let Err(e) = &r {
            self.problems.push(format!("shader {}: {}", path, e));
        }
        self.custom.insert(path.to_string(), r);
    }

    /// A custom sprite shader's pipeline for one blend (built once; errors are reported).
    pub(crate) fn ensure_sprite_shader(&mut self, device: &wgpu::Device, vfs: &Vfs, path: &str, blend: Blend) {
        if path.is_empty() {
            return;
        }
        if !self.shader_steps.contains_key(path) {
            // (One that can't be read draws as a plain sprite.)
            let steps = shader_text(vfs, path).map_or(Some(0), |user| sprite_shader_steps(&user));
            self.shader_steps.insert(path.to_string(), steps);
        }
        let key = (path.to_string(), blend);
        if self.sprite_custom.contains_key(&key) {
            return;
        }
        let r = shader_text(vfs, path).and_then(|user| {
            if reads_screen(&user) {
                self.screen_shaders.insert(path.to_string());
            }
            build_sprite_pipeline(device, &self.globals_layout, &self.tex_layout, path, &user, blend)
        });
        self.stats.shaders += 1;
        if let Err(e) = &r {
            self.problems.push(format!("shader {}: {}", path, e));
        }
        self.sprite_custom.insert(key, r);
    }

    /// Builds (once) a project's full-screen shader: its fn post(...) over the picture.
    pub(crate) fn ensure_post_shader(&mut self, device: &wgpu::Device, vfs: &Vfs, path: &str) {
        if self.post_custom.contains_key(path) {
            return;
        }
        self.stats.shaders += 1;
        let r = (|| -> Result<wgpu::RenderPipeline, String> {
            let user = shader_text(vfs, path)?;
            let src = post_source(path, &user);
            let module = wgpu::naga::front::wgsl::parse_str(&src).map_err(|e| e.emit_to_string(&src))?;
            wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all())
                .validate(&module)
                .map_err(|e| e.emit_to_string(&src))?;
            let sm = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(path), source: wgpu::ShaderSource::Wgsl(src.into()) });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("gex post shader"),
                bind_group_layouts: &[Some(&self.globals_layout), Some(&self.tex_layout)],
                immediate_size: 0,
            });
            let targets = [Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })];
            Ok(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(path),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &sm, entry_point: Some("vs_sky"), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &sm, entry_point: Some("fs_post_custom"), compilation_options: Default::default(), targets: &targets }),
                multiview_mask: None,
                cache: None,
            }))
        })();
        if let Err(e) = &r {
            self.problems.push(format!("shader {}: {}", path, e));
        }
        self.post_custom.insert(path.to_string(), r);
    }

    /// The picture of a label's text at a scale (made once; kept while it's shown).
    pub(crate) fn ensure_text(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, l: &gex_core::render::Label, scale: f32, tinted: bool) -> String {
        let base = if tinted { [255u8; 4] } else { l.color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8) };
        let base = [base[0], base[1], base[2], 255];
        let oc = l.outline_color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        let key = format!("@text:{}\u{1}{}\u{1}{}\u{1}{:?}\u{1}{}\u{1}{}\u{1}{}\u{1}{:?}\u{1}{}", l.font, l.size, scale, base, l.anchor.x, l.wrap, l.outline, oc, l.text);
        let frame = self.frame_no;
        if let Some(t) = self.texts.get_mut(&key) {
            t.used = frame;
            return key;
        }
        self.stats.texts += 1;
        let style = text::Style { font: &l.font, size: l.size, scale, color: base, align: l.anchor.x, wrap: l.wrap, outline: l.outline, outline_color: oc };
        let img = text::rasterize(&mut self.fonts, vfs, &l.text, &style, &mut self.problems);
        let tex = make_tex(device, queue, &self.tex_layout, &self.linear, img.w, img.h, &img.rgba, false, TEX_FORMAT);
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.tex_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&tex.view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.nearest) }],
        });
        let tex_px = Tex { bind, view: tex.view.clone(), size: tex.size, bytes: 0, used: std::cell::Cell::new(NEVER), uv_k: [1.0, 1.0] };
        self.texts.insert(key.clone(), TextTex { tex, tex_px, size: [img.w, img.h], scale: img.scale, pad: img.pad, used: frame });
        key
    }

    /// What's drawn into canvases this frame, in order: this frame's drawing, and before it what
    /// waited for a picture that has loaded since (see CanvasWait). True: drawn with whatever is
    /// loaded, however much that is.
    pub(crate) fn canvas_draws<'a>(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, now: &'a [gex_core::render::CanvasDraw], sprite_pixel: bool) -> Vec<(std::borrow::Cow<'a, gex_core::render::CanvasDraw>, bool)> {
        use std::borrow::Cow;
        let mut out = Vec::new();
        for c in now {
            let Some(cv) = self.canvases.get(&c.key) else { continue };
            let fresh = cv.fresh;
            let busy = !c.sprites.is_empty() || !c.labels.is_empty() || !c.lines.is_empty();
            if !self.canvas_wait.is_empty() {
                if c.clear || fresh {
                    // Cleared since: what waited would be gone anyway.
                    self.canvas_wait.remove(&c.key);
                } else if let Some(mut w) = self.canvas_wait.remove(&c.key) {
                    if busy {
                        w.draws.push(c.clone());
                    }
                    let late = self.frame_no - w.since > CANVAS_WAIT;
                    let mut ready = true;
                    for s in w.draws.iter().flat_map(|d| &d.sprites) {
                        let pixel = s.pixel.unwrap_or(sprite_pixel);
                        self.request_texture(device, queue, vfs, &s.texture, pixel, true);
                        ready &= self.texture_ready(&s.texture, pixel) || s.texture.starts_with(gex_core::video::PREFIX);
                    }
                    if ready || late {
                        out.extend(w.draws.into_iter().map(|d| (Cow::Owned(d), true)));
                    } else {
                        self.canvas_wait.insert(c.key.clone(), w);
                    }
                    continue;
                }
            }
            if busy || c.clear || fresh {
                out.push((Cow::Borrowed(c), false));
            }
        }
        out
    }

    /// Makes (or remakes, at a new size) a canvas.
    pub(crate) fn ensure_canvas(&mut self, device: &wgpu::Device, key: &str, size: [u32; 2]) {
        let max = device.limits().max_texture_dimension_2d.min(8192);
        let size = [size[0].clamp(1, max), size[1].clamp(1, max)];
        let now = self.frame_no;
        if let Some(c) = self.canvases.get_mut(key) {
            c.seen = now;
            if c.size == size {
                return;
            }
        }
        let mk = |format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("canvas"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let color = mk(COLOR_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let depth = mk(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let view = color.create_view(&Default::default());
        let bind = |sampler: &wgpu::Sampler| {
            let v = color.create_view(&Default::default());
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.tex_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&v) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) }],
            });
            Tex { bind, view: v, size, bytes: size[0] as u64 * size[1] as u64 * 4, used: std::cell::Cell::new(NEVER), uv_k: [1.0, 1.0] }
        };
        let tex = [bind(&self.linear), bind(&self.nearest)];
        let globals = device.create_buffer(&wgpu::BufferDescriptor { label: Some("canvas globals"), size: std::mem::size_of::<Globals>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("canvas globals"),
            layout: &self.globals_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.shadow_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.shadow_samp) },
            ],
        });
        let depth_view = depth.create_view(&Default::default());
        self.canvases.insert(key.to_string(), Canvas { _color: color, view, _depth: depth, depth_view, tex, size, globals, globals_bg, fresh: true, seen: now });
    }

    /// A 2D label as a sprite of its text's picture (made when its text or look changes).
    /// `zoom`: picture pixels per world pixel.
    pub(crate) fn text_sprite(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, l: &gex_core::render::Label, zoom: f32) -> Option<gex_core::render::Sprite> {
        if l.text.is_empty() || l.color[3] <= 0.0 {
            return None;
        }
        let k = l.model.x_axis.truncate().length().max(l.model.y_axis.truncate().length()).max(1e-4);
        // Made at the size it's shown (to a 64th), so each of its pixels is one on screen: as
        // sharp as text in a browser. (Zooming makes a new picture now and then.)
        let want = (zoom * k).clamp(0.05, 16.0);
        let mut scale = (want * 64.0).round() / 64.0;
        // At most 4096 pixels across.
        let longest = l.text.lines().map(|t| t.chars().count()).max().unwrap_or(1).max(1) as f32;
        if longest * l.size * 0.7 * scale > 4096.0 {
            scale = 4096.0 / (longest * l.size * 0.7);
        }
        let tinted = !l.text.contains("[color=");
        let key = self.ensure_text(device, queue, vfs, l, scale, tinted);
        let t = &self.texts[&key];
        let (w, h) = (t.size[0] as f32 / t.scale, t.size[1] as f32 / t.scale);
        let pad = t.pad / t.scale;
        // The anchor point of the text block (without the padding) sits at the label's position.
        let inner = gex_core::glam::Vec2::new(w - pad * 2.0, h - pad * 2.0);
        let off = -(l.anchor * inner) - gex_core::glam::Vec2::splat(pad);
        let color = if tinted { l.color } else { [1.0, 1.0, 1.0, l.color[3]] };
        Some(gex_core::render::Sprite {
            object: l.object,
            model: l.model * Mat4::from_translation(off.extend(0.0)),
            size: gex_core::glam::Vec2::new(w, h),
            color,
            texture: key,
            layer: l.layer,
            // Upright and at its own size: drawn pixel for pixel (smoothing would blur it).
            pixel: Some(l.model.x_axis.y.abs() < 1e-4 && (scale - want).abs() < 0.02),
            lit: false,
            ..Default::default()
        })
    }

    /// When 2D pictures take more video memory than PICTURE_BUDGET, the ones not drawn for the
    /// longest (and not for a few seconds at least) are let go, down to most of the budget.
    /// Drawn again, they load again in the background.
    pub(crate) fn let_go_of_pictures(&mut self) {
        if !self.frame_no.is_multiple_of(60) {
            return;
        }
        let held: u64 = self.textures.iter().flat_map(|m| m.values()).filter_map(|t| t.as_ref().ok()).filter(|t| t.used.get() != NEVER).map(|t| t.bytes).sum();
        if held <= PICTURE_BUDGET {
            return;
        }
        let now = self.frame_no;
        let mut old: Vec<(u64, usize, String, u64)> = Vec::new();
        for (i, m) in self.textures.iter().enumerate() {
            for (k, t) in m {
                if let Ok(t) = t {
                    if t.used.get() != NEVER && now - t.used.get() > 300 {
                        old.push((t.used.get(), i, k.clone(), t.bytes));
                    }
                }
            }
        }
        old.sort();
        let mut over = held - PICTURE_BUDGET * 3 / 4;
        for (_, i, k, b) in old {
            self.textures[i].remove(&k);
            over = over.saturating_sub(b);
            if over == 0 {
                break;
            }
        }
    }

    pub(crate) fn tex(&self, path: &str, pixel: bool) -> &Tex {
        if path.is_empty() {
            return if pixel { &self.white_nearest } else { &self.white_linear };
        }
        if path == "@circle" {
            return &self.circle;
        }
        if path.starts_with(gex_core::video::PREFIX) {
            return self.videos.get(path).map(|v| &v.0).unwrap_or(&self.missing);
        }
        if path == "@glow" {
            return &self.glow;
        }
        if path.starts_with("@text:") {
            return self.texts.get(path).map(|t| if pixel { &t.tex_px } else { &t.tex }).unwrap_or(&self.missing);
        }
        if is_canvas(path) {
            return self.canvases.get(path).map(|c| &c.tex[pixel as usize]).unwrap_or(&self.missing);
        }
        match self.textures[pixel as usize].get(path) {
            Some(Ok(t)) => {
                if t.used.get() != NEVER {
                    t.used.set(self.frame_no);
                }
                t
            }
            // Still on its way: plain white for the moment.
            None if self.loading[pixel as usize].contains_key(path) => if pixel { &self.white_nearest } else { &self.white_linear },
            _ => &self.missing,
        }
    }

    /// The pixel size of a loaded texture (for sizing sprites to their image).
    pub fn texture_size(&self, path: &str) -> Option<[u32; 2]> {
        match self.textures[1].get(path) {
            Some(Ok(t)) => Some(t.size),
            _ => None,
        }
    }

    pub(crate) fn ensure_model(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vfs: &Vfs, path: &str) {
        if self.models.contains_key(path) {
            return;
        }
        let r = gex_assets::model::cached(vfs, path).map(|data| {
            let mut parts = Vec::new();
            for (i, p) in data.parts.iter().enumerate() {
                let verts: Vec<mesh::Vertex> = (0..p.positions.len())
                    .map(|k| mesh::Vertex { pos: p.positions[k].into(), normal: p.normals[k].into(), uv: p.uvs[k].into(), uv2: p.uvs2.get(k).copied().unwrap_or_default().into() })
                    .collect();
                let texture = match &p.texture {
                    None => String::new(),
                    Some(ModelTexture::Path(t)) => t.clone(),
                    Some(ModelTexture::Embedded { key, image }) => {
                        if !self.textures[0].contains_key(key) {
                            let t = make_tex(device, queue, &self.tex_layout, &self.linear, image.width, image.height, &image.pixels, self.mipmaps, TEX_FORMAT);
                            self.textures[0].insert(key.clone(), Ok(t));
                        }
                        key.clone()
                    }
                };
                let _ = i;
                // The model's own data maps, kept with the other data maps under their keys.
                let mut data_map = |t: &Option<ModelTexture>| match t {
                    None => String::new(),
                    Some(ModelTexture::Path(t)) => {
                        self.ensure_normal(device, queue, vfs, t);
                        t.clone()
                    }
                    Some(ModelTexture::Embedded { key, image }) => {
                        if !self.normals.contains_key(key) {
                            let t = make_tex(device, queue, &self.tex_layout, &self.linear, image.width, image.height, &image.pixels, true, wgpu::TextureFormat::Rgba8Unorm);
                            self.normals.insert(key.clone(), Ok(t));
                        }
                        key.clone()
                    }
                };
                let normal = data_map(&p.normal_tex);
                let metal_rough = data_map(&p.metal_rough_tex);
                let occlusion = data_map(&p.occlusion_tex);
                parts.push(GpuPart { mesh: upload_mesh(device, &mesh::MeshData { vertices: verts, indices: p.indices.clone() }), texture, color: p.color, normal, metal_rough, occlusion });
            }
            // Baked light: stored as plain values (not colors), filtered smoothly, no mipmaps.
            let lightmap = data.lightmap.as_ref().map(|l| make_tex(device, queue, &self.tex_layout, &self.clamp, l.width, l.height, &l.pixels, false, wgpu::TextureFormat::Rgba8Unorm));
            GpuModel { parts, data, lightmap }
        });
        if let Err(e) = &r {
            self.problems.push(format!("model {}: {}", path, e));
        }
        if let Ok(m) = &r {
            let paths: Vec<String> = m.parts.iter().map(|p| p.texture.clone()).filter(|t| !self.textures[0].contains_key(t)).collect();
            for t in paths {
                self.ensure_texture(device, queue, vfs, &t, false);
            }
        }
        self.models.insert(path.to_string(), r);
    }

    /// Remakes what the graphics settings are baked into, when they change.
    pub(crate) fn apply_settings(&mut self, device: &wgpu::Device, g: &Graphics) {
        let want = (g.anisotropy, g.mipmaps, g.shadow_resolution, g.sprite_filter == "sharp", self.bc && g.texture_compression == "big" && !cfg!(target_arch = "wasm32"));
        if want == self.applied {
            return;
        }
        self.sharp = want.3;
        self.compress = want.4.then(|| std::sync::Arc::new(loader::Compress { dir: gex_core::user_data_dir().join("cache").join("pictures"), min_pixels: 256 * 256 }));
        if want.0 != self.applied.0 || want.1 != self.applied.1 || want.3 != self.applied.3 || want.4 != self.applied.4 {
            self.linear = make_linear(device, g.anisotropy);
            self.reload_textures();
        }
        if want.2 != self.applied.2 {
            let (v, bg, size) = make_shadow_map(device, g.shadow_resolution, &self.globals_layout, &self.globals, &self.shadow_samp);
            self.shadow_view = v;
            self.globals_bg = bg;
            self.shadow_size = size;
        }
        self.applied = want;
        self.mipmaps = g.mipmaps;
    }

    pub(crate) fn ensure_target(&mut self, device: &wgpu::Device, size: [u32; 2]) -> bool {
        let max = device.limits().max_texture_dimension_2d.min(8192);
        let size = [size[0].clamp(1, max), size[1].clamp(1, max)];
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return false;
        }
        let mk = |format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("viewport"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let color = mk(COLOR_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC);
        let depth = mk(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let view = color.create_view(&Default::default());
        let depth_view = depth.create_view(&Default::default());
        let bind_of = |v: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.tex_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(v) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.clamp) },
                ],
            })
        };
        let extra = |w: u32, h: u32| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("gex pass"),
                size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLOR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            let b = bind_of(&v);
            (v, b)
        };
        let color_bind = bind_of(&view);
        let post_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gex post"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let post_view = post_tex.create_view(&Default::default());
        let post = (bind_of(&post_view), post_view);
        let post = (post.1, post.0);
        let light = extra(size[0], size[1]);
        let bloom_a = extra(size[0] / 2, size[1] / 2);
        let bloom_b = extra(size[0] / 2, size[1] / 2);
        self.target = Some(Target { color, view, _depth: depth, depth_view, size, color_bind, post_tex, post, light, bloom_a, bloom_b });
        true
    }

    /// The texture rendered into (for reading it back).
    pub fn target_texture(&self) -> Option<&wgpu::Texture> {
        self.target.as_ref().map(|t| &t.color)
    }

    /// The color texture of the last render (for showing it, e.g. in egui).
    pub fn target_view(&self) -> Option<&wgpu::TextureView> {
        self.target.as_ref().map(|t| &t.view)
    }

    /// Whether a sprite batch's shader reads the picture under it (and built).
    pub(crate) fn batch_reads_screen(&self, b: &SpriteBatch) -> bool {
        !b.5.is_empty() && self.screen_shaders.contains(&b.5) && matches!(self.sprite_custom.get(&(b.5.clone(), b.2)), Some(Ok(_)))
    }

    pub(crate) fn draw_sprites<'p>(&'p self, pass: &mut wgpu::RenderPass<'p>, batches: &[SpriteBatch]) {
        pass.set_vertex_buffer(0, self.quad.vb.slice(..));
        pass.set_vertex_buffer(1, self.instances.as_ref().unwrap().slice(..));
        pass.set_index_buffer(self.quad.ib.slice(..), wgpu::IndexFormat::Uint32);
        // The 2D light map, for lit sprites (each says whether it's lit).
        if let Some(t) = &self.target {
            pass.set_bind_group(2, &t.light.1, &[]);
        }
        let mut screen_bound = false;
        let mut current: Option<(Blend, &str)> = None;
        for (tex, px, blend, start, count, shader) in batches {
            if current != Some((*blend, shader.as_str())) {
                let builtin = match blend {
                    Blend::Normal => &self.sprite_pipe,
                    Blend::Add => &self.sprite_add_pipe,
                    Blend::Multiply => &self.sprite_mul_pipe,
                };
                // A custom shader that didn't build draws as a plain sprite.
                let p = match self.sprite_custom.get(&(shader.clone(), *blend)) {
                    Some(Ok(p)) if !shader.is_empty() => p,
                    _ => builtin,
                };
                pass.set_pipeline(p);
                // A shader reading the screen gets the copy of it (made just before: see render).
                if !screen_bound && !shader.is_empty() && self.screen_shaders.contains(shader) && !std::ptr::eq(p, builtin) {
                    if let Some(t) = &self.target {
                        pass.set_bind_group(3, &t.post.1, &[]);
                        screen_bound = true;
                    }
                }
                current = Some((*blend, shader.as_str()));
            }
            pass.set_bind_group(1, &self.tex(tex, *px).bind, &[]);
            pass.draw_indexed(0..self.quad.count, 0, *start..start + count);
        }
    }

    pub(crate) fn geo(&self, g: &Geo) -> Option<(&wgpu::Buffer, &wgpu::Buffer, u32)> {
        match g {
            Geo::Prim(p) => self.meshes.get(p).map(|m| (&m.vb, &m.ib, m.count)),
            Geo::Terrain(h, d) => self.terrains.get(&(h.clone(), *d))?.as_ref().map(|m| (&m.vb, &m.ib, m.count)),
            Geo::Part(path, i) => match self.models.get(path) {
                Some(Ok(m)) => m.parts.get(*i).map(|p| (&p.mesh.vb, &p.mesh.ib, p.mesh.count)),
                _ => None,
            },
            Geo::Skinned(object, path, i) => {
                let vb = self.skinned.get(&(*object, path.clone()))?.get(*i)?;
                match self.models.get(path) {
                    Some(Ok(m)) => m.parts.get(*i).map(|p| (vb, &p.mesh.ib, p.mesh.count)),
                    _ => None,
                }
            }
        }
    }
}

/// A custom shader's WGSL: the file itself, or made from a node shader (.jshader).
pub(crate) fn shader_text(vfs: &Vfs, path: &str) -> Result<String, String> {
    let text = vfs.read_text(path)?;
    if gex_core::shader_graph::is_graph(path) {
        return gex_core::shader_graph::Graph::parse(&text)?.to_wgsl();
    }
    Ok(text)
}

/// A full-screen shader's whole WGSL: GEX's shaders, the user's fn post, and its entry point.
pub(crate) fn post_source(path: &str, user: &str) -> String {
    format!(
                "{}\n// ---- {} ----\n{}\n\n// The finished picture anywhere (screen colors).\nfn post_texture(uv: vec2<f32>) -> vec4<f32> {{\n    return textureSampleLevel(tex, samp, uv, 0.0);\n}}\n\n@fragment\nfn fs_post_custom(o: SkyOut) -> @location(0) vec4<f32> {{\n    let uv = screen_uv(o.ndc);\n    let c = textureSampleLevel(tex, samp, uv, 0.0);\n    return clamp(post(c, uv, g.post.z, g.user), vec4<f32>(0.0), vec4<f32>(1.0));\n}}\n",
                include_str!("shaders.wgsl"),
                path,
                user
            )
}
