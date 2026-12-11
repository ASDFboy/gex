//! A Mac installer (.pkg): opened, macOS's Installer puts the game's app in /Applications, where
//! Launchpad and Spotlight find it. Made here without Apple's tools: a "flat package" is a xar
//! archive holding a Distribution file and a component package (PackageInfo, Bom, and the
//! Payload: the app as a gzipped cpio archive).
//!
//! It isn't signed by Apple (that needs a paid Apple Developer ID), so the first time, people
//! right-click it → Open (or allow it in System Settings → Privacy & Security).

use std::io::Write;
use std::path::Path;

/// `app`: the exported `Name.app` folder; `exe`: its program's path inside the app
/// ("Contents/MacOS/Name").
pub fn pkg(app: &Path, exe: &str, name: &str, id: &str, version: &str, out: &Path) -> Result<(), String> {
    let app_name = app.file_name().ok_or("no app")?.to_string_lossy().into_owned();
    let mut files = Vec::new();
    crate::archive::list(app, app, &mut files)?;
    files.sort();
    let runnable = |rel: &str| rel == exe;

    // The payload: a cpio ("odc") archive of ./Name.app, gzipped.
    let mut cpio = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut ino = 1u32;
    let mut put = |w: &mut dyn Write, path: &str, mode: u32, data: &[u8]| -> Result<(), String> {
        let head = format!("070707{:06o}{:06o}{:06o}{:06o}{:06o}{:06o}{:06o}{:011o}{:06o}{:011o}", 0, ino, mode, 0, 80, 1, 0, 0, path.len() + 1, data.len());
        ino += 1;
        w.write_all(head.as_bytes()).and_then(|_| w.write_all(path.as_bytes())).and_then(|_| w.write_all(&[0])).and_then(|_| w.write_all(data)).map_err(|e| e.to_string())
    };
    let mut dirs = std::collections::BTreeSet::new();
    dirs.insert(".".to_string());
    dirs.insert(format!("./{}", app_name));
    for rel in &files {
        let mut at = format!("./{}", app_name);
        let parts: Vec<&str> = rel.split('/').collect();
        for p in &parts[..parts.len() - 1] {
            at = format!("{}/{}", at, p);
            dirs.insert(at.clone());
        }
    }
    for d in &dirs {
        put(&mut cpio, d, 0o040755, &[])?;
    }
    let mut size = 0u64;
    let mut datas = Vec::new();
    for rel in &files {
        let data = gex_core::disk::read(app.join(rel)).map_err(|e| format!("{}: {}", rel, e))?;
        size += data.len() as u64;
        let mode = if runnable(rel) { 0o100755 } else { 0o100644 };
        put(&mut cpio, &format!("./{}/{}", app_name, rel), mode, &data)?;
        datas.push((format!("./{}/{}", app_name, rel), mode as u16, data));
    }
    put(&mut cpio, "TRAILER!!!", 0, &[])?;
    let payload = cpio.finish().map_err(|e| e.to_string())?;
    let mut items: Vec<crate::bom::Item> = dirs.iter().map(|d| crate::bom::Item { path: d.clone(), mode: 0o40755, data: None }).collect();
    items.extend(datas.iter().map(|(p, m, d)| crate::bom::Item { path: p.clone(), mode: *m, data: Some(&d[..]) }));
    items.sort_by(|a, b| (a.path != ".").cmp(&(b.path != ".")).then(a.path.cmp(&b.path)));
    let bom = crate::bom::bom(&items);
    let kb = size / 1024 + 1;
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let component = format!("{}.pkg", crate::package_name(name));
    let package_info = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<pkg-info overwrite-permissions="true" relocatable="false" identifier="{id}" postinstall-action="none" version="{v}" format-version="2" install-location="/Applications" auth="root">
    <payload numberOfFiles="{n}" installKBytes="{kb}"/>
</pkg-info>
"#,
        id = esc(id),
        v = esc(version),
        n = files.len() + dirs.len(),
        kb = kb
    );
    let distribution = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
    <title>{name}</title>
    <options customize="never" require-scripts="false" hostArchitectures="x86_64,arm64"/>
    <domains enable_anywhere="false" enable_currentUserHome="false" enable_localSystem="true"/>
    <choices-outline>
        <line choice="default">
            <line choice="{id}"/>
        </line>
    </choices-outline>
    <choice id="default"/>
    <choice id="{id}" visible="false">
        <pkg-ref id="{id}"/>
    </choice>
    <pkg-ref id="{id}" version="{v}" onConclusion="none" installKBytes="{kb}">#{component}</pkg-ref>
</installer-gui-script>
"#,
        name = esc(name),
        id = esc(id),
        v = esc(version),
        kb = kb,
        component = esc(&component)
    );
    let entries = vec![
        Entry::File { name: "Distribution".into(), data: distribution.into_bytes() },
        Entry::Dir {
            name: component,
            items: vec![
                Entry::File { name: "Bom".into(), data: bom },
                Entry::File { name: "PackageInfo".into(), data: package_info.into_bytes() },
                Entry::File { name: "Payload".into(), data: payload },
            ],
        },
    ];
    let bytes = xar(&entries)?;
    gex_core::disk::write(out, bytes).map_err(|e| format!("{}: {}", out.display(), e))
}

enum Entry {
    File { name: String, data: Vec<u8> },
    Dir { name: String, items: Vec<Entry> },
}

/// A xar archive: a header, its table of contents (XML, zlib-compressed), then the "heap":
/// the table's SHA-1, then each file's bytes as they are.
fn xar(entries: &[Entry]) -> Result<Vec<u8>, String> {
    use sha1::Digest;
    let mut heap: Vec<u8> = vec![0; 20];
    let mut toc = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xar>\n <toc>\n  <checksum style=\"sha1\">\n   <offset>0</offset>\n   <size>20</size>\n  </checksum>\n  <creation-time>2026-01-01T00:00:00</creation-time>\n");
    let mut id = 0u32;
    fn walk(es: &[Entry], toc: &mut String, heap: &mut Vec<u8>, id: &mut u32, depth: usize) {
        let pad = " ".repeat(2 + depth);
        for e in es {
            *id += 1;
            match e {
                Entry::File { name, data } => {
                    let sum = hex(&sha1::Sha1::digest(data));
                    toc.push_str(&format!(
                        "{p}<file id=\"{id}\">\n{p} <data>\n{p}  <length>{len}</length>\n{p}  <offset>{off}</offset>\n{p}  <size>{len}</size>\n{p}  <encoding style=\"application/octet-stream\"/>\n{p}  <extracted-checksum style=\"sha1\">{sum}</extracted-checksum>\n{p}  <archived-checksum style=\"sha1\">{sum}</archived-checksum>\n{p} </data>\n{p} <name>{name}</name>\n{p} <type>file</type>\n{p} <mode>0644</mode>\n{p} <uid>0</uid>\n{p} <gid>0</gid>\n{p}</file>\n",
                        p = pad,
                        id = id,
                        len = data.len(),
                        off = heap.len(),
                        sum = sum,
                        name = name
                    ));
                    heap.extend_from_slice(data);
                }
                Entry::Dir { name, items } => {
                    toc.push_str(&format!("{p}<file id=\"{id}\">\n{p} <name>{name}</name>\n{p} <type>directory</type>\n{p} <mode>0755</mode>\n{p} <uid>0</uid>\n{p} <gid>0</gid>\n", p = pad, id = id, name = name));
                    walk(items, toc, heap, id, depth + 1);
                    toc.push_str(&format!("{}</file>\n", pad));
                }
            }
        }
    }
    walk(entries, &mut toc, &mut heap, &mut id, 0);
    toc.push_str(" </toc>\n</xar>\n");
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(toc.as_bytes()).map_err(|e| e.to_string())?;
    let ztoc = z.finish().map_err(|e| e.to_string())?;
    heap[..20].copy_from_slice(&sha1::Sha1::digest(&ztoc));
    let mut out = Vec::with_capacity(28 + ztoc.len() + heap.len());
    out.extend_from_slice(b"xar!");
    out.extend_from_slice(&28u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&(ztoc.len() as u64).to_be_bytes());
    out.extend_from_slice(&(toc.len() as u64).to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&ztoc);
    out.extend_from_slice(&heap);
    Ok(out)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn makes_a_pkg() {
        let dir = std::env::temp_dir().join(format!("gex-pkg-test-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        gex_core::disk::create_dir_all(dir.join("Dash.app/Contents/MacOS")).unwrap();
        gex_core::disk::create_dir_all(dir.join("Dash.app/Contents/Resources/game")).unwrap();
        gex_core::disk::write(dir.join("Dash.app/Contents/MacOS/Dash"), "program").unwrap();
        gex_core::disk::write(dir.join("Dash.app/Contents/Info.plist"), "plist").unwrap();
        gex_core::disk::write(dir.join("Dash.app/Contents/Resources/game/project.jproj"), "p").unwrap();
        let out = dir.join("Dash.pkg");
        super::pkg(&dir.join("Dash.app"), "Contents/MacOS/Dash", "Dash", "gex.game.dash", "1.0", &out).unwrap();
        // Read the table of contents back.
        let b = gex_core::disk::read(&out).unwrap();
        assert_eq!(&b[..4], b"xar!");
        let zlen = u64::from_be_bytes(b[8..16].try_into().unwrap()) as usize;
        let mut toc = String::new();
        std::io::Read::read_to_string(&mut flate2::read::ZlibDecoder::new(&b[28..28 + zlen]), &mut toc).unwrap();
        assert!(toc.contains("<name>Distribution</name>") && toc.contains("<name>dash.pkg</name>") && toc.contains("<name>Payload</name>"), "{}", toc);
        // The heap starts with the table's SHA-1.
        use sha1::Digest;
        assert_eq!(&b[28 + zlen..28 + zlen + 20], &sha1::Sha1::digest(&b[28..28 + zlen])[..]);
        // The payload, unpacked by cpio where it's installed.
        let start = toc.find("<name>Payload</name>").unwrap();
        let data = &toc[..start];
        let data = &data[data.rfind("<data>").unwrap()..];
        let num = |tag: &str| data[data.find(&format!("<{}>", tag)).unwrap() + tag.len() + 2..].split('<').next().unwrap().parse::<usize>().unwrap();
        let (off, len) = (num("offset"), num("length"));
        let heap = 28 + zlen;
        let mut cpio = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&b[heap + off..heap + off + len]), &mut cpio).unwrap();
        assert!(cpio.starts_with(b"070707"));
        let text = String::from_utf8_lossy(&cpio);
        assert!(text.contains("./Dash.app/Contents/MacOS/Dash") && text.contains("TRAILER!!!"));
        if let Ok(mut c) = std::process::Command::new("cpio").args(["-t", "-v"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn() {
            std::io::Write::write_all(c.stdin.as_mut().unwrap(), &cpio).unwrap();
            let o = c.wait_with_output().unwrap();
            let list = String::from_utf8_lossy(&o.stdout);
            assert!(list.contains("rwxr-xr-x") && list.contains("./Dash.app/Contents/Resources/game/project.jproj"), "{}", list);
        }
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
