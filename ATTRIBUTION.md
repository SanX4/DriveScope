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

The DriveScope icon and logo in `brand/` were made for this project.

DriveScope is not affiliated with or endorsed by any of the projects above.
