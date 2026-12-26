# Roadmap

What is missing today, roughly in order. No dates are promised; ideas and reports are welcome in
[issues](https://github.com/SanX4/DriveScope/issues).

## 1. Release the native window

- Publish the native edition in place of the WebView2 one, and then retire `crates/drivescope-tauri`:
  the file rules both share move into a crate of their own.
- Code signing, so Windows stops warning about the downloads.

## 2. Find more to clean up

- A duplicate finder that compares contents before calling files equal, and never selects for you.
- A finder for build output and package folders across your projects.

## 3. Understand a drive over time

- Capacity history, and a richer comparison between scans.
- A panel showing what a scan could and could not read.
- Disk health.
