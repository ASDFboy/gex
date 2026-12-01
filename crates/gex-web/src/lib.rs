//! The GEX player in a web page. The page (index.html, made by Export) calls `start` with its
//! canvas: the game's pack (game.gexpack, beside the page) is downloaded, its files go into
//! memory (gex_core::fs), saves come back from the browser's storage, and the game runs.

#[cfg(target_arch = "wasm32")]
mod web {
    use std::path::Path;
    use wasm_bindgen::prelude::*;

    /// Where the game's files are (in memory).
    const ROOT: &str = "/game";
    /// Saves are kept in the browser under keys starting with this.
    const KEY: &str = "gex:";

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    /// What the game writes (saves, display settings) is kept in the browser too.
    fn keep(path: &Path, bytes: Option<&[u8]>) {
        let Some(s) = storage() else { return };
        let key = format!("{}{}", KEY, path.to_string_lossy());
        match bytes {
            Some(b) => {
                let _ = s.set_item(&key, &String::from_utf8_lossy(b));
            }
            None => {
                let _ = s.remove_item(&key);
            }
        }
    }

    fn say(msg: &str) {
        web_sys::console::error_1(&msg.into());
        if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("gex-status")) {
            e.set_text_content(Some(msg));
        }
    }

    /// Starts the game in the canvas with this id.
    #[wasm_bindgen]
    pub async fn start(canvas_id: String) -> Result<(), JsValue> {
        let window = web_sys::window().ok_or("no window")?;
        // The game's files.
        let resp: web_sys::Response = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str(gex_player::pack::FILE)).await?.dyn_into()?;
        if !resp.ok() {
            let m = format!("couldn't download the game ({} {})", resp.status(), resp.status_text());
            say(&m);
            return Err(m.into());
        }
        let buf = wasm_bindgen_futures::JsFuture::from(resp.array_buffer()?).await?;
        let bytes = js_sys::Uint8Array::new(&buf).to_vec();
        let files = gex_player::pack::files(&bytes).map_err(|e| {
            say(&e);
            JsValue::from_str(&e)
        })?;
        for (name, b) in files {
            gex_core::fs::add(&Path::new(ROOT).join(name), b);
        }
        // Saves from earlier visits.
        if let Some(s) = storage() {
            let n = s.length().unwrap_or(0);
            for i in 0..n {
                let Ok(Some(k)) = s.key(i) else { continue };
                if let Some(p) = k.strip_prefix(KEY) {
                    if let Ok(Some(v)) = s.get_item(&k) {
                        gex_core::fs::add(Path::new(p), v.into_bytes());
                    }
                }
            }
        }
        gex_core::fs::on_write(keep);
        let project = gex_core::project::Project::open(Path::new(ROOT)).map_err(|e| {
            say(&e);
            JsValue::from_str(&e)
        })?;
        let canvas: web_sys::HtmlCanvasElement = window.document().ok_or("no document")?.get_element_by_id(&canvas_id).ok_or("no canvas")?.dyn_into()?;
        let mut opts = eframe::WebOptions::default();
        // Compressed textures where the browser's graphics have them.
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(new) = &mut opts.wgpu_options.wgpu_setup {
            let base = new.device_descriptor.clone();
            new.device_descriptor = std::sync::Arc::new(move |adapter| {
                let mut d = base(adapter);
                d.required_features |= adapter.features() & eframe::wgpu::Features::TEXTURE_COMPRESSION_BC;
                d
            });
        }
        let r = eframe::WebRunner::new()
            .start(
                canvas,
                opts,
                Box::new(move |cc| {
                    cc.egui_ctx.set_theme(eframe::egui::Theme::Dark);
                    gex_player::play::PlayerApp::new(project).map(|a| Box::new(a) as Box<dyn eframe::App>).map_err(|e| e.into())
                }),
            )
            .await;
        if let Err(e) = &r {
            say(&format!("the game couldn't start: {:?}", e));
        } else if let Some(e) = window.document().and_then(|d| d.get_element_by_id("gex-status")) {
            e.set_text_content(None);
        }
        r
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::start;

// (getrandom 0.2 is here only to turn on its browser source.)
#[cfg(target_arch = "wasm32")]
use getrandom_02 as _;
