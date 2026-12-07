# Changelog

All notable changes to Pitlane are documented in this file.

## [0.1.0] - 2026-12-06

Initial public release of **Pitlane** — a Windows launcher and content manager for Assetto Corsa.

### Highlights

- **First-run setup & localization**: Automatic Steam / Assetto Corsa folder detection, welcoming first-run onboarding with inline language and theme selection, full **English** and **Ukrainian** UI, dark & light themes, and a `Ctrl+K` command palette.
- **Library & fast indexing**: Parallel, incremental content indexer with downscaled JPEG/PNG thumbnails (`thumb://`), tolerant parsing of real-world mod `ui_*.json`, search, multi-facet filters, favourites, custom user tags, folder reveal, and live filesystem watching. Per-item panic isolation prevents a single broken mod from crashing the scanner.
- **Quick Drive**: Car/skin/track/layout pickers, Practice / Hotlap / Race / Track Day / Drift modes, weather/time/temperature/grip controls, assist presets (Pro / Default / Easy / Custom), backup-before-write `race.ini` & `assists.ini`, Steam launch supervision, `race_out.json` session results & lap history, and `log.txt` crash tails.
- **Safe Mod Manager**: Drag-and-drop and file-picker installation for `.zip`, `.7z`, `.rar`, and unpacked folders with archive safety checks (path traversal, Windows reserved names, zip-bomb size/count caps, executable flagging), conflict preview (Replace / Keep / Skip), automatic backups of replaced mods, enable/disable toggle, and Recycle Bin uninstall (original Kunos content is strictly protected).
- **Online Server Browser**: Official Kunos lobby (with disposable offline cache and custom lobby URL setting), Add-by-IP, parallel UDP ping sweep, live `/INFO` / `/JSON` / `/api/details` inspection, filters, missing-content detection with safe external download links, live CSP version checks, and one-click `[REMOTE]` server join.
- **Custom Shaders Patch (CSP) Management**: Version/build detection from `extension/config/data_manifest.ini`, automatic online version listing and streaming download/install from `acstuff.club/patch/` (with live progress and cancel) plus local `.zip` install/update (root, wrapper-folder, and JSGME layouts), automatic reusable rollback snapshots, one-click rollback, enable/disable toggle (including externally disabled `dwrite.dll.disabled`), and inline Online actions — without touching user configs in `Documents\Assetto Corsa\cfg\extension`.
- **Backup & Diagnostics**: Versioned JSON export/import of `user.db` (settings, favourites, user tags, saved servers, session history), GitHub Releases update check, and one-click links to logs and backups folders.
- **Windows Packaging**: Per-user NSIS installer (English & Ukrainian, never requiring admin elevation) and MSI installer, explicit Content Security Policy, and automated Windows CI & tag-triggered release workflows.
