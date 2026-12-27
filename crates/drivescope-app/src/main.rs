//! DriveScope: a local Windows storage inspector with a native window drawn by Slint. Everything that touches the disk
//! or Windows, and every safety rule, is shared with the Tauri window (`crates/drivescope-tauri/src`); this program draws and wires.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chart;
mod explain;
mod facts;
mod format;
mod history;
mod keep;
mod lists;
mod map;
mod morph;
mod news;
mod panels;
mod prefs;
mod rows;
mod sunburst;
mod system;
#[cfg(test)]
mod theme;
mod tree;
mod treemap;
mod update;
#[cfg(test)]
mod vectors;
mod when;
mod window;

/// Shared with the Tauri window, unchanged: everything that touches the disk or Windows, and every safety rule.
macro_rules! shared {
    ($($(#[$on:meta])* $name:ident $file:literal),* $(,)?) => {$(
        $(#[$on])*
        #[allow(dead_code)]
        #[path = $file]
        mod $name;
    )*};
}
shared! {
    actions "../../drivescope-tauri/src/actions.rs",
    apps "../../drivescope-tauri/src/apps.rs",
    bin "../../drivescope-tauri/src/bin.rs",
    drives "../../drivescope-tauri/src/drives.rs",
    #[cfg(feature = "verify-hooks")] hooks "../../drivescope-tauri/src/hooks.rs",
    journal "../../drivescope-tauri/src/journal.rs",
    paths "../../drivescope-tauri/src/paths.rs",
    protect "../../drivescope-tauri/src/protect.rs",
    report "../../drivescope-tauri/src/report.rs",
    safety "../../drivescope-tauri/src/safety.rs",
    scan "../../drivescope-tauri/src/scan.rs",
    settings "../../drivescope-tauri/src/settings.rs",
    shell "../../drivescope-tauri/src/shell.rs",
    state "../../drivescope-tauri/src/state.rs",
    winfs "../../drivescope-tauri/src/winfs.rs",
}

use slint::{ComponentHandle, SharedString, Timer, TimerMode};
use std::rc::Rc;
use std::time::Duration;
use window::Window;

slint::include_modules!();

const LICENCES: &str = "DriveScope is under the Apache License 2.0. Its window is drawn by Slint, used under the Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0. The other Rust packages in it (among them winit, AccessKit, tiny-skia, trash, rfd, serde_json, regex-lite and windows-sys) are under the MIT, Apache 2.0, BSD, Zlib, Unicode and similar permissive licences. Its typeface is Inter, under the SIL Open Font License 1.1. THIRD-PARTY-LICENSES.txt, next to the installed program and in the source code at github.com/SanX4/DriveScope, names every package and holds the licence texts.";

/// The folder every version has used, so settings, scan history and the cleanup log carry over.
fn data_dir() -> std::path::PathBuf {
    #[cfg(feature = "verify-hooks")]
    if let Ok(dir) = std::env::var("DRIVESCOPE_DATA_DIR") {
        return dir.into();
    }
    std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("DriveScope")
}

/// Connects the window's controls to what they do.
fn wire(ui: &Main, w: &Rc<Window>) {
    macro_rules! on {
        ($from:expr, $set:ident, |$a:ident $(, $arg:ident)*| $body:expr) => {{
            let $a = w.clone();
            $from.$set(move |$($arg),*| $body);
        }};
    }
    on!(ui, on_choose, |a, i| a.choose(i as usize));
    on!(ui, on_refresh, |a| a.refresh());
    on!(ui, on_scan, |a| a.scan());
    on!(ui, on_pause, |a| a.pause());
    on!(ui, on_set_full, |a, full| a.set_full(full));
    on!(ui, on_set_tab, |a, i| a.go(i as usize));
    on!(ui, on_dismiss, |a| a.notice(""));
    on!(ui, on_say, |a, t| a.ui().set_hint(t));
    on!(ui, on_zoom, |a, way| a.step_zoom(way));
    on!(ui, on_chart_frame, |a, _tick| a.frame());
    on!(ui, on_chart_resized, |a| a.resized());
    on!(ui, on_chart_hover, |a, x, y| a.light(a.at(x, y).ok()));
    on!(ui, on_chart_leave, |a| a.light(None));
    on!(ui, on_chart_click, |a, x, y| match a.at(x, y) {
        Ok(i) => a.act(i),
        Err(true) => { a.up(); }
        Err(false) => {}
    });
    on!(ui, on_chart_key, |a, k| a.key(&k));
    on!(ui, on_chart_focus, |a, on| a.focus(on));
    on!(ui, on_open_arc, |a, i| a.act(i as usize));
    on!(ui, on_hover_arc, |a, i, on| if on { a.light(Some(i as usize)) } else if a.view.borrow().lit == Some(i as usize) { a.light(None) });
    on!(ui, on_open_crumb, |a, i| a.crumb(i));
    on!(ui, on_set_sunburst, |a, on| a.set_sunburst(on));
    on!(ui, on_set_rings, |a, n| a.set_rings(n as usize));
    on!(ui, on_reveal_here, |a| a.reveal_here());
    on!(ui, on_review_here, |a| a.review_here());
    on!(ui, on_choose_scope, |a| a.pick(false));
    on!(ui, on_reset_scope, |a| a.entire_drive());
    on!(ui, on_add_exclusion, |a| a.pick(true));
    on!(ui, on_remove_exclusion, |a, i| a.unexclude(i as usize));
    on!(ui, on_set_remember, |a, on| a.remember(on));
    on!(ui, on_close_result, |a| a.ui().set_result_open(false));
    on!(ui, on_open_bin, |_a| shell::explorer_open("shell:RecycleBinFolder"));
    on!(ui, on_show_log, |a| if let Err(e) = actions::show_cleanup_log(&a.app) { a.notice(e) });

    let s = ui.global::<Settings>();
    on!(s, on_set_auto, |a, on| a.prefer(|p| p.auto = on));
    on!(s, on_set_last, |a, on| a.prefer(|p| p.last = on));
    on!(s, on_set_after, |a, i| a.prefer(|p| p.after = i as usize));
    on!(s, on_set_calm, |a, on| { a.prefer(|p| p.calm = on); a.look(); });
    on!(s, on_set_tint, |a, i| { a.prefer(|p| p.tint = i as usize); a.look(); a.show(); });
    on!(s, on_defaults, |a| a.default_prefs());
    on!(s, on_open_data, |a| if let Err(e) = system::open_folder(&a.app.data_dir) { a.notice(e) });

    let u = ui.global::<Updates>();
    on!(u, on_check, |a| a.look_for_update(true));
    on!(u, on_go, |a| a.get_update());
    on!(u, on_page, |_a| shell::explorer_open(update::page()));
    on!(u, on_show_news, |a| a.show_news());
    on!(u, on_set_auto, |a, on| a.prefer(|p| p.updates = on));

    let l = ui.global::<Listing>();
    on!(l, on_searched, |a, t| a.search(t.into()));
    on!(l, on_set_kind, |a, i| a.set_kind(i as usize));
    on!(l, on_set_least, |a, i| a.set_least(i as usize));
    on!(l, on_set_age, |a, i| a.set_age(i as usize));
    on!(l, on_set_sort, |a, i| a.set_sort(i as usize));
    on!(l, on_toggled, |a, i, on| a.tick(i, on));
    on!(l, on_open, |a, i| a.open_row(i));
    on!(l, on_folder, |a, i| a.reveal_row(i));
    on!(l, on_explain, |a, i| a.explain_row(i));
    on!(l, on_turn, |a, by| a.turn(by));
    on!(l, on_check_page, |a, on| a.tick_page(on));
    on!(l, on_explore, |a| a.explore_scan());
    on!(l, on_export, |a| a.export());
    on!(l, on_trash, |a| a.trash());
    on!(l, on_manage_apps, |_a| shell::explorer_open("ms-settings:appsfeatures"));

    let f = ui.global::<FactsOfScan>();
    on!(f, on_more_changes, |a| a.more_changes());
    on!(f, on_more_past, |a| a.more_past());
    on!(f, on_clear_history, |a| a.clear_history());

    let e = ui.global::<Findings>();
    on!(e, on_toggled, |a, i| a.fold(i, false));
    on!(e, on_places, |a, i| a.fold(i, true));
    on!(e, on_copy, |a, i, k| a.copy_step(i, k));
    on!(e, on_tool, |a, i, k| a.open_tool(i, k));
    on!(e, on_reveal, |a, i, k| a.reveal_place(i, k));
}

/// The first look at a window that now exists: its title bar, its place, and an ear for Windows' settings.
fn dress(w: &Rc<Window>) -> bool {
    let Some(hwnd) = system::hwnd(&w.ui()) else { return false };
    system::mark(hwnd);
    system::centre(hwnd);
    system::watch_settings(hwnd, || {
        window::tell(|w| w.look());
    });
    w.look();
    w.apply_zoom();
    true
}

fn main() -> Result<(), slint::PlatformError> {
    // Tests run beside a copy the person may have open.
    #[cfg(not(feature = "verify-hooks"))]
    if !system::only_copy(std::env::args().any(|a| a == update::UPDATED)) {
        return Ok(());
    }
    #[cfg(feature = "verify-hooks")]
    if let Some(script) = std::env::var("DRIVESCOPE_TEST_SCRIPT").ok().and_then(|t| serde_json::from_str(&t).ok()) {
        hooks::set(&script);
    }
    let ui = Main::new()?;
    ui.set_version(SharedString::from(env!("CARGO_PKG_VERSION")));
    ui.set_licences(LICENCES.into());
    let w = Window::new(&ui, state::App::new(data_dir()));
    wire(&ui, &w);
    w.start();
    // The window exists only once the event loop has made it.
    let dresser = Rc::new(Timer::default());
    let (again, its) = (Rc::downgrade(&dresser), w.clone());
    dresser.start(TimerMode::Repeated, Duration::from_millis(5), move || {
        if dress(&its) {
            if let Some(t) = again.upgrade() {
                t.stop();
            }
        }
    });
    let result = ui.run();
    w.look_file.finish();
    // Closing the window stops a scan that is still running: nothing is left working in the background.
    if let Some(job) = &w.app.lock().active {
        job.controls.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    #[cfg(feature = "verify-hooks")]
    if let Ok(file) = std::env::var("DRIVESCOPE_TEST_SEEN") {
        let _ = std::fs::write(file, hooks::seen().to_string());
    }
    result
}
