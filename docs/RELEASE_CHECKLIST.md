# Pitlane Release Checklist (Real Assetto Corsa Install)

Run this manual verification checklist on a real Windows 10/11 machine with Assetto Corsa installed before publishing a tagged release.

## 1. Installer & First Run
- [ ] Run the NSIS per-user installer (`Pitlane_*_x64-setup.exe`) on a standard (non-admin) Windows user account — confirm no UAC elevation prompt is required.
- [ ] Verify both **English** and **Ukrainian** installer language options render cleanly.
- [ ] Launch Pitlane with a fresh `%APPDATA%\Pitlane` and `%LOCALAPPDATA%\Pitlane`:
  - [ ] Confirm Assetto Corsa auto-detection finds the Steam install (including secondary Steam libraries).
  - [ ] Switch Language (`English` / `Українська`) and Theme (`Dark` / `Light`) on the first-run screen and verify persistence.
  - [ ] Confirm thumbnails load cleanly under the production Content Security Policy (`thumb://` / `http://thumb.localhost/`).

## 2. Library & Quick Drive
- [ ] Verify full content scan completes without errors; inspect a multi-layout track and confirm track outline thumbnails render transparently over the track preview.
- [ ] Launch **Practice**, **Hotlap**, **Race** (confirm 1-based `STARTING_POSITION` matches the selected grid slot), **Track Day**, and **Drift** (`DRIFT_MODE=0`, session `TYPE=6`).
- [ ] Complete at least one timed lap and confirm real `race_out.json` parses into session results and recent setups history.
- [ ] Verify backups of original `race.ini` / `assists.ini` exist in `%APPDATA%\Pitlane\backups`.

## 3. Mods & Write Protection
- [ ] Drop real `.zip`, `.7z`, `.rar`, and unpacked folder mods (car pack, track pack with `extension/`, skin pack, weather pack) onto the Mods page and verify detection, conflict Replace/Keep/Skip, backup creation, disable/enable, and Recycle Bin uninstall.
- [ ] Confirm original Kunos content cannot be disabled, replaced, or deleted.
- [ ] On an Assetto Corsa install under a write-protected `C:\Program Files (x86)\Steam` folder, confirm the localized `notWritable` explanation appears clearly without crashing.

## 4. Online & Custom Shaders Patch (CSP)
- [ ] Install a real CSP `0.2.11` and/or `0.3.1` `.zip` archive from Mods → Custom Shaders Patch; confirm version/build detection from `extension\config\data_manifest.ini`.
- [ ] Toggle CSP off and back on; roll back to a previous CSP snapshot and to the stock snapshot; confirm `Documents\Assetto Corsa\cfg\extension` is untouched.
- [ ] Browse Online servers (or add a known server by IP:port), verify UDP ping, missing-content detection, live CSP requirement status, and joining a server.

## 5. Backup, Diagnostics & Release Artifacts
- [ ] Export user data (`Settings → Backup & restore → Export data…`), reset `user.db`, and re-import the JSON backup; confirm settings, favourites, tags, saved servers, and history are restored.
- [ ] Click **Open logs folder**, **Open backups folder**, and **Check for updates** in Settings.
- [ ] Verify `SHA256SUMS.txt` matches the published `.exe` / `.msi` installers and, if code-signing secrets (`WINDOWS_CERT_PFX_BASE64`, `WINDOWS_CERT_PASSWORD`) are configured, verify Authenticode signatures with `signtool verify /pa`.
