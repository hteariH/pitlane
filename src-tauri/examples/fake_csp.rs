//! Generates sample CSP zip archives (root layout and JSGME layout) for manual testing.
//! Pair it with `fake_ac` and `fake_online` to test install, update, disable/enable, rollback,
//! and Online CSP version checks end to end.
//! Usage: cargo run --manifest-path src-tauri/Cargo.toml --example fake_csp --features dev-tools -- <dir>

use std::path::Path;

use pitlane_lib::fake_ac::mods::zip_entries;

fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: fake_csp <target dir>");
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).expect("cannot create the target folder");

    let v0211 = dir.join("csp-0.2.11.zip");
    zip_entries(
        &v0211,
        &[
            ("dwrite.dll", b"fake-csp-dll-0.2.11"),
            (
                "extension/config/data_manifest.ini",
                b"[VERSION]\r\nSHADERS_PATCH=0.2.11\r\nSHADERS_PATCH_BUILD=3462\r\n",
            ),
            ("extension/shaders/sample.fxo", b"shader-0.2.11"),
        ],
    )
    .expect("cannot create csp-0.2.11.zip");

    let v031 = dir.join("csp-0.3.1.zip");
    zip_entries(
        &v031,
        &[
            ("mods/Shaders Light Patch/dwrite.dll", b"fake-csp-dll-0.3.1"),
            (
                "mods/Shaders Light Patch/extension/config/data_manifest.ini",
                b"[VERSION]\r\nSHADERS_PATCH=0.3.1\r\nSHADERS_PATCH_BUILD=4100\r\n",
            ),
            (
                "mods/Shaders Light Patch/extension/shaders/sample.fxo",
                b"shader-0.3.1",
            ),
        ],
    )
    .expect("cannot create csp-0.3.1.zip");

    println!("{}", v0211.display());
    println!("{}", v031.display());
}
