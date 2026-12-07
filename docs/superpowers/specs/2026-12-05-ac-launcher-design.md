# AC Launcher — design spec

- Date: 2026-12-05
- Status: draft, awaiting review
- Working name: **Pitlane** (placeholder — final name is an open question; must not use "Content Manager" or acstuff branding)

## 1. Goal

A public, open-source replacement for Assetto Corsa Content Manager (CM, gro-ove/actools) with a modern,
convenient UI. Written from scratch; actools (MS-PL) is used only as a reference for file formats and
game behaviour. Nothing from CM's closed `AcManager.Internal` library or private acstuff API is used.

### MVP scope

1. **Content library** — cars, skins, tracks: previews, search, filters, tags, favourites.
2. **Quick Drive** — pick car / skin / track / layout / mode / conditions, launch the game, show results.
3. **Online** — Kunos lobby server browser, filters, ping, favourites, missing-content check, join.
4. **Mod installation** — drag-and-drop archives/folders, type detection, conflicts, enable/disable, delete.
5. **CSP management** — detect version, install / update / rollback / enable-disable (see §8 open question on permission).

### Non-goals for MVP

Custom showroom / 3D preview, livery and weather editors, content repair, career/championships,
server presets, AC settings editor, live timing integrations (RSR, SRS, WSS), track map generator.

### Product constraints

- Windows only (same as the game). AC v1.16.x, 64-bit.
- Public release from day one: GitHub releases, auto-update, UI in **English and Ukrainian** (no Russian).
- Error log to file; telemetry/crash reports only with explicit opt-in.
- Must coexist safely with an installed original CM.

## 2. Architecture

Tauri 2. Thick Rust core, React is a pure view layer.

```
React UI (TypeScript, Vite, Tailwind, TanStack Query + Router, Zustand, i18next)
   │  typed Tauri commands + events (tauri-specta generates TS bindings)
Rust core (workspace crates)
 ├─ ac_paths   — locate game (Steam registry, libraryfolders.vdf, manual), Documents\Assetto Corsa
 ├─ content    — scan cars/skins/tracks (ui_car.json, ui_skin.json, ui_track.json, previews),
 │               SQLite index, thumbnail cache, file watcher (M3)
 ├─ launcher   — race.ini generation, Steam check + steam_appid.txt, start/track acs.exe, parse results
 ├─ online     — Kunos lobby, parallel server queries (/INFO, /JSON|guid, /api/details), UDP ping,
 │               content/CSP requirement check, join
 ├─ installer  — unpack zip/7z/rar to temp, detect content type, conflicts, enable/disable (quarantine
 │               folder), uninstall
 ├─ csp        — detect installed version, install/update from official zip, snapshot + rollback
 └─ app        — Tauri commands, settings, user DB, background task manager, logging
```

Background work (indexing, unpacking, downloads, server polling) runs as tasks reporting progress via
Tauri events to a global status bar.

Implementation (M3): the installer unpacks zip (`zip`), 7z (`sevenz-rust2`) and rar (`unrar-ng`, UnRAR licence) archives or copies dropped folders to `%LOCALAPPDATA%\Pitlane\tmp\job-<n>`, detects cars, tracks, skins and weather, previews conflicts (name, version, author, newest file; default Replace when newer, else Keep) and installs cars → tracks → weather → skins after probing write access. Replaced content goes to `%APPDATA%\Pitlane\backups\mods\<UTC timestamp>\<kind>\<id>`; disabled cars and tracks move to `<AC root>\_pitlane_disabled\`; uninstall moves to the Recycle Bin. Kunos content is never changed: it cannot be replaced by an install (the conflict defaults to Keep and Replace is refused with `kunosProtected`), disabled or deleted; adding skins to Kunos cars is allowed. One mod job runs at a time; the UI polls its status.

All Tauri commands are `async` and run blocking work via `spawn_blocking`; a single-instance guard prevents two app processes.

### Game launch (reference: actools `AppIdStarter`)

1. Write `Documents\Assetto Corsa\cfg\race.ini` (plus `assists.ini`) from the Quick Drive state.
2. Ensure Steam is running (start it and wait with timeout if not).
3. Ensure `<AC root>\steam_appid.txt` contains `244210`.
4. Start `acs.exe` (or `acs_pro.exe` if present) with the AC root as working directory.
5. Track the process; on exit read `Documents\Assetto Corsa\out\race_out.json` for results, or
   `logs\log.txt` tail on abnormal exit.

Implementation (M2): race.ini and assists.ini are generated from scratch on every launch; the originals are copied once to `%APPDATA%\Pitlane\backups\*.original` (an empty `*.none` marker records that there was no original). Steam is started with `steam.exe -silent` if needed (30 s timeout). Results are read only when `race_out.json` is newer than the launch; the file is never deleted.

Fallback starter: prepare `race.ini` and run the stock `AssettoCorsa.exe`.
Online join uses the same path with the `[REMOTE]` section of `race.ini` filled.

### Online (reference: actools `KunosApiProvider`)

- List: `http://<kunos-lobby>/lobby.ashx/list?guid=<steamid>` — try known lobby hosts in order
  (`93.57.10.21`, `lobby.assettocorsa.net`) with `User-Agent: Assetto Corsa Launcher`, or a
  user-configured `Settings.lobbyUrl` (custom Kunos-compatible host or direct JSON list). Cache the
  last good list in `%LOCALAPPDATA%\Pitlane\lobby_cache.json`.
- Per server: `http://ip:http_port/INFO`, `/JSON|<guid>` (players, free cars), and
  `http://ip:port/api/details` (AC Server Wrapper / AssettoServer extension: content download links,
  CSP requirements; extended port parsed from the ` ℹ<port>` suffix in server name or `cport`).
- Ping via UDP to the server's game port (`200i32.to_le_bytes()` → 3-byte `[200, lo, hi]` reply);
  bounded concurrency (64 in flight).
- Steam id and persona name read from Steam's `loginusers.vdf` (most recent user); no Steamworks dependency in MVP.
- Implementation (M4): saved favourites and manually-added IP:port servers live in `user.db` table
  `online_servers` (migration 5). Join writes `[REMOTE]` (`ACTIVE=1`) into `race.ini` and launches
  through `launcher` + `game_task` without recording into Quick Drive `sessions` history. CSP
  requirements from `/api/details` are shown as a notice; automatic CSP version checks and updates
  arrive in M5.

## 3. UI

Frameless window, narrow left sidebar: **Drive, Library, Online, Mods**, Settings at the bottom.
Dark theme default, light available. Bottom status bar for background tasks.

- **First run wizard (3 steps):** find game → check Steam / CSP / VC++ redist → initial indexing with progress.
- **Drive ("garage"):** car card (big skin preview, skin arrows, click opens picker), track card (map,
  layout), conditions card (mode Practice / Hotlap / Race / Track Day / Drift, time, temperature,
  weather, track grip; Race adds laps, AI count/level, grid position), assist presets
  (Pro / Default / Easy / custom), recent setups (one-click restore), big **Go** button, "in game"
  state, post-session results (laps, best lap) saved to history.
  (M2: AI opponents use the player's car with its other skins; mixed grids later. Driver name is "Player" until a profile setting exists.)
- **Picker overlay (cars / tracks):** search, filter chips (brand, class, tag, favourites,
  mods / Kunos), lazy-loaded grid, details pane (power, weight, skins). Full keyboard control.
- **Library:** same grid with tabs Cars / Tracks / Skins; open folder, delete (to Recycle Bin),
  disable, favourite, tags; sort by name / date added / brand / usage (M1: favourite and open folder; M3: user tags, and delete / disable for mod content — Kunos content cannot be deleted or disabled; the Skins tab and sorting come later).
- **Online:** server table (name, track, cars, players, ping, password, CSP requirement,
  "have all content"); filters (my content only, no password, non-empty, favourites, country), search;
  details pane (players, sessions, free cars, missing content with download links, required CSP with
  "Update" action); Join with free car/skin choice; add server by IP:port.
- **Mods:** drop zone → preview of detected contents and conflicts (replace / keep / skip) → install;
  installed list with enable toggle and uninstall; CSP section (current version/build, local `.zip`
  install/update with automatic rollback snapshots, one-click rollback, enable/disable, external link to
  `acstuff.club/patch`). (M3: zip / 7z / rar archives and folders; unknown items are listed and skipped — marking them manually is not implemented; weather and skins are installed but have no disable / uninstall UI; M5: CSP installed from local `.zip` archives until redistribution permission is clarified.)
- **Ctrl+K palette:** search cars, tracks, servers and commands ("drive last setup",
  "open game folder"); picking a car sets it in Drive.

Localization: all strings via i18next, `en` and `uk` catalogues; language auto-detected from OS, switchable.

## 4. Data

- **Game files are the source of truth.**
- `%LOCALAPPDATA%\Pitlane\index.db` (SQLite) — disposable cache: path, id, name, brand, class, tags, specs,
  mtime, hash of ui json. Rebuilt on corruption or schema change.
- `%APPDATA%\Pitlane\user.db` — user data, never auto-deleted: favourites, user tags, setup history,
  results, assist presets, favourite servers, settings. JSON export/import. Quick Drive history lives in table `sessions` (setup JSON, best lap, summary JSON). User tags live in table `user_tags` (migration 4); tracks are keyed `id/layout`.
- `%LOCALAPPDATA%\Pitlane\thumbs` — downscaled JPEG previews (max side 512 px, quality 85) served via the custom `thumb` URI scheme.
- `%LOCALAPPDATA%\Pitlane\tmp` — staging for mod archives; emptied at startup.
- `%APPDATA%\Pitlane\backups` — copies of any game file before we overwrite it. Mod installs move replaced content to `backups\mods\<timestamp>\<kind>\<id>`; CSP installs/updates save reusable rollback snapshots in `backups\csp\<timestamp>` (`meta.json`, `dwrite.dll`, `extension\`).
- `%APPDATA%\Pitlane\logs` — rotating log files.

Indexing: parallel first pass (rayon), incremental by mtime afterwards, scan on
startup and on demand (Rescan); since M3 a debounced (2 s) watcher on `content\cars`, `content\tracks` and `content\weather` queues a rescan (a content folder that does not exist when watching starts is not watched until the game folder changes or the app restarts; Pitlane's own installs rescan directly). Tolerant JSON parsing (json5, then a
cleanup pass for trailing commas / comments / BOM / non-UTF8). Unparseable items are still listed by
folder id with a ⚠ marker.

## 5. Error handling and edge cases

| Situation | Behaviour |
|---|---|
| Game in `Program Files`, no write access | Probe write; offer a one-off elevated helper (UAC) for that operation. The app itself never runs elevated (M3: probe + localized explanation and fixes; the elevated helper arrives with M6) |
| Steam not running | Start it, wait with timeout; clear error + Retry |
| `acs.exe` crashes / exits without results | Show tail of `log.txt` with common hints (missing content, CSP version, broken mod) |
| Original CM running | Don't interfere; back up before writing `race.ini` / CSP files; block a second launch while the game runs |
| Kunos lobby down | Try hosts in order; show cached list marked stale; add-by-IP still works |
| Broken / password-protected / unknown-layout archive | Show file tree, let user mark what it is; always unpack to temp, move into game only on success (M3: password-protected archives are rejected with "extract it yourself and drop the folder"; marking unknown items manually is deferred) |
| Mod version conflict | Compare version/date, offer replace / keep; old copy goes to backups |
| CSP install | Snapshot `dwrite.dll`, `extension\` and related files first; one-click rollback; never touch user configs in `Documents\Assetto Corsa\cfg\extension` |
| Panic while scanning content | Resolved in M6: release builds use `panic = "unwind"` and the scanner wraps each car and track in `catch_unwind`, logging the panic and marking that item with `has_problem = true` |

Archive safety: reject path traversal (`..`, absolute paths), cap unpacked size and file count (zip bombs),
flag executables inside mods. M3 limits: 20 GiB and 200 000 files per source; `.exe .dll .bat .cmd .ps1 .vbs .scr` are flagged in the preview.

## 6. Testing

- Rust unit tests on fixtures: a corpus of real malformed `ui_*.json`, archives of varied layouts,
  golden `race.ini` files compared against CM-generated ones.
- Online: mock lobby and mock `/INFO` / `/JSON` / `/api/details` servers.
- UI: Vitest + Playwright against mocked Tauri commands.
- Manual checklist on a real AC install before every release.
- CI: GitHub Actions on `windows-latest` — lint, tests, signed build artifacts.
- Dev-only `dev-tools` feature: `fake_ac` (fake install), `fake_acs` (stand-in for acs.exe), `quick_drive` (backend end-to-end run), `fake_mods` (sample mod downloads), `fake_online` (mock lobby + HTTP/UDP AC servers) and `fake_csp` (sample CSP zip archives in root and JSGME layouts); env `PITLANE_AC_DOCS` and `PITLANE_SKIP_STEAM` are honoured only in that feature.

## 7. Milestones

| # | Milestone | Done when |
|---|---|---|
| M0 | Skeleton | Tauri + React app builds in CI, sidebar shell, i18n (en/uk), logging, settings |
| M1 | Paths + library | Game auto-detected, index built, Library grid with search/filters/favourites, thumbnails |
| M2 | Quick Drive | Garage screen, pickers, race.ini, launch, results, history, Ctrl+K |
| M3 | Mods | Drag-and-drop install with detection and conflicts, enable/disable, uninstall, backups |
| M4 | Online | Lobby list, server details, ping, filters, missing-content check, join |
| M5 | CSP | Detect, install/update from official zip, rollback, CSP checks in Online |
| M6 | Release | First-run wizard polish, auto-updater, code-signed installer, README, v0.1.0 on GitHub |

## 8. Open questions

1. **Product name** (and icon). Must be distinct from Content Manager.
2. **CSP redistribution permission.** acstuff.club/patch states no license or terms. Before shipping
   automatic CSP download, ask the CSP author. Fallback until then: user downloads the zip from
   acstuff.club/patch, the launcher installs it from the local file.
3. **Kunos lobby hosts.** Verified on 2026-12-06: `93.57.10.21` / `lobby.assettocorsa.net` respond to `User-Agent: Assetto Corsa Launcher` on `/lobby.ashx/list` (returning an upstream Kunos DB error `1064` at the time of probing). M4 defaults to those hosts, caches the last good list, allows a custom lobby URL in Settings, and supports direct Add-by-IP independently of the master lobby.
4. **Code signing certificate** for the installer (cost / provider) — `.github/workflows/release.yml` ships ready-to-enable Authenticode signing via `WINDOWS_CERT_PFX_BASE64` / `WINDOWS_CERT_PASSWORD` secrets and `SHA256SUMS.txt`; supply a certificate before publishing signed public binaries to avoid SmartScreen warnings.
5. **CSP zip layout and version detection** — M5 reads `[VERSION] SHADERS_PATCH` / `SHADERS_PATCH_BUILD` from `extension\config\data_manifest.ini` and supports root, single wrapper folder, and JSGME `mods\Shaders Light Patch\` archive layouts; confirm against real 0.2.11 / 0.3.1 archives on a real install (manual checklist).
6. **STARTING_POSITION** is written 1-based; confirm against a real install (manual checklist).
7. **Drift, outlines and race_out.json** — confirm on a real install (manual checklist): `DRIFT_MODE=0` with
   session `TYPE=6` starts a Drift session; track outline thumbnails (RGBA PNG, white line on transparent
   background) render transparently over the track preview; a real `race_out.json` (nulls, `raceResult`) parses.
8. **Mod archive layouts** — check the detection rules against real downloads (car packs, track packs with extension folders, skin packs, weather packs) on a real install (manual checklist).
9. **Write-protected installs** — confirm the `notWritable` message on an install under `C:\Program Files (x86)\Steam` (manual checklist).
