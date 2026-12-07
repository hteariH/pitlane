//! Creates sample mod downloads (zip, 7z, rar, a folder, an unsafe zip) for manual testing.
//! Pair it with the fake_ac example: the archives update and extend its content.
//! Usage: cargo run --manifest-path src-tauri/Cargo.toml --example fake_mods --features dev-tools -- <dir>

fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: fake_mods <target dir>");
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).expect("cannot create the target folder");
    let created =
        pitlane_lib::fake_ac::mods::sample_downloads(dir).expect("cannot create sample mods");
    for path in created {
        println!("{}", path.display());
    }
}
