//! The DriveScope scan engine as a library. `drivescope-scan.exe` wraps it in a stdin/stdout protocol (for the
//! contract tests and the benchmark); the desktop app runs it in-process.
pub mod engine;
mod winfs;
