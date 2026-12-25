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
