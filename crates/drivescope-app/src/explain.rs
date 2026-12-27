//! Space Explainer: recognises well-known space users (caches, build output, virtual disks, Windows leftovers) among what
//! a scan found. The catalogue is data, written by `test/tools/ui-vectors.js` from `drivescope-tauri/ui/space-explainer.js`; the rules are the
//! same as there and `test/vectors/ui.json` holds their recorded answers. DriveScope never acts on a finding: commands
//! are only shown and copied, and the only things opened are the fixed Windows pages in `actions::open_tool`.
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub struct Step {
    pub text: String,
    pub command: String,
    /// The id and the button's words of a fixed Windows page.
    pub tool: Option<(String, String)>,
}
pub struct Signature {
    pub id: String,
    pub title: String,
    /// The kind of thing it is, such as "Developer tools".
    pub group: String,
    pub what: String,
    /// The badge, and the kind of advice behind it.
    pub badge: String,
    pub advice: String,
    pub hint: String,
    pub steps: Vec<Step>,
    folder: bool,
    patterns: Vec<Vec<Part>>,
    /// A file that must be there for the match to count: beside the folder (true) or in it.
    marker: Option<(bool, String)>,
}
enum Part {
    /// Any number of folders.
    Deep,
    Drive,
    Name(String),
}

/// Every combination of the pattern's `{a,b}` choices, lower case.
fn expand(p: &str) -> Vec<String> {
    let Some(open) = p.find('{') else { return vec![p.to_lowercase()] };
    let Some(close) = p[open..].find('}').map(|i| open + i) else { return vec![] };
    p[open + 1..close].split(',').flat_map(|c| expand(&format!("{}{c}{}", &p[..open], &p[close + 1..]))).collect()
}
/// `*` stands for any run of characters.
fn like(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((head, rest)) => name.strip_prefix(head).is_some_and(|tail| (0..=tail.len()).filter(|&i| tail.is_char_boundary(i)).any(|i| like(rest, &tail[i..]))),
    }
}
fn matches(segs: &[&str], pat: &[Part], first: bool) -> bool {
    let Some(p) = pat.first() else { return segs.is_empty() };
    match p {
        Part::Deep => (0..=segs.len()).any(|k| matches(&segs[k..], &pat[1..], first && k == 0)),
        Part::Drive => first && segs.first().is_some_and(|s| s.len() == 2 && s.ends_with(':') && s.as_bytes()[0].is_ascii_alphabetic()) && matches(&segs[1..], &pat[1..], false),
        Part::Name(n) => segs.first().is_some_and(|s| like(n, s)) && matches(&segs[1..], &pat[1..], false),
    }
}

pub fn catalog() -> &'static [Signature] {
    static CATALOG: OnceLock<Vec<Signature>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let v: Value = serde_json::from_str(include_str!("catalog.json")).unwrap_or_default();
        let text = |v: &Value| v.as_str().unwrap_or("").to_owned();
        v["catalog"].as_array().into_iter().flatten().map(|s| {
            let pattern = s["folder"].as_str().or(s["file"].as_str()).unwrap_or("");
            let mut hint = Vec::new();
            if s["rebuilds"] == "yes" && s["advice"] != "keep" {
                hint.push("It comes back when needed.");
            }
            match s["estimate"].as_str() {
                Some("upTo") => hint.push("You may get back less than this."),
                Some("unknown") => hint.push("Windows decides how much can be freed."),
                _ => {}
            }
            Signature {
                id: text(&s["id"]),
                title: text(&s["title"]),
                group: text(&s["group"]),
                what: text(&s["what"]),
                badge: text(&v["advice"][s["advice"].as_str().unwrap_or("")]),
                advice: text(&s["advice"]),
                hint: hint.join(" "),
                steps: s["steps"].as_array().into_iter().flatten().map(|t| Step { text: text(&t["text"]), command: text(&t["command"]), tool: t["open"].as_str().map(|id| (id.to_owned(), text(&v["tools"][id]))) }).collect(),
                folder: s["folder"].is_string(),
                patterns: expand(pattern).iter().map(|p| p.split('\\').map(|seg| match seg {
                    "**" => Part::Deep,
                    "<root>" => Part::Drive,
                    _ => Part::Name(seg.to_owned()),
                }).collect()).collect(),
                marker: s["marker"]["name"].as_str().map(|n| (s["marker"]["at"] == "parent", n.to_owned())),
            }
        }).collect()
    })
}

/// A folder or file the scan offers for matching.
pub struct Found {
    pub path: String,
    pub size: u64,
    pub folder: bool,
    pub partial: bool,
}
pub struct Place {
    pub path: String,
    pub size: u64,
    pub folder: bool,
}
pub struct Finding {
    /// Its place in `catalog()`.
    pub signature: usize,
    pub total: u64,
    pub count: usize,
    pub partial: bool,
    pub places: Vec<Place>,
}
const MAX_MARKER_CHECKS: usize = 500;
const MAX_PLACES: usize = 100;

/// Windows paths compare without case; a drive root keeps its backslash, other paths lose a trailing one.
pub fn key(p: &str) -> String {
    let k = p.to_lowercase().replace('/', "\\");
    if k.len() == 3 && k.ends_with(":\\") { k } else { k.trim_end_matches('\\').to_owned() }
}
fn parent(p: &str) -> &str {
    let k = p.trim_end_matches(['\\', '/']);
    match k.rfind('\\') {
        None => "",
        Some(2) if k.as_bytes()[1] == b':' => &k[..3],
        Some(i) => &k[..i],
    }
}
type Match<'a> = (&'a Found, usize);
fn raw(list: &[Found]) -> Vec<Match<'_>> {
    let mut out = Vec::new();
    for f in list {
        let k = f.path.replace('/', "\\").to_lowercase();
        let segs: Vec<&str> = k.split('\\').filter(|s| !s.is_empty()).collect();
        if let Some(i) = catalog().iter().position(|s| s.folder == f.folder && s.patterns.iter().any(|p| matches(&segs, p, true))) {
            out.push((f, i));
        }
    }
    out
}
fn marker_path((f, sig): &Match) -> Option<String> {
    let (beside, name) = catalog()[*sig].marker.as_ref()?;
    let dir = if *beside { parent(&f.path) } else { &f.path };
    Some(if dir.ends_with(['\\', '/']) { format!("{dir}{name}") } else { format!("{dir}\\{name}") })
}
/// The marker files these results depend on, those of the largest folders first.
pub fn markers_needed(list: &[Found]) -> Vec<String> {
    let mut need: Vec<(u64, String)> = raw(list).iter().filter_map(|m| Some((m.0.size, marker_path(m)?))).collect();
    need.sort_by_key(|n| std::cmp::Reverse(n.0));
    let mut seen = HashSet::new();
    need.into_iter().map(|n| n.1).filter(|p| seen.insert(p.clone())).take(MAX_MARKER_CHECKS).collect()
}
/// One finding per signature, largest first. `markers` are the marker files that exist. A match inside a folder that
/// already matched is left out, so nothing is counted twice.
pub fn explain(list: &[Found], markers: &[String]) -> Vec<Finding> {
    let there: HashSet<&str> = markers.iter().map(String::as_str).collect();
    let mut found: Vec<Match> = raw(list).into_iter().filter(|m| marker_path(m).is_none_or(|p| there.contains(p.as_str()))).collect();
    found.sort_by_key(|(f, _)| key(&f.path).encode_utf16().count());
    let (mut taken, mut groups) = (HashSet::<String>::new(), HashMap::<usize, Finding>::new());
    for (f, signature) in found {
        let mut up = parent(&f.path);
        let inside = loop {
            if up.is_empty() {
                break false;
            }
            if taken.contains(&key(up)) {
                break true;
            }
            let next = parent(up);
            if next == up {
                break false;
            }
            up = next;
        };
        if inside {
            continue;
        }
        taken.insert(key(&f.path));
        let g = groups.entry(signature).or_insert_with(|| Finding { signature, total: 0, count: 0, partial: false, places: vec![] });
        g.total += f.size;
        g.count += 1;
        g.partial |= f.partial;
        g.places.push(Place { path: f.path.clone(), size: f.size, folder: f.folder });
    }
    let units = |a: &str, b: &str| a.encode_utf16().cmp(b.encode_utf16());
    let mut out: Vec<Finding> = groups.into_values().collect();
    for g in &mut out {
        g.places.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| units(&a.path, &b.path)));
        g.places.truncate(MAX_PLACES);
    }
    out.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| units(&catalog()[a.signature].id, &catalog()[b.signature].id)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectors::ui;

    #[test]
    fn findings_match_the_javascript() {
        let v = &ui()["explained"];
        let read = |k: &str, folder: bool| -> Vec<Found> {
            v[k].as_array().unwrap().iter().filter(|f| f["cloud"] != true).map(|f| Found { path: f["path"].as_str().unwrap().into(), size: f["size"].as_f64().unwrap() as u64, folder, partial: folder && f["partial"] == true }).collect()
        };
        let mut list = read("folders", true);
        list.extend(read("files", false));
        assert_eq!(serde_json::json!(markers_needed(&list)), v["markers"]);
        let present: Vec<String> = v["present"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_owned()).collect();
        let (mine, theirs) = (explain(&list, &present), v["findings"].as_array().unwrap());
        assert_eq!(mine.len(), theirs.len());
        for (m, t) in mine.iter().zip(theirs) {
            assert_eq!((catalog()[m.signature].id.as_str(), m.total, m.count as u64, m.partial), (t["id"].as_str().unwrap(), t["total"].as_u64().unwrap(), t["count"].as_u64().unwrap(), t["partial"] == true));
            let paths: Vec<&str> = m.places.iter().map(|p| p.path.as_str()).collect();
            assert_eq!(serde_json::json!(paths), serde_json::json!(t["locations"].as_array().unwrap().iter().map(|l| &l["path"]).collect::<Vec<_>>()));
        }
    }
    #[test]
    fn the_catalogue_is_complete_and_opens_only_fixed_pages() {
        let fixed = ["recycle-bin", "storage", "storage-sense", "disk-cleanup", "system-protection", "apps"];
        assert_eq!(catalog().len(), 32);
        for s in catalog() {
            assert!(!s.title.is_empty() && !s.what.is_empty() && !s.badge.is_empty() && !s.steps.is_empty() && !s.patterns.is_empty(), "{}", s.id);
            assert!(s.steps.iter().all(|t| !t.text.is_empty() && t.tool.as_ref().is_none_or(|(id, label)| fixed.contains(&id.as_str()) && !label.is_empty())), "{}", s.id);
        }
    }
}
