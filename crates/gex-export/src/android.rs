//! An Android app (.apk): the GEX player's native library for each kind of phone, the game's
//! pack in its assets, its name and icon, signed with this computer's key (made once and kept:
//! a phone only takes an update signed with the same key as the app it has).

use std::path::Path;

use apk::prelude::*;

/// The player's library for each kind of phone: (ABI folder name like "arm64-v8a", the .so).
pub fn export(dest: &Path, libs: &[(String, std::path::PathBuf)], game: &crate::Game, key_pem: &str) -> Result<(), String> {
    let id: PackageName = game.app_id().parse().map_err(|x| format!("the app id {}: {}", game.app_id(), x))?;
    let lib: LibraryName = "gex_android".parse().map_err(text)?;
    let mut app = ApkBuilder::native_activity(id, lib);
    let code = VersionCode::try_new(crate::build_number()).map_err(text)?;
    app.label(game.name.clone()).version(code, game.version_name()).min_sdk(ApiLevel::try_new(26).map_err(text)?).target_sdk(ApiLevel::try_new(crate::ANDROID_TARGET).map_err(text)?);
    for p in crate::ANDROID_PERMISSIONS {
        app.permission(p.parse().map_err(text)?);
    }
    let application = app.manifest_mut().application_mut();
    if let Ok(v) = attr::APP_CATEGORY.parse("game") {
        application.set_attr(attr::APP_CATEGORY, v);
    }
    application.set_attr(attr::ENABLE_ON_BACK_INVOKED_CALLBACK, false);
    // Turned the way the game is shaped; full screen, and the activity keeps running when the
    // phone turns (the game just gets a new size).
    if let Some(activity) = app.manifest_mut().application_mut().element_mut("activity") {
        let o = if game.landscape { "sensorLandscape" } else { "sensorPortrait" };
        if let Ok(v) = attr::SCREEN_ORIENTATION.parse(o) {
            activity.set_attr(attr::SCREEN_ORIENTATION, v);
        }
        // Every kind of configuration change is the game's to handle (a new size, at most):
        // Android never restarts the activity for one (a phone's carrier code loading, the
        // font size or language changing...). See gex-android's gex_on_create.
        if let Ok(v) = attr::CONFIG_CHANGES.parse(crate::ANDROID_CONFIG_CHANGES) {
            activity.set_attr(attr::CONFIG_CHANGES, v);
        }
        activity.push_child(apk::manifest::meta_data("android.app.func_name", "gex_on_create"));
        // Full screen, no title bar or status bar (android:style/Theme.NoTitleBar.Fullscreen).
        activity.set_attr(attr::THEME, apk::res::ResourceRef::Id(apk::res::ResourceId(0x0103_0007)));
    }
    // Google Play Games: the player's Java part, and what Play Games needs in the manifest.
    if let Some(pg) = &game.play_games {
        app.dex(pg.dex.clone());
        let theme = apk::res::ResourceRef::Id(apk::res::ResourceId(crate::TRANSLUCENT_THEME));
        let application = app.manifest_mut().application_mut();
        application.set_attr(attr::HAS_CODE, true);
        application.push_child(apk::manifest::meta_data("com.google.android.gms.games.APP_ID", pg.project_id.as_str()));
        application.push_child(apk::manifest::meta_data("com.google.android.gms.version", pg.gms_version));
        application.push_child(apk::manifest::meta_data("com.google.android.gms.games.version", pg.games_version.as_str()));
        for name in crate::PLAY_ACTIVITIES {
            application.push_child(apk::xml::Element::new("activity").with_attr(attr::NAME, name).with_attr(attr::EXPORTED, false).with_attr(attr::THEME, theme.clone()));
        }
        let mut queries = apk::xml::Element::new("queries");
        for p in crate::PLAY_QUERIES {
            queries.push_child(apk::xml::Element::new("package").with_attr(attr::NAME, p));
        }
        app.manifest_mut().root_mut().push_child(queries);
    }
    for (d, px) in [(Density::MDPI, 48), (Density::HDPI, 72), (Density::XHDPI, 96), (Density::XXHDPI, 144), (Density::XXXHDPI, 192)] {
        app.icon(d, game.icon_png(px, &[])).map_err(text)?;
    }
    app.asset(gex_player::pack::FILE, game.pack.clone()).map_err(text)?;
    let mut any = false;
    for (abi, path) in libs {
        let abi = match abi.as_str() {
            "arm64-v8a" => Abi::Arm64V8a,
            "armeabi-v7a" => Abi::ArmeabiV7a,
            "x86_64" => Abi::X86_64,
            "x86" => Abi::X86,
            other => return Err(format!("{} isn't a kind of phone GEX knows", other)),
        };
        app.native_library(abi, path).map_err(text)?;
        any = true;
    }
    if !any {
        return Err("the Android player has no libraries in it".into());
    }
    let identity = SigningIdentity::from_pem(key_pem).map_err(|x| format!("the signing key: {}", x))?;
    app.sign_with(Signer::new(identity));
    app.write(dest).map_err(text)
}

/// The Android player's libraries, from its folder (lib/<ABI>/*.so): (ABI, file) for each.
pub fn player_libs(player: &Path) -> Result<Vec<(String, std::path::PathBuf)>, String> {
    let mut libs = Vec::new();
    for e in gex_core::disk::read_dir(player.join("lib")).map_err(|e| format!("the Android player: {}", e))?.flatten() {
        let abi = e.file_name().to_string_lossy().into_owned();
        let mut sos: Vec<std::path::PathBuf> = gex_core::disk::read_dir(e.path()).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|x| x == "so")).collect();
        sos.sort();
        libs.extend(sos.into_iter().map(|so| (abi.clone(), so)));
    }
    if !libs.iter().any(|(_, so)| so.file_name().is_some_and(|n| n == "libgex_android.so")) {
        return Err("the Android player has no libgex_android.so".into());
    }
    Ok(libs)
}

fn text<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

/// This computer's key for signing Android apps: read from `file`, or made and kept there.
pub fn signing_key(file: &Path) -> Result<String, String> {
    if let Ok(k) = gex_core::disk::read_to_string(file) {
        return Ok(k);
    }
    let pem = new_key("GEX game")?;
    if let Some(d) = file.parent() {
        gex_core::disk::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    gex_core::disk::write(file, &pem).map_err(|e| format!("keeping the signing key: {}", e))?;
    Ok(pem)
}

/// A new P-256 key and a self-signed certificate for it (good until 2075), as PEM.
pub fn new_key(name: &str) -> Result<String, String> {
    use p256::ecdsa::signature::Signer as _;
    use p256::pkcs8::{EncodePrivateKey, LineEnding};
    let secret = <p256::SecretKey as p256::elliptic_curve::Generate>::try_generate_from_rng(&mut getrandom::SysRng).map_err(|e| e.to_string())?;
    let signing = p256::ecdsa::SigningKey::from(&secret);
    let point = p256::ecdsa::VerifyingKey::from(&signing).to_sec1_point(false);
    let mut serial = [0u8; 8];
    getrandom::fill(&mut serial).map_err(|e| e.to_string())?;
    serial[0] = (serial[0] & 0x7f) | 0x10;
    let ecdsa_sha256 = der(0x30, &der(0x06, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]));
    let cn = der(0x30, &der(0x31, &der(0x30, &[der(0x06, &[0x55, 0x04, 0x03]), der(0x0c, name.as_bytes())].concat())));
    let validity = der(0x30, &[der(0x17, b"250101000000Z"), der(0x18, b"20751231235959Z")].concat());
    let spki = der(
        0x30,
        &[
            der(0x30, &[der(0x06, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01]), der(0x06, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07])].concat()),
            der(0x03, &[&[0u8][..], point.as_bytes()].concat()),
        ]
        .concat(),
    );
    let tbs = der(0x30, &[der(0xa0, &der(0x02, &[2])), der(0x02, &serial), ecdsa_sha256.clone(), cn.clone(), validity, cn, spki].concat());
    let sig: p256::ecdsa::Signature = signing.sign(&tbs);
    let cert = der(0x30, &[tbs, ecdsa_sha256, der(0x03, &[&[0u8][..], sig.to_der().as_bytes()].concat())].concat());
    let key = secret.to_pkcs8_pem(LineEnding::LF).map_err(|e| e.to_string())?;
    Ok(format!("{}{}", key.as_str(), pem("CERTIFICATE", &cert)))
}

/// One DER element.
pub(crate) fn der(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let n = body.len();
    if n < 128 {
        out.push(n as u8);
    } else {
        let bytes: Vec<u8> = n.to_be_bytes().iter().copied().skip_while(|b| *b == 0).collect();
        out.push(0x80 | bytes.len() as u8);
        out.extend(bytes);
    }
    out.extend_from_slice(body);
    out
}

pub(crate) fn pem(label: &str, der: &[u8]) -> String {
    use base64::Engine;
    let b = base64::engine::general_purpose::STANDARD.encode(der);
    let mut s = format!("-----BEGIN {}-----\n", label);
    for line in b.as_bytes().chunks(64) {
        s.push_str(std::str::from_utf8(line).unwrap());
        s.push('\n');
    }
    s + &format!("-----END {}-----\n", label)
}

#[cfg(test)]
mod tests {
    #[test]
    fn makes_a_signed_apk() {
        let pem = super::new_key("test").unwrap();
        assert!(apk::sign::SigningIdentity::from_pem(&pem).is_ok(), "the key and certificate go together");
        let dir = std::env::temp_dir().join(format!("gex-apk-{}", gex_core::disk::pid()));
        gex_core::disk::create_dir_all(&dir).unwrap();
        // A no-op library with the activity's entry point (see tests/README.md).
        let so = dir.join("libgex_android.so");
        gex_core::disk::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/libstub-aarch64.so"), &so).unwrap();
        let game = crate::Game { name: "Test Game".into(), pack: gex_player::pack::FILE.as_bytes().to_vec(), icon: Some(image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 30, 30, 255]))), landscape: true, play_games: None, version: String::new() };
        let apk = dir.join("t.apk");
        super::export(&apk, &[("arm64-v8a".into(), so)], &game, &pem).unwrap();
        let v = apk::sign::verify(&apk).unwrap();
        assert!(!v.schemes.is_empty());
        let mut a = apk::Apk::open(&apk).unwrap();
        let m = a.manifest().unwrap().to_string();
        assert!(m.contains("gex.game.testgame"), "{}", m);
        // Multiplayer and score boards need the internet; Google Play takes nothing older.
        for want in ["android.permission.INTERNET", "appCategory", "enableOnBackInvokedCallback", "targetSdkVersion=\"36\""] {
            assert!(m.contains(want), "{} in {}", want, m);
        }
        assert!(a.read("assets/game.gexpack").is_ok());
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod config_tests {
    #[test]
    fn every_config_change_is_the_games() {
        use apk::prelude::*;
        assert_eq!(attr::CONFIG_CHANGES.parse(crate::ANDROID_CONFIG_CHANGES).unwrap(), apk::res::Value::Hex(crate::ANDROID_CONFIG_CHANGES_BITS));
    }
}
