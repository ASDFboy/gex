//! Compiles real-world manifests with both this crate and aapt2 and requires
//! identical binary XML, as seen by `aapt2 dump xmltree`.

mod common;

use std::io::Write;
use std::path::Path;
use std::process::Command;

use apk::Apk;
use apk::res::ResourceTable;
use apk::xml::Document;

/// Attributes aapt2's linker adds on its own.
const LINKER_ATTRIBUTES: [&str; 4] =
    ["compileSdkVersion(", "compileSdkVersionCodename(", "platformBuildVersionCode=", "platformBuildVersionName="];

const NAMESPACES: &str =
    r#"xmlns:android="http://schemas.android.com/apk/res/android" xmlns:tools="http://schemas.android.com/tools""#;

/// `(name, <manifest> attributes and children)`.
const MANIFESTS: &[(&str, &str)] = &[
    (
        "native game",
        r##"package="com.example.game" android:versionCode="42" android:versionName="1.2.3" android:installLocation="preferExternal">
  <uses-sdk android:minSdkVersion="24" android:targetSdkVersion="35" android:maxSdkVersion="36" tools:overrideLibrary="x.y"/>
  <uses-feature android:glEsVersion="0x00030002" android:required="true"/>
  <uses-feature android:name="android.hardware.vulkan.level" android:version="1" android:required="false"/>
  <uses-permission android:name="android.permission.INTERNET"/>
  <uses-permission-sdk-23 android:name="android.permission.READ_EXTERNAL_STORAGE" android:maxSdkVersion="32"/>
  <application android:label="@string/app_name" android:hasCode="false" android:isGame="true" android:appCategory="game"
      android:extractNativeLibs="false" android:largeHeap="true" android:icon="@drawable/icon" android:roundIcon="@mipmap/round">
    <meta-data android:name="com.example.APP_ID" android:value="123456"/>
    <meta-data android:name="scale" android:value="1.5"/>
    <meta-data android:name="enabled" android:value="true"/>
    <meta-data android:name="tint" android:value="#ff00ff00"/>
    <meta-data android:name="paths" android:resource="@xml/paths"/>
    <activity android:name="android.app.NativeActivity" android:exported="true" android:screenOrientation="sensorLandscape"
        android:configChanges="orientation|keyboardHidden|screenSize|smallestScreenSize|density|keyboard|layoutDirection|uiMode"
        android:launchMode="singleTask" android:resizeableActivity="false" android:theme="@android:style/Theme.NoTitleBar.Fullscreen"
        android:windowSoftInputMode="stateHidden|adjustResize" android:maxAspectRatio="2.4" android:colorMode="wideColorGamut">
      <meta-data android:name="android.app.lib_name" android:value="game"/>
      <intent-filter><action android:name="android.intent.action.MAIN"/><category android:name="android.intent.category.LAUNCHER"/></intent-filter>
    </activity>
  </application>"##,
    ),
    (
        "deep links",
        r##"package="com.example.links" android:versionCode="1" android:versionName="1.0">
  <uses-sdk android:minSdkVersion="23" android:targetSdkVersion="35"/>
  <application android:label="Links">
    <activity android:name=".MainActivity" android:exported="true" android:launchMode="singleTop">
      <intent-filter android:autoVerify="true" android:priority="5">
        <action android:name="android.intent.action.VIEW"/>
        <category android:name="android.intent.category.DEFAULT"/>
        <category android:name="android.intent.category.BROWSABLE"/>
        <data android:scheme="https" android:host="example.com" android:pathPrefix="/shop"/>
        <data android:scheme="https" android:host="*.example.com" android:pathPattern=".*"/>
        <data android:scheme="https" android:host="example.org" android:pathAdvancedPattern="/a(b|c)*d"/>
        <data android:scheme="https" android:host="example.net" android:pathSuffix=".html" android:port="8443"/>
        <data android:mimeType="image/*"/>
      </intent-filter>
    </activity>
  </application>"##,
    ),
    (
        "services, receivers, and providers",
        r##"package="com.example.svc" android:versionCode="3" android:versionName="3">
  <uses-sdk android:minSdkVersion="26" android:targetSdkVersion="34"/>
  <application android:label="Svc" android:name=".App">
    <service android:name=".Player" android:exported="false" android:foregroundServiceType="mediaPlayback|location" android:process=":player"/>
    <receiver android:name=".Boot" android:exported="true" android:permission="android.permission.RECEIVE_BOOT_COMPLETED">
      <intent-filter android:priority="100"><action android:name="android.intent.action.BOOT_COMPLETED"/></intent-filter>
    </receiver>
    <provider android:name=".Files" android:authorities="com.example.svc.files;com.example.svc.more" android:exported="false" android:grantUriPermissions="true">
      <meta-data android:name="android.support.FILE_PROVIDER_PATHS" android:resource="@xml/paths"/>
    </provider>
  </application>"##,
    ),
    (
        "tools attributes",
        r##"package="com.example.tools" android:versionCode="1" tools:ignore="MissingVersion">
  <uses-sdk android:minSdkVersion="21" tools:targetApi="31"/>
  <application android:label="T" tools:replace="android:label" android:supportsRtl="false">
    <activity android:name=".A" tools:node="replace" android:exported="true"/>
  </application>"##,
    ),
    (
        "queries",
        r##"package="com.example.q" android:versionCode="1">
  <uses-sdk android:minSdkVersion="30" android:targetSdkVersion="35"/>
  <queries>
    <package android:name="com.android.vending"/>
    <intent><action android:name="android.intent.action.SEND"/><data android:mimeType="text/plain"/></intent>
    <provider android:authorities="com.example.other.provider"/>
  </queries>
  <application android:label="Q"/>"##,
    ),
    (
        "numbers and flags",
        r##"package="com.example.n" android:versionCode="2147483647" android:versionName="1">
  <uses-sdk android:minSdkVersion="9" android:targetSdkVersion="36"/>
  <application android:label="N" android:debuggable="true" android:usesCleartextTraffic="true">
    <activity android:name=".A" android:exported="false" android:noHistory="true" android:supportsPictureInPicture="true"
        android:documentLaunchMode="intoExisting" android:taskAffinity="com.example.task" android:screenOrientation="userPortrait"
        android:configChanges="fontScale|fontWeightAdjustment|grammaticalGender|locale|mcc|mnc|touchscreen|navigation"/>
  </application>"##,
    ),
    (
        "libraries and profileable",
        r##"package="com.example.lib" android:versionCode="1">
  <uses-sdk android:minSdkVersion="31" android:targetSdkVersion="35"/>
  <application android:label="L">
    <uses-library android:name="org.apache.http.legacy" android:required="false"/>
    <uses-native-library android:name="libOpenCL.so" android:required="false"/>
    <profileable android:shell="true"/>
  </application>"##,
    ),
];

/// Resources the manifests reference.
fn write_resources(res: &Path) {
    for dir in ["values", "drawable", "mipmap", "xml"] {
        std::fs::create_dir_all(res.join(dir)).unwrap();
    }
    std::fs::write(res.join("values/strings.xml"), r#"<resources><string name="app_name">Game</string></resources>"#)
        .unwrap();
    std::fs::write(res.join("drawable/icon.png"), common::PNG).unwrap();
    std::fs::write(res.join("mipmap/round.png"), common::PNG).unwrap();
    std::fs::write(res.join("xml/paths.xml"), r#"<paths><files-path name="f" path="."/></paths>"#).unwrap();
}

/// `aapt2 dump xmltree` without line numbers and linker-added attributes.
fn xmltree(apk: &Path) -> Vec<String> {
    let run = common::aapt2(&["dump", "xmltree", "--file", "AndroidManifest.xml"], apk).unwrap();
    let dump = run.expect_success("aapt2 dump xmltree").stdout;
    dump.lines()
        .filter(|line| !LINKER_ATTRIBUTES.iter().any(|attribute| line.contains(attribute)))
        .map(|line| line.split(" (line=").next().unwrap_or(line).to_owned())
        .collect()
}

#[test]
fn manifests_compile_exactly_like_aapt2() {
    let (Some(aapt2), Some(android_jar)) = (common::tool("aapt2"), common::android_jar()) else { return };
    let dir = tempfile::tempdir().unwrap();
    write_resources(&dir.path().join("res"));
    let aapt2 = |args: &[&str]| {
        let output = Command::new(&aapt2).args(args).current_dir(dir.path()).output().unwrap();
        assert!(output.status.success(), "aapt2 {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    };
    aapt2(&["compile", "--dir", "res", "-o", "res.zip"]);

    for (name, body) in MANIFESTS {
        let text = format!("<manifest {NAMESPACES} {body}\n</manifest>");
        std::fs::write(dir.path().join("AndroidManifest.xml"), &text).unwrap();
        aapt2(&[
            "link",
            "-I",
            android_jar.to_str().unwrap(),
            "--manifest",
            "AndroidManifest.xml",
            "-o",
            "linked.apk",
            "res.zip",
        ]);
        let linked = dir.path().join("linked.apk");

        // Compile the same text against the resource IDs aapt2 assigned.
        let table_bytes = Apk::open(&linked).unwrap().read("resources.arsc").unwrap();
        let table = ResourceTable::parse(&table_bytes).unwrap();
        let ours = Document::parse(&text).unwrap().encode(&table).unwrap();
        let ours_apk = dir.path().join("ours.apk");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&ours_apk).unwrap());
        zip.start_file("AndroidManifest.xml", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(&ours).unwrap();
        zip.finish().unwrap();

        let expected = xmltree(&linked);
        assert!(expected.iter().any(|line| line.contains("E: application")), "{name}: empty aapt2 dump");
        assert_eq!(xmltree(&ours_apk), expected, "{name}: binary XML differs from aapt2's");
    }
}
