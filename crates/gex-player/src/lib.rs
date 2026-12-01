//! The GEX game player, shared by the editor (`gex --play`) and every platform's player.

pub mod gamepad;
pub mod hitch;
pub mod pack;
pub mod paint;
pub mod play;
pub mod text;
pub mod ui_layer;

/// How GEX sets up the graphics card (every player and the editor): compressed textures (BC7)
/// where the card has them, and no more of anything than the card can give (some phones and the
/// iOS simulator fall short of wgpu's usual minimums, which would stop the game from starting).
pub fn wgpu_configuration() -> eframe::egui_wgpu::WgpuConfiguration {
    let mut c = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(new) = &mut c.wgpu_setup {
        let base = new.device_descriptor.clone();
        new.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut d = base(adapter);
            d.required_features |= adapter.features() & eframe::wgpu::Features::TEXTURE_COMPRESSION_BC;
            d.required_limits = d.required_limits.clone().or_worse_values_from(&adapter.limits());
            d
        });
    }
    c
}
