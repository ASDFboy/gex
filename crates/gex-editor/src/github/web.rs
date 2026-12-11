//! Sync with GitHub in a browser, where there's no Git: the same syncing through GitHub's own
//! API (blobs, trees, commits), which lets web pages use it. What was last the same on both sides
//! is kept in the project's .gex folder (each copy's own), so each sync knows which side changed
//! what: a file changed on one side goes to the other; changed on both, the newer one is kept and
//! the other put in "<project> (sync conflicts)", as with Git.
//!
//! The sign-in is a GitHub token the person makes and pastes (a browser page can't use GitHub's
//! own sign-in without a server of its own); it's kept in the browser's storage for GEX's site.

use super::{api_error, computer, ignore_file, save_link, Link, Repo, Synced, BRANCH, MAX_FILE, OFFLINE, SIGN_IN};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::Digest as _;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Where the token is kept (in the browser's storage, with GEX's settings).
fn token_path() -> PathBuf {
    crate::state::config_dir().join("github-token")
}

pub fn save_token(t: &str) {
    let _ = gex_core::disk::create_dir_all(crate::state::config_dir());
    let _ = gex_core::disk::write(token_path(), t.trim());
}

pub fn forget_token() {
    let _ = gex_core::disk::remove_file(token_path());
}

pub fn token(_ask: bool) -> Result<String, String> {
    gex_core::disk::read_to_string(token_path()).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).ok_or_else(|| format!("{}no GitHub token yet", SIGN_IN))
}

/// The new-token page on GitHub, filled in for what GEX needs (repositories: make, read, write).
pub const NEW_TOKEN: &str = "https://github.com/settings/tokens/new?scopes=repo&description=GEX%20in%20the%20browser";

/// GitHub's API (a test can point it elsewhere: localStorage "gex-github-api").
fn api_base() -> String {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item("gex-github-api").ok().flatten()).unwrap_or_else(|| "https://api.github.com".into())
}

pub fn api_raw(token: &str, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
    let auth = format!("Bearer {}", token);
    let mut h = vec![("Accept", "application/vnd.github+json"), ("X-GitHub-Api-Version", "2022-11-28"), ("Authorization", auth.as_str())];
    let text = body.map(|b| b.to_string());
    if text.is_some() {
        h.push(("Content-Type", "application/json"));
    }
    let (code, out) = crate::web::http(method, &format!("{}{}", api_base(), path), &h, text.as_deref().map(str::as_bytes)).map_err(|e| format!("{}{}", OFFLINE, e))?;
    Ok((code, serde_json::from_slice(&out).unwrap_or(Value::Null)))
}

/// `api_raw` without holding up the page (syncing and getting projects: many calls).
async fn api(token: &str, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
    let auth = format!("Bearer {}", token);
    let mut h = vec![("Accept", "application/vnd.github+json"), ("X-GitHub-Api-Version", "2022-11-28"), ("Authorization", auth.as_str())];
    let text = body.map(|b| b.to_string());
    if text.is_some() {
        h.push(("Content-Type", "application/json"));
    }
    let (code, out) = crate::web::fetch(method, &format!("{}{}", api_base(), path), &h, text.as_deref().map(str::as_bytes)).await.map_err(|e| format!("{}{}", OFFLINE, e))?;
    Ok((code, serde_json::from_slice(&out).unwrap_or(Value::Null)))
}

/// Files fetched or sent at once.
const AT_ONCE: usize = 8;

/// A call that must work (2xx).
async fn call(t: &str, method: &str, path: &str, body: Option<&Value>, what: &str) -> Result<Value, String> {
    let (code, v) = api(t, method, path, body).await?;
    match code {
        200..=299 => Ok(v),
        401 => Err(format!("{}GitHub didn't accept the token", SIGN_IN)),
        404 => Err("the repository isn't on GitHub any more (deleted or renamed?), or the token can't see it".into()),
        _ => Err(api_error(what, code, &v)),
    }
}

/// Git's name for a file's contents (the same as `git hash-object`).
fn blob_id(bytes: &[u8]) -> String {
    let mut h = sha1::Sha1::new();
    h.update(format!("blob {}\0", bytes.len()).as_bytes());
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

/// What both sides last had: path → blob id, and the commit that was.
#[derive(Default, Serialize, Deserialize)]
struct Base {
    commit: String,
    files: BTreeMap<String, String>,
}

fn base_path(dir: &Path) -> PathBuf {
    dir.join(".gex").join("github-base.json")
}

fn load_base(dir: &Path) -> Base {
    gex_core::disk::read(base_path(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_base(dir: &Path, b: &Base) {
    let _ = gex_core::disk::create_dir_all(dir.join(".gex"));
    if let Ok(s) = serde_json::to_vec(b) {
        let _ = gex_core::disk::write(base_path(dir), s);
    }
}

/// The .gitignore lines GEX understands here: "name/" (a folder anywhere), "*.ext", "name", "/path".
struct Ignore(Vec<String>);

impl Ignore {
    fn of(dir: &Path) -> Ignore {
        let text = gex_core::disk::read_to_string(dir.join(".gitignore")).unwrap_or_default();
        Ignore(text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('!')).map(String::from).collect())
    }

    fn skips(&self, rel: &str, is_dir: bool) -> bool {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        self.0.iter().any(|p| {
            let (p, dir_only) = match p.strip_suffix('/') {
                Some(p) => (p, true),
                None => (p.as_str(), false),
            };
            if dir_only && !is_dir {
                return false;
            }
            if let Some(abs) = p.strip_prefix('/') {
                return rel == abs;
            }
            if let Some(ext) = p.strip_prefix('*') {
                return name.ends_with(ext);
            }
            if p.contains('/') {
                return rel == p;
            }
            name == p
        })
    }
}

/// The project's files here (path → blob id), and those too big for GitHub.
fn here(dir: &Path) -> (BTreeMap<String, String>, Vec<String>) {
    let ig = Ignore::of(dir);
    let mut files = BTreeMap::new();
    let mut big = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = gex_core::disk::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(rel) = p.strip_prefix(dir) else { continue };
            let rel = rel.to_string_lossy().replace('\\', "/");
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
            if rel == ".git" || rel == ".gex" || ig.skips(&rel, is_dir) {
                continue;
            }
            if is_dir {
                stack.push(p);
            } else if e.metadata().is_ok_and(|m| m.len() > MAX_FILE) {
                big.push(rel);
            } else if let Ok(b) = gex_core::disk::read(&p) {
                files.insert(rel, blob_id(&b));
            }
        }
    }
    (files, big)
}

/// What GitHub has: (commit, its tree, its time in seconds, path → blob id). None: empty repository.
async fn there(t: &str, l: &Link, base: &Base) -> Result<Option<(String, String, i64, BTreeMap<String, String>)>, String> {
    let (code, r) = api(t, "GET", &format!("/repos/{}/{}/git/ref/heads/{}", l.owner, l.repo, BRANCH), None).await?;
    if code == 404 || code == 409 {
        return Ok(None);
    }
    if code == 401 {
        return Err(format!("{}GitHub didn't accept the token", SIGN_IN));
    }
    if code != 200 {
        return Err(api_error("couldn't read the repository", code, &r));
    }
    let commit = r.pointer("/object/sha").and_then(Value::as_str).ok_or("GitHub sent no commit")?.to_string();
    let c = call(t, "GET", &format!("/repos/{}/{}/git/commits/{}", l.owner, l.repo, commit), None, "couldn't read the repository").await?;
    let tree = c.pointer("/tree/sha").and_then(Value::as_str).unwrap_or("").to_string();
    let when = c.pointer("/committer/date").and_then(Value::as_str).and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok()).map(|d| d.timestamp()).unwrap_or(0);
    if commit == base.commit {
        return Ok(Some((commit, tree, when, base.files.clone())));
    }
    let tr = call(t, "GET", &format!("/repos/{}/{}/git/trees/{}?recursive=1", l.owner, l.repo, tree), None, "couldn't read the repository").await?;
    if tr.get("truncated").and_then(Value::as_bool) == Some(true) {
        return Err("the project has too many files for GitHub to list at once".into());
    }
    let files = tr
        .get("tree")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|e| e.get("type").and_then(Value::as_str) == Some("blob"))
                .filter_map(|e| Some((e.get("path")?.as_str()?.to_string(), e.get("sha")?.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    Ok(Some((commit, tree, when, files)))
}

async fn fetch_blob(t: &str, l: &Link, sha: &str) -> Result<Vec<u8>, String> {
    let v = call(t, "GET", &format!("/repos/{}/{}/git/blobs/{}", l.owner, l.repo, sha), None, "couldn't get a file").await?;
    let text: String = v.get("content").and_then(Value::as_str).unwrap_or("").split_whitespace().collect();
    base64::engine::general_purpose::STANDARD.decode(text).map_err(|e| e.to_string())
}

fn write_file(dir: &Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let p = dir.join(rel);
    if let Some(parent) = p.parent() {
        gex_core::disk::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    gex_core::disk::write(&p, bytes).map_err(|e| format!("couldn't write {}: {}", rel, e))
}

/// The first commit of an empty repository (GitHub's API needs one before the rest).
async fn start_repo(t: &str, dir: &Path, l: &Link) -> Result<(), String> {
    let b = gex_core::disk::read(dir.join(".gitignore")).unwrap_or_default();
    let body = json!({"message": format!("Linked on {}", computer()), "content": base64::engine::general_purpose::STANDARD.encode(&b), "committer": {"name": l.owner, "email": l.email}});
    call(t, "PUT", &format!("/repos/{}/{}/contents/.gitignore", l.owner, l.repo), Some(&body), "couldn't start the repository").await.map(|_| ())
}

/// One sync, as `super::sync_with` does with Git.
pub async fn sync_with(dir: &Path, l: &Link, merge: bool, push_too: bool) -> Result<Synced, String> {
    let t = token(false)?;
    ignore_file(dir);
    for attempt in 0..3 {
        match once(&t, dir, l, merge, push_too).await? {
            Some(out) => return Ok(out),
            // GitHub moved on meanwhile (another computer sent something): again.
            None if attempt < 2 => continue,
            None => {}
        }
    }
    let (_, too_big) = here(dir);
    Ok(Synced { waiting: true, too_big, ..Default::default() })
}

/// None: GitHub changed while this sync was sending.
async fn once(t: &str, dir: &Path, l: &Link, merge: bool, push_too: bool) -> Result<Option<Synced>, String> {
    let base = load_base(dir);
    let (mine, too_big) = here(dir);
    let mut out = Synced { too_big, ..Default::default() };
    let theirs = match there(t, l, &base).await? {
        Some(x) => x,
        None if push_too => {
            start_repo(t, dir, l).await?;
            match there(t, l, &base).await? {
                Some(x) => x,
                None => return Err("GitHub didn't start the repository".into()),
            }
        }
        None => return Ok(Some(out)),
    };
    let (commit, tree, when, remote) = theirs;
    let all: BTreeSet<&String> = mine.keys().chain(remote.keys()).chain(base.files.keys()).collect();
    // What goes up (path → blob id, None: removed) and what comes in.
    let mut send: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut take: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut held: BTreeSet<String> = BTreeSet::new();
    let aside_dir = PathBuf::from(format!("{} (sync conflicts)", dir.display()));
    for p in all {
        let (m, r, b) = (mine.get(p), remote.get(p), base.files.get(p));
        if m == r {
            continue;
        }
        if r == b {
            send.insert(p.clone(), m.cloned());
        } else if m == b {
            if merge {
                take.insert(p.clone(), r.cloned());
            } else {
                out.waiting = true;
                held.insert(p.clone());
            }
        } else if !merge {
            out.waiting = true;
            held.insert(p.clone());
        } else {
            // Changed on both: the newer one stays, the other goes beside the project.
            let mtime = gex_core::disk::metadata(dir.join(p)).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
            let mine_newer = m.is_some() && mtime >= when;
            let (aside, other) = if mine_newer { ("other computer", r) } else { ("this computer", m) };
            let bytes = match (mine_newer, other) {
                (_, None) => None,
                (true, Some(sha)) => Some(fetch_blob(t, l, sha).await?),
                (false, Some(_)) => gex_core::disk::read(dir.join(p)).ok(),
            };
            if let Some(bytes) = bytes {
                let rp = Path::new(p);
                let stem = rp.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let name = match rp.extension() {
                    Some(e) => format!("{} ({}).{}", stem, aside, e.to_string_lossy()),
                    None => format!("{} ({})", stem, aside),
                };
                let to = aside_dir.join(rp.with_file_name(name));
                let _ = gex_core::disk::create_dir_all(to.parent().unwrap_or(&aside_dir));
                let _ = gex_core::disk::write(to, bytes);
            }
            if mine_newer {
                send.insert(p.clone(), m.cloned());
            } else {
                take.insert(p.clone(), r.cloned());
            }
            out.conflicts.push(p.clone());
        }
    }
    // Bring in (a few files at a time).
    let wanted: Vec<(String, String)> = take.iter().filter_map(|(p, sha)| Some((p.clone(), sha.clone()?))).collect();
    fetch_all(t, l, dir, &wanted, &|_, _| {}).await?;
    for (p, sha) in &take {
        if sha.is_none() {
            let _ = gex_core::disk::remove_file(dir.join(p));
        }
        out.pulled.push(p.clone());
    }
    // What both sides now agree on (held: still the old, so this computer's copy isn't sent over it).
    let mut agreed: BTreeMap<String, String> = remote.clone();
    for p in &held {
        match base.files.get(p) {
            Some(b) => agreed.insert(p.clone(), b.clone()),
            None => agreed.remove(p),
        };
    }
    let mut new_base = Base { commit: if held.is_empty() { commit.clone() } else { base.commit.clone() }, files: agreed };
    // Send: only when nothing from there is waiting (as Git refuses to push then).
    if push_too && held.is_empty() && !send.is_empty() {
        // Each file sent (a few at a time).
        use futures_util::stream::{self, StreamExt, TryStreamExt};
        let entries: Vec<Value> = stream::iter(send.iter())
            .map(|(p, sha)| async move {
                Ok::<Value, String>(match sha {
                    Some(_) => {
                        let bytes = gex_core::disk::read(dir.join(p)).map_err(|e| format!("couldn't read {}: {}", p, e))?;
                        let v = call(t, "POST", &format!("/repos/{}/{}/git/blobs", l.owner, l.repo), Some(&json!({"content": base64::engine::general_purpose::STANDARD.encode(&bytes), "encoding": "base64"})), "couldn't send a file").await?;
                        let sha = v.get("sha").and_then(Value::as_str).unwrap_or("").to_string();
                        json!({"path": p, "mode": "100644", "type": "blob", "sha": sha})
                    }
                    None => json!({"path": p, "mode": "100644", "type": "blob", "sha": Value::Null}),
                })
            })
            .buffered(AT_ONCE)
            .try_collect()
            .await?;
        let tr = call(t, "POST", &format!("/repos/{}/{}/git/trees", l.owner, l.repo), Some(&json!({"base_tree": tree, "tree": entries})), "couldn't send the project").await?;
        let new_tree = tr.get("sha").and_then(Value::as_str).unwrap_or("").to_string();
        let now = chrono::Utc::now().to_rfc3339();
        let who = json!({"name": l.owner, "email": l.email, "date": now});
        let c = call(t, "POST", &format!("/repos/{}/{}/git/commits", l.owner, l.repo), Some(&json!({"message": format!("Saved on {}", computer()), "tree": new_tree, "parents": [commit], "author": who, "committer": who})), "couldn't send the project").await?;
        let new_commit = c.get("sha").and_then(Value::as_str).unwrap_or("").to_string();
        let (code, v) = api(t, "PATCH", &format!("/repos/{}/{}/git/refs/heads/{}", l.owner, l.repo, BRANCH), Some(&json!({"sha": new_commit, "force": false}))).await?;
        match code {
            200 => {}
            // Not a fast-forward: someone else sent first.
            409 | 422 => {
                save_base(dir, &new_base);
                return Ok(None);
            }
            _ => return Err(api_error("couldn't send the project", code, &v)),
        }
        new_base.commit = new_commit;
        for (p, sha) in &send {
            match sha {
                Some(s) => new_base.files.insert(p.clone(), s.clone()),
                None => new_base.files.remove(p),
            };
        }
    }
    save_base(dir, &new_base);
    Ok(Some(out))
}

/// Fetches `files` (path, blob id) into `dir`, a few at a time; `got(done, of)` after each.
async fn fetch_all(t: &str, l: &Link, dir: &Path, files: &[(String, String)], got: &dyn Fn(usize, usize)) -> Result<(), String> {
    use futures_util::stream::{self, StreamExt};
    let mut done = 0;
    let mut s = stream::iter(files.iter()).map(|(p, sha)| async move { fetch_blob(t, l, sha).await.map(|b| (p, b)) }).buffer_unordered(AT_ONCE);
    while let Some(r) = s.next().await {
        let (p, bytes) = r?;
        write_file(dir, p, &bytes)?;
        done += 1;
        got(done, files.len());
    }
    Ok(())
}

/// Gets a linked project into `dir` (everything GitHub has), saying how far it's got.
pub async fn get_into(r: &Repo, email: &str, dir: &Path, say: &dyn Fn(&str)) -> Result<(), String> {
    let t = token(false)?;
    let l = Link { owner: r.owner.clone(), repo: r.name.clone(), email: email.to_string() };
    let Some((commit, _, _, files)) = there(&t, &l, &Base::default()).await? else {
        return Err(format!("{} is empty", r.name));
    };
    let list: Vec<(String, String)> = files.iter().map(|(p, s)| (p.clone(), s.clone())).collect();
    say(&format!("Getting the project: 0 of {} files…", list.len()));
    fetch_all(&t, &l, dir, &list, &|n, of| say(&format!("Getting the project: {} of {} files…", n, of))).await?;
    save_base(dir, &Base { commit, files });
    save_link(dir, &l)
}

/// Linking a project (the repository is made): what's here goes up, what's there comes in.
pub async fn first_sync(dir: &Path, l: &Link) -> Result<(), String> {
    save_link(dir, l)?;
    let r = sync_with(dir, l, true, true).await;
    if r.is_err() {
        let _ = gex_core::disk::remove_file(super::link_path(dir));
    }
    r.map(|_| ())
}
