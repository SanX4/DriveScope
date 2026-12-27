//! How the sunburst moves: every arc is one shape that travels from where it is to where it belongs, so a folder that
//! opens, closes or gains a ring is the same shape before and after. No window code here.
use crate::chart::{mix, Palette, Rgb};
use crate::sunburst::{Arc, Radii, TAU};
use crate::tree::Kind;

/// What an arc stands for, the same in every layout: its kind, the folder it is or lies in, and a file's path.
#[derive(Clone, PartialEq, Debug)]
pub struct Key(usize, Kind, String);

/// An arc as it is drawn. Rings are counted from 1 and may be between two while the map moves.
#[derive(Clone, PartialEq, Debug)]
pub struct Shape {
    pub key: Key,
    pub start: f64,
    pub end: f64,
    /// Its inner and outer edge, in rings.
    pub low: f64,
    pub high: f64,
    pub colour: Rgb,
    pub alpha: f32,
    /// How far it has slid out of its place, in window units.
    pub out: f64,
    pub partial: bool,
}
impl Shape {
    /// Whether it cannot be seen on a map of `rings` rings: too thin, in the middle, or past the edge.
    fn hidden(&self, rings: f64) -> bool {
        self.end - self.start < 1e-4 || self.high - self.low < 1e-3 || self.high < 1.001 || self.low > rings + 0.999 || self.alpha <= 0.0
    }
    fn toward(&self, to: &Shape, t: f64) -> Shape {
        let at = |a: f64, b: f64| a + (b - a) * t;
        Shape {
            key: to.key.clone(), partial: to.partial,
            start: at(self.start, to.start), end: at(self.end, to.end), low: at(self.low, to.low), high: at(self.high, to.high),
            colour: mix(self.colour, to.colour, t as f32), alpha: at(self.alpha as f64, to.alpha as f64) as f32, out: at(self.out, to.out),
        }
    }
}

/// The arcs of the folder `folder` in their own places.
pub fn rest(arcs: &[Arc], folder: usize, palette: &Palette) -> Vec<Shape> {
    arcs.iter().map(|a| {
        let place = if a.tile.kind == Kind::Folder { a.tile.index } else { a.parent.map_or(folder, |p| arcs[p].tile.index) };
        Shape {
            key: Key(place, a.tile.kind, a.tile.path.clone()), start: a.start, end: a.end, low: a.ring as f64, high: a.ring as f64 + 1.0,
            colour: palette.on_ring(a.tile.kind, a.branch, a.ring), alpha: 1.0, out: 0.0, partial: a.tile.partial,
        }
    }).collect()
}

/// Where one of two maps lies in the other: the angles and the ring of the arc that opens.
#[derive(Clone, Copy)]
pub struct Span {
    pub start: f64,
    pub end: f64,
    pub ring: f64,
}
impl Span {
    pub fn of(a: &Arc) -> Span {
        Span { start: a.start, end: a.end, ring: a.ring as f64 }
    }
    /// A place on the outer map, seen from inside the span: what lies beside it is pressed flat against its edges.
    fn inside(&self, s: &Shape) -> Shape {
        let to = |x: f64| ((x - self.start) / (self.end - self.start).max(1e-9)).clamp(0.0, 1.0) * TAU;
        Shape { start: to(s.start), end: to(s.end), low: s.low - self.ring, high: s.high - self.ring, ..s.clone() }
    }
    /// A place on the inner map, seen from outside.
    fn outside(&self, s: &Shape) -> Shape {
        let from = |x: f64| self.start + x / TAU * (self.end - self.start);
        Shape { start: from(s.start), end: from(s.end), low: s.low + self.ring, high: s.high + self.ring, ..s.clone() }
    }
}
/// How the map before is related to the one after.
#[derive(Clone, Copy)]
pub enum Way {
    /// The new folder is this arc of the old map.
    In(Span),
    /// The old folder is this arc of the new map, or lies in it.
    Out(Span),
    /// The same folder with other rings, or two folders that share nothing on the map.
    Same,
}

struct Moving {
    from: Shape,
    to: Shape,
    /// The part of the whole time before it starts.
    wait: f64,
}
pub struct Morph {
    moving: Vec<Moving>,
    /// How many rings fill the map, before and after.
    rings: (f64, f64),
    /// The longest wait.
    last: f64,
}

/// Starts from rest, moves off quickly and settles without a bump: a critically damped spring that arrives at 1.
pub fn spring(t: f64) -> f64 {
    const STIFF: f64 = 8.0;
    let at = |t: f64| 1.0 - (1.0 + STIFF * t) * (-STIFF * t).exp();
    at(t.clamp(0.0, 1.0)) / at(1.0)
}

impl Morph {
    /// From what is on screen now to a new layout. A shape in both travels; the others come from, or go to, the place
    /// they would have on the other map, and fade only where that place can be seen.
    pub fn new(now: Vec<Shape>, next: Vec<Shape>, way: Way, rings: (f64, f64)) -> Morph {
        let mut arriving = Vec::new();
        let mut left: Vec<Option<Shape>> = now.into_iter().map(Some).collect();
        for to in next {
            let from = left.iter_mut().find(|s| s.as_ref().is_some_and(|s| s.key == to.key)).and_then(Option::take).unwrap_or_else(|| {
                let mut from = match way {
                    Way::In(s) => s.outside(&to),
                    Way::Out(s) => s.inside(&to),
                    Way::Same => to.clone(),
                };
                if !from.hidden(rings.0) {
                    from.alpha = 0.0;
                }
                from
            });
            arriving.push(Moving { from, to, wait: 0.0 });
        }
        let mut moving: Vec<Moving> = left.into_iter().flatten().map(|from| {
            let mut to = match way {
                Way::In(s) => s.inside(&from),
                Way::Out(s) => s.outside(&from),
                Way::Same => from.clone(),
            };
            if !to.hidden(rings.1) {
                to.alpha = 0.0;
            }
            Moving { from, to, wait: 0.0 }
        }).collect();
        // What leaves lies under what stays.
        moving.append(&mut arriving);
        Morph { moving, rings, last: 0.0 }
    }
    /// The map unfolding clockwise from the top, each ring growing out of the one inside it a moment later.
    pub fn unfold(next: Vec<Shape>, rings: f64) -> Morph {
        const STEP: f64 = 0.1;
        let moving: Vec<Moving> = next.into_iter().map(|to| Moving { from: Shape { start: 0.0, end: 0.0, high: to.low, ..to.clone() }, wait: (to.low - 1.0) * STEP, to }).collect();
        Morph { last: moving.iter().map(|m| m.wait).fold(0.0, f64::max), moving, rings: (rings, rings) }
    }
    /// The shapes, and the number of rings that fill the map, when the part `t` of the time has passed.
    pub fn at(&self, t: f64) -> (Vec<Shape>, f64) {
        let shapes = self.moving.iter().map(|m| m.from.toward(&m.to, spring((t - m.wait) / (1.0 - self.last)))).collect();
        (shapes, self.rings.0 + (self.rings.1 - self.rings.0) * spring(t))
    }
}
/// The radii of a map that `rings` rings fill, a number that may be between two.
pub fn radii(r: Radii, rings: f64) -> Radii {
    Radii { width: (r.outer - r.centre) / rings.max(1.0), ..r }
}

/// How an arc answers the pointer, each from 0 to 1: `lit` it is pointed at, `back` it steps back for another one, `out` it
/// slides out with the folder pointed at.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Glow {
    pub lit: f32,
    pub back: f32,
    pub out: f32,
}
/// Moves every arc's light `dt` of a `time` towards what is wanted; whether any still has a way to go.
pub fn glow(now: &mut Vec<Glow>, want: &[Glow], dt: f64, time: f64) -> bool {
    now.resize(want.len(), Glow::default());
    // A third of the time as the time constant: 95% of the way when it is over.
    let k = if time <= 0.0 { 1.0 } else { 1.0 - (-3.0 * dt / time).exp() as f32 };
    let mut busy = false;
    for (n, w) in now.iter_mut().zip(want) {
        for (n, w) in [(&mut n.lit, w.lit), (&mut n.back, w.back), (&mut n.out, w.out)] {
            *n += (w - *n) * k;
            if (w - *n).abs() < 0.01 {
                *n = w;
            } else {
                busy = true;
            }
        }
    }
    busy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sunburst::arcs;
    use crate::tree::Tree;

    fn tree() -> Tree {
        Tree::read(&serde_json::json!({ "nodes": [
            [-1, "C:\\", 1000, 9, 0, 0], [0, "a", 600, 5, 0, 0], [0, "b", 400, 4, 0, 0],
            [1, "x", 400, 3, 0, 0], [1, "y", 200, 2, 0, 0], [3, "deep", 400, 3, 0, 0]
        ] })).unwrap()
    }
    fn shapes(folder: usize, rings: usize) -> Vec<Shape> {
        let palette = Palette { hues: vec![[200, 0, 0], [0, 200, 0]], rings: vec![0.0], ..Palette::default() };
        rest(&arcs(&tree(), folder, &[], &vec![0.01; rings]), folder, &palette)
    }
    fn span(folder: usize) -> Span {
        Span::of(arcs(&tree(), 0, &[], &[0.01; 3]).iter().find(|a| a.tile.index == folder).unwrap())
    }
    fn close(a: &[Shape], b: &[Shape]) {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        for b in b {
            let a = a.iter().find(|a| a.key == b.key).expect("a shape is missing");
            assert!(near(a.start, b.start) && near(a.end, b.end) && near(a.low, b.low) && near(a.high, b.high) && a.colour == b.colour && a.alpha == b.alpha, "{a:?} is not {b:?}");
        }
    }

    #[test]
    fn a_morph_starts_on_the_old_map_and_ends_on_the_new_one() {
        for (old, new, way) in [(0, 1, Way::In(span(1))), (1, 0, Way::Out(span(1))), (0, 3, Way::In(span(3))), (3, 0, Way::Out(span(3))), (1, 2, Way::Same)] {
            let (before, after) = (shapes(old, 3), shapes(new, 3));
            let m = Morph::new(before.clone(), after.clone(), way, (3.0, 3.0));
            close(&m.at(0.0).0, &before);
            close(&m.at(1.0).0, &after);
            // Whatever else there is at either end cannot be seen.
            assert!(m.at(1.0).0.iter().all(|s| after.iter().any(|a| a.key == s.key) || s.hidden(3.0)));
            assert!(m.at(0.0).0.iter().all(|s| before.iter().any(|a| a.key == s.key) || s.hidden(3.0)));
        }
    }

    #[test]
    fn opening_a_folder_carries_its_contents_along_without_fading() {
        let m = Morph::new(shapes(0, 3), shapes(1, 3), Way::In(span(1)), (3.0, 3.0));
        for t in [0.1, 0.5, 0.9] {
            assert!(m.at(t).0.iter().all(|s| s.alpha == 1.0));
        }
    }

    #[test]
    fn a_morph_cut_short_goes_on_from_where_it_was() {
        let half = Morph::new(shapes(0, 3), shapes(1, 3), Way::In(span(1)), (3.0, 3.0)).at(0.4).0;
        let back = Morph::new(half.clone(), shapes(0, 3), Way::Out(span(1)), (3.0, 3.0));
        close(&back.at(0.0).0, &half);
        close(&back.at(1.0).0, &shapes(0, 3));
    }

    #[test]
    fn another_ring_slides_in_past_the_edge() {
        let m = Morph::new(shapes(0, 2), shapes(0, 3), Way::Same, (2.0, 3.0));
        assert!(m.at(0.5).0.iter().all(|s| s.alpha == 1.0));
        assert_eq!((m.at(0.0).1, m.at(1.0).1), (2.0, 3.0));
    }

    #[test]
    fn the_map_unfolds_from_nothing_to_its_place() {
        let m = Morph::unfold(shapes(0, 3), 3.0);
        assert!(m.at(0.0).0.iter().all(|s| s.hidden(3.0)));
        close(&m.at(1.0).0, &shapes(0, 3));
    }

    #[test]
    fn the_spring_never_turns_back() {
        let v: Vec<f64> = (0..=200).map(|i| spring(i as f64 / 200.0)).collect();
        assert_eq!((v[0], v[200]), (0.0, 1.0));
        assert!(v.windows(2).all(|w| w[0] <= w[1]));
        assert!(v[1] < 0.005, "it starts from rest");
    }

    #[test]
    fn light_settles_and_is_at_once_without_motion() {
        let want = [Glow { lit: 1.0, back: 0.0, out: 1.0 }, Glow { lit: 0.0, back: 1.0, out: 0.0 }];
        let mut now = vec![];
        assert!(glow(&mut now, &want, 0.016, 0.15));
        assert!(now[0].lit > 0.1 && now[0].lit < 0.9);
        while glow(&mut now, &want, 0.016, 0.15) {}
        assert_eq!(now, want);
        assert!(!glow(&mut now, &[Glow::default(); 2], 0.0, 0.0));
        assert_eq!(now, [Glow::default(); 2]);
    }
}
