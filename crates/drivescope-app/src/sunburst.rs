//! The geometry of the sunburst map: the same rules as `drivescope-tauri/ui/sunburst.js`, checked against its recorded answers in
//! `test/vectors/map.json`. Angles are in radians, 0 at the top and growing clockwise; ring 1 is the folder shown.
use crate::format;
use crate::tree::{BigFile, Kind, Tile, Tree};

pub const TAU: f64 = std::f64::consts::TAU;
pub const MAX_DEPTH: usize = 4;
/// Arcs thinner than this are not worth a click; they join the "smaller items" arc.
pub const MIN_ANGLE: f64 = 0.035;

#[derive(Clone)]
pub struct Arc {
    pub tile: Tile,
    pub start: f64,
    pub end: f64,
    pub ring: usize,
    /// The arc it sits on (None in ring 1), as an index into the same list.
    pub parent: Option<usize>,
    /// The position of its ring-1 ancestor, for colour.
    pub branch: usize,
    pub share: f64,
}
impl Arc {
    pub fn can_act(&self) -> bool {
        matches!(self.tile.kind, Kind::Folder | Kind::File)
    }
}

/// One folder's tiles cut into arcs that exactly fill `[start, end)`, those below the minimum merged into a last one.
fn cut(tiles: Vec<Tile>, start: f64, end: f64, min_angle: f64) -> Vec<(Tile, f64, f64)> {
    let sum: u64 = tiles.iter().map(|t| t.size).sum();
    if sum == 0 || end <= start {
        return vec![];
    }
    let (sum, span) = (sum as f64, end - start);
    let (small, mut kept): (Vec<Tile>, Vec<Tile>) = tiles.into_iter().partition(|t| span * t.size as f64 / sum < min_angle);
    if !small.is_empty() {
        let count: u64 = small.iter().map(|t| t.count.max(1)).sum();
        let name = format!("{} smaller item{}", format::count(count), if count == 1 { "" } else { "s" });
        kept.push(Tile { kind: Kind::More, name, size: small.iter().map(|t| t.size).sum(), index: 0, path: String::new(), partial: false, count });
    }
    let (mut at, mut used, last) = (start, 0u64, kept.len() - 1);
    kept.into_iter()
        .enumerate()
        .map(|(i, t)| {
            used += t.size;
            // The last arc ends exactly where the span does, so rounding leaves neither a gap nor an overlap.
            let to = if i == last { end } else { start + span * used as f64 / sum };
            let from = std::mem::replace(&mut at, to);
            (t, from, to)
        })
        .collect()
}

/// The arcs for the folder at `index`, `min_angle.len()` rings deep, ring by ring: each ring in the order of its
/// parents and then largest first. `files` are the large files directly in that folder.
pub fn arcs(tree: &Tree, index: usize, files: &[BigFile], min_angle: &[f64]) -> Vec<Arc> {
    let total = tree.nodes[index].size as f64;
    let share = |size: u64| if total > 0.0 { size as f64 / total } else { 0.0 };
    let mut out: Vec<Arc> = Vec::new();
    for (i, (tile, start, end)) in cut(tree.tiles(index, files), 0.0, TAU, min_angle[0]).into_iter().enumerate() {
        out.push(Arc { share: share(tile.size), tile, start, end, ring: 1, parent: None, branch: i });
    }
    let mut level = 0..out.len();
    for (ring, &min) in min_angle.iter().enumerate().skip(1) {
        let begin = out.len();
        for p in level {
            if out[p].tile.kind != Kind::Folder {
                continue;
            }
            let (from, to, branch) = (out[p].start, out[p].end, out[p].branch);
            for (tile, start, end) in cut(tree.tiles(out[p].tile.index, &[]), from, to, min) {
                out.push(Arc { share: share(tile.size), tile, start, end, ring: ring + 1, parent: Some(p), branch });
            }
        }
        level = begin..out.len();
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Radii {
    pub outer: f64,
    pub centre: f64,
    pub width: f64,
    pub rings: usize,
}
/// Radii for a chart `size` across: a centre hole that can hold the folder's name, then rings of equal width.
pub fn radii(size: f64, rings: usize, margin: f64, hole: f64, min_hole: f64) -> Radii {
    let rings = rings.clamp(1, MAX_DEPTH);
    let outer = (size / 2.0 - margin).max(0.0);
    let centre = (outer * 0.6).min(min_hole.max(outer * hole));
    Radii { outer, centre, width: (outer - centre) / rings as f64, rings }
}
impl Radii {
    /// The inner radius of `ring`, which may be between two rings while the map is moving.
    pub fn inner(&self, ring: f64) -> f64 {
        (self.centre + self.width * (ring - 1.0)).clamp(self.centre, self.outer)
    }
    pub fn mid(&self, ring: usize) -> f64 {
        self.centre + self.width * (ring as f64 - 0.5)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Right,
    Left,
    Home,
    End,
    In,
    Out,
}
/// Which arc a key moves to: Left and Right walk along the ring, In goes to the arc below, Out to its largest subfolder.
pub fn neighbour(items: &[Arc], at: usize, to: Move) -> Option<usize> {
    let here = items.get(at)?;
    let siblings: Vec<usize> = (0..items.len()).filter(|&i| items[i].parent == here.parent && items[i].can_act()).collect();
    let i = siblings.iter().position(|&s| s == at);
    let n = siblings.len();
    match to {
        Move::Right => i.filter(|_| n > 1).map(|i| siblings[(i + 1) % n]),
        Move::Left => i.filter(|_| n > 1).map(|i| siblings[(i + n - 1) % n]),
        Move::Home => siblings.first().copied(),
        Move::End => siblings.last().copied(),
        Move::In => here.parent,
        Move::Out => (0..items.len()).find(|&j| items[j].parent == Some(at) && items[j].can_act()),
    }
}

/// The arc under a point given from the centre of the chart.
pub fn hit(items: &[Arc], r: &Radii, dx: f64, dy: f64) -> Option<usize> {
    let distance = dx.hypot(dy);
    if distance < r.centre || distance >= r.outer || r.width <= 0.0 {
        return None;
    }
    let ring = ((distance - r.centre) / r.width) as usize + 1;
    let angle = dx.atan2(-dy).rem_euclid(TAU);
    items.iter().position(|a| a.ring == ring && a.start <= angle && angle < a.end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn vectors() -> Value {
        serde_json::from_str(include_str!("../../../test/vectors/map.json")).unwrap()
    }
    fn near(a: f64, b: &Value) -> bool {
        (a - b.as_f64().unwrap()).abs() < 1e-9
    }

    #[test]
    fn arcs_match_the_recorded_javascript() {
        let v = vectors();
        let mut checked = 0;
        for case in v["maps"].as_array().unwrap() {
            let tree = Tree::read(&case["tree"]).unwrap();
            let files: Vec<BigFile> = case["files"].as_array().unwrap().iter().map(|f| BigFile { name: f["name"].as_str().unwrap().into(), path: f["path"].as_str().unwrap().into(), size: f["size"].as_u64().unwrap() }).collect();
            for call in case["calls"].as_array().unwrap() {
                let index = call["index"].as_u64().unwrap() as usize;
                assert_eq!(tree.path(index), call["path"].as_str().unwrap());
                let min: Vec<f64> = call["minAngle"].as_array().unwrap().iter().map(|m| m.as_f64().unwrap()).collect();
                let got = arcs(&tree, index, if index == 0 { &files } else { &[] }, &min);
                let want = call["items"].as_array().unwrap();
                assert_eq!(got.len(), want.len());
                let ids: Vec<&str> = want.iter().map(|w| w["id"].as_str().unwrap()).collect();
                for (g, w) in got.iter().zip(want) {
                    let kind = match g.tile.kind {
                        Kind::Folder => "folder",
                        Kind::File => "file",
                        Kind::Files => "files",
                        Kind::Rest => "rest",
                        Kind::More => "more",
                    };
                    assert_eq!((kind, g.tile.name.as_str(), g.tile.size), (w["kind"].as_str().unwrap(), w["name"].as_str().unwrap(), w["size"].as_u64().unwrap()));
                    assert_eq!((g.ring as u64, g.branch as u64), (w["ring"].as_u64().unwrap(), w["branch"].as_u64().unwrap()));
                    assert_eq!(g.parent.map(|p| ids[p]), w["parent"].as_str());
                    assert!(near(g.start, &w["start"]) && near(g.end, &w["end"]) && near(g.share, &w["share"]));
                    checked += 1;
                }
                for step in call["moves"].as_array().unwrap() {
                    let at = ids.iter().position(|i| *i == step[0].as_str().unwrap()).unwrap();
                    let to = [("ArrowRight", Move::Right), ("ArrowLeft", Move::Left), ("Home", Move::Home), ("End", Move::End), ("ArrowUp", Move::In), ("ArrowDown", Move::Out)].into_iter().find(|k| k.0 == step[1].as_str().unwrap()).unwrap().1;
                    assert_eq!(neighbour(&got, at, to).map(|i| ids[i]), step[2].as_str(), "{step}");
                }
            }
        }
        assert!(checked > 300, "only {checked} arcs were compared");
    }

    #[test]
    fn radii_match_the_recorded_javascript() {
        for c in vectors()["radii"].as_array().unwrap() {
            let r = radii(c["size"].as_f64().unwrap(), c["depth"].as_u64().unwrap() as usize, 4.0, 0.26, 38.0);
            assert!(near(r.outer, &c["outer"]) && near(r.centre, &c["centre"]) && near(r.width, &c["width"]));
        }
    }

    #[test]
    fn text_matches_the_recorded_javascript() {
        let v = vectors();
        for c in v["sizes"].as_array().unwrap() {
            assert_eq!(format::size(c[0].as_u64().unwrap()), c[1].as_str().unwrap(), "{c}");
        }
        for c in v["percents"].as_array().unwrap() {
            assert_eq!(format::percent(c[0].as_f64().unwrap()), c[1].as_str().unwrap(), "{c}");
        }
    }

    #[test]
    fn a_point_finds_the_arc_drawn_there() {
        let v = vectors();
        let tree = Tree::read(&v["maps"][0]["tree"]).unwrap();
        let r = radii(700.0, 3, 4.0, 0.26, 38.0);
        let items = arcs(&tree, 0, &[], &[MIN_ANGLE; 3]);
        for (i, a) in items.iter().enumerate() {
            let (angle, d) = ((a.start + a.end) / 2.0, r.mid(a.ring));
            assert_eq!(hit(&items, &r, d * angle.sin(), -d * angle.cos()), Some(i));
        }
        assert_eq!(hit(&items, &r, 0.0, 0.0), None);
        assert_eq!(hit(&items, &r, 400.0, 0.0), None);
    }

    #[test]
    fn malformed_trees_are_refused() {
        for text in [r#"{"nodes":[]}"#, r#"{"nodes":[[0,"C:\\",1,1,0,0]]}"#, r#"{"nodes":[[-1,"C:\\",1,1,0,0],[1,"a",1,1,0,0]]}"#, r#"{"nodes":[[-1,"C:\\",1,1,0,0],[0,"a\\b",1,1,0,0]]}"#, r#"{"nodes":[[-1,"C:\\",-1,1,0,0]]}"#, "null"] {
            assert!(Tree::read(&serde_json::from_str(text).unwrap()).is_none(), "{text}");
        }
    }
}
