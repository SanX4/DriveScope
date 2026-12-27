//! What the window needs from Windows: its place and title bar, dialogs over it, the clipboard, the high-contrast and
//! animation settings, and one running copy at a time.
use crate::chart::{Contrast, Rgb};
use crate::winfs::wide;
use core::ffi::c_void;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::ComponentHandle;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::{Dwm::*, Gdi::*};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn hwnd(ui: &crate::Main) -> Option<HWND> {
    let holder = ui.window().window_handle();
    match holder.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(w)) => Some(w.hwnd.get() as HWND),
        _ => None,
    }
}

/// A dark title bar in the desk's colour, or Windows' own (Windows 11 takes the colour; earlier versions keep theirs).
pub fn title_bar(hwnd: HWND, colour: Option<Rgb>) {
    let set = |what: i32, value: u32| unsafe { DwmSetWindowAttribute(hwnd, what as u32, (&value as *const u32).cast(), 4) };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(colour.is_some()));
    set(DWMWA_CAPTION_COLOR, colour.map_or(DWMWA_COLOR_DEFAULT, |c| u32::from_le_bytes([c[0], c[1], c[2], 0])));
}
/// In the middle of the screen, and never larger than it.
pub fn centre(hwnd: HWND) {
    unsafe {
        let mut screen: MONITORINFO = std::mem::zeroed();
        screen.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let mut at: RECT = std::mem::zeroed();
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut screen) == 0 || GetWindowRect(hwnd, &mut at) == 0 {
            return;
        }
        let area = screen.rcWork;
        let (w, h) = ((at.right - at.left).min(area.right - area.left), (at.bottom - at.top).min(area.bottom - area.top));
        SetWindowPos(hwnd, std::ptr::null_mut(), area.left + (area.right - area.left - w) / 2, area.top + (area.bottom - area.top - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}
/// The display's own scale for this window (1.0 at 100%).
pub fn display_scale(hwnd: HWND) -> f32 {
    match unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) } {
        0 => 1.0,
        dpi => dpi as f32 / 96.0,
    }
}

/// Windows' "Animation effects" setting.
pub fn animations_on() -> bool {
    #[cfg(feature = "verify-hooks")]
    if std::env::var_os("DRIVESCOPE_TEST_STILL").is_some() {
        return false;
    }
    let mut on = 1i32;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
    on != 0
}
/// The system's colours while a high-contrast theme is on.
pub fn contrast() -> Option<Contrast> {
    #[cfg(feature = "verify-hooks")]
    if std::env::var_os("DRIVESCOPE_TEST_CONTRAST").is_some() {
        // Windows' "Night sky" theme.
        return Some(Contrast { back: [0, 0, 0], text: [255, 255, 255], high: [214, 180, 253], high_text: [43, 43, 43], dim: [166, 166, 166] });
    }
    use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    let mut hc: HIGHCONTRASTW = unsafe { std::mem::zeroed() };
    hc.cbSize = std::mem::size_of::<HIGHCONTRASTW>() as u32;
    let known = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, (&mut hc as *mut HIGHCONTRASTW).cast(), 0) };
    if known == 0 || hc.dwFlags & HCF_HIGHCONTRASTON == 0 {
        return None;
    }
    let colour = |i: SYS_COLOR_INDEX| -> Rgb {
        let c = unsafe { GetSysColor(i) };
        [c as u8, (c >> 8) as u8, (c >> 16) as u8]
    };
    Some(Contrast { back: colour(COLOR_WINDOW), text: colour(COLOR_WINDOWTEXT), high: colour(COLOR_HIGHLIGHT), high_text: colour(COLOR_HIGHLIGHTTEXT), dim: colour(COLOR_GRAYTEXT) })
}
/// Calls `changed` on the window's thread whenever a system setting or colour changes.
pub fn watch_settings(hwnd: HWND, changed: fn()) {
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, changed: usize) -> LRESULT {
        if msg == WM_SETTINGCHANGE || msg == WM_SYSCOLORCHANGE || msg == WM_THEMECHANGED {
            let changed: fn() = std::mem::transmute(changed);
            // Later, from the event loop: this can arrive in the middle of a redraw.
            let _ = slint::invoke_from_event_loop(changed);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
    unsafe { SetWindowSubclass(hwnd, Some(proc), 1, changed as usize) };
}

// ---------- one copy at a time ----------
const MARK: &str = "DriveScope.Main";
pub fn mark(hwnd: HWND) {
    unsafe { SetPropW(hwnd, wide(MARK).as_ptr(), 1 as HANDLE) };
}
/// False when another copy is already running for this user; its window is then brought forward. After an update the other
/// copy is the old one on its way out, so it is `waited` for first.
#[cfg_attr(feature = "verify-hooks", allow(dead_code))]
pub fn only_copy(waited: bool) -> bool {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    // Kept until the program ends.
    for _ in 0..if waited { 150 } else { 1 } {
        let made = unsafe { CreateMutexW(std::ptr::null(), 0, wide("Local\\DriveScope.Native").as_ptr()) };
        if made.is_null() || unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            return true;
        }
        if waited {
            unsafe { CloseHandle(made) };
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    unsafe extern "system" fn look(hwnd: HWND, _: LPARAM) -> BOOL {
        if GetPropW(hwnd, wide(MARK).as_ptr()).is_null() {
            return 1;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
        0
    }
    // The first copy may still be opening its window.
    for _ in 0..20 {
        if unsafe { EnumWindows(Some(look), 0) } == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

// ---------- dialogs ----------
/// The window a dialog belongs to, passed to the worker thread that shows the dialog.
#[derive(Clone, Copy)]
pub struct Owner(pub isize);
impl HasWindowHandle for Owner {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let at = std::num::NonZeroIsize::new(self.0).ok_or(raw_window_handle::HandleError::Unavailable)?;
        // The window outlives its dialogs: it is disabled while one is open and closes only with the program.
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(RawWindowHandle::Win32(raw_window_handle::Win32WindowHandle::new(at))) })
    }
}
impl raw_window_handle::HasDisplayHandle for Owner {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}
impl Owner {
    pub fn pick_folder(self, title: &str, dir: &str) -> Option<String> {
        #[cfg(feature = "verify-hooks")]
        return crate::hooks::next_folder().flatten().filter(|_| !title.is_empty() && !dir.is_empty());
        #[cfg(not(feature = "verify-hooks"))]
        rfd::FileDialog::new().set_parent(&self).set_title(title).set_directory(dir).pick_folder().map(|p| p.to_string_lossy().into_owned())
    }
    pub fn save_file(self, title: &str, name: &str) -> Option<String> {
        #[cfg(feature = "verify-hooks")]
        return crate::hooks::next_save().flatten().filter(|_| !title.is_empty() && !name.is_empty());
        #[cfg(not(feature = "verify-hooks"))]
        rfd::FileDialog::new().set_parent(&self).set_title(title).set_file_name(name).add_filter("CSV report", &["csv"]).save_file().map(|p| p.to_string_lossy().into_owned())
    }
    pub fn confirm_move(self, title: &str, question: &str, detail: &str) -> bool {
        crate::shell::confirm_move(self.0 as *mut c_void, title, question, detail)
    }
}

/// DriveScope's own data folder, in Explorer.
pub fn open_folder(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not open the data folder: {e}"))?;
    crate::shell::explorer_open(&dir.to_string_lossy());
    Ok(())
}
/// Puts text on the clipboard.
pub fn copy_text(hwnd: HWND, text: &str) -> Result<(), String> {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    const CF_UNICODETEXT: u32 = 13;
    let w = wide(text);
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return Err("another program is using the clipboard".into());
        }
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        let at = if memory.is_null() { std::ptr::null_mut() } else { GlobalLock(memory) as *mut u16 };
        let mut done = false;
        if !at.is_null() {
            std::ptr::copy_nonoverlapping(w.as_ptr(), at, w.len());
            GlobalUnlock(memory);
            // From here the memory belongs to the clipboard.
            done = !SetClipboardData(CF_UNICODETEXT, memory).is_null();
        }
        CloseClipboard();
        if done { Ok(()) } else { Err("Windows did not take the text".into()) }
    }
}
/// Gives memory the program no longer uses back to Windows.
pub fn trim_memory() {
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapCompact, HeapSetInformation};
    // HeapOptimizeResources: the heap also lets go of what it keeps ready for small allocations. A scan leaves tens of
    // megabytes of that behind. The two numbers are the structure's version and flags.
    const OPTIMIZE: i32 = 3;
    let how = [1u32, 0];
    unsafe {
        HeapSetInformation(std::ptr::null_mut(), OPTIMIZE, how.as_ptr().cast(), 8);
        HeapCompact(GetProcessHeap(), 0);
    }
}
