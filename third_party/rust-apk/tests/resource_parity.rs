//! Compiles the same resources with this crate and with aapt2 and requires
//! identical tables, as seen by `aapt2 dump resources`.

mod common;

use std::path::Path;
use std::process::Command;

use apk::prelude::*;
use apk::res::{Color, Dimension, DimensionUnit, Fraction, ResourceRef, Value};
use apk::xml::Document;

const MANIFEST: &str = r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.example.res">
  <uses-sdk android:minSdkVersion="24" android:targetSdkVersion="35"/>
  <application android:label="@string/app_name" android:icon="@mipmap/ic_launcher" android:hasCode="false"/>
</manifest>"#;

const ADAPTIVE_ICON: &str = r#"<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
  <background android:drawable="@color/background"/>
  <foreground android:drawable="@mipmap/ic_launcher"/>
</adaptive-icon>"#;

/// Resource directory files for aapt2: `(path, contents)`.
fn sources() -> Vec<(&'static str, Vec<u8>)> {
    let long = "x".repeat(1500);
    vec![
        (
            "values/values.xml",
            format!(
                r#"<resources>
  <string name="app_name">Resources</string>
  <string name="emoji">Snow ☃ and crab 🦀</string>
  <string name="rtl">مرحبا بالعالم</string>
  <string name="literal_at">\@not_a_reference</string>
  <string name="long">{long}</string>
  <string name="alias">@string/app_name</string>
  <bool name="enabled">true</bool>
  <integer name="answer">42</integer>
  <integer name="mask">0x10</integer>
  <color name="background">#ff336699</color>
  <color name="short_red">#f00</color>
  <color name="translucent">#8000ff00</color>
  <dimen name="margin">16dp</dimen>
  <dimen name="text">1.5sp</dimen>
  <dimen name="hairline">0.5px</dimen>
  <dimen name="scientific">1e3dp</dimen>
  <fraction name="half">50%</fraction>
  <fraction name="quarter_parent">25%p</fraction>
</resources>"#
            )
            .into_bytes(),
        ),
        ("values-fr/values.xml", r#"<resources><string name="app_name">Ressources</string></resources>"#.into()),
        ("values-mcc001/values.xml", r#"<resources><string name="app_name">MCC 001</string></resources>"#.into()),
        ("values-pt-rBR/values.xml", r#"<resources><string name="app_name">Recursos</string></resources>"#.into()),
        ("values-b+zh+Hant+TW/values.xml", r#"<resources><string name="app_name">資源</string></resources>"#.into()),
        ("values-b+es+419/values.xml", r#"<resources><string name="app_name">Recursos!</string></resources>"#.into()),
        (
            "values-b+ca+ES+valencia/values.xml",
            r#"<resources><string name="app_name">Recursos</string></resources>"#.into(),
        ),
        ("values-night/values.xml", r#"<resources><color name="background">#ff000000</color></resources>"#.into()),
        ("values-sw600dp-land/values.xml", r#"<resources><dimen name="margin">32dp</dimen></resources>"#.into()),
        ("mipmap-mdpi/ic_launcher.png", common::PNG.to_vec()),
        ("mipmap-xxxhdpi/ic_launcher.png", common::PNG.to_vec()),
        ("mipmap-anydpi-v26/ic_launcher_round.xml", ADAPTIVE_ICON.into()),
        ("drawable-nodpi/splash.png", common::PNG.to_vec()),
        ("raw/data.bin", b"\x00\x01binary".to_vec()),
    ]
}

/// The same resources, built with this crate.
fn build_ours(path: &Path) {
    let mut app = ApkBuilder::new(Manifest::parse(MANIFEST).unwrap());
    let resources = app.resources_mut();
    let default = Config::default();
    let reference = |text: &str| Value::Reference(text.parse::<ResourceRef>().unwrap());
    resources
        .string("app_name", "Resources")
        .unwrap()
        .string("emoji", "Snow ☃ and crab 🦀")
        .unwrap()
        .string("rtl", "مرحبا بالعالم")
        .unwrap()
        .string("literal_at", "@not_a_reference")
        .unwrap()
        .string("long", "x".repeat(1500))
        .unwrap()
        .value(ResourceType::String, "alias", default, reference("@string/app_name"))
        .unwrap()
        .value(ResourceType::Bool, "enabled", default, true)
        .unwrap()
        .value(ResourceType::Integer, "answer", default, 42)
        .unwrap()
        .value(ResourceType::Integer, "mask", default, Value::Hex(0x10))
        .unwrap()
        .value(ResourceType::Color, "background", default, "#ff336699".parse::<Color>().unwrap())
        .unwrap()
        .value(ResourceType::Color, "short_red", default, "#f00".parse::<Color>().unwrap())
        .unwrap()
        .value(ResourceType::Color, "translucent", default, "#8000ff00".parse::<Color>().unwrap())
        .unwrap()
        .value(ResourceType::Dimen, "margin", default, Dimension::new(16.0, DimensionUnit::Dp).unwrap())
        .unwrap()
        .value(ResourceType::Dimen, "text", default, "1.5sp".parse::<Dimension>().unwrap())
        .unwrap()
        .value(ResourceType::Dimen, "hairline", default, "0.5px".parse::<Dimension>().unwrap())
        .unwrap()
        .value(ResourceType::Dimen, "scientific", default, "1e3dp".parse::<Dimension>().unwrap())
        .unwrap()
        .value(ResourceType::Fraction, "half", default, "50%".parse::<Fraction>().unwrap())
        .unwrap()
        .value(ResourceType::Fraction, "quarter_parent", default, "25%p".parse::<Fraction>().unwrap())
        .unwrap();
    for (locale, name) in [
        ("fr", "Ressources"),
        ("pt-BR", "Recursos"),
        ("zh-Hant-TW", "資源"),
        ("es-419", "Recursos!"),
        ("ca-ES-valencia", "Recursos"),
    ] {
        resources.localized_string("app_name", locale.parse().unwrap(), name).unwrap();
    }
    resources.value(ResourceType::String, "app_name", "mcc001".parse().unwrap(), "MCC 001").unwrap();
    resources
        .value(ResourceType::Color, "background", "night".parse().unwrap(), "#ff000000".parse::<Color>().unwrap())
        .unwrap()
        .value(ResourceType::Dimen, "margin", "sw600dp-land".parse().unwrap(), "32dp".parse::<Dimension>().unwrap())
        .unwrap();
    for density in [Density::MDPI, Density::XXXHDPI] {
        resources.file(ResourceType::Mipmap, "ic_launcher", Config::for_density(density), "png", common::PNG).unwrap();
    }
    let icon = Document::parse(ADAPTIVE_ICON).unwrap();
    resources.xml(ResourceType::Mipmap, "ic_launcher_round", "anydpi-v26".parse().unwrap(), icon).unwrap();
    resources.file(ResourceType::Drawable, "splash", Config::for_density(Density::NODPI), "png", common::PNG).unwrap();
    resources.file(ResourceType::Raw, "data", Config::default(), "bin", b"\x00\x01binary").unwrap();
    app.write(path).unwrap();
}

/// `aapt2 dump resources`, without the line naming the file.
fn dump(apk: &Path) -> Vec<String> {
    let run = common::aapt2(&["dump", "resources"], apk).unwrap().expect_success("aapt2 dump resources");
    run.stdout.lines().filter(|line| !line.starts_with("Binary APK")).map(str::to_owned).collect()
}

#[test]
fn resources_compile_exactly_like_aapt2() {
    let (Some(aapt2), Some(android_jar)) = (common::tool("aapt2"), common::android_jar()) else { return };
    let dir = tempfile::tempdir().unwrap();
    for (path, contents) in sources() {
        let path = dir.path().join("res").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    std::fs::write(dir.path().join("AndroidManifest.xml"), MANIFEST).unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(&aapt2).args(args).current_dir(dir.path()).output().unwrap();
        assert!(output.status.success(), "aapt2 {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    };
    run(&["compile", "--dir", "res", "-o", "res.zip"]);
    run(&[
        "link",
        "-I",
        android_jar.to_str().unwrap(),
        "--manifest",
        "AndroidManifest.xml",
        "-o",
        "aapt2.apk",
        "res.zip",
    ]);

    let ours = dir.path().join("ours.apk");
    build_ours(&ours);
    let expected = dump(&dir.path().join("aapt2.apk"));
    assert!(expected.iter().any(|line| line.contains("string/app_name")), "empty aapt2 dump");
    let actual = dump(&ours);
    let differences: Vec<String> = expected
        .iter()
        .zip(&actual)
        .filter(|(expected, actual)| expected != actual)
        .map(|(expected, actual)| format!("aapt2: {expected}\nours:  {actual}"))
        .collect();
    assert!(
        differences.is_empty() && expected.len() == actual.len(),
        "tables differ ({} vs {} lines):\n{}\n\naapt2:\n{}\n\nours:\n{}",
        expected.len(),
        actual.len(),
        differences.join("\n"),
        expected.join("\n"),
        actual.join("\n")
    );
}
