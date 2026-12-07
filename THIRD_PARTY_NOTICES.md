# Third-Party Notices

Pitlane is licensed under the GNU General Public License v3.0 or later (`GPL-3.0-or-later`; see `LICENSE`), with an explicit Section 7 Additional Permission for linking with UnRAR (see `LICENSE-EXCEPTIONS.md`). It builds on open-source software and libraries, including:

## UnRAR (`unrar-ng`)

RAR archive extraction uses the UnRAR source code by Alexander Roshal via the `unrar-ng` Rust crate.
Per the UnRAR license:

- The UnRAR source code may be used in any software to handle RAR archives without limitations free of charge,
  **provided that it is not used to re-create the RAR compression algorithm**, which is proprietary.
- Pitlane uses `unrar-ng` strictly for read-only extraction of user-supplied `.rar` mod archives.

## Key Open-Source Frameworks & Crates

- **Tauri 2** (Apache-2.0 / MIT) — desktop application shell and WebView2 bridge
- **React**, **TanStack Query**, **TanStack Router**, **Tailwind CSS**, **i18next**, **Lucide** (MIT / ISC)
- **SQLite** via `rusqlite` (MIT / Public Domain)
- **Rayon**, **Serde**, **Reqwest**, **Tokio**, **zip**, **sevenz-rust2**, **image**, **trash** (MIT / Apache-2.0)

## Trademarks & Independence

Pitlane is an independent open-source project and is not affiliated with Kunos Simulazioni, Steam / Valve,
Custom Shaders Patch, or the authors of Content Manager.
