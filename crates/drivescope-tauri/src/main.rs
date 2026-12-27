//! DriveScope: a local Windows storage inspector. The window shows the page in `ui/`; this program does everything
//! that touches the disk or Windows, and checks every request against the current scan (see `commands.rs`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod apps;
mod bin;
mod commands;
mod drives;
#[cfg(feature = "verify-hooks")]
mod hooks;
mod journal;
mod paths;
mod protect;
mod report;
mod safety;
mod scan;
mod settings;
mod shell;
mod state;
#[cfg(feature = "verify-hooks")]
mod test_commands;
mod ui;
mod winfs;

use tauri::{Manager, RunEvent};

fn data_dir() -> std::path::PathBuf {
    // The folder earlier (Electron) versions used, so settings, scan history and the cleanup log carry over.
    #[cfg(feature = "verify-hooks")]
    if let Ok(dir) = std::env::var("DRIVESCOPE_DATA_DIR") {
        return dir.into();
    }
    let base = std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("DriveScope")
}

fn main() {
    let app_state = state::App::new(data_dir());
    let builder = tauri::Builder::default();
    #[cfg(not(feature = "verify-hooks"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| commands::focus_main(app)));
    #[cfg(not(feature = "verify-hooks"))]
    let builder = builder.invoke_handler(tauri::generate_handler![commands::drives, commands::list_drives, commands::known_drives, commands::applications, commands::manage_apps, commands::settings, commands::pick_folder, commands::save_exclusions, commands::start, commands::browse, commands::cancel, commands::pause, commands::reveal, commands::trash, commands::export, commands::bin_info, commands::open_recycle_bin, commands::show_cleanup_log, commands::open_tool, commands::explain_input, commands::markers_present, commands::history_read, commands::history_write, commands::history_aside, commands::set_zoom]);
    #[cfg(feature = "verify-hooks")]
    let builder = builder.invoke_handler(tauri::generate_handler![commands::drives, commands::list_drives, commands::known_drives, commands::applications, commands::manage_apps, commands::settings, commands::pick_folder, commands::save_exclusions, commands::start, commands::browse, commands::cancel, commands::pause, commands::reveal, commands::trash, commands::export, commands::bin_info, commands::open_recycle_bin, commands::show_cleanup_log, commands::open_tool, commands::explain_input, commands::markers_present, commands::history_read, commands::history_write, commands::history_aside, commands::set_zoom, test_commands::test_script, test_commands::test_seen, test_commands::test_add_drive, test_commands::test_env, test_commands::test_set_free]);
    builder
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .setup(|app| {
            // The window is described in tauri.conf.json and made here, so the test build can open a debugging port on it.
            let config = app.config().app.windows.first().cloned().ok_or("no window configured")?;
            // A test window opens on the second monitor when there is one, out of the way of whoever is working.
            #[cfg(feature = "verify-hooks")]
            let config = match app.primary_monitor()?.zip(app.available_monitors()?.into_iter().find(|m| m.position().x != 0 || m.position().y != 0)) {
                Some((main, second)) => {
                    let at = second.position().to_logical::<f64>(main.scale_factor());
                    tauri::utils::config::WindowConfig { center: false, x: Some(at.x + 20.0), y: Some(at.y + 20.0), ..config }
                }
                None => config,
            };
            let window = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;
            #[cfg(feature = "verify-hooks")]
            let window = match std::env::var("DRIVESCOPE_DEBUG_PORT") {
                // Its own browser profile too, so a test run never meets the profile of a copy the user has open.
                Ok(port) => window.data_directory(data_dir().join("webview")).additional_browser_args(&format!("--remote-debugging-port={port} --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection")),
                Err(_) => window,
            };
            window.build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("DriveScope could not start")
        .run(|app, event| {
            // Closing the window stops a scan that is still running: nothing is left working in the background.
            if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
                if let Some(state) = app.try_state::<std::sync::Arc<state::App>>() {
                    if let Some(job) = &state.lock().active {
                        job.controls.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
        });
}
