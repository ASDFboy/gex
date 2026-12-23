//! The graphics card stopping under a running window: its driver restarted (Windows does that
//! when the card hangs for ~2 s, also on a driver update or a switch between cards), and every
//! program drawing with it loses its device at once. wgpu then fails every call, and by default
//! turns those failures into a panic: "GEX crashed". Instead the loss is noted here, and the
//! window starts again on a fresh device (startup::restart_after_gpu_loss, on desktops).

use egui_wgpu::wgpu;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static LOST: Mutex<Option<String>> = Mutex::new(None);
static WATCHING: AtomicBool = AtomicBool::new(false);
/// The window, woken when the loss is noted (an idle editor draws nothing until something happens).
static WAKE: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);

/// Why the graphics device was lost, once it has been.
pub fn lost() -> Option<String> {
    LOST.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

fn mark(why: String) {
    let mut l = LOST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if l.is_none() {
        log::warn!(target: "gex", "the graphics card stopped: {}", why);
        *l = Some(why);
        if let Some(ctx) = WAKE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
            ctx.request_repaint();
        }
    }
}

/// An error wgpu hands back for a device that's gone.
fn is_loss(e: &wgpu::Error) -> bool {
    let t = e.to_string().to_lowercase();
    t.contains("device is lost") || t.contains("device lost") || t.contains("parent device is lost")
}

/// Drawing the graphics card refused (each once, and not without end), not told about yet.
static REFUSED: Mutex<(Vec<String>, Vec<String>)> = Mutex::new((Vec::new(), Vec::new()));

/// What the graphics card refused since last asked: the picture or shape is missing, and the
/// game goes on.
pub fn take_refused() -> Vec<String> {
    std::mem::take(&mut REFUSED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).1)
}

/// An error that isn't the device's loss. Only GEX's own shaders failing ends the program:
/// nothing at all would show.
fn refused(e: String) {
    if e.contains("\"gex sha") {
        panic!("wgpu error: {e}\n");
    }
    // (On one line: the editor reads a built game's log line by line.)
    let e = e.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut r = REFUSED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if r.0.len() < 20 && !r.0.contains(&e) {
        log::error!(target: "gex", "the graphics card refused something: {}", e);
        r.1.push(format!("the graphics card refused something: {}", e));
        r.0.push(e);
    }
}

/// Watches the window's graphics device (once per program: there's one window's device).
/// Other wgpu errors are noted and the game goes on without what failed: one picture the card
/// can't take used to end the whole game.
pub fn watch(device: &wgpu::Device) {
    if WATCHING.swap(true, Ordering::Relaxed) {
        return;
    }
    device.set_device_lost_callback(|reason, msg| mark(format!("{:?}: {}", reason, msg)));
    device.on_uncaptured_error(std::sync::Arc::new(|e: wgpu::Error| {
        if lost().is_some() || is_loss(&e) {
            mark(e.to_string());
            return;
        }
        refused(e.to_string());
    }));
    // For checking this without a driver to crash: GEX_TEST_LOSE_GPU=<seconds> drops the device
    // that long after the window is up (a fresh start doesn't inherit it).
    #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
    if let Some(secs) = std::env::var("GEX_TEST_LOSE_GPU").ok().and_then(|s| s.parse::<f64>().ok()) {
        let device = device.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs_f64(secs));
            device.destroy();
            let _ = device.poll(wgpu::PollType::Poll);
        });
    }
}

/// Each frame: watches the window's device, and notes it lost when the last frame's drawing
/// couldn't even write its buffers (wgpu says nothing else when that's how it shows). The
/// reason, once it's lost.
pub fn check(rs: &egui_wgpu::RenderState, ctx: &eframe::egui::Context) -> Option<String> {
    if !WATCHING.load(Ordering::Relaxed) {
        *WAKE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(ctx.clone());
    }
    watch(&rs.device);
    if lost().is_none() && rs.renderer.read().skips_frame() {
        mark("the last frame couldn't be drawn".into());
    }
    lost()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A texture the card can't make is told about once; the program goes on.
    #[test]
    fn a_refused_texture_does_not_end_the_game() {
        for _ in 0..3 {
            refused("Dimension X value 9000 exceeds the limit of 8192".into());
        }
        assert_eq!(take_refused().len(), 1);
        assert!(take_refused().is_empty());
        assert!(std::panic::catch_unwind(|| refused("[Invalid ShaderModule \"gex shaders\"] is invalid".into())).is_err());
    }

    /// A lost device (here: destroyed, as the driver restarting does to it) is noticed, the
    /// calls failing after it don't panic, and egui's renderer skips the frame instead of
    /// panicking ("Failed to create staging buffer for index data").
    #[test]
    fn a_lost_device_is_noticed_and_drawing_does_not_panic() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
            eprintln!("no graphics adapter here: skipped");
            return;
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
        let mut renderer = egui_wgpu::Renderer::new(&device, wgpu::TextureFormat::Rgba8Unorm, egui_wgpu::RendererOptions::default());
        watch(&device);
        assert!(lost().is_none());
        device.destroy();
        let _ = device.poll(wgpu::PollType::Poll);
        assert!(lost().is_some(), "the loss should be noted");
        // After the loss: a buffer, and a frame of egui drawing.
        let _ = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 64, usage: wgpu::BufferUsages::VERTEX, mapped_at_creation: false });
        let mesh = eframe::egui::epaint::Mesh { indices: vec![0, 1, 2], vertices: vec![Default::default(); 3], texture_id: eframe::egui::TextureId::default() };
        let jobs = vec![eframe::egui::ClippedPrimitive { clip_rect: eframe::egui::Rect::EVERYTHING, primitive: eframe::egui::epaint::Primitive::Mesh(mesh) }];
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let sd = egui_wgpu::ScreenDescriptor { size_in_pixels: [8, 8], pixels_per_point: 1.0 };
        renderer.update_buffers(&device, &queue, &mut enc, &jobs, &sd);
        assert!(renderer.skips_frame(), "the frame's buffers couldn't be written: skip it");
    }
}
