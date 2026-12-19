# Tauri port: plan

**Status: implemented.** Differences from the plan below: the JavaScript scanner is kept, outside the app, as the
reference the tests compare the engine with (`test/helpers/reference`); `history-store.js` takes its three file
operations as a parameter; the confirmation is DriveScope's own TaskDialog so that Cancel is the default.
Results: Setup 1.9 MB (was 103.2 MB), portable 6.9 MB (was 102.9 MB).

Goal: replace Electron with Tauri 2 (WebView2) so the Windows installer drops from about 103 MB to a few MB. The UI,
the `window.driveScope` API and every safety rule stay as they are.

## What stays JavaScript

All of `index.html`, `style.css` and the UI modules (`renderer.js`, `sunburst*.js`, `treemap.js`, `motion.js`, ...), plus
every **pure** module that holds no privilege: `protection.js` (the "Protected" label), `filters.js`, `folder-tree.js`,
`breakdown.js`, `history-bars.js`, `drive-list.js`, `scan-history.js` (summarise/compare/sanitise),
`space-explainer.js` (catalog and matching), `settings-store.js` (the volume key). They keep their Node tests.

`preload.js` becomes `bridge.js`: the same `window.driveScope` object, built on `window.__TAURI__.core.invoke` and
`event.listen`. `renderer.js` does not change.

## What moves to Rust (`src-tauri`, one crate, depends on the scan crate by path)

Everything that touches the disk, Windows or the trust boundary, with the same checks:

| Electron (`main.js` and helpers) | Rust |
|---|---|
| `drives` via PowerShell/CIM | Win32 (`GetLogicalDrives`, `GetVolumeInformationW`, `GetDiskFreeSpaceExW`); same fields, serial as 8 hex digits |
| scan worker + `native-engine.js` + JS fallback scanner | the existing engine as a library, run on a thread in-process; progress shaped like `native-engine.js`; **the JS scanner and `scan-worker.js` are dropped** (the helper was already the default; the fallback only covered a missing helper, which cannot happen in a single exe) |
| `stampIdentity`, `validateRecycle`, `refusalReason`, `path-safety` | `safety.rs`: identity from an attribute-only handle (volume serial, file index, creation time, link count); the same re-check, in the same order |
| `shell.trashItem` | `trash` crate (`IFileOperation` with recycle-only flags: it fails instead of deleting permanently); the Recycle Bin growth check stays |
| `recycle-bin.js` (PowerShell P/Invoke) | `SHQueryRecycleBinW` directly |
| `cleanup-journal.js`, `createReport` (`wx`), `reportCSV` | `journal.rs`, `report.rs` (same file, same lines, exclusive create) |
| `settings`, `save-exclusions` | `settings.rs`, same `scan-settings.json`, same key rules |
| app inventory | still PowerShell (`inventory.ps1` embedded); `normalizeApplications`, `markMissing`, `mergeApplications` ported |
| dialogs, clipboard | `tauri-plugin-dialog` / clipboard called from Rust only; the page gets no plugin permissions |
| `shell.openPath/showItemInFolder`, fixed Windows pages | `explorer.exe` with fixed or allow-listed arguments; `TOOLS` table in Rust |
| single instance, zoom keys, no menu, dark window | `tauri-plugin-single-instance`, JS key handler + `set_zoom`, `decorations` as now |
| scan history file | JS `history-store.js` keeps its queue/`.bad` logic over three fixed Rust file commands (read, atomic write, set aside) of `scan-history.json` |

Rust owns all state (drives, known files/folders, snapshot, active job); the page can only name paths the current scan
produced, exactly as before.

## Security and CSP

CSP stays strict; the only change is `connect-src ipc: http://ipc.localhost` (Tauri's IPC) instead of `'none'`.
`withGlobalTauri` on, capabilities list only the app's own commands plus `core:event:default` (as Rbittorrent).
No updater, no telemetry, no network plugin. Test hooks exist only under the cargo feature `verify-hooks`, which the
shipped build does not enable.

## Data compatibility

`%APPDATA%\DriveScope` (Electron `userData`, productName) holds `scan-settings.json`, `scan-history.json`,
`cleanup-journal.jsonl`. The Tauri app resolves the same folder (not the `identifier` folder) and keeps the formats.
WebView data (zoom, `localStorage` map style) lives under `%LOCALAPPDATA%\local.drivescope.desktop`; the map-style
preference resets once.

## Risks

1. WebView2 runtime must exist (Windows 11 and updated Windows 10: yes). The installer uses Tauri's bootstrapper only when missing.
2. `trash` crate semantics on huge files / bin disabled: failure mapping and the bin-growth check are retested.
3. NSIS bundling downloads NSIS and plugins on first build (network); the CI job needs the same.
4. In-process scanner: a panic must not take down the app (`catch_unwind` on the scan thread, reported as a scan error).
5. Behaviour drift between ported Rust and the kept JS rules (protection list, settings key): shared test vectors read by Node and Rust tests.
6. The old installer-safety rules (`install-safety.ps1`, `owned-files.json`) assumed Electron's file tree; the manifest becomes the one exe.

## Tests today and their replacement

| Today | Replacement |
|---|---|
| `npm test` pure-module tests (explainer, history, tree, treemap, sunburst, filters, bars, drive list, breakdown) | unchanged |
| `scanner`, `scan-accuracy`, `file-safety`, `features` (JS scanner) | Rust tests next to the engine (accuracy, links, cloud, long paths) + node CLI contract tests on `drivescope-scan.exe` |
| `engine`, `native-contract`, `volumes` (JS vs native parity) | node contract tests against the CLI (parity half dropped with the JS scanner); VHD/ISO tests kept |
| `cleanup-safety`, `file-safety` (validateRecycle, journal, bin) | Rust unit tests on a scratch tree (same cases); `protection` cases shared as `test/vectors/protection.json` |
| `settings-store`, `applications`, `history-store` | Node (pure parts) + Rust (ported parts), shared vectors |
| `npm run verify-ui` (Electron offscreen, 750 lines) | same script driving the **real Tauri build** (feature `verify-hooks`) over WebView2's remote-debugging port (CDP): evaluate, keyboard input, screenshots; dialogs, trash and launches are simulated inside Rust by the hooks |
| `build/verify-installer.ps1` | adapted: Tauri NSIS setup, install/upgrade/uninstall, per-user, sentinel folder rejected, then `verify-ui` on the installed exe |

## Stages (each builds and passes its tests)

1. **Scaffold**: `src-tauri`, `bridge.js`, frontend served from `src/`, window opens, drives listed, CSP intact. Electron files still present.
2. **Engine in-process**: scan crate as a lib + bin; scan/pause/cancel/browse events; identity stamping; settings; exclusions; history I/O.
3. **Safety path**: validate + trash + journal + bin info + export + reveal + tools + clipboard. Rust tests.
4. **Remove Electron**: delete `main.js`, `preload.js`, JS scanner/worker/native-engine, electron deps; port or retire their tests.
5. **verify-ui over CDP** + verify hooks.
6. **Packaging**: Tauri NSIS Setup + portable exe, installer script adapted, sizes measured against 103.2 / 102.9 MB.
7. **Docs and CI**: README, ARCHITECTURE, CHANGELOG, workflow.
