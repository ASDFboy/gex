//! Draws one picture as a 2D sprite headless and saves the frame: for checking compressed
//! pictures and sprite filters. `picshot <project dir> <res path> <out.png> <scale> [compression] [filter]`
use egui_wgpu::wgpu;
use gex_core::glam::Vec3;
use gex_core::render::extract;
use gex_core::{BlueprintTree, Object, ObjectKind, Variant};
use gex_render::{Cameras, EditorCamera2D, EditorCamera3D, Overlay, Renderer};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (dir, res, out) = (&a[0], &a[1], &a[2]);
    let scale: f32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("no adapter");
    let feats = adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC;
    eprintln!("adapter: {:?} {:?} bc={}", adapter.get_info().name, adapter.get_info().backend, !feats.is_empty());
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features: feats, ..Default::default() })).expect("no device");
    let mut tree = BlueprintTree::new();
    let root = tree.add(None, Object::new("R", ObjectKind::Object2D));
    let mut s = Object::new("S", ObjectKind::Sprite2D);
    s.transform.position = Vec3::new(320.0, 180.0, 0.0);
    s.transform.scale = Vec3::new(scale, scale, 1.0);
    s.props.insert("texture".into(), Variant::Res(res.clone()));
    let [w, h] = gex_assets::image_load::file_image_size(&std::path::Path::new(dir).join(res.trim_start_matches("res://"))).unwrap();
    s.props.insert("width".into(), Variant::Num(w as f64));
    s.props.insert("height".into(), Variant::Num(h as f64));
    tree.add(Some(root), s);
    let mut list = extract(&tree);
    list.graphics.texture_compression = a.get(4).cloned().unwrap_or_else(|| "big".into());
    list.graphics.sprite_filter = a.get(5).cloned().unwrap_or_else(|| "sharp".into());
    let size = [640u32, 360u32];
    let cams = Cameras::for_editor(false, &EditorCamera2D::default(), &EditorCamera3D::default(), size);
    let vfs = gex_assets::Vfs::new(std::path::Path::new(dir), &Default::default());
    let mut r = Renderer::new(&device, &queue);
    let t = std::time::Instant::now();
    for _ in 0..2000 {
        r.render(&device, &queue, &vfs, size, &list, &cams, &Overlay::default());
        if !r.loading() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    r.render(&device, &queue, &vfs, size, &list, &cams, &Overlay::default());
    eprintln!("loaded in {:?}", t.elapsed());
    if let Ok(w) = std::env::var("PICSHOT_WAIT") { std::thread::sleep(std::time::Duration::from_millis(w.parse().unwrap_or(0))); }
    for p in &r.problems {
        eprintln!("problem: {}", p);
    }
    let tex = r.target_texture().unwrap();
    let row = (size[0] * 4).div_ceil(256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * size[1]) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
        wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
    );
    queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let data = buf.slice(..).get_mapped_range().expect("mapped").to_vec();
    let mut px = Vec::with_capacity((size[0] * size[1] * 4) as usize);
    for y in 0..size[1] {
        px.extend_from_slice(&data[(y * row) as usize..(y * row + size[0] * 4) as usize]);
    }
    image::RgbaImage::from_raw(size[0], size[1], px).unwrap().save(out).unwrap();
}
