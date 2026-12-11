//! Free assets: Poly Haven and ambientCG (both CC0, both with public APIs) browsed in GEX and
//! downloaded straight into the project, plus links to other good free sources (Kenney,
//! Quaternius, OpenGameArt...) whose packs are downloaded on their sites and dropped on GEX.
//!
//! Everything happens on background threads with curl (as the updater does), and only while the
//! window is open: lists come a page at a time, thumbnails only for what's on screen (cached on
//! disk), and their textures are let go when the window closes.

use gex_core::disk::PathExt as _;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui::{self, RichText};
use serde_json::Value;

use crate::docs::Tip as _;
use crate::state::{EditorState, FileOp};
use gex_script::LogKind;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Source {
    PolyHaven,
    AmbientCg,
    Elsewhere,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    Texture,
    Hdri,
    Model,
    Decal,
}

impl Kind {
    fn label(self, s: Source) -> &'static str {
        match (self, s) {
            (Kind::Texture, Source::AmbientCg) => "Materials",
            (Kind::Texture, _) => "Textures",
            (Kind::Hdri, _) => "HDRI skies",
            (Kind::Model, _) => "3D models",
            (Kind::Decal, _) => "Decals",
        }
    }
    fn help(self) -> &'static str {
        match self {
            Kind::Texture => "Surfaces for 3D: color, normal, roughness and more maps",
            Kind::Hdri => "360° skies (.hdr): an Environment's sky_texture",
            Kind::Model => "glTF models with their textures: a Mesh3D's mesh",
            Kind::Decal => "Cut-out surface details (with transparency)",
        }
    }
}

fn kinds(s: Source) -> &'static [Kind] {
    match s {
        Source::PolyHaven => &[Kind::Texture, Kind::Hdri, Kind::Model],
        Source::AmbientCg => &[Kind::Texture, Kind::Hdri, Kind::Decal],
        Source::Elsewhere => &[],
    }
}

const RES: [&str; 3] = ["1k", "2k", "4k"];
const PAGE: usize = 100;
const THUMB: f32 = 104.0;
const MAX_THUMB_JOBS: usize = 6;

#[derive(Clone)]
struct Item {
    id: String,
    name: String,
    category: String,
    /// Lowercase name, tags and categories, for searching.
    words: String,
    thumb: String,
    popularity: f64,
}

#[derive(Default)]
struct List {
    items: Vec<Item>,
    /// ambientCG comes in pages; Poly Haven in one go.
    more: bool,
    loading: bool,
    error: Option<String>,
    /// The search the list was asked for (ambientCG searches on its side).
    query: String,
}

enum Msg {
    List { key: (Source, Kind), query: String, page: Result<(Vec<Item>, bool), String> },
    Thumb(String, Option<egui::ColorImage>),
    Done(Result<(String, bool, String), String>),
    Step(String),
}

struct Store {
    open: bool,
    source: Source,
    kind: Kind,
    query: String,
    res: usize,
    lists: HashMap<(Source, Kind), List>,
    thumbs: HashMap<String, Option<egui::TextureHandle>>,
    waiting: Vec<(String, String)>,
    jobs: usize,
    selected: Option<String>,
    busy: Option<String>,
    note: String,
    /// The material just downloaded (its folder), to put on a Mesh3D in one click.
    material: Option<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl Default for Store {
    fn default() -> Self {
        let (tx, rx) = channel();
        Store {
            open: false,
            source: Source::PolyHaven,
            kind: Kind::Texture,
            query: String::new(),
            res: 0,
            lists: HashMap::new(),
            thumbs: HashMap::new(),
            waiting: Vec::new(),
            jobs: 0,
            selected: None,
            busy: None,
            note: String::new(),
            material: None,
            tx,
            rx,
        }
    }
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store::default());
}

/// Opens the Free assets window.
pub fn open() {
    STORE.with(|s| s.borrow_mut().open = true);
}

// ------------------------------------------------------------------------------------ fetching

fn get(url: &str) -> Result<Vec<u8>, String> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::get(url);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let out = crate::update::curl_cmd().args(["-m", "60", url]).output().map_err(|e| format!("couldn't run curl: {}", e))?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if e.is_empty() { "no answer (are you online?)".into() } else { e })
        }
    }
}

fn get_json(url: &str) -> Result<Value, String> {
    serde_json::from_slice(&get(url)?).map_err(|e| format!("odd answer: {}", e))
}

fn get_to(url: &str, to: &Path) -> Result<(), String> {
    if let Some(d) = to.parent() {
        gex_core::disk::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    #[cfg(target_arch = "wasm32")]
    return crate::web::get(url).and_then(|b| gex_core::disk::write(to, b).map_err(|e| e.to_string()));
    #[cfg(not(target_arch = "wasm32"))]
    {
        let part = to.with_extension("part");
        let out = crate::update::curl_cmd()
            .args(["-m", "1800", "-o"])
            .arg(&part)
            .arg(url)
            .output()
            .map_err(|e| format!("couldn't run curl: {}", e))?;
        if !out.status.success() {
            let _ = gex_core::disk::remove_file(&part);
            return Err(format!("{}: {}", url, String::from_utf8_lossy(&out.stderr).trim()));
        }
        gex_core::disk::rename(&part, to).map_err(|e| e.to_string())
    }
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(text).collect::<Vec<_>>().join(" "),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{:02X}", b) })
        .collect()
}

fn poly_haven_list(kind: Kind) -> Result<(Vec<Item>, bool), String> {
    let t = match kind {
        Kind::Hdri => "hdris",
        Kind::Model => "models",
        _ => "textures",
    };
    let v = get_json(&format!("https://api.polyhaven.com/assets?t={}", t))?;
    let mut items: Vec<Item> = v
        .as_object()
        .ok_or("odd answer from Poly Haven")?
        .iter()
        .map(|(id, a)| {
            let name = a["name"].as_str().unwrap_or(id).to_string();
            let category = a["categories"].as_array().and_then(|c| c.first()).map(text).unwrap_or_default();
            Item {
                words: format!("{} {} {} {}", name, id, text(&a["tags"]), text(&a["categories"])).to_lowercase(),
                thumb: format!("https://cdn.polyhaven.com/asset_img/thumbs/{}.png?width=128&height=128", id),
                popularity: a["download_count"].as_f64().unwrap_or(0.0),
                id: id.clone(),
                name,
                category,
            }
        })
        .collect();
    items.sort_by(|a, b| b.popularity.total_cmp(&a.popularity));
    Ok((items, false))
}

fn ambient_list(kind: Kind, query: &str, offset: usize) -> Result<(Vec<Item>, bool), String> {
    let t = match kind {
        Kind::Hdri => "HDRI",
        Kind::Decal => "Decal",
        _ => "Material",
    };
    let mut url = format!("https://ambientcg.com/api/v2/full_json?type={}&sort=Popular&limit={}&offset={}", t, PAGE, offset);
    if !query.trim().is_empty() {
        url.push_str(&format!("&q={}", enc(query.trim())));
    }
    let v = get_json(&url)?;
    let total = v["numberOfResults"].as_u64().unwrap_or(0) as usize;
    let items: Vec<Item> = v["foundAssets"]
        .as_array()
        .ok_or("odd answer from ambientCG")?
        .iter()
        .filter_map(|a| {
            let id = a["assetId"].as_str()?.to_string();
            let name = a["displayName"].as_str().unwrap_or(&id).to_string();
            Some(Item {
                words: format!("{} {} {} {}", name, id, text(&a["tags"]), text(&a["displayCategory"])).to_lowercase(),
                thumb: format!("https://acg-media.struffelproductions.com/file/ambientCG-Web/media/thumbnail/128-PNG/{}.png", id),
                popularity: a["popularityScore"].as_f64().unwrap_or(0.0),
                category: text(&a["displayCategory"]),
                id,
                name,
            })
        })
        .collect();
    let more = offset + items.len() < total && !items.is_empty();
    Ok((items, more))
}

fn thumb_cache() -> PathBuf {
    crate::state::config_dir().join("asset-thumbs")
}

fn load_thumb(key: &str, url: &str) -> Option<egui::ColorImage> {
    let file = thumb_cache().join(format!("{}.png", key.replace(['/', '\\', ':'], "_")));
    let bytes = match gex_core::disk::read(&file) {
        Ok(b) => b,
        Err(_) => {
            let b = get(url).ok()?;
            let _ = gex_core::disk::create_dir_all(thumb_cache());
            let _ = gex_core::disk::write(&file, &b);
            b
        }
    };
    let img = image::load_from_memory(&bytes).ok()?.thumbnail(128, 128).to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

/// A file name inside a download that stays inside its folder.
fn safe_rel(rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    let ok = p.components().all(|c| matches!(c, std::path::Component::Normal(_)));
    (ok && !rel.is_empty()).then(|| p.to_path_buf())
}

fn last_part(url: &str) -> String {
    url.split('?').next().unwrap_or(url).rsplit('/').next().unwrap_or("file").to_string()
}

/// The resolution asked for, or the nearest one there is (smaller first).
fn pick_res<'a>(v: &'a Value, want: &str) -> Option<&'a Value> {
    let o = v.as_object()?;
    if let Some(x) = o.get(want) {
        return Some(x);
    }
    let n = |k: &str| k.trim_end_matches('k').parse::<u32>().unwrap_or(999);
    let w = n(want);
    o.iter().filter(|(k, _)| n(k) <= w).max_by_key(|(k, _)| n(k)).or_else(|| o.iter().min_by_key(|(k, _)| n(k))).map(|(_, v)| v)
}

fn poly_haven_get(kind: Kind, id: &str, res: &str, dir: &Path, tx: &Sender<Msg>) -> Result<(), String> {
    let v = get_json(&format!("https://api.polyhaven.com/files/{}", enc(id)))?;
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    match kind {
        Kind::Hdri => {
            let f = pick_res(&v["hdri"], res).and_then(|r| r["hdr"]["url"].as_str()).ok_or("no .hdr for this sky")?;
            files.push((f.into(), PathBuf::from(last_part(f))));
        }
        Kind::Model => {
            let g = &pick_res(&v["gltf"], res).ok_or("no glTF for this model")?["gltf"];
            let url = g["url"].as_str().ok_or("no glTF for this model")?;
            files.push((url.into(), PathBuf::from(last_part(url))));
            for (rel, f) in g["include"].as_object().into_iter().flatten() {
                if let (Some(p), Some(u)) = (safe_rel(rel), f["url"].as_str()) {
                    files.push((u.into(), p));
                }
            }
        }
        _ => {
            for map in ["Diffuse", "nor_gl", "Rough", "AO", "Displacement", "Metal"] {
                if let Some(r) = pick_res(&v[map], res) {
                    if let Some(u) = r["jpg"]["url"].as_str().or_else(|| r["png"]["url"].as_str()) {
                        files.push((u.into(), PathBuf::from(last_part(u))));
                    }
                }
            }
            if files.is_empty() {
                return Err("no maps for this texture".into());
            }
        }
    }
    let n = files.len();
    for (i, (url, rel)) in files.into_iter().enumerate() {
        let _ = tx.send(Msg::Step(format!("{} of {}: {}", i + 1, n, rel.display())));
        get_to(&url, &dir.join(rel))?;
    }
    Ok(())
}

fn ambient_get(kind: Kind, id: &str, res: &str, dir: &Path, tx: &Sender<Msg>) -> Result<(), String> {
    let v = get_json(&format!("https://ambientcg.com/api/v2/full_json?id={}&include=downloadData", enc(id)))?;
    let downloads: Vec<&Value> = v["foundAssets"][0]["downloadFolders"]["default"]["downloadFiletypeCategories"]
        .as_object()
        .into_iter()
        .flat_map(|c| c.values())
        .flat_map(|c| c["downloads"].as_array().into_iter().flatten())
        .collect();
    let want = match kind {
        Kind::Hdri => res.to_uppercase(),
        _ => format!("{}-JPG", res.to_uppercase()),
    };
    let size = |d: &&&Value| d["size"].as_u64().unwrap_or(u64::MAX);
    let d = downloads
        .iter()
        .find(|d| d["attribute"].as_str() == Some(&want))
        .or_else(|| downloads.iter().min_by_key(size))
        .ok_or("nothing to download for this one")?;
    let url = d["downloadLink"].as_str().ok_or("no download link")?;
    let mb = d["size"].as_u64().unwrap_or(0) as f64 / 1e6;
    let _ = tx.send(Msg::Step(format!("{} ({:.0} MB)", last_part(url).trim_start_matches("get?file="), mb)));
    let zip = dir.join(format!("{}.zip", id));
    get_to(url, &zip)?;
    let _ = tx.send(Msg::Step("unpacking".into()));
    let r = crate::files::unzip(&zip, dir);
    let _ = gex_core::disk::remove_file(&zip);
    r
}

impl Store {
    fn key(&self) -> (Source, Kind) {
        (self.source, self.kind)
    }

    fn fetch(&mut self, ctx: &egui::Context, more: bool) {
        let key = self.key();
        let query = if key.0 == Source::AmbientCg { self.query.trim().to_string() } else { String::new() };
        let list = self.lists.entry(key).or_default();
        if list.loading {
            return;
        }
        if !more {
            list.items.clear();
        }
        list.loading = true;
        list.error = None;
        list.query = query.clone();
        let offset = list.items.len();
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::bg::spawn(move || {
            let page = match key.0 {
                Source::PolyHaven => poly_haven_list(key.1),
                _ => ambient_list(key.1, &query, offset),
            };
            let _ = tx.send(Msg::List { key, query, page });
            ctx.request_repaint();
        });
    }

    fn take_messages(&mut self, ctx: &egui::Context, st: &mut EditorState) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::List { key, query, page } => {
                    let l = self.lists.entry(key).or_default();
                    if l.query != query {
                        continue;
                    }
                    l.loading = false;
                    match page {
                        Ok((items, more)) => {
                            let have: HashSet<String> = l.items.iter().map(|i| i.id.clone()).collect();
                            l.items.extend(items.into_iter().filter(|i| !have.contains(&i.id)));
                            l.more = more;
                        }
                        Err(e) => l.error = Some(e),
                    }
                }
                Msg::Thumb(key, img) => {
                    self.jobs = self.jobs.saturating_sub(1);
                    if self.open {
                        let t = img.map(|i| ctx.load_texture(format!("asset thumb {}", key), i, egui::TextureOptions::LINEAR));
                        self.thumbs.insert(key, t);
                    }
                }
                Msg::Step(s) => self.note = s,
                Msg::Done(r) => {
                    self.busy = None;
                    match r {
                        Ok((res, new, name)) => {
                            self.note = format!("{} is in {}", name, res.trim_start_matches("res://"));
                            st.log(LogKind::Info, format!("downloaded {} to {}", name, res));
                            if new {
                                st.file_undo.push(FileOp::Created(vec![res.clone()]));
                            }
                            self.material = (!crate::materials::found(st, &res).is_empty()).then(|| res.clone());
                            st.asset_dir = res;
                            st.asset_selected = None;
                        }
                        Err(e) => {
                            self.note = format!("Download failed: {}", e);
                            st.log(LogKind::Error, format!("free assets: {}", e));
                        }
                    }
                }
            }
        }
    }

    fn start_thumbs(&mut self, ctx: &egui::Context) {
        while self.jobs < MAX_THUMB_JOBS {
            let Some((key, url)) = self.waiting.pop() else { break };
            self.jobs += 1;
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            crate::bg::spawn(move || {
                let img = load_thumb(&key, &url);
                let _ = tx.send(Msg::Thumb(key, img));
                ctx.request_repaint();
            });
        }
    }

    fn download(&mut self, ctx: &egui::Context, st: &EditorState, item: &Item) {
        let (source, kind, res) = (self.source, self.kind, RES[self.res]);
        let folder = match source {
            Source::PolyHaven => "polyhaven",
            _ => "ambientcg",
        };
        let res_dir = format!("res://assets/{}/{}", folder, item.id);
        let Some(dir) = st.project.res_to_path(&res_dir) else { return };
        let new = !dir.fs_exists();
        let (tx, ctx, item) = (self.tx.clone(), ctx.clone(), item.clone());
        self.busy = Some(item.name.clone());
        self.note = format!("Downloading {}…", item.name);
        crate::bg::spawn(move || {
            let r = match source {
                Source::PolyHaven => poly_haven_get(kind, &item.id, res, &dir, &tx),
                _ => ambient_get(kind, &item.id, res, &dir, &tx),
            };
            let r = r.map(|()| {
                let (site, page) = match source {
                    Source::PolyHaven => ("Poly Haven", format!("https://polyhaven.com/a/{}", item.id)),
                    _ => ("ambientCG", format!("https://ambientcg.com/a/{}", item.id)),
                };
                let credit = format!("{} from {}\n{}\nLicense: CC0 1.0 (public domain). Credit is welcome but not required.\n", item.name, site, page);
                let _ = gex_core::disk::write(dir.join("CREDITS.txt"), credit);
                (res_dir, new, item.name.clone())
            });
            if r.is_err() && new {
                let _ = gex_core::disk::remove_dir_all(&dir);
            }
            let _ = tx.send(Msg::Done(r));
            ctx.request_repaint();
        });
    }
}

// ------------------------------------------------------------------------------------ window

const ELSEWHERE: &[(&str, &str, &str)] = &[
    ("Kenney", "https://kenney.nl/assets", "Thousands of 2D, 3D, UI and audio assets in matching styles. CC0."),
    ("Quaternius", "https://quaternius.com", "Low-poly 3D models: characters (animated), nature, buildings, vehicles. CC0."),
    ("OpenGameArt", "https://opengameart.org", "Sprites, tiles, music and sounds by many artists. Licenses vary: check each one (CC0 is the easiest)."),
    ("itch.io free game assets", "https://itch.io/game-assets/free", "Asset packs by indie artists. Licenses vary: read each pack's page."),
    ("Freesound", "https://freesound.org", "Sound effects and recordings. Filter by license: CC0 needs no credit."),
    ("Sonniss GDC audio bundles", "https://sonniss.com/gameaudiogdc", "Big yearly packs of pro sound effects, free and royalty-free."),
    ("Lospec palettes", "https://lospec.com/palette-list", "Color palettes for pixel art."),
    ("Poly Haven", "https://polyhaven.com", "Also browsable here: textures, HDRI skies and models. CC0."),
    ("ambientCG", "https://ambientcg.com", "Also browsable here: materials, HDRI skies and decals. CC0."),
];

pub fn show(ctx: &egui::Context, st: &mut EditorState) {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        if !s.open {
            if !s.thumbs.is_empty() {
                s.thumbs.clear();
                s.waiting.clear();
            }
            return;
        }
        s.take_messages(ctx, st);
        let mut open = true;
        crate::docks::show(ctx, crate::docks::Pane::FindAssets, &mut open, |ui| s.ui(ui, st));
        s.open = open;
        s.start_thumbs(ctx);
    });
}

impl Store {
    fn ui(&mut self, ui: &mut egui::Ui, st: &mut EditorState) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            for (src, label, tip) in [
                (Source::PolyHaven, "Poly Haven", "polyhaven.com: textures, HDRI skies and models, all CC0"),
                (Source::AmbientCg, "ambientCG", "ambientcg.com: materials, HDRI skies and decals, all CC0"),
                (Source::Elsewhere, "More free sources", "Other good free asset sites, to download from and drop on GEX"),
            ] {
                if ui.selectable_label(self.source == src, label).tip(tip).clicked() && self.source != src {
                    self.source = src;
                    if let Some(k) = kinds(src).first() {
                        if !kinds(src).contains(&self.kind) {
                            self.kind = *k;
                        }
                    }
                    self.selected = None;
                }
            }
        });
        ui.separator();
        if self.source == Source::Elsewhere {
            self.elsewhere(ui);
            return;
        }
        // ambientCG doesn't let web pages download from it (no CORS): its site, then drop the .zip.
        if cfg!(target_arch = "wasm32") && self.source == Source::AmbientCg {
            ui.label("ambientCG doesn't let web pages download from it, so in the browser GEX can't bring its assets in by itself. Download them on ambientcg.com and drop the .zip on GEX (it's unpacked into the open folder).");
            if ui.button("Open ambientcg.com").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab("https://ambientcg.com"));
            }
            return;
        }
        let mut search = false;
        ui.horizontal(|ui| {
            for k in kinds(self.source) {
                if ui.selectable_label(self.kind == *k, k.label(self.source)).tip(k.help()).clicked() && self.kind != *k {
                    self.kind = *k;
                    self.selected = None;
                }
            }
            ui.separator();
            let r = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Search").desired_width(170.0));
            search = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if self.source == Source::AmbientCg && r.changed() && self.query.is_empty() {
                search = true;
            }
            ui.separator();
            ui.label("Size");
            egui::ComboBox::from_id_salt("asset res").width(56.0).show_index(ui, &mut self.res, RES.len(), |i| RES[i].to_uppercase());
        });
        let key = self.key();
        let stale = self.lists.get(&key).is_none_or(|l| l.items.is_empty() && !l.loading && l.error.is_none());
        if stale || (search && key.0 == Source::AmbientCg) {
            self.fetch(&ctx, false);
        }
        // What shows: Poly Haven filtered here, ambientCG as it answered.
        let words: Vec<String> = self.query.to_lowercase().split_whitespace().map(String::from).collect();
        let list = self.lists.entry(key).or_default();
        let shown: Vec<Item> = if key.0 == Source::PolyHaven {
            list.items.iter().filter(|i| words.iter().all(|w| i.words.contains(w.as_str()))).cloned().collect()
        } else {
            list.items.clone()
        };
        let (loading, more, error) = (list.loading, list.more, list.error.clone());
        let bottom = 58.0;
        let avail = ui.available_size();
        let cols = ((avail.x + 6.0) / (THUMB + 6.0)).floor().max(1.0) as usize;
        let rows = shown.len().div_ceil(cols) + usize::from(more || loading);
        let row_h = THUMB + 22.0;
        let mut want_more = false;
        let mut download = None;
        egui::ScrollArea::vertical().max_height((avail.y - bottom).max(120.0)).auto_shrink([false, false]).show_rows(ui, row_h, rows.max(1), |ui, range| {
            if shown.is_empty() {
                ui.label(if loading {
                    "Loading…".to_string()
                } else if let Some(e) = &error {
                    format!("Couldn't reach the site: {}", e)
                } else {
                    "Nothing found.".to_string()
                });
                return;
            }
            for r in range {
                let start = r * cols;
                if start >= shown.len() {
                    if more && !loading {
                        want_more = true;
                    }
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label("Loading more…");
                    });
                    continue;
                }
                ui.horizontal(|ui| {
                    for item in &shown[start..(start + cols).min(shown.len())] {
                        let key = format!("{:?}-{}", self.source, item.id);
                        let tex = match self.thumbs.get(&key) {
                            Some(t) => t.clone(),
                            None => {
                                self.thumbs.insert(key.clone(), None);
                                self.waiting.push((key.clone(), item.thumb.clone()));
                                None
                            }
                        };
                        let picked = self.selected.as_deref() == Some(&item.id);
                        let r = ui
                            .vertical(|ui| {
                                ui.set_width(THUMB);
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(THUMB, THUMB), egui::Sense::click());
                                let p = ui.painter();
                                p.rect_filled(rect, 4.0, theme::bg_deep());
                                match &tex {
                                    Some(t) => {
                                        p.image(t.id(), rect.shrink(2.0), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                                    }
                                    None => {
                                        p.text(rect.center(), egui::Align2::CENTER_CENTER, "…", egui::FontId::proportional(16.0), theme::text_dim());
                                    }
                                }
                                if picked || resp.hovered() {
                                    p.rect_stroke(rect, 4.0, egui::Stroke::new(if picked { 2.0 } else { 1.0 }, theme::accent()), egui::StrokeKind::Inside);
                                }
                                ui.add(egui::Label::new(RichText::new(&item.name).small()).truncate());
                                resp
                            })
                            .inner;
                        let r = r.tip(format!("{}\n{}\nDouble-click to download", item.name, item.category));
                        if r.clicked() {
                            self.selected = Some(item.id.clone());
                        }
                        if r.double_clicked() && self.busy.is_none() {
                            download = Some(item.clone());
                        }
                    }
                });
            }
        });
        // Only what's on screen asks for thumbnails, the latest first.
        if want_more {
            self.fetch(&ctx, true);
        }
        ui.separator();
        let sel = self.selected.as_ref().and_then(|id| shown.iter().find(|i| &i.id == id)).cloned();
        ui.horizontal(|ui| {
            match &sel {
                Some(item) => {
                    ui.label(RichText::new(&item.name).strong());
                    if !item.category.is_empty() {
                        ui.label(RichText::new(&item.category).small().color(theme::text_dim()));
                    }
                    let label = format!("Download {}", RES[self.res].to_uppercase());
                    if ui
                        .add_enabled(self.busy.is_none(), egui::Button::new(label))
                        .tip("Into assets/ in the project, with a CREDITS.txt (CC0: credit is welcome, not required)")
                        .clicked()
                    {
                        download = Some(item.clone());
                    }
                }
                None => {
                    ui.label(RichText::new("Pick one to download it into the project (or double-click it).").color(theme::text_dim()));
                }
            }
            if self.busy.is_some() {
                ui.add(egui::Spinner::new());
            }
        });
        ui.horizontal(|ui| {
            if !self.note.is_empty() {
                ui.label(RichText::new(&self.note).small());
                ui.separator();
            }
            if let Some(dir) = self.material.clone() {
                let any = !crate::materials::selected_meshes(st).is_empty();
                let r = ui
                    .add_enabled(any, egui::Button::new("Use on the selected Mesh3D"))
                    .on_hover_text("Puts the material just downloaded on the selected Mesh3D: its color, normal, roughness, metal, height and occlusion pictures, each in its slot (any of them can be changed or cleared in the inspector).")
                    .on_disabled_hover_text("Select a Mesh3D in the blueprint to put this material on it.");
                if r.clicked() {
                    let maps = crate::materials::found(st, &dir);
                    self.note = crate::materials::apply(st, &maps);
                }
                ui.separator();
            }
            let (site, url) = match self.source {
                Source::PolyHaven => ("Powered by Poly Haven", "https://polyhaven.com"),
                _ => ("From ambientCG", "https://ambientcg.com"),
            };
            ui.hyperlink_to(RichText::new(site).small(), url);
            ui.label(RichText::new("· CC0, free for any use").small().color(theme::text_dim()));
        });
        if let Some(item) = download {
            self.download(&ctx, st, &item);
        }
        // Newest requests first, and none for rows scrolled away long ago.
        if self.waiting.len() > 60 {
            let n = self.waiting.len() - 60;
            for (k, _) in self.waiting.drain(..n) {
                self.thumbs.remove(&k);
            }
        }
    }

    fn elsewhere(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::Label::new(
            RichText::new("These sites have no way for programs to browse them, so get packs on their pages: download the .zip, then drop it on the GEX window and it's unpacked into the folder open in Assets.")
                .small()
                .color(theme::text_dim()),
        ).wrap());
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (name, url, what) in ELSEWHERE {
                ui.hyperlink_to(RichText::new(*name).strong().color(ui.visuals().hyperlink_color), *url);
                ui.add(egui::Label::new(RichText::new(*what).color(theme::text_dim())).wrap());
                ui.add_space(6.0);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_paths_stay_inside() {
        assert!(safe_rel("textures/a.jpg").is_some());
        assert!(safe_rel("../evil").is_none());
        assert!(safe_rel("/etc/passwd").is_none());
        assert!(safe_rel("").is_none());
        assert_eq!(last_part("https://x/y/z_1k.hdr?v=2"), "z_1k.hdr");
    }

    #[test]
    fn nearest_resolution() {
        let v: Value = serde_json::json!({ "1k": 1, "2k": 2, "8k": 8 });
        assert_eq!(pick_res(&v, "2k"), Some(&Value::from(2)));
        assert_eq!(pick_res(&v, "4k"), Some(&Value::from(2)));
        let only8: Value = serde_json::json!({ "8k": 8 });
        assert_eq!(pick_res(&only8, "1k"), Some(&Value::from(8)));
    }

    #[test]
    fn search_text_is_url_safe() {
        assert_eq!(enc("red brick"), "red%20brick");
        assert_eq!(enc("a&b=c"), "a%26b%3Dc");
    }
}
