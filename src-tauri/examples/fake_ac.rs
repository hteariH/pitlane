//! Creates a fake Assetto Corsa installation for manual testing.
//! Usage: cargo run --manifest-path src-tauri/Cargo.toml --example fake_ac --features dev-tools -- <dir>

fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: fake_ac <target dir>");
    let ac = pitlane_lib::fake_ac::FakeAc::sample(std::path::Path::new(&dir))
        .expect("cannot create fake AC");
    println!("Fake Assetto Corsa created at {}", ac.root.display());
}
