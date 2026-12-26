# Attribution

| Component | Used for | License |
|---|---|---|
| [Tauri](https://tauri.app), with wry and tao | The desktop window and its bridge to Rust | MIT OR Apache-2.0 |
| [tauri-plugin-dialog, tauri-plugin-single-instance](https://github.com/tauri-apps/plugins-workspace) | File dialogs; one running copy | MIT OR Apache-2.0 |
| [trash](https://github.com/Byron/trash-rs) | Moving files to the Recycle Bin | MIT |
| [windows-sys](https://github.com/microsoft/windows-rs) | Windows calls | MIT OR Apache-2.0 |
| [serde_json, serde](https://serde.rs) | Messages and stored files | MIT OR Apache-2.0 |
| [regex-lite](https://github.com/rust-lang/regex) | Telling drivers from applications | MIT OR Apache-2.0 |
| [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) | Drawing the window; part of Windows, not distributed | Microsoft |
| [NSIS](https://nsis.sourceforge.io), through Tauri's bundler | The installer | zlib |

Every crate linked into the program, with its licence text, is listed in [`THIRD-PARTY-LICENSES.txt`](THIRD-PARTY-LICENSES.txt). A few crates that Tauri depends on (`cssparser`, `selectors`, `dtoa-short`, `option-ext`) are under MPL-2.0; they are used unmodified, and their source is at the addresses listed there.

The native window in `app/` uses [Slint](https://slint.dev) under the Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0, which asks for the badge shown under About DriveScope; [AccessKit](https://github.com/AccessKit/accesskit) (MIT OR Apache-2.0) for screen readers; [tiny-skia](https://github.com/linebender/tiny-skia) (BSD-3-Clause) for the map; and [rfd](https://github.com/PolyMeilex/rfd) (MIT) for the file dialogs. Its text is set in [Inter](https://rsms.me/inter/) (SIL Open Font License 1.1), carried in `app/ui/fonts` with the characters it needs. Its crates and their licence texts are in [`app/THIRD-PARTY-LICENSES.txt`](app/THIRD-PARTY-LICENSES.txt). `app/vendor/parley_engine` is a copy with one change, described in its [`CHANGES.md`](app/vendor/parley_engine/CHANGES.md).

The DriveScope icon and logo in `brand/` were made for this project.

DriveScope is not affiliated with or endorsed by any of the projects above.
