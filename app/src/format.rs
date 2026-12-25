//! Sizes, shares and counts as text, the same as the JavaScript interface writes them.

/// "0 B", "12 KB", "1.5 GB": 1,024-based, one decimal from megabytes up, halves rounded up.
pub fn size(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut unit = 0;
    while unit < 4 && n >> (10 * (unit + 1)) > 0 {
        unit += 1;
    }
    let one = 1u128 << (10 * unit);
    if unit < 2 {
        return format!("{} {}", (2 * n as u128 + one) / (2 * one), UNITS[unit]);
    }
    let tenths = (20 * n as u128 + one) / (2 * one);
    format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[unit])
}

/// A file, folder or drive name to draw. A line that opens with a right-to-left letter would be laid out from the right,
/// which moves a file's extension to the front; an unseen left-to-right mark keeps names as Explorer shows them.
pub fn name(s: &str) -> slint::SharedString {
    if s.chars().any(|c| matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFE | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF)) {
        return format!("\u{200E}{s}").into();
    }
    s.into()
}

pub fn percent(share: f64) -> String {
    if share > 0.0 && share < 0.01 {
        return "<1%".into();
    }
    format!("{}%", (share * 100.0 + 0.5).floor())
}

pub fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn seconds(ms: u64) -> String {
    if ms < 60_000 {
        format!("{}.{} s", ms / 1000, ms % 1000 / 100)
    } else {
        format!("{} min {} s", ms / 60_000, ms / 1000 % 60)
    }
}

/// "1 file", "2,000 files".
pub fn plural(n: u64, one: &str) -> String {
    format!("{} {one}{}", count(n), if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    #[test]
    fn right_to_left_names_keep_their_extension_last() {
        assert_eq!(super::name("Wedding.mkv"), "Wedding.mkv");
        assert_eq!(super::name("結婚式.mov"), "結婚式.mov");
        assert_eq!(super::name("فیلم 1403.mp4"), "\u{200E}فیلم 1403.mp4");
    }
}
