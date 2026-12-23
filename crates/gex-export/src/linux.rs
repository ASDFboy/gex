//! A Linux package (.deb, for Ubuntu, Debian, Mint, Pop!_OS and the like): the game goes in
//! /opt/<name>, with a menu entry, its icon, and a command to start it; the system's software
//! manager (or `sudo apt install ./file.deb`) installs and removes it.

use std::io::Write;
use std::path::Path;

/// `folder`: the exported game (the program `exe` and its `game` folder). `icon`: a PNG.
pub fn deb(folder: &Path, exe: &str, name: &str, version: &str, icon: &[u8], out: &Path) -> Result<(), String> {
    let pkg = crate::package_name(name);
    let root = format!("./opt/{}/", pkg);
    let mut files = Vec::new();
    crate::archive::list(folder, folder, &mut files)?;
    files.sort();

    // data.tar.gz: what's installed.
    let mut data = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default()));
    data.mode(tar::HeaderMode::Deterministic);
    let mut dirs = std::collections::BTreeSet::new();
    let mut add_dirs = |path: &str, data: &mut tar::Builder<_>| -> Result<(), String> {
        let mut at = String::new();
        for part in path.trim_end_matches('/').split('/').collect::<Vec<_>>().iter().rev().skip(1).rev() {
            at.push_str(part);
            at.push('/');
            if at != "./" && dirs.insert(at.clone()) {
                dir_entry(data, &at)?;
            }
        }
        Ok(())
    };
    let mut size = 0u64;
    for rel in &files {
        let path = format!("{}{}", root, rel);
        add_dirs(&path, &mut data)?;
        let mut f = gex_core::disk::File::open(folder.join(rel)).map_err(|e| format!("{}: {}", rel, e))?;
        let len = f.metadata().map_err(|e| e.to_string())?.len();
        size += len;
        let mut h = tar::Header::new_gnu();
        h.set_size(len);
        h.set_mode(if rel == exe { 0o755 } else { 0o644 });
        h.set_entry_type(tar::EntryType::Regular);
        data.append_data(&mut h, &path, &mut f).map_err(|e| e.to_string())?;
    }
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec=\"/opt/{}/{}\"\nIcon={}\nTerminal=false\nCategories=Game;\n",
        name.replace('\n', " "),
        pkg,
        exe,
        pkg
    );
    let extra: [(String, Vec<u8>, u32); 2] = [(format!("./usr/share/applications/{}.desktop", pkg), desktop.into_bytes(), 0o644), (format!("./usr/share/icons/hicolor/256x256/apps/{}.png", pkg), icon.to_vec(), 0o644)];
    for (path, bytes, mode) in &extra {
        add_dirs(path, &mut data)?;
        let mut h = tar::Header::new_gnu();
        h.set_size(bytes.len() as u64);
        h.set_mode(*mode);
        h.set_entry_type(tar::EntryType::Regular);
        data.append_data(&mut h, path, &bytes[..]).map_err(|e| e.to_string())?;
    }
    // A command: /usr/bin/<name>.
    add_dirs("./usr/bin/x", &mut data)?;
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tar::EntryType::Symlink);
    h.set_size(0);
    h.set_mode(0o777);
    data.append_link(&mut h, format!("./usr/bin/{}", pkg), format!("/opt/{}/{}", pkg, exe)).map_err(|e| e.to_string())?;
    let data = data.into_inner().map_err(|e| e.to_string())?.finish().map_err(|e| e.to_string())?;

    // control.tar.gz: what it is.
    let control = format!(
        "Package: {pkg}\nVersion: {version}\nArchitecture: amd64\nMaintainer: {name} <nobody@localhost>\nInstalled-Size: {kb}\nDepends: libasound2t64 | libasound2, libudev1, libstdc++6, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6\nRecommends: libvulkan1, curl\nSection: games\nPriority: optional\nDescription: {name}\n A game made with GEX.\n",
        pkg = pkg,
        version = version,
        name = name.replace('\n', " "),
        kb = size / 1024 + 1
    );
    let mut ctl = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default()));
    ctl.mode(tar::HeaderMode::Deterministic);
    dir_entry(&mut ctl, "./")?;
    let mut h = tar::Header::new_gnu();
    h.set_size(control.len() as u64);
    h.set_mode(0o644);
    h.set_entry_type(tar::EntryType::Regular);
    ctl.append_data(&mut h, "./control", control.as_bytes()).map_err(|e| e.to_string())?;
    let ctl = ctl.into_inner().map_err(|e| e.to_string())?.finish().map_err(|e| e.to_string())?;

    // The .deb: an "ar" archive of the three.
    let mut o = std::io::BufWriter::new(gex_core::disk::File::create(out).map_err(|e| format!("{}: {}", out.display(), e))?);
    o.write_all(b"!<arch>\n").map_err(|e| e.to_string())?;
    for (n, b) in [("debian-binary", &b"2.0\n"[..]), ("control.tar.gz", &ctl[..]), ("data.tar.gz", &data[..])] {
        let head = format!("{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", n, 0, 0, 0, "100644", b.len());
        o.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
        o.write_all(b).map_err(|e| e.to_string())?;
        if b.len() % 2 == 1 {
            o.write_all(b"\n").map_err(|e| e.to_string())?;
        }
    }
    o.flush().map_err(|e| e.to_string())
}

fn dir_entry<W: Write>(t: &mut tar::Builder<W>, path: &str) -> Result<(), String> {
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tar::EntryType::Directory);
    h.set_size(0);
    h.set_mode(0o755);
    t.append_data(&mut h, path, std::io::empty()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn makes_a_deb() {
        let dir = std::env::temp_dir().join(format!("gex-deb-test-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        gex_core::disk::create_dir_all(dir.join("Dash/game")).unwrap();
        gex_core::disk::write(dir.join("Dash/Dash"), "program").unwrap();
        gex_core::disk::write(dir.join("Dash/game/project.jproj"), "p").unwrap();
        let out = dir.join("dash.deb");
        super::deb(&dir.join("Dash"), "Dash", "Dash!", "1.0+5", b"png", &out).unwrap();
        let b = gex_core::disk::read(&out).unwrap();
        assert!(b.starts_with(b"!<arch>\ndebian-binary"));
        // When dpkg-deb is here, it reads it back.
        if let Ok(o) = std::process::Command::new("dpkg-deb").arg("--contents").arg(&out).output() {
            let list = String::from_utf8_lossy(&o.stdout);
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            assert!(list.contains("opt/dash/game/project.jproj") && list.contains("rwxr-xr-x") && list.contains("usr/bin/dash -> /opt/dash/Dash") && list.contains("usr/share/applications/dash.desktop"), "{}", list);
            let info = std::process::Command::new("dpkg-deb").arg("--info").arg(&out).output().unwrap();
            let info = String::from_utf8_lossy(&info.stdout);
            assert!(info.contains("Package: dash"));
            // What opens the window: a bare system has none of these.
            assert!(["libx11-6", "libx11-xcb1", "libxcursor1", "libxi6", "libxkbcommon-x11-0"].iter().all(|l| info.lines().any(|x| x.trim().starts_with("Depends:") && x.contains(l))), "{}", info);
        }
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
