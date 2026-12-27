//! What the person set in Settings about the look and the way DriveScope works. Kept in `view-settings.json` next to the
//! map's style. A missing or odd value reads as its default.
use serde_json::{json, Value};

pub const TINTS: usize = 5;
pub const ZOOMS: [f32; 8] = [0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Prefs {
    /// Scan the drive as soon as the window opens.
    pub auto: bool,
    /// Open with the drive used last instead of the first one.
    pub last: bool,
    /// The letter of the drive used last.
    pub drive: Option<char>,
    /// What to show when a scan ends: 0 the page on view, 1 the map, 2 the overview.
    pub after: usize,
    pub zoom: f32,
    /// No movement, whatever Windows says.
    pub calm: bool,
    /// The accent colour's place in the theme.
    pub tint: usize,
    /// Ask GitHub for a newer version when the window opens.
    pub updates: bool,
}
impl Default for Prefs {
    fn default() -> Prefs {
        Prefs { auto: false, last: false, drive: None, after: 0, zoom: 1.0, calm: false, tint: 0, updates: true }
    }
}
impl Prefs {
    pub fn read(v: &Value) -> Prefs {
        let n = |k: &str, end: usize| v[k].as_u64().map(|n| n as usize).filter(|n| *n < end).unwrap_or(0);
        Prefs {
            auto: v["auto"] == true,
            last: v["last"] == true,
            drive: v["drive"].as_str().and_then(|s| s.chars().next()).filter(char::is_ascii_alphabetic),
            after: n("after", 3),
            zoom: v["zoom"].as_f64().and_then(|z| ZOOMS.into_iter().find(|n| (*n as f64 - z).abs() < 0.01)).unwrap_or(1.0),
            calm: v["calm"] == true,
            tint: n("tint", TINTS),
            updates: v["updates"] != false,
        }
    }
    pub fn write(&self, to: &mut Value) {
        to["auto"] = json!(self.auto);
        to["last"] = json!(self.last);
        to["after"] = json!(self.after);
        to["zoom"] = json!((self.zoom as f64 * 100.0).round() / 100.0);
        to["calm"] = json!(self.calm);
        to["tint"] = json!(self.tint);
        to["updates"] = json!(self.updates);
        if let Some(c) = self.drive {
            to["drive"] = json!(c.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preferences_come_back_as_they_were_kept() {
        let p = Prefs { auto: true, last: true, drive: Some('E'), after: 2, zoom: 1.1, calm: true, tint: 4, updates: false };
        let mut v = json!({"map": "treemap"});
        p.write(&mut v);
        assert_eq!((Prefs::read(&v), v["map"].as_str()), (p, Some("treemap")));
    }
    #[test]
    fn odd_values_read_as_the_defaults() {
        assert_eq!(Prefs::read(&json!({})), Prefs::default());
        assert_eq!(Prefs::read(&json!({"auto": "yes", "drive": "\\", "after": 9, "zoom": 40, "tint": -1, "calm": 1})), Prefs::default());
    }
}
