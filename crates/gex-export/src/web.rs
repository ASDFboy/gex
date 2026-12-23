//! A web page: the web player (gex_web.js, gex_web_bg.wasm), its index.html with the game's
//! name, and the game's pack beside them. Put the folder on any web server (itch.io takes it
//! zipped); browsers don't run it straight from the disk.
//!
//! As an installable web app (`app`), it also has a web app manifest and a service worker:
//! Chrome, Edge and Safari (Add to Dock / Home Screen) offer to install it, after which it opens
//! in a window of its own, with its icon, and plays without the internet.

use std::path::Path;

/// A fingerprint of an export's files, for their addresses in its page.
fn fnv(h: u64, b: &[u8]) -> u64 {
    b.iter().fold(h, |h, x| (h ^ *x as u64).wrapping_mul(0x100000001b3))
}

/// `player`: the web player's folder (gex_web.js, gex_web_bg.wasm, index.html).
pub fn export(dest: &Path, player: &Path, game: &crate::Game, app: bool) -> Result<(), String> {
    gex_core::disk::create_dir_all(dest).map_err(|e| format!("{}: {}", dest.display(), e))?;
    let mut id = [game.name.as_bytes(), &game.icon_png(64, &[]), &game.pack].iter().fold(0xcbf29ce484222325, |h, b| fnv(h, b));
    for f in ["gex_web.js", "gex_web_bg.wasm"] {
        let b = gex_core::disk::read(player.join(f)).map_err(|e| format!("the web player's {}: {}", f, e))?;
        id = fnv(id, &b);
        gex_core::disk::write(dest.join(f), b).map_err(|e| format!("{}: {}", f, e))?;
    }
    let page = gex_core::disk::read_to_string(player.join("index.html")).map_err(|e| format!("the web player's page: {}", e))?;
    let name = game.name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut page = page.replace("GEX_GAME_NAME", &name).replace("GEX_EXPORT", &format!("{:x}", id));
    gex_core::disk::write(dest.join(gex_player::pack::FILE), &game.pack).map_err(|e| e.to_string())?;
    gex_core::disk::write(dest.join("favicon.png"), game.icon_png(64, &[])).map_err(|e| e.to_string())?;
    if app {
        gex_core::disk::write(dest.join("icon-192.png"), game.icon_png(192, &[])).map_err(|e| e.to_string())?;
        gex_core::disk::write(dest.join("icon-512.png"), game.icon_png(512, &[])).map_err(|e| e.to_string())?;
        let manifest = serde_json::json!({
            "name": game.name,
            "short_name": game.name,
            "id": game.app_id(),
            "start_url": "./",
            "scope": "./",
            "display": "fullscreen",
            "display_override": ["fullscreen", "standalone"],
            "orientation": if game.landscape { "landscape" } else { "portrait" },
            "background_color": "#000000",
            "theme_color": "#000000",
            "icons": [
                {"src": "icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any"},
                {"src": "icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any"}
            ]
        });
        gex_core::disk::write(dest.join("manifest.webmanifest"), serde_json::to_string_pretty(&manifest).unwrap()).map_err(|e| e.to_string())?;
        // Every file, kept by the browser on the first visit; a new export (a new list, under a
        // new name) replaces the old one the next time the game is opened online.
        let files = ["./", "index.html", "gex_web.js", "gex_web_bg.wasm", gex_player::pack::FILE, "favicon.png", "icon-192.png", "icon-512.png", "manifest.webmanifest"];
        let sw = SERVICE_WORKER.replace("GEX_CACHE", &format!("{}-v{:x}", game.app_id(), id)).replace("GEX_ID", &game.app_id()).replace("GEX_FILES", &serde_json::to_string(&files).unwrap());
        gex_core::disk::write(dest.join("sw.js"), sw).map_err(|e| e.to_string())?;
        let head = "<link rel=\"manifest\" href=\"manifest.webmanifest\">\n<link rel=\"apple-touch-icon\" href=\"icon-192.png\">\n<meta name=\"apple-mobile-web-app-capable\" content=\"yes\">\n<meta name=\"mobile-web-app-capable\" content=\"yes\">\n<script>if (\"serviceWorker\" in navigator && location.protocol !== \"file:\") navigator.serviceWorker.register(\"sw.js\");</script>\n</head>";
        page = page.replacen("</head>", head, 1);
    }
    gex_core::disk::write(dest.join("index.html"), page).map_err(|e| e.to_string())?;
    Ok(())
}

/// Keeps the game's files so it plays offline. Online, the web's files are used (the browser asks
/// whether they changed): its copy first would play an old export until the next visit, and could
/// mix the files of two.
const SERVICE_WORKER: &str = r#"// Made by GEX: keeps this game's files so it plays without the internet.
const CACHE = "GEX_CACHE";
const FILES = GEX_FILES;
self.addEventListener("install", e => {
  e.waitUntil(caches.open(CACHE).then(c => c.addAll(FILES.map(f => new Request(f, { cache: "reload" })))).then(() => self.skipWaiting()));
});
self.addEventListener("activate", e => {
  // Earlier exports of this game only: the same site can have other games.
  const kind = k => k !== CACHE && k.startsWith("GEX_ID-") ? k.slice("GEX_ID-".length) : "";
  e.waitUntil(caches.keys().then(async ks => {
    // Before GEX 0.9.15 the kept files came first, so the page that's open is the old game.
    const old = ks.some(k => /^\d+$/.test(kind(k)));
    await Promise.all(ks.filter(k => /^(\d+|v[0-9a-f]+)$/.test(kind(k))).map(k => caches.delete(k)));
    await self.clients.claim();
    // (Not waited for: the page's files wait for this.)
    if (old) self.clients.matchAll({ type: "window" }).then(cs => cs.forEach(c => c.navigate(c.url).catch(() => {})));
  }));
});
self.addEventListener("fetch", e => {
  if (e.request.method !== "GET" || new URL(e.request.url).origin !== location.origin) return;
  const kept = () => caches.open(CACHE).then(c => c.match(e.request, { ignoreSearch: true }));
  e.respondWith(fetch(e.request, { cache: "no-cache" }).then(async r => r.ok ? r : (await kept()) || r, async x => {
    const r = await kept();
    if (r) return r;
    throw x;
  }));
});
"#;

#[cfg(test)]
mod tests {
    use gex_core::disk::PathExt as _;
    #[test]
    fn web_app_files() {
        let dir = std::env::temp_dir().join(format!("gex-web-test-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        gex_core::disk::create_dir_all(dir.join("player")).unwrap();
        for f in ["gex_web.js", "gex_web_bg.wasm"] {
            gex_core::disk::write(dir.join("player").join(f), "x").unwrap();
        }
        gex_core::disk::write(dir.join("player/index.html"), "<head><title>GEX_GAME_NAME</title></head> ?v=GEX_EXPORT").unwrap();
        let game = crate::Game { name: "Dash & Co".into(), pack: b"pack".to_vec(), icon: None, landscape: true, play_games: None, version: String::new() };
        super::export(&dir.join("page"), &dir.join("player"), &game, false).unwrap();
        assert!(!dir.join("page/sw.js").fs_exists());
        // A changed game's files have new addresses (a browser put a kept old player with a new
        // one), an unchanged one's keep them.
        let address = |game: &crate::Game| {
            super::export(&dir.join("again"), &dir.join("player"), game, false).unwrap();
            gex_core::disk::read_to_string(dir.join("again/index.html")).unwrap()
        };
        assert!(!address(&game).contains("GEX_EXPORT"));
        assert_eq!(address(&game), address(&game));
        assert_ne!(address(&game), address(&crate::Game { pack: b"pack 2".to_vec(), ..crate::Game { name: "Dash & Co".into(), pack: Vec::new(), icon: None, landscape: true, play_games: None, version: String::new() } }));
        super::export(&dir.join("app"), &dir.join("player"), &game, true).unwrap();
        let page = gex_core::disk::read_to_string(dir.join("app/index.html")).unwrap();
        assert!(page.contains("Dash &amp; Co") && page.contains("manifest.webmanifest") && page.contains("serviceWorker"));
        let m: serde_json::Value = serde_json::from_str(&gex_core::disk::read_to_string(dir.join("app/manifest.webmanifest")).unwrap()).unwrap();
        assert_eq!(m["orientation"], "landscape");
        let sw = gex_core::disk::read_to_string(dir.join("app/sw.js")).unwrap();
        // The app's file keeper asks the web first (kept files first played an old export after an
        // update) and names what it keeps after the export.
        assert!(!sw.contains("GEX_") && sw.contains("e.respondWith(fetch(") && sw.contains(&format!("const CACHE = \"{}-v", game.app_id())), "{sw}");
        assert!(sw.contains("\"gex_web_bg.wasm\"") && sw.contains("gex.game.dashco-"));
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
