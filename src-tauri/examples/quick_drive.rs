//! Runs one Quick Drive session end to end against a (fake) AC install.
//! Usage: PITLANE_AC_DOCS=<dir> PITLANE_SKIP_STEAM=1 \
//!   cargo run --manifest-path src-tauri/Cargo.toml --example quick_drive --features dev-tools -- <ac root> <work dir>

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args
        .next()
        .expect("usage: quick_drive <ac root> <work dir>");
    let work = args
        .next()
        .expect("usage: quick_drive <ac root> <work dir>");
    match pitlane_lib::dev::quick_drive(std::path::Path::new(&root), std::path::Path::new(&work)) {
        Ok(report) => println!("{report}"),
        Err(e) => {
            eprintln!("quick drive failed: {e}");
            std::process::exit(1);
        }
    }
}
