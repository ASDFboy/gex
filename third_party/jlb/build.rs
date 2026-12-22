// 1. Builds the shared graphics core (native/gfx, the same C code jlb-c uses), so both
//    interpreters draw exactly the same pixels.
// 2. On Windows, gives jlb.exe the JLB logo (windows/jlb.ico) as its icon, which is
//    also the icon .jlb files get once windows\install.bat has set them up. That needs
//    a resource compiler: windres (MinGW) or rc.exe (Visual Studio). Without one,
//    jlb.exe is built with the default icon and everything else still works.
// 3. For a browser, a second copy of the code that runs statements and expressions, made
//    from src/interp.rs, that can stop anywhere and go on later (see src/tasks.rs).

use std::path::PathBuf;
use std::process::Command;

fn main() {
    tasks();
    println!("cargo:rerun-if-changed=native/gfx");
    println!("cargo:rerun-if-changed=windows/jlb.ico");
    println!("cargo:rerun-if-changed=build.rs");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    // The web has no C library to build the graphics core with (graphics_stub.rs stands in).
    // Nor do phones need it: a game engine embedding jlb draws its own way.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") && os != "android" && os != "ios" {
        graphics(&os);
    }
    if os == "windows" {
        icon();
    }
}

/// The functions of src/interp.rs that run a program's own code, so a WAIT can be inside them.
const PAUSABLE: &[&str] = &[
    "exec_typed", "exec_global", "exec_global_in", "exec_block", "exec_stmt", "loop_body", "exec_kind", "loop_num", "for_to", "loop_entries", "for_in",
    "share_slot", "lvalue_slot", "assign", "assign_entry", "undefine", "eval", "truth_of", "binary", "call", "start", "call_args", "call_func", "enter_call",
    "bind_inputs", "run_call", "action", "run_module", "do_import", "do_load",
];

/// Writes OUT_DIR/pausable.rs: each PAUSABLE function as `async fn <name>_t`, awaiting the
/// others where it called them.
fn tasks() {
    println!("cargo:rerun-if-changed=src/interp.rs");
    let wanted = std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") || std::env::var_os("CARGO_FEATURE_INLINE_TASKS").is_some();
    if !wanted {
        return;
    }
    let src = std::fs::read_to_string("src/interp.rs").expect("src/interp.rs").replace("\r\n", "\n");
    let mut out = String::from("impl Interp {\n");
    for name in PAUSABLE {
        let at = ["    fn ", "    pub fn ", "    pub(crate) fn "]
            .iter()
            .find_map(|head| src.find(&format!("\n{}{}(", head, name)).map(|i| i + 1 + head.len()))
            .unwrap_or_else(|| panic!("src/interp.rs has no fn {}", name));
        let end = at + src[at..].find("\n    }\n").expect("the function's end") + 7;
        let (head, body) = src[at..end].split_once('(').unwrap();
        out.push_str(&format!("    pub(crate) async fn {}_t({}", head, awaiting(body)));
    }
    out.push_str("}\n");
    let to = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("pausable.rs");
    std::fs::write(to, out).expect("pausable.rs");
}

/// `self.eval(x)` becomes `Box::pin(self.eval_t(x)).await`, and so on (also inside x).
fn awaiting(code: &str) -> String {
    let code = code
        .replace("self.tick()", "self.tick_t().await")
        .replace("builtins::call(self, name, v)", "self.builtin_t(name, v).await")
        .replace("self.call_body(&func, &decl, vals)", "self.call_body_t(&func, &decl, vals).await");
    let mut out = String::new();
    let mut rest = code.as_str();
    'code: while let Some(i) = rest.find("self.") {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        for name in PAUSABLE {
            let call = format!("self.{}(", name);
            let Some(inside) = rest.strip_prefix(&call) else { continue };
            let mut depth = 1;
            let end = inside
                .find(|c| {
                    depth += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    depth == 0
                })
                .expect("a call's end");
            out.push_str(&format!("Box::pin(self.{}_t({})).await", name, awaiting(&inside[..end])));
            rest = &inside[end + 1..];
            continue 'code;
        }
        out.push_str("self.");
        rest = &rest[5..];
    }
    out.push_str(rest);
    out
}

fn graphics(os: &str) {
    let mut b = cc::Build::new();
    b.file("native/gfx/gfx.c").file("native/gfx/gfx_window.c").std("c11").warnings(false).opt_level(2);
    if os == "windows" {
        b.define("_WIN32_WINNT", "0x0601");
    } else {
        b.define("_DEFAULT_SOURCE", None).define("_POSIX_C_SOURCE", "200809L");
    }
    b.compile("jlbgfx");
    let libs: &[&str] = match os {
        "windows" => &["gdi32", "user32", "winmm"],
        "linux" | "freebsd" | "openbsd" | "netbsd" => &["dl", "pthread", "m"],
        _ => &["m"],
    };
    for lib in libs {
        println!("cargo:rustc-link-lib={}", lib);
    }
}

fn icon() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let ico = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).join("windows").join("jlb.ico");
    let rc = out.join("jlb.rc");
    // Resource scripts want forward slashes (or doubled backslashes).
    let ico_path = ico.to_string_lossy().replace('\\', "/");
    if std::fs::write(&rc, format!("1 ICON \"{}\"\n", ico_path)).is_err() {
        return;
    }

    if target.contains("msvc") {
        let res = out.join("jlb.res");
        let ok = Command::new("rc.exe").arg("/nologo").arg("/fo").arg(&res).arg(&rc).status().map(|s| s.success()).unwrap_or(false);
        if ok {
            println!("cargo:rustc-link-arg-bins={}", res.display());
        } else {
            println!("cargo:warning=rc.exe wasn't found, so jlb.exe gets the default icon");
        }
        return;
    }

    let obj = out.join("jlb-icon.o");
    let tools = ["x86_64-w64-mingw32-windres", "windres"];
    let ok = tools.iter().any(|tool| {
        Command::new(tool)
            .args(["-O", "coff", "-i"])
            .arg(&rc)
            .arg("-o")
            .arg(&obj)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    });
    if ok {
        println!("cargo:rustc-link-arg-bins={}", obj.display());
    } else {
        println!("cargo:warning=windres wasn't found, so jlb.exe gets the default icon");
    }
}
