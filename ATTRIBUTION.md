# Attribution

| Component | Used for | License |
|---|---|---|
| [Slint](https://slint.dev) | The window | Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0 |
| [AccessKit](https://github.com/AccessKit/accesskit) | Screen readers | MIT OR Apache-2.0 |
| [tiny-skia](https://github.com/linebender/tiny-skia) | Drawing the map | BSD-3-Clause |
| [Parley](https://github.com/linebender/parley) | Laying out text, in `vendor/parley_engine` | Apache-2.0 OR MIT |
| [trash](https://github.com/Byron/trash-rs) | Moving files to the Recycle Bin | MIT |
| [rfd](https://github.com/PolyMeilex/rfd) | File dialogs | MIT |
| [windows-sys](https://github.com/microsoft/windows-rs) | Windows calls | MIT OR Apache-2.0 |
| [serde_json](https://github.com/serde-rs/json) | Stored files | MIT OR Apache-2.0 |
| [regex-lite](https://github.com/rust-lang/regex) | Telling drivers from applications | MIT OR Apache-2.0 |
| [Inter](https://github.com/rsms/inter) | The typeface, in the program and the logo | OFL-1.1 |
| [NSIS](https://nsis.sourceforge.io), through [Tauri's](https://tauri.app) bundler | The setup program | zlib |

What was changed in the Parley code is recorded in
[`vendor/parley_engine/CHANGES.md`](vendor/parley_engine/CHANGES.md). Every crate and font built into
the program is listed with its licence in [`THIRD-PARTY-LICENSES.txt`](THIRD-PARTY-LICENSES.txt).

## The WebView2 edition

Version 1.7.0 was built from `crates/drivescope-tauri`. It uses [Tauri](https://tauri.app) and its
[dialog and single-instance plugins](https://github.com/tauri-apps/plugins-workspace) (MIT OR
Apache-2.0), and Microsoft Edge WebView2, a part of Windows that is not distributed with it. A few
crates that Tauri depends on (`cssparser`, `selectors`, `dtoa-short`, `option-ext`) are under
MPL-2.0; they are used unmodified, and their source is at the addresses in that edition's own
[`THIRD-PARTY-LICENSES.txt`](crates/drivescope-tauri/THIRD-PARTY-LICENSES.txt).

The DriveScope icon and logo in `brand/` were made for this project.

DriveScope is not affiliated with or endorsed by any of the projects above.
