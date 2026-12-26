//! Checks the colours of `ui/theme.slint`: a calm look must still be readable (WCAG AA).
use crate::chart::{mix, Rgb};

const THEME: &str = include_str!("../ui/theme.slint");

fn hexes(name: &str) -> Vec<Rgb> {
    let line = THEME.lines().find(|l| l.contains(&format!("> {name}:"))).unwrap_or_else(|| panic!("{name} is not in the theme"));
    line.split('#').skip(1).map(|p| std::array::from_fn(|i| u8::from_str_radix(&p[i * 2..i * 2 + 2], 16).unwrap())).collect()
}
fn hex(name: &str) -> Rgb {
    hexes(name)[0]
}
fn rings() -> Vec<f32> {
    let line = THEME.lines().find(|l| l.contains("> rings:")).unwrap();
    line.split(['[', ']']).nth(3).unwrap().split(',').map(|n| n.trim().parse().unwrap()).collect()
}
fn light(c: Rgb) -> f64 {
    let [r, g, b] = c.map(|v| {
        let v = v as f64 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
fn ratio(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
/// Every pair that falls short of `least`, so one run tells all.
fn check(pairs: impl IntoIterator<Item = (String, Rgb, Rgb)>, least: f64) {
    let short: Vec<String> = pairs.into_iter().filter(|p| ratio(p.1, p.2) < least).map(|(n, a, b)| format!("{n}: {:.2}", ratio(a, b))).collect();
    assert!(short.is_empty(), "below {least}: {short:#?}");
}

#[test]
fn text_reads_on_every_surface() {
    let mut pairs = Vec::new();
    for (words, surfaces) in [
        (&["text", "dim"][..], &["desk", "well", "island", "sheet", "pop", "raised", "raised-over", "row-over", "row-on", "thumb", "thumb-over"][..]),
        (&["faint"], &["desk", "well", "island", "sheet", "pop", "row-over", "row-on"]),
        (&["warn", "grew", "freed"], &["desk", "island", "sheet", "row-over", "row-on"]),
        (&["accent-text"], &["accent-soft", "accent-soft-over", "island", "row-over", "row-on"]),
        (&["accent-ink"], &["accent", "accent-over"]),
    ] {
        for w in words {
            for s in surfaces {
                pairs.push((format!("{w} on {s}"), hex(w), hex(s)));
            }
        }
    }
    check(pairs, 4.5);
}

#[test]
fn text_reads_on_the_map() {
    let (words, back) = (hex("on-chart"), hex("island"));
    let bases = [hexes("hues"), vec![hex("file"), hex("files"), hex("rest")]].concat();
    let mut pairs = Vec::new();
    for (i, base) in bases.iter().enumerate() {
        for ring in rings() {
            pairs.push((format!("colour {i} towards the island by {ring}"), words, mix(*base, back, ring)));
        }
        // A treemap tile, plain and pointed at.
        pairs.push((format!("tile {i}"), words, mix(*base, back, 0.16)));
    }
    check(pairs, 4.5);
}

#[test]
fn marks_stand_out() {
    let pairs = [("accent", "island"), ("accent", "track"), ("accent", "desk"), ("used", "island"), ("knob", "track"), ("accent-ink", "accent")];
    check(pairs.map(|(a, b)| (format!("{a} on {b}"), hex(a), hex(b))), 3.0);
}

#[test]
fn every_accent_reads() {
    let all = |n: &str| hexes(n);
    let (accent, over, soft, soft_over, text, ink) = (all("accent"), all("accent-over"), all("accent-soft"), all("accent-soft-over"), all("accent-text"), all("accent-ink"));
    assert!([&accent, &over, &soft, &soft_over, &text, &ink].iter().all(|l| l.len() == crate::prefs::TINTS) && all("tints").len() == crate::prefs::TINTS);
    let mut words = Vec::new();
    let mut marks = Vec::new();
    for i in 0..accent.len() {
        assert_eq!(accent[i], hexes("tints")[i]);
        words.extend([(ink[i], accent[i]), (ink[i], over[i]), (text[i], soft[i]), (text[i], soft_over[i]), (text[i], hex("row-on")), (accent[i], hex("island"))].map(|(a, b)| (format!("accent {i}"), a, b)));
        marks.extend(["track", "desk", "sheet"].map(|b| (format!("accent {i} on {b}"), accent[i], hex(b))));
    }
    check(words, 4.5);
    check(marks, 3.0);
}
