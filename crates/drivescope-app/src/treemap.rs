//! The folder map as tiles: a squarified treemap (Bruls, Huizing and van Wijk, "Squarified Treemaps", 2000). The same
//! rules as `drivescope-tauri/ui/treemap.js`; `test/vectors/ui.json` holds its recorded answers. The tiles come from `tree.rs`.
use crate::format;
use crate::sunburst::Arc;
use crate::tree::{BigFile, Kind, Tile, Tree};

pub const MAX_TILES: usize = 60;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
/// Space between tiles, and the side under which one is too small to see or click.
const GAP: f64 = 2.0;
const MIN_SIDE: f64 = 8.0;
impl Rect {
    fn inner(&self) -> (f64, f64) {
        (((self.x + self.w).round() - self.x.round() - GAP).max(0.0), ((self.y + self.h).round() - self.y.round() - GAP).max(0.0))
    }
    /// Too small a tile is not drawn; the Folders tab lists it.
    pub fn shown(&self) -> bool {
        let (w, h) = self.inner();
        w >= MIN_SIDE && h >= MIN_SIDE
    }
    /// Large enough to carry its name.
    pub fn readable(&self) -> bool {
        let (w, h) = self.inner();
        w >= 88.0 && h >= 44.0
    }
    /// The rectangle `t` of the way from this one to `to`.
    pub fn toward(&self, to: Rect, t: f64) -> Rect {
        let mix = |a: f64, b: f64| a + (b - a) * t;
        Rect { x: mix(self.x, to.x), y: mix(self.y, to.y), w: mix(self.w, to.w), h: mix(self.h, to.h) }
    }
    /// Where `r` goes when the space `from` is stretched over this rectangle.
    pub fn carry(&self, from: Rect, r: Rect) -> Rect {
        let (sx, sy) = (self.w / from.w.max(1e-9), self.h / from.h.max(1e-9));
        Rect { x: self.x + (r.x - from.x) * sx, y: self.y + (r.y - from.y) * sy, w: r.w * sx, h: r.h * sy }
    }
}
/// The nearest tile of `among` in a direction (dx, dy each -1, 0 or 1), measured between centres.
pub fn neighbour(rects: &[Rect], among: impl Fn(usize) -> bool, at: usize, dx: f64, dy: f64) -> Option<usize> {
    let centre = |r: &Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let (x, y) = centre(rects.get(at)?);
    let mut best: Option<(f64, usize)> = None;
    for (i, r) in rects.iter().enumerate().filter(|(i, _)| *i != at && among(*i)) {
        let (cx, cy) = centre(r);
        let (ahead, aside) = ((cx - x) * dx + (cy - y) * dy, ((cx - x) * dy).abs() + ((cy - y) * dx).abs());
        let cost = ahead + 2.0 * aside;
        if ahead > 0.5 && best.is_none_or(|b| cost < b.0) {
            best = Some((cost, i));
        }
    }
    best.map(|b| b.1)
}
impl Rect {
    pub fn holds(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// Rectangles with areas in proportion to `values` (largest first) that fill a `width` by `height` box. Rows are laid
/// along the shorter side of the space left, adding tiles while that does not worsen the worst shape in the row.
pub fn layout(values: &[f64], width: f64, height: f64) -> Vec<Rect> {
    let mut out = vec![Rect::default(); values.len()];
    let mut order: Vec<usize> = (0..values.len()).filter(|&i| values[i].is_finite() && values[i] > 0.0).collect();
    order.sort_by(|&a, &b| values[b].total_cmp(&values[a]).then(a.cmp(&b)));
    let total: f64 = order.iter().map(|&i| values[i]).sum();
    if order.is_empty() || width <= 0.0 || height <= 0.0 {
        return out;
    }
    let scale = width * height / total;
    let (mut x, mut y, mut w, mut h, mut at) = (0.0, 0.0, width, height, 0);
    // The worst shape in a row of this total area, largest and smallest tile, along a side of this length.
    let worst = |sum: f64, most: f64, least: f64, side: f64| (side * side * most / (sum * sum)).max(sum * sum / (side * side * least));
    while at < order.len() {
        let side = w.min(h);
        let first = values[order[at]] * scale;
        let (mut row, mut sum, mut least) = (vec![(order[at], first)], first, first);
        at += 1;
        while at < order.len() {
            let next = values[order[at]] * scale;
            if worst(sum + next, first, least.min(next), side) > worst(sum, first, least, side) {
                break;
            }
            row.push((order[at], next));
            sum += next;
            least = least.min(next);
            at += 1;
        }
        // The final strip takes whatever is left, so rounding cannot leave a gap.
        let last = at >= order.len();
        let upright = w >= h;
        let strip = match (last, upright) {
            (true, true) => w,
            (true, false) => h,
            (false, true) => sum / h,
            (false, false) => sum / w,
        };
        let (mut along, end) = if upright { (y, y + h) } else { (x, x + w) };
        let n = row.len();
        for (k, (i, area)) in row.into_iter().enumerate() {
            let tile = if last && k == n - 1 { end - along } else { area / strip };
            out[i] = if upright { Rect { x, y: along, w: strip, h: tile } } else { Rect { x: along, y, w: tile, h: strip } };
            along += tile;
        }
        if upright {
            x += strip;
            w -= strip;
        } else {
            y += strip;
            h -= strip;
        }
    }
    out
}

/// What is in the folder at `index` as at most `MAX_TILES` tiles, each with its share of the folder. They are arcs of
/// ring 1, so the list beside the map and the keyboard treat both kinds of map alike.
pub fn tiles(tree: &Tree, index: usize, files: &[BigFile]) -> Vec<Arc> {
    let mut all = tree.tiles(index, files);
    if all.len() > MAX_TILES {
        let small = all.split_off(MAX_TILES - 1);
        let count = small.len() as u64;
        all.push(Tile { kind: Kind::More, name: format!("{} smaller items", format::count(count)), size: small.iter().map(|t| t.size).sum(), index: 0, path: String::new(), partial: false, count });
    }
    let total = tree.nodes[index].size as f64;
    all.into_iter().enumerate().map(|(branch, tile)| Arc { share: if total > 0.0 { tile.size as f64 / total } else { 0.0 }, tile, start: 0.0, end: 0.0, ring: 1, parent: None, branch }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectors::{close, ui};

    #[test]
    fn rectangles_match_the_javascript() {
        let v = ui();
        let cases = v["layouts"].as_array().unwrap();
        assert!(cases.len() >= 18);
        for c in cases {
            let values: Vec<f64> = c["values"].as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect();
            for (m, t) in layout(&values, c["w"].as_f64().unwrap(), c["h"].as_f64().unwrap()).iter().zip(c["rects"].as_array().unwrap()) {
                assert!(close(m.x, &t[0]) && close(m.y, &t[1]) && close(m.w, &t[2]) && close(m.h, &t[3]), "{m:?} {t}");
            }
        }
    }
    #[test]
    fn arrow_keys_find_the_tile_beside() {
        let r = |x, y| Rect { x, y, w: 50.0, h: 50.0 };
        let grid = [r(0.0, 0.0), r(50.0, 0.0), r(0.0, 50.0), r(50.0, 50.0)];
        assert_eq!(neighbour(&grid, |_| true, 0, 1.0, 0.0), Some(1));
        assert_eq!(neighbour(&grid, |_| true, 0, 0.0, 1.0), Some(2));
        assert_eq!(neighbour(&grid, |_| true, 3, -1.0, 0.0), Some(2));
        assert_eq!(neighbour(&grid, |_| true, 0, -1.0, 0.0), None);
        assert_eq!(neighbour(&grid, |i| i != 1, 0, 1.0, 0.0), Some(3));
    }
    #[test]
    fn tiles_too_small_to_see_are_left_out() {
        let r = |w, h| Rect { x: 0.0, y: 0.0, w, h };
        assert!(r(10.0, 10.0).shown() && !r(9.0, 40.0).shown() && r(90.0, 46.0).readable() && !r(89.0, 46.0).readable());
        let half = r(100.0, 80.0).toward(Rect { x: 50.0, y: 0.0, w: 0.0, h: 80.0 }, 0.5);
        assert_eq!(half, Rect { x: 25.0, y: 0.0, w: 50.0, h: 80.0 });
        assert_eq!(half.carry(r(100.0, 80.0), Rect { x: 50.0, y: 40.0, w: 10.0, h: 10.0 }), Rect { x: 50.0, y: 40.0, w: 5.0, h: 10.0 });
    }
    #[test]
    fn a_crowded_folder_keeps_sixty_tiles() {
        let c = &ui()["tiles"];
        let tree = Tree::read(&c["tree"]).unwrap();
        let files: Vec<BigFile> = c["files"].as_array().unwrap().iter().map(|f| BigFile { name: f["name"].as_str().unwrap().into(), path: f["path"].as_str().unwrap().into(), size: f["size"].as_u64().unwrap() }).collect();
        let (mine, theirs) = (tiles(&tree, 0, &files), c["out"].as_array().unwrap());
        assert_eq!((mine.len(), theirs.len()), (60, 60));
        for (m, t) in mine.iter().zip(theirs) {
            assert_eq!((m.tile.name.as_str(), m.tile.size), (t[1].as_str().unwrap(), t[2].as_u64().unwrap()));
            assert!(close(m.share, &t[3]));
        }
    }
}
