//! Packs a project folder into a .gexpack: `pack <project folder> <out file>` (tests, CI).
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::Path::new(&a[0]);
    let cfg = std::fs::read_to_string(dir.join(gex_core::project::PROJECT_FILE)).unwrap();
    std::fs::write(&a[1], gex_player::pack::pack(dir, &cfg).unwrap()).unwrap();
}
