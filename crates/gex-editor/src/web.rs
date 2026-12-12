//! The editor in a web page (wasm32). The editor itself is the same as on Windows; what's
//! different is only around it: files live in memory (gex_core::disk) and the page keeps them
//! in the browser's storage (IndexedDB, through `gexStore` in index.html), the canvas is the
//! window, and a crash is shown on the page.

use std::path::Path;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// The page's file keeper (index.html): every file kept, as [path, bytes] pairs (a path
    /// ending in "/" is a folder).
    #[wasm_bindgen(js_namespace = gexStore, js_name = load)]
    async fn store_load() -> JsValue;
    #[wasm_bindgen(js_namespace = gexStore, js_name = put)]
    fn store_put(path: &str, bytes: &[u8]);
    #[wasm_bindgen(js_namespace = gexStore, js_name = del)]
    fn store_del(path: &str);

    /// The page's file pickers (index.html): a .zip as [name, bytes]; a folder (Chrome, Edge)
    /// as [name, [[path in it, bytes]...]], kept in step with the files under /Disk/<name>.
    #[wasm_bindgen(js_namespace = gexPage, js_name = pickZip)]
    async fn page_pick_zip() -> JsValue;
    #[wasm_bindgen(js_namespace = gexPage, js_name = pickFolder)]
    async fn page_pick_folder() -> JsValue;
    #[wasm_bindgen(js_namespace = gexPage, js_name = play)]
    fn page_play(pack: &[u8], title: &str);
    #[wasm_bindgen(js_namespace = gexPage, js_name = mount)]
    fn page_mount(name: &str);
    #[wasm_bindgen(js_namespace = gexPage, js_name = canPickFolder)]
    fn page_can_pick_folder() -> bool;
    #[wasm_bindgen(js_namespace = gexPage, js_name = localFonts)]
    async fn page_local_fonts() -> JsValue;
    #[wasm_bindgen(js_namespace = gexPage, js_name = fontFile)]
    async fn page_font_file(i: u32) -> JsValue;
    #[wasm_bindgen(js_namespace = gexPage, js_name = pickFiles)]
    async fn page_pick_files(accept: &str, multiple: bool) -> JsValue;
    #[wasm_bindgen(js_namespace = gexPage, js_name = download)]
    fn page_download(name: &str, bytes: &[u8]);
}

/// The editor's context (to wake it when something the page was asked for comes in).
static CTX: std::sync::OnceLock<eframe::egui::Context> = std::sync::OnceLock::new();

/// Files picked with the browser's file chooser, by what asked for them.
static FILES: std::sync::Mutex<Vec<(String, Vec<std::path::PathBuf>)>> = std::sync::Mutex::new(Vec::new());

/// Opens the browser's file chooser for `key` (`exts`: endings allowed, none: any). The files
/// come in under /tmp/picked; `take_files(key)` has them once chosen (an empty list: cancelled).
pub fn pick_files(key: &str, exts: &[&str], multiple: bool) {
    let accept = exts.iter().map(|e| format!(".{}", e)).collect::<Vec<_>>().join(",");
    let key = key.to_string();
    wasm_bindgen_futures::spawn_local(async move { files_in(key, page_pick_files(&accept, multiple).await, None) });
}

/// Files dropped on the page while a project is open: they come in as if picked with Import
/// files (`appearance::dialog::MANY`).
pub fn dropped(files: Vec<std::sync::Arc<dyn eframe::egui::DroppedFile + Send + Sync>>) {
    wasm_bindgen_futures::spawn_local(async move {
        let list = js_sys::Array::new();
        for f in files {
            if let Ok(b) = f.bytes_async().await {
                let pair = js_sys::Array::new();
                pair.push(&JsValue::from_str(&f.path().to_string_lossy()));
                pair.push(&js_sys::Uint8Array::from(&b[..]));
                list.push(&pair);
            }
        }
        files_in(crate::appearance::dialog::MANY.to_string(), list.into(), None);
    });
}

/// Fonts on the computer (Chrome, Edge), by name: None until the browser has answered (asked
/// the first time; empty if it can't or wasn't allowed).
pub fn local_fonts() -> Option<Vec<String>> {
    static FONTS: std::sync::Mutex<(bool, Option<Vec<String>>)> = std::sync::Mutex::new((false, None));
    let mut f = FONTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !f.0 {
        f.0 = true;
        wasm_bindgen_futures::spawn_local(async {
            let v = page_local_fonts().await;
            let names: Vec<String> = v.dyn_into::<js_sys::Array>().map(|a| a.iter().filter_map(|n| n.as_string()).collect()).unwrap_or_default();
            FONTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).1 = Some(names);
            if let Some(c) = CTX.get() {
                c.request_repaint();
            }
        });
    }
    f.1.clone()
}

/// The file of computer font `i` (of `local_fonts`), for `key` (see `take_files`).
pub fn local_font_file(key: &str, i: usize) {
    let key = key.to_string();
    wasm_bindgen_futures::spawn_local(async move { files_in(key, page_font_file(i as u32).await, Some("/gex/fonts".into())) });
}

/// Files the page handed over ([[name, bytes]...]) into /tmp/picked, for `key`.
fn files_in(key: String, v: JsValue, dir: Option<std::path::PathBuf>) {
    {
        let list: js_sys::Array = v.dyn_into().unwrap_or_default();
        let stamp = gex_core::time::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let dir = dir.unwrap_or_else(|| Path::new("/tmp/picked").join(stamp.to_string()));
        let mut paths = Vec::new();
        for e in list.iter() {
            let Ok(e) = e.dyn_into::<js_sys::Array>() else { continue };
            let name = e.get(0).as_string().unwrap_or_default().replace(['/', '\\'], "_");
            let p = dir.join(&name);
            let _ = gex_core::disk::create_dir_all(&dir);
            if gex_core::disk::write(&p, js_sys::Uint8Array::new(&e.get(1)).to_vec()).is_ok() {
                paths.push(p);
            }
        }
        FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((key, paths));
        if let Some(c) = CTX.get() {
            c.request_repaint();
        }
    }
}

/// Whether files for `key` came in (and wait to be taken).
pub fn has_files(key: &str) -> bool {
    FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().any(|(k, _)| k == key)
}

/// The files picked for `key`, once (None: nothing came in for it).
pub fn take_files(key: &str) -> Option<Vec<std::path::PathBuf>> {
    let mut f = FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let i = f.iter().position(|(k, _)| k == key)?;
    // (What they're used for shows on the next frame.)
    if let Some(c) = CTX.get() {
        c.request_repaint();
    }
    Some(f.remove(i).1)
}

/// Where projects opened from a folder on the computer are (Chrome, Edge).
pub const DISK: &str = "/Disk";

/// Can this browser open a folder on the computer?
pub fn can_pick_folder() -> bool {
    page_can_pick_folder()
}

/// A project picked from the computer, once it's in: its folder, or what went wrong.
static PICKED: std::sync::Mutex<Option<Result<std::path::PathBuf, String>>> = std::sync::Mutex::new(None);

pub fn take_picked() -> Option<Result<std::path::PathBuf, String>> {
    PICKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
}

fn picked(r: Result<std::path::PathBuf, String>, ctx: &eframe::egui::Context) {
    *PICKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(r);
    ctx.request_repaint();
}

/// The project in these files: the folder (under `root`) with the project file nearest the top.
fn project_in(root: &Path, files: &[(String, Vec<u8>)]) -> Result<std::path::PathBuf, String> {
    let pf = gex_core::project::PROJECT_FILE;
    let top = files
        .iter()
        .map(|(p, _)| p.as_str())
        .filter(|p| *p == pf || p.ends_with(&format!("/{}", pf)))
        .min_by_key(|p| p.matches('/').count())
        .ok_or_else(|| format!("there's no GEX project in it (no {})", pf))?;
    Ok(root.join(top.trim_end_matches(pf).trim_end_matches('/')))
}

/// Puts files in at `root` (its old files go).
fn put_files(root: &Path, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    let _ = gex_core::disk::remove_dir_all(root);
    gex_core::disk::create_dir_all(root).map_err(|e| e.to_string())?;
    for (rel, bytes) in files {
        if rel.split('/').any(|c| c == "..") {
            continue;
        }
        let p = root.join(rel);
        if rel.ends_with('/') {
            gex_core::disk::create_dir_all(&p).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(up) = p.parent() {
            gex_core::disk::create_dir_all(up).map_err(|e| e.to_string())?;
        }
        gex_core::disk::write(&p, bytes).map_err(|e| format!("{}: {}", rel, e))?;
    }
    Ok(())
}

/// A free folder name in `dir` for `name`.
fn free(dir: &Path, name: &str) -> std::path::PathBuf {
    use gex_core::disk::PathExt as _;
    let base = crate::launcher::slug(name);
    let base = if base.is_empty() { "project".to_string() } else { base };
    let mut p = dir.join(&base);
    let mut n = 2;
    while p.fs_exists() {
        p = dir.join(format!("{}-{}", base, n));
        n += 1;
    }
    p
}

/// A zip's files, (path, bytes).
pub fn unzip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    use std::io::Read;
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("not a zip file ({})", e))?;
    let mut out = Vec::new();
    for i in 0..a.len() {
        let mut f = a.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = f.enclosed_name().map(|p| p.to_string_lossy().replace('\\', "/")) else { continue };
        if f.is_dir() {
            out.push((format!("{}/", name.trim_end_matches('/')), Vec::new()));
            continue;
        }
        let mut b = Vec::new();
        f.read_to_end(&mut b).map_err(|e| e.to_string())?;
        out.push((name, b));
    }
    Ok(out)
}

/// Brings in a zipped project (from the picker, or dropped on the page): it goes in the
/// projects folder. Gives its folder.
pub fn import_zip(name: &str, bytes: &[u8], projects: &Path) -> Result<std::path::PathBuf, String> {
    let files = unzip(bytes)?;
    project_in(Path::new("/"), &files)?;
    let root = free(projects, name.trim_end_matches(".zip"));
    put_files(&root, &files)?;
    project_in(&root, &files)
}

/// A zipped project dropped on the page.
pub fn import_dropped(ctx: &eframe::egui::Context, f: std::sync::Arc<dyn eframe::egui::DroppedFile + Send + Sync>, projects: std::path::PathBuf) {
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let name = f.path().to_string_lossy().into_owned();
        let r = f.bytes_async().await.and_then(|b| import_zip(&name, &b, &projects)).map_err(|e| format!("{}: {}", name, e));
        picked(r, &ctx);
    });
}

/// Asks for a zipped project (File → Import a project).
pub fn pick_zip(ctx: &eframe::egui::Context, projects: std::path::PathBuf) {
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let v = page_pick_zip().await;
        let Ok(pair) = v.dyn_into::<js_sys::Array>() else { return };
        let name = pair.get(0).as_string().unwrap_or_default();
        let bytes = js_sys::Uint8Array::new(&pair.get(1)).to_vec();
        picked(import_zip(&name, &bytes, &projects), &ctx);
    });
}

/// Asks for a project folder on the computer (Chrome, Edge): its files come in under
/// /Disk/<name>, and what GEX changes there goes back to the folder.
pub fn pick_folder(ctx: &eframe::egui::Context) {
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let v = page_pick_folder().await;
        let Ok(pair) = v.dyn_into::<js_sys::Array>() else { return };
        let name = pair.get(0).as_string().unwrap_or_default();
        let list: js_sys::Array = pair.get(1).dyn_into().unwrap_or_default();
        let files: Vec<(String, Vec<u8>)> = list
            .iter()
            .filter_map(|e| {
                let e: js_sys::Array = e.dyn_into().ok()?;
                Some((e.get(0).as_string()?, js_sys::Uint8Array::new(&e.get(1)).to_vec()))
            })
            .collect();
        let root = Path::new(DISK).join(&name);
        let r = project_in(&root, &files).and_then(|dir| put_files(&root, &files).map(|_| dir));
        // From now on what changes there goes back to the folder (coming in wasn't a change).
        if r.is_ok() {
            page_mount(&name);
        }
        picked(r, &ctx);
    });
}

/// Build: the packed game, played in a new tab (play/ beside the editor: the web player).
pub fn play_in_tab(pack: &[u8], title: &str) {
    page_play(pack, title);
}

/// Hands the browser a file to save (into the computer's Downloads).
pub fn download(name: &str, bytes: &[u8]) {
    page_download(name, bytes);
}

/// Hands the browser what an export made: the file, or the folder zipped.
pub fn download_made(made: &Path) -> Result<(), String> {
    use gex_core::disk::PathExt as _;
    let name = made.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "game".into());
    if made.fs_is_dir() {
        download_folder(made, &name)
    } else {
        let bytes = gex_core::disk::read(made).map_err(|e| e.to_string())?;
        download(&name, &bytes);
        Ok(())
    }
}

/// Hands the browser a folder, zipped, to save.
pub fn download_folder(dir: &Path, name: &str) -> Result<(), String> {
    let tmp = Path::new("/tmp").join(format!("{}.zip", name));
    let _ = gex_core::disk::create_dir_all("/tmp");
    gex_export::archive::zip_folder(dir, "", &tmp, &|_| false)?;
    let bytes = gex_core::disk::read(&tmp).map_err(|e| e.to_string())?;
    let _ = gex_core::disk::remove_file(&tmp);
    download(&format!("{}.zip", name), &bytes);
    Ok(())
}

fn keep(path: &Path, bytes: Option<&[u8]>) {
    let p = path.to_string_lossy();
    if !gex_core::fs::worth_keeping(path) {
        return;
    }
    match bytes {
        Some(b) => store_put(&p, b),
        None => store_del(&p),
    }
}

fn say(msg: &str) {
    web_sys::console::error_1(&msg.into());
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("gex-status")) {
        e.set_text_content(Some(msg));
        let _ = e.set_attribute("class", "shown");
    }
}

/// GEX crashed: the page says so (the log is kept, and shown as a crash report next time).
pub fn crashed(what: &str) {
    say(&format!("GEX crashed: {}. Reload the page to go on; your saved work is kept.", what));
}

#[wasm_bindgen]
pub async fn start(canvas_id: String) -> Result<(), JsValue> {
    let window = web_sys::window().ok_or("no window")?;
    let kept = store_load().await;
    let kept: js_sys::Array = kept.dyn_into().unwrap_or_default();
    for pair in kept.iter() {
        let pair: js_sys::Array = pair.dyn_into()?;
        let path = pair.get(0).as_string().unwrap_or_default();
        let bytes = js_sys::Uint8Array::new(&pair.get(1)).to_vec();
        let when = pair.get(2).as_f64().unwrap_or(0.0) as u64;
        if !gex_core::fs::worth_keeping(Path::new(&path)) {
            store_del(&path); // kept by an older GEX
            continue;
        }
        gex_core::fs::add_at(Path::new(&path), bytes, when);
    }
    gex_core::fs::on_write(keep);
    crate::startup::init();
    let canvas: web_sys::HtmlCanvasElement = window.document().ok_or("no document")?.get_element_by_id(&canvas_id).ok_or("no canvas")?.dyn_into()?;
    let mut opts = eframe::WebOptions::default();
    opts.wgpu_options = gex_player::wgpu_configuration();
    let r = eframe::WebRunner::new().start(canvas, opts, Box::new(move |cc| {
        let _ = CTX.set(cc.egui_ctx.clone());
        Ok(Box::new(crate::app::EditorApp::new(cc, None)))
    })).await;
    match &r {
        Err(e) => say(&format!("GEX couldn't start: {:?}", e)),
        Ok(()) => {
            if let Some(e) = window.document().and_then(|d| d.get_element_by_id("gex-status")) {
                e.set_text_content(None);
                let _ = e.set_attribute("class", "");
            }
        }
    }
    r
}

// The browser's random numbers for every getrandom version in the build.
use getrandom_02 as _;
use getrandom_03 as _;

/// An HTTP request from the page: (status, body). It waits for the answer like curl does on
/// a computer (GEX asks from background work, which in a browser runs on the page's turn).
/// The site must allow pages to ask it (CORS); when it doesn't, that's said.
pub fn http(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Result<(u16, Vec<u8>), String> {
    let x = web_sys::XmlHttpRequest::new().map_err(|e| format!("{:?}", e))?;
    x.open_with_async(method, url, false).map_err(|e| format!("{:?}", e))?;
    // Bytes as they are (a waiting request can't ask for an ArrayBuffer).
    x.override_mime_type("text/plain; charset=x-user-defined").map_err(|e| format!("{:?}", e))?;
    for (k, v) in headers {
        let _ = x.set_request_header(k, v);
    }
    let sent = match body {
        Some(b) => x.send_with_opt_u8_array(Some(b)),
        None => x.send(),
    };
    if sent.is_err() || x.status().unwrap_or(0) == 0 {
        let host = url.split('/').nth(2).unwrap_or(url);
        return Err(format!("couldn't reach {} (offline, or the site doesn't let web pages download from it)", host));
    }
    let text = x.response_text().ok().flatten().unwrap_or_default();
    Ok((x.status().unwrap_or(0), text.encode_utf16().map(|c| c as u8).collect()))
}

/// The same as `http`, without holding up the page: the editor keeps drawing while it's on its
/// way (for big or many downloads, like getting a project from GitHub).
pub async fn fetch(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Result<(u16, Vec<u8>), String> {
    use wasm_bindgen::JsCast;
    let host = url.split('/').nth(2).unwrap_or(url).to_string();
    let unreachable = move || format!("couldn't reach {} (offline, or the site doesn't let web pages download from it)", host);
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    let h = web_sys::Headers::new().map_err(|e| format!("{:?}", e))?;
    for (k, v) in headers {
        let _ = h.set(k, v);
    }
    init.set_headers(&h);
    if let Some(b) = body {
        init.set_body(&js_sys::Uint8Array::from(b).into());
    }
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| format!("{:?}", e))?;
    let window = web_sys::window().ok_or("no window")?;
    let resp: web_sys::Response = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&req)).await.map_err(|_| unreachable())?.dyn_into().map_err(|_| unreachable())?;
    let buf = wasm_bindgen_futures::JsFuture::from(resp.array_buffer().map_err(|_| unreachable())?).await.map_err(|_| unreachable())?;
    Ok((resp.status(), js_sys::Uint8Array::new(&buf).to_vec()))
}

/// `http` GET that must succeed (2xx): the body.
pub fn get(url: &str) -> Result<Vec<u8>, String> {
    let (code, body) = http("GET", url, &[], None)?;
    if (200..300).contains(&code) {
        Ok(body)
    } else {
        Err(format!("{} said {}", url.split('/').nth(2).unwrap_or(url), code))
    }
}
