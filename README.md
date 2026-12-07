# Pitlane

**English** · [Українська](README.uk.md)

A fast, open-source Windows launcher and content manager for **Assetto Corsa**.

> Not affiliated with Kunos Simulazioni, Steam / Valve, Custom Shaders Patch, or the authors of Content Manager.

## Features

- **Quick Drive** — Car, skin, track & layout pickers, Practice / Hotlap / Race / Track Day / Drift modes, weather/time/temperature/grip controls, assist presets (Pro / Default / Easy / Custom), recent setups, live session results (`race_out.json`), and crash log tails (`log.txt`).
- **Library** — Fast parallel & incremental indexing with thumbnails, tolerant parsing of real-world mod `ui_*.json`, per-item panic isolation, search, multi-facet filters, favourites, custom tags, folder reveal, and live content watching.
- **Safe Mod Manager** — Drag-and-drop or file-picker installs for `.zip`, `.7z`, `.rar`, and folders with zip-slip / zip-bomb / executable safety checks, conflict preview (Replace / Keep / Skip), automatic backups of replaced mods, enable/disable toggle, and Recycle Bin uninstall. Original Kunos content is protected.
- **Custom Shaders Patch (CSP)** — Automatic version/build detection, one-click online download & install from the public `acstuff.club/patch/` version catalog (with live progress and cancellation) plus local `.zip` install/update (root, wrapper, and JSGME layouts), automatic reusable rollback snapshots, one-click rollback, and enable/disable — never touching `Documents\Assetto Corsa\cfg\extension`.
- **Online Server Browser** — Official Kunos lobby (with offline cache and custom lobby URL support), Add-by-IP, parallel UDP ping, live `/INFO` / `/JSON` / `/api/details` inspection, missing-content & CSP requirement checks, and direct `[REMOTE]` join.
- **User Data & UX** — English and Ukrainian (`en` / `uk`) UI, dark & light themes, `Ctrl+K` command palette, JSON backup export/import for `user.db`, GitHub Releases update check, and zero admin elevation required.

## Safety Guarantees

- **Never runs elevated** (including the per-user NSIS installer).
- **Never permanently deletes user files** — uninstalls go to the Windows Recycle Bin, and replaced files/mods/CSP versions are backed up under `%APPDATA%\Pitlane\backups`.
- **Game files remain the source of truth** — `%LOCALAPPDATA%\Pitlane` holds only disposable caches (`index.db`, `thumbs`, `tmp`, `lobby_cache.json`).

## Installation

Download the latest Windows installer (`Pitlane_*_x64-setup.exe` or `.msi`) from GitHub Releases and verify against `SHA256SUMS.txt`.

Requirements: Windows 10/11 (64-bit) with WebView2 (pre-installed on Windows 11 and modern Windows 10; downloaded automatically by the installer if absent) and Steam + Assetto Corsa.

## Development

Requirements: Windows 10/11, Node.js 26 LTS, Rust stable, Visual Studio Build Tools 2022 (C++), WebView2.

```powershell
npm install
npm run tauri dev      # run the app in development mode
npm run typecheck      # TypeScript check
npm test               # frontend unit & UI tests (Vitest)
cargo test --manifest-path src-tauri/Cargo.toml   # backend tests; also regenerates src/bindings.ts
```

### Testing Without Assetto Corsa (`dev-tools`)

Create a fake Assetto Corsa installation and select it in **Settings → Game folder → Browse…**:

```powershell
cargo run --manifest-path src-tauri/Cargo.toml --example fake_ac --features dev-tools -- "$env:TEMP\pitlane-fake-ac"
```

Try a Quick Drive launch end to end with the stand-in executable:

```powershell
cargo build --manifest-path src-tauri/Cargo.toml --example fake_acs --features dev-tools
Copy-Item src-tauri\target\debug\examples\fake_acs.exe "$env:TEMP\pitlane-fake-ac\acs.exe"
$env:PITLANE_AC_DOCS = "$env:TEMP\pitlane-docs"
$env:PITLANE_SKIP_STEAM = "1"
cargo run --manifest-path src-tauri/Cargo.toml --example quick_drive --features dev-tools -- "$env:TEMP\pitlane-fake-ac" "$env:TEMP\pitlane-work"
```

Generate sample mod downloads (`.zip`, `.7z`, `.rar`, folder, and an unsafe zip) to drop onto the **Mods** page:

```powershell
cargo run --manifest-path src-tauri/Cargo.toml --example fake_mods --features dev-tools -- "$env:TEMP\pitlane-fake-mods"
```

Run a local mock Kunos lobby + HTTP (`/INFO`, `/JSON`, `/api/details`) + UDP ping server for **Online**:

```powershell
cargo run --manifest-path src-tauri/Cargo.toml --example fake_online --features dev-tools
```

Then set **Settings → Online → Custom lobby URL** to `http://127.0.0.1:18080` (or add `127.0.0.1:18081` by IP).

Generate sample Custom Shaders Patch `.zip` archives (root layout and JSGME layout):

```powershell
cargo run --manifest-path src-tauri/Cargo.toml --example fake_csp --features dev-tools -- "$env:TEMP\pitlane-fake-csp"
```

Then choose one of the zips in **Mods → Custom Shaders Patch → Install / update from zip…**.

### Notes for Contributors

- `src/bindings.ts` is generated from Rust by `tauri-specta` — never edit it by hand; run `cargo test` and commit the updated file.
- UI languages are **English** and **Ukrainian** (`src/i18n/en.json` and `src/i18n/uk.json` — keep the key sets identical; enforced by `src/i18n/i18n.test.ts`).
- Before tagging a release, run through [docs/RELEASE_CHECKLIST.md](docs/RELEASE_CHECKLIST.md).
- See [docs/superpowers/specs/2026-12-05-ac-launcher-design.md](docs/superpowers/specs/2026-12-05-ac-launcher-design.md) for the architecture and milestone specs.

## License

Licensed under the [GNU General Public License v3.0 or later (GPL-3.0-or-later)](LICENSE), with an [Additional Permission under GPLv3 Section 7 for UnRAR](LICENSE-EXCEPTIONS.md). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for third-party notices (including the UnRAR license for `.rar` extraction via `unrar-ng`).
