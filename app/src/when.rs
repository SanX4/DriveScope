//! Dates and times as this PC's clock shows them, written in English like the rest of the window.
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime};

const EPOCH_GAP_MS: i64 = 11_644_473_600_000;
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
fn local(ms: i64) -> SYSTEMTIME {
    let ticks = ((ms + EPOCH_GAP_MS).max(0) as u64) * 10_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    unsafe {
        let (mut utc, mut here): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
        FileTimeToSystemTime(&ft, &mut utc);
        if SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut here) == 0 {
            return utc;
        }
        here
    }
}
fn from_local(t: &SYSTEMTIME) -> i64 {
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut ft: FILETIME = std::mem::zeroed();
        TzSpecificLocalTimeToSystemTime(std::ptr::null(), t, &mut utc);
        SystemTimeToFileTime(&utc, &mut ft);
        ((((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64) / 10_000) as i64 - EPOCH_GAP_MS
    }
}
fn days_in(year: u16, month: u16) -> u16 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
/// The same local day and time `months` earlier, as JavaScript's `setMonth` counts: 31 May less 3 months is 3 March.
pub fn months_before(ms: i64, months: u32) -> i64 {
    let mut t = local(ms);
    let at = t.wYear as i64 * 12 + t.wMonth as i64 - 1 - months as i64;
    (t.wYear, t.wMonth) = ((at.div_euclid(12)) as u16, at.rem_euclid(12) as u16 + 1);
    let days = days_in(t.wYear, t.wMonth);
    if t.wDay > days {
        t.wDay -= days;
        t.wMonth += 1;
    }
    from_local(&t)
}

fn clock(t: &SYSTEMTIME) -> String {
    format!("{}:{:02} {}", (t.wHour + 11) % 12 + 1, t.wMinute, if t.wHour < 12 { "AM" } else { "PM" })
}
/// "Nov 23, 2026"
pub fn date(ms: i64) -> String {
    let t = local(ms);
    format!("{} {}, {}", MONTHS[(t.wMonth as usize + 11) % 12], t.wDay, t.wYear)
}
/// "Nov 23, 2026, 3:44 PM"
pub fn full(ms: i64) -> String {
    format!("{}, {}", date(ms), clock(&local(ms)))
}
/// "Nov 23, 3:44 PM", with the year when it is not this year.
pub fn short(ms: i64, now: i64) -> String {
    let t = local(ms);
    if t.wYear != local(now).wYear {
        return full(ms);
    }
    format!("{} {}, {}", MONTHS[(t.wMonth as usize + 11) % 12], t.wDay, clock(&t))
}
/// "since 3:44 PM" for a scan earlier the same day, otherwise "since Nov 23" (with the year when it is another year).
pub fn since(then: i64, now: i64) -> String {
    let (a, b) = (local(then), local(now));
    if (a.wYear, a.wMonth, a.wDay) == (b.wYear, b.wMonth, b.wDay) {
        return format!("since {}", clock(&a));
    }
    if a.wYear == b.wYear {
        return format!("since {} {}", MONTHS[(a.wMonth as usize + 11) % 12], a.wDay);
    }
    format!("since {}", date(then))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(y: u16, m: u16, d: u16, h: u16, min: u16) -> i64 {
        let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
        (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute) = (y, m, d, h, min);
        from_local(&t)
    }
    #[test]
    fn times_are_written_in_words() {
        let (then, now) = (at(2026, 11, 23, 15, 44), at(2026, 12, 25, 9, 5));
        assert_eq!(date(then), "Nov 23, 2026");
        assert_eq!(full(at(2026, 1, 2, 0, 7)), "Jan 2, 2026, 12:07 AM");
        assert_eq!(short(then, now), "Nov 23, 3:44 PM");
        assert_eq!(short(at(2025, 11, 23, 12, 0), now), "Nov 23, 2025, 12:00 PM");
        assert_eq!(since(then, now), "since Nov 23");
        assert_eq!(since(at(2026, 12, 25, 8, 0), now), "since 8:00 AM");
        assert_eq!(since(at(2025, 12, 25, 8, 0), now), "since Dec 25, 2025");
    }
    #[test]
    fn months_go_back_like_javascript() {
        assert_eq!(months_before(at(2026, 5, 31, 10, 0), 3), at(2026, 3, 3, 10, 0));
        assert_eq!(months_before(at(2026, 5, 10, 10, 0), 6), at(2025, 11, 10, 10, 0));
        assert_eq!(months_before(at(2026, 1, 10, 10, 0), 12), at(2025, 1, 10, 10, 0));
    }
}
