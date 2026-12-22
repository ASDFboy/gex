//! An Android App Bundle (.aab), what Google Play takes: the same app as the .apk, laid out for
//! Play to make each phone's own APK from. Inside: BundleConfig.pb, and the "base" module with
//! its manifest and resource table in protocol-buffer form (aapt2's Resources.proto), the icon,
//! the game's pack and the player's libraries. Signed (JAR signature) with the upload key, an
//! RSA key, as Play wants.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Protocol-buffer writing: just what's needed here.
#[derive(Default)]
struct Pb(Vec<u8>);

impl Pb {
    fn varint(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.0.push((v as u8) | 0x80);
            v >>= 7;
        }
        self.0.push(v as u8);
    }
    fn uint(mut self, field: u32, v: u64) -> Pb {
        self.varint((field as u64) << 3);
        self.varint(v);
        self
    }
    fn bytes(mut self, field: u32, b: &[u8]) -> Pb {
        self.varint(((field as u64) << 3) | 2);
        self.varint(b.len() as u64);
        self.0.extend_from_slice(b);
        self
    }
    fn str(self, field: u32, s: &str) -> Pb {
        self.bytes(field, s.as_bytes())
    }
    fn msg(self, field: u32, m: Pb) -> Pb {
        self.bytes(field, &m.0)
    }
}

const ANDROID: &str = "http://schemas.android.com/apk/res/android";

/// A value an attribute has once compiled.
enum V<'a> {
    Str(&'a str),
    Int(i32),
    Hex(u32),
    Bool(bool),
    Ref(u32, &'a str),
}

/// An attribute: android:name (with its framework id) or plain, its text and compiled value.
fn attr(android_id: Option<u32>, name: &str, text: &str, v: V) -> Pb {
    let item = match v {
        V::Str(s) => Pb::default().msg(2, Pb::default().str(1, s)),
        V::Int(i) => Pb::default().msg(7, Pb::default().uint(6, i as u32 as u64)),
        V::Hex(h) => Pb::default().msg(7, Pb::default().uint(7, h as u64)),
        V::Bool(b) => Pb::default().msg(7, Pb::default().uint(8, b as u64)),
        V::Ref(id, name) => Pb::default().msg(1, Pb::default().uint(2, id as u64).str(3, name)),
    };
    let mut a = Pb::default();
    if android_id.is_some() {
        a = a.str(1, ANDROID);
    }
    a = a.str(2, name).str(3, text);
    if let Some(id) = android_id {
        a = a.uint(5, id as u64);
    }
    a.msg(6, item)
}

/// An element (as an XmlNode) with its attributes and children.
fn element(name: &str, attrs: Vec<Pb>, children: Vec<Pb>, root: bool) -> Pb {
    let mut e = Pb::default();
    if root {
        e = e.msg(1, Pb::default().str(1, "android").str(2, ANDROID));
    }
    e = e.str(3, name);
    for a in attrs {
        e = e.msg(4, a);
    }
    for c in children {
        e = e.msg(5, c);
    }
    Pb::default().msg(1, e)
}

const ICON_ID: u32 = 0x7f01_0000;

fn manifest(id: &str, label: &str, version_code: u32, version_name: &str, landscape: bool, play: Option<&crate::PlayGames>) -> Vec<u8> {
    let a = |rid: u32, n: &str, t: &str, v: V| attr(Some(rid), n, t, v);
    let orientation = if landscape { ("sensorLandscape", 6) } else { ("sensorPortrait", 7) };
    let activity = element(
        "activity",
        vec![
            a(0x0101_0000, "theme", "@android:style/Theme.NoTitleBar.Fullscreen", V::Ref(0x0103_0007, "android:style/Theme.NoTitleBar.Fullscreen")),
            a(0x0101_0003, "name", "android.app.NativeActivity", V::Str("android.app.NativeActivity")),
            a(0x0101_0010, "exported", "true", V::Bool(true)),
            a(0x0101_001e, "screenOrientation", orientation.0, V::Int(orientation.1)),
            a(0x0101_001f, "configChanges", crate::ANDROID_CONFIG_CHANGES, V::Hex(crate::ANDROID_CONFIG_CHANGES_BITS)),
        ],
        vec![
            element("meta-data", vec![a(0x0101_0003, "name", "android.app.lib_name", V::Str("android.app.lib_name")), a(0x0101_0024, "value", "gex_android", V::Str("gex_android"))], vec![], false),
            // GEX's own entry point (see gex-android's gex_on_create).
            element("meta-data", vec![a(0x0101_0003, "name", "android.app.func_name", V::Str("android.app.func_name")), a(0x0101_0024, "value", "gex_on_create", V::Str("gex_on_create"))], vec![], false),
            element(
                "intent-filter",
                vec![],
                vec![
                    element("action", vec![a(0x0101_0003, "name", "android.intent.action.MAIN", V::Str("android.intent.action.MAIN"))], vec![], false),
                    element("category", vec![a(0x0101_0003, "name", "android.intent.category.LAUNCHER", V::Str("android.intent.category.LAUNCHER"))], vec![], false),
                ],
                false,
            ),
        ],
        false,
    );
    let mut children = vec![activity];
    let mut top: Vec<_> = crate::ANDROID_PERMISSIONS.iter().map(|p| element("uses-permission", vec![a(0x0101_0003, "name", p, V::Str(p))], vec![], false)).collect();
    // Google Play Games: what it needs in the manifest (as android.rs puts in the .apk).
    if let Some(pg) = play {
        let meta = |n: &str, t: &str, v: V| element("meta-data", vec![a(0x0101_0003, "name", n, V::Str(n)), a(0x0101_0024, "value", t, v)], vec![], false);
        children.push(meta("com.google.android.gms.games.APP_ID", &pg.project_id, V::Str(&pg.project_id)));
        let gms = pg.gms_version.to_string();
        children.push(meta("com.google.android.gms.version", &gms, V::Int(pg.gms_version)));
        children.push(meta("com.google.android.gms.games.version", &pg.games_version, V::Str(&pg.games_version)));
        for name in crate::PLAY_ACTIVITIES {
            children.push(element(
                "activity",
                vec![
                    a(0x0101_0000, "theme", "@android:style/Theme.Translucent.NoTitleBar", V::Ref(crate::TRANSLUCENT_THEME, "android:style/Theme.Translucent.NoTitleBar")),
                    a(0x0101_0003, "name", name, V::Str(name)),
                    a(0x0101_0010, "exported", "false", V::Bool(false)),
                ],
                vec![],
                false,
            ));
        }
        let packages = crate::PLAY_QUERIES.iter().map(|p| element("package", vec![a(0x0101_0003, "name", p, V::Str(p))], vec![], false)).collect();
        top.push(element("queries", vec![], packages, false));
    }
    let code_text = if play.is_some() { "true" } else { "false" };
    let app = element(
        "application",
        vec![
            a(0x0101_0001, "label", label, V::Str(label)),
            a(0x0101_0002, "icon", "@mipmap/icon", V::Ref(ICON_ID, "mipmap/icon")),
            a(0x0101_000c, "hasCode", code_text, V::Bool(play.is_some())),
            a(0x0101_04ea, "extractNativeLibs", "false", V::Bool(false)),
            a(0x0101_0545, "appCategory", "game", V::Int(0)),
            a(0x0101_066c, "enableOnBackInvokedCallback", "false", V::Bool(false)),
        ],
        children,
        false,
    );
    let code = version_code.to_string();
    let target = crate::ANDROID_TARGET.to_string();
    let uses_sdk = element("uses-sdk", vec![a(0x0101_020c, "minSdkVersion", "26", V::Int(26)), a(0x0101_0270, "targetSdkVersion", &target, V::Int(crate::ANDROID_TARGET as i32))], vec![], false);
    element(
        "manifest",
        vec![a(0x0101_021b, "versionCode", &code, V::Int(version_code as i32)), a(0x0101_021c, "versionName", version_name, V::Str(version_name)), attr(None, "package", id, V::Str(id))],
        std::iter::once(uses_sdk).chain(top).chain(std::iter::once(app)).collect(),
        true,
    )
    .0
}

/// The resource table: just the icon (mipmap/icon, for every screen).
fn resources(id: &str) -> Vec<u8> {
    let file = Pb::default().msg(5, Pb::default().str(1, "res/mipmap/icon.png").uint(2, 1));
    let value = Pb::default().msg(4, file);
    let config_value = Pb::default().msg(1, Pb::default()).msg(2, value);
    let entry = Pb::default().msg(1, Pb::default().uint(1, 0)).str(2, "icon").msg(6, config_value);
    let ty = Pb::default().msg(1, Pb::default().uint(1, 1)).str(2, "mipmap").msg(3, entry);
    let package = Pb::default().msg(1, Pb::default().uint(1, 0x7f)).str(2, id).msg(3, ty);
    Pb::default().msg(2, package).msg(4, Pb::default().str(1, "GEX").str(2, env!("CARGO_PKG_VERSION"))).0
}

/// Makes `dest` (.aab). `upload_key_pem`: an RSA key and certificate (upload_key).
pub fn bundle(dest: &Path, libs: &[(String, PathBuf)], game: &crate::Game, upload_key_pem: &str) -> Result<(), String> {
    if libs.is_empty() {
        return Err("the Android player has no libraries in it".into());
    }
    let id = game.app_id();
    let tmp = dest.with_extension("aab.part");
    let r = (|| -> Result<(), String> {
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(gex_core::disk::File::create(&tmp).map_err(|e| format!("{}: {}", tmp.display(), e))?));
        let deflate = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let mut put = |name: &str, data: &[u8], opts| -> Result<(), String> {
            z.start_file(name, opts).map_err(|e| e.to_string())?;
            z.write_all(data).map_err(|e| e.to_string())
        };
        put("BundleConfig.pb", &Pb::default().msg(1, Pb::default().str(2, "1.18.1")).0, deflate)?;
        put("base/manifest/AndroidManifest.xml", &manifest(&id, &game.name, crate::build_number(), game.version_name(), game.landscape, game.play_games.as_ref()), deflate)?;
        if let Some(pg) = &game.play_games {
            put("base/dex/classes.dex", &pg.dex, deflate)?;
        }
        put("base/resources.pb", &resources(&id), deflate)?;
        put("base/res/mipmap/icon.png", &game.icon_png(192, &[]), stored)?;
        put(&format!("base/assets/{}", gex_player::pack::FILE), &game.pack, stored)?;
        for (abi, so) in libs {
            let name = so.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            put(&format!("base/lib/{}/{}", abi, name), &gex_core::disk::read(so).map_err(|e| format!("{}: {}", so.display(), e))?, deflate)?;
        }
        z.finish().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())?;
        let identity = apk::sign::SigningIdentity::from_pem(upload_key_pem).map_err(|e| format!("the upload key: {}", e))?;
        let signer = apk::sign::Signer::new(identity).schemes(apk::sign::Schemes::V1).min_sdk(apk::prelude::ApiLevel::try_new(26).map_err(|e| e.to_string())?);
        signer.sign(&tmp, dest).map_err(|e| e.to_string())
    })();
    let _ = gex_core::disk::remove_file(&tmp);
    r
}

/// This computer's upload key for Google Play (RSA, as Play wants): read from `file`, or made
/// and kept there.
pub fn upload_key(file: &Path) -> Result<String, String> {
    if let Ok(k) = gex_core::disk::read_to_string(file) {
        return Ok(k);
    }
    let pem = new_rsa_key("GEX game upload key")?;
    if let Some(d) = file.parent() {
        gex_core::disk::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    gex_core::disk::write(file, &pem).map_err(|e| format!("keeping the upload key: {}", e))?;
    Ok(pem)
}

/// A new 2048-bit RSA key and a self-signed certificate for it (good until 2075), as PEM.
pub fn new_rsa_key(name: &str) -> Result<String, String> {
    use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
    use rsa::signature::{SignatureEncoding, Signer};
    let key = rsa::PrivateKey::new(&mut getrandom::SysRng, 2048).map_err(|e| e.to_string())?;
    let spki = key.to_public_key().to_public_key_der().map_err(|e| e.to_string())?;
    let mut serial = [0u8; 8];
    getrandom::fill(&mut serial).map_err(|e| e.to_string())?;
    serial[0] = (serial[0] & 0x7f) | 0x10;
    let der = crate::android::der;
    let sha256_rsa = der(0x30, &[der(0x06, &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b]), der(0x05, &[])].concat());
    let cn = der(0x30, &der(0x31, &der(0x30, &[der(0x06, &[0x55, 0x04, 0x03]), der(0x0c, name.as_bytes())].concat())));
    let validity = der(0x30, &[der(0x17, b"250101000000Z"), der(0x18, b"20751231235959Z")].concat());
    let tbs = der(0x30, &[der(0xa0, &der(0x02, &[2])), der(0x02, &serial), sha256_rsa.clone(), cn.clone(), validity, cn, spki.as_bytes().to_vec()].concat());
    let signer = rsa::pkcs1v15::SigningKey::<rsa::sha2::Sha256>::new(key.clone());
    let sig = signer.try_sign(&tbs).map_err(|e| e.to_string())?.to_vec();
    let cert = der(0x30, &[tbs, sha256_rsa, der(0x03, &[&[0u8][..], &sig[..]].concat())].concat());
    let key_pem = key.to_pkcs8_pem(LineEnding::LF).map_err(|e| e.to_string())?;
    Ok(format!("{}{}", key_pem.as_str(), crate::android::pem("CERTIFICATE", &cert)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn makes_a_signed_bundle() {
        let pem = super::new_rsa_key("test").unwrap();
        let id = apk::sign::SigningIdentity::from_pem(&pem).unwrap();
        assert!(matches!(id.key().kind(), apk::sign::KeyKind::Rsa { bits: 2048 }));
        let dir = std::env::temp_dir().join(format!("gex-aab-{}", gex_core::disk::pid()));
        gex_core::disk::create_dir_all(&dir).unwrap();
        let so = dir.join("libgex_android.so");
        gex_core::disk::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/libstub-aarch64.so"), &so).unwrap();
        let game = crate::Game { name: "Test Game".into(), pack: b"pack".to_vec(), icon: None, landscape: true, play_games: None, version: String::new() };
        let aab = dir.join("t.aab");
        super::bundle(&aab, &[("arm64-v8a".into(), so)], &game, &pem).unwrap();
        let z = zip::ZipArchive::new(gex_core::disk::File::open(&aab).unwrap()).unwrap();
        let names: Vec<&str> = z.file_names().collect();
        for n in ["BundleConfig.pb", "base/manifest/AndroidManifest.xml", "base/resources.pb", "base/res/mipmap/icon.png", "base/assets/game.gexpack", "base/lib/arm64-v8a/libgex_android.so", "META-INF/MANIFEST.MF"] {
            assert!(names.contains(&n), "{} in {:?}", n, names);
        }
        let m = String::from_utf8_lossy(&super::manifest("a.b", "T", 1, "1", true, None)).into_owned();
        assert!(m.contains("android.permission.INTERNET") && m.contains("enableOnBackInvokedCallback"));
        assert!(names.iter().any(|n| n.ends_with(".RSA")), "{:?}", names);
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
