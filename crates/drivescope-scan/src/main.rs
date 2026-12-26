//! drivescope-scan: the optional native scan engine for DriveScope.
//!
//! Protocol (stdin/stdout, one JSON object per line):
//!   * `drivescope-scan --version` prints `{"protocol":1,...}` and exits.
//!   * Otherwise the first stdin line is the scan request. Later lines are the commands
//!     `cancel`, `pause` and `resume`. Closing stdin cancels the scan.
//!   * stdout carries progress messages (`"t":"p"`); the last one has `"done":true`.
//! The engine only lists directories. It never opens a file, writes, or changes anything.
use drivescope_scan::engine;

use std::io::BufRead;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

const PROTOCOL: u32 = 1;

fn fail(message: &str) -> ! {
    println!("{}", serde_json::json!({"t": "p", "error": message, "done": true}));
    std::process::exit(2);
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("{}", serde_json::json!({"protocol": PROTOCOL, "name": "drivescope-scan", "version": env!("CARGO_PKG_VERSION")}));
        return;
    }
    let mut first = String::new();
    if std::io::stdin().lock().read_line(&mut first).unwrap_or(0) == 0 {
        fail("No scan request received.");
    }
    let value: serde_json::Value = serde_json::from_str(first.trim()).unwrap_or_else(|e| fail(&format!("Invalid scan request: {e}")));
    let request = engine::Request::from_json(&value).unwrap_or_else(|e| fail(&e));
    let controls = Arc::new(engine::Controls::default());
    {
        let controls = controls.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                match line.as_deref().map(str::trim) {
                    Ok("cancel") => controls.cancelled.store(true, Relaxed),
                    Ok("pause") => controls.paused.store(true, Relaxed),
                    Ok("resume") => controls.paused.store(false, Relaxed),
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            // stdin closed: the parent is gone or finished with us.
            controls.cancelled.store(true, Relaxed);
        });
    }
    std::process::exit(engine::run(request, controls));
}
