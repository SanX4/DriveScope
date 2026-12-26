//! Draws the round chart (the drive's gauge, or the sunburst map) into an image. No window code here.
use crate::morph::{Glow, Shape};
use crate::sunburst::{Arc, Radii, TAU};
use crate::tree::Kind;
use crate::treemap::Rect;
use tiny_skia::{Color, FillRule, LineCap, Paint, Path, PathBuilder, PixmapMut, Stroke, StrokeDash, Transform};

pub type Rgb = [u8; 3];
/// The map's colours, as `ui/theme.slint` gives them.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Palette {
    /// One per top-level item, repeated after the last.
    pub hues: Vec<Rgb>,
    /// How far each ring's colour is towards `back`, from the inside out.
    pub rings: Vec<f32>,
    pub file: Rgb,
    pub files: Rgb,
    pub rest: Rgb,
    /// What the map lies on.
    pub back: Rgb,
    pub track: Rgb,
    pub accent: Rgb,
    pub mark: Rgb,
    /// The gauge's radius in window units.
    pub gauge: f64,
    pub contrast: Option<Contrast>,
}
impl Palette {
    pub fn hue(&self, kind: Kind, branch: usize) -> Rgb {
        match kind {
            Kind::Folder => self.hues.get(branch % self.hues.len().max(1)).copied().unwrap_or_default(),
            Kind::File => self.file,
            Kind::Files => self.files,
            Kind::Rest | Kind::More => self.rest,
        }
    }
    /// The colour of an item on `ring`, counted from 1.
    pub fn on_ring(&self, kind: Kind, branch: usize, ring: usize) -> Rgb {
        let away = self.rings.get(ring - 1).or(self.rings.last()).copied().unwrap_or(0.0);
        mix(self.hue(kind, branch), self.back, away)
    }
}
/// `a` blended towards `b` by `t` (0 to 1).
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// The system's colours while a high-contrast theme is on: shapes are then outlines, never told apart by colour.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Contrast {
    pub back: Rgb,
    pub text: Rgb,
    pub high: Rgb,
    pub high_text: Rgb,
    pub dim: Rgb,
}

fn paint(c: Rgb, alpha: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, alpha.clamp(0.0, 1.0)).unwrap_or(Color::BLACK));
    p
}

/// How round an arc's corners are, and how far the folder pointed at slides out, in window units.
const CORNER: f64 = 4.0;
const SLIDE: f64 = 3.0;

/// Where the chart sits in its image, in image pixels.
#[derive(Clone, Copy)]
pub struct Frame<'a> {
    pub cx: f64,
    pub cy: f64,
    pub r: Radii,
    pub scale: f64,
    pub palette: &'a Palette,
}

fn line_arc(b: &mut PathBuilder, f: &Frame, radius: f64, from: f64, to: f64, first: bool) {
    // Short enough steps that the chord is within a twentieth of a pixel of the circle.
    let step = 2.0 * (1.0 - 0.05 / radius.max(1.0)).acos();
    let n = ((to - from).abs() / step).ceil().max(1.0) as usize;
    for i in 0..=n {
        let a = from + (to - from) * i as f64 / n as f64;
        let (x, y) = ((f.cx + radius * a.sin()) as f32, (f.cy - radius * a.cos()) as f32);
        if first && i == 0 {
            b.move_to(x, y);
        } else {
            b.line_to(x, y);
        }
    }
}

/// A ring segment with soft corners, `gap` pixels narrower all round so neighbours are kept apart by an even line of the island.
fn segment(f: &Frame, inner: f64, outer: f64, a0: f64, a1: f64, gap: f64) -> Option<Path> {
    let (inner, outer) = (inner + gap, outer - gap);
    if outer - inner < 0.3 || inner <= 0.0 || a1 <= a0 {
        return None;
    }
    let mut b = PathBuilder::new();
    if a1 - a0 >= TAU - 1e-9 {
        line_arc(&mut b, f, outer, 0.0, TAU, true);
        b.close();
        line_arc(&mut b, f, inner, TAU, 0.0, true);
        b.close();
        return b.finish();
    }
    let mid = (a0 + a1) / 2.0;
    // `off` pixels in from the side that starts (or ends) the segment, at `radius`.
    let from = |radius: f64, off: f64| (a0 + (gap + off) / radius).min(mid);
    let to = |radius: f64, off: f64| (a1 - (gap + off) / radius).max(mid);
    let soft = |radius: f64| (CORNER * f.scale).min((outer - inner) / 2.0).min(((a1 - a0) * radius / 2.0 - gap).max(0.0));
    let (co, ci) = (soft(outer), soft(inner));
    let at = |radius: f64, a: f64| ((f.cx + radius * a.sin()) as f32, (f.cy - radius * a.cos()) as f32);
    let turn = |b: &mut PathBuilder, corner: (f32, f32), end: (f32, f32)| b.quad_to(corner.0, corner.1, end.0, end.1);
    line_arc(&mut b, f, outer, from(outer, co), to(outer, co), true);
    turn(&mut b, at(outer, to(outer, 0.0)), at(outer - co, to(outer - co, 0.0)));
    let (x, y) = at(inner + ci, to(inner + ci, 0.0));
    b.line_to(x, y);
    turn(&mut b, at(inner, to(inner, 0.0)), at(inner, to(inner, ci)));
    line_arc(&mut b, f, inner, to(inner, ci), from(inner, ci), false);
    turn(&mut b, at(inner, from(inner, 0.0)), at(inner + ci, from(inner + ci, 0.0)));
    let (x, y) = at(outer - co, from(outer - co, 0.0));
    b.line_to(x, y);
    turn(&mut b, at(outer, from(outer, 0.0)), at(outer, from(outer, co)));
    b.close();
    b.finish()
}

/// The drive as a ring: `share` of it filled.
pub fn gauge(pm: &mut PixmapMut, f: &Frame, share: f64, alpha: f32) {
    let (track, colour) = f.palette.contrast.map_or((f.palette.track, f.palette.accent), |c| (c.dim, c.high));
    let width = 10.0 * f.scale;
    let radius = (f.palette.gauge * f.scale).min(f.r.outer) - width / 2.0;
    if radius <= width {
        return;
    }
    // Round ends, so a part of the ring reads as one stroke.
    let mut ring = |to: f64, c: Rgb| {
        let mut b = PathBuilder::new();
        line_arc(&mut b, f, radius, 0.0, to, true);
        if let Some(p) = b.finish() {
            pm.stroke_path(&p, &paint(c, alpha), &Stroke { width: width as f32, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None);
        }
    };
    ring(TAU, track);
    if share > 0.002 {
        ring(TAU * share.min(1.0), colour);
    }
}

/// Draws the sunburst's shapes. `edges` is how clearly partly read folders are marked.
pub fn shapes(pm: &mut PixmapMut, f: &Frame, shapes: &[Shape], edges: f32) {
    for s in shapes.iter().filter(|s| s.alpha > 0.0) {
        shape(pm, f, s, 0.0, edges);
    }
}
fn shape(pm: &mut PixmapMut, f: &Frame, s: &Shape, lit: f32, edges: f32) {
    let gap = f.scale;
    let (inner, outer) = (f.r.inner(s.low), f.r.inner(s.high));
    // Pressed flat on its way in or out, it would be no more than a stray line.
    if outer - inner < 0.3 || (s.end - s.start) * outer < 2.0 * gap + 0.5 * f.scale {
        return;
    }
    let (inner, outer) = (inner + s.out * f.scale, outer + s.out * f.scale);
    let Some(path) = segment(f, inner, outer, s.start, s.end, gap) else { return };
    match f.palette.contrast {
        Some(c) => outline(pm, f, &path, c, s.alpha, lit > 0.5),
        None => {
            pm.fill_path(&path, &paint(s.colour, s.alpha), FillRule::Winding, Transform::identity(), None);
        }
    }
    if s.partial && edges > 0.0 {
        // A folder that was not fully read has a dotted outer edge.
        let r = outer - gap - 2.0 * f.scale;
        let side = (2.0 * gap + CORNER * f.scale) / r.max(1.0);
        if r > inner && s.end - s.start > 2.0 * side {
            let mut b = PathBuilder::new();
            line_arc(&mut b, f, r, s.start + side, s.end - side, true);
            if let Some(p) = b.finish() {
                dotted(pm, f, &p, s.alpha * edges);
            }
        }
    }
}
/// How each arc should answer the pointer on `lit`: its own line of folders stays bright, what is in it slides out along
/// with it, and the rest steps back.
pub fn lights(arcs: &[Arc], lit: Option<usize>) -> Vec<Glow> {
    let on = |yes: bool| if yes { 1.0 } else { 0.0 };
    (0..arcs.len()).map(|i| lit.map_or(Glow::default(), |l| {
        let inside = above(arcs, i, l);
        Glow { lit: on(l == i), back: on(!inside && !above(arcs, l, i)), out: on(inside) }
    })).collect()
}
/// The map at rest under the light `glow`.
pub fn lit_shapes(palette: &Palette, arcs: &[Arc], mut rest: Vec<Shape>, glow: &[Glow]) -> Vec<Shape> {
    for ((s, a), g) in rest.iter_mut().zip(arcs).zip(glow) {
        // The item pointed at shows its full colour, on which its name still reads.
        s.colour = mix(mix(s.colour, palette.back, 0.42 * g.back), palette.hue(a.tile.kind, a.branch), g.lit);
        s.out = SLIDE * g.out as f64;
    }
    rest
}
/// Draws the map at rest. `rest` are its shapes as they are lit, `focus` is the arc the keyboard is on.
pub fn map(pm: &mut PixmapMut, f: &Frame, arcs: &[Arc], rest: &[Shape], glow: &[Glow], focus: Option<usize>) {
    for (i, s) in rest.iter().enumerate() {
        shape(pm, f, s, glow.get(i).map_or(0.0, |g| g.lit), 1.0);
    }
    if let Some(a) = focus.and_then(|i| arcs.get(i)) {
        if let Some(p) = segment(f, f.r.inner(a.ring as f64), f.r.inner(a.ring as f64 + 1.0), a.start, a.end, f.scale) {
            pm.stroke_path(&p, &paint(f.palette.contrast.map_or(f.palette.mark, |c| c.high), 1.0), &Stroke { width: 2.4 * f.scale as f32, ..Stroke::default() }, Transform::identity(), None);
        }
    }
}
fn outline(pm: &mut PixmapMut, f: &Frame, path: &Path, c: Contrast, alpha: f32, lit: bool) {
    let (colour, width) = if lit { (c.high, 3.0) } else { (c.text, 1.0) };
    pm.fill_path(path, &paint(c.back, alpha), FillRule::Winding, Transform::identity(), None);
    pm.stroke_path(path, &paint(colour, alpha), &Stroke { width: width * f.scale as f32, ..Stroke::default() }, Transform::identity(), None);
}
/// The edge of a folder that was not fully read.
fn dotted(pm: &mut PixmapMut, f: &Frame, path: &Path, alpha: f32) {
    let s = f.scale as f32;
    let stroke = Stroke { width: 1.4 * s, line_cap: LineCap::Butt, dash: StrokeDash::new(vec![3.0 * s, 3.0 * s], 0.0), ..Stroke::default() };
    let (colour, strength) = f.palette.contrast.map_or(([255, 255, 255], 0.32), |c| (c.text, 1.0));
    pm.stroke_path(path, &paint(colour, strength * alpha), &stroke, Transform::identity(), None);
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.quad_to(x + w, y, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.quad_to(x + w, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.quad_to(x, y + h, x, y + h - r);
    b.line_to(x, y + r);
    b.quad_to(x, y, x + r, y);
    b.close();
    b.finish()
}
/// Draws the treemap. `rects` belong to `arcs`, in window units; `place` moves them while a folder opens or closes.
pub fn tiles(pm: &mut PixmapMut, f: &Frame, arcs: &[Arc], rects: &[Rect], place: impl Fn(Rect) -> Rect, alpha: f32, glow: &[Glow], focus: Option<usize>) {
    let gap = (3.0 * f.scale).round();
    for (i, (a, r)) in arcs.iter().zip(rects).enumerate() {
        if !r.shown() {
            continue;
        }
        let r = place(*r);
        let lit = glow.get(i).map_or(0.0, |g| g.lit);
        // Whole pixels, so every gap is equally sharp.
        let (x, y) = ((r.x * f.scale).round(), (r.y * f.scale).round());
        let (w, h) = (((r.x + r.w) * f.scale).round() - x - gap, ((r.y + r.h) * f.scale).round() - y - gap);
        if w < 1.0 || h < 1.0 {
            continue;
        }
        let round = 8.0 * f.scale as f32;
        let Some(path) = rounded(x as f32, y as f32, w as f32, h as f32, round) else { continue };
        if let Some(c) = f.palette.contrast {
            outline(pm, f, &path, c, alpha, lit > 0.5);
        } else {
            let base = f.palette.hue(a.tile.kind, a.branch);
            let colour = mix(base, f.palette.back, 0.16 * (1.0 - lit));
            pm.fill_path(&path, &paint(colour, alpha), FillRule::Winding, Transform::identity(), None);
        }
        let inset = 3.0 * f.scale as f32;
        if a.tile.partial && w as f32 > 3.0 * inset && h as f32 > 3.0 * inset {
            if let Some(p) = rounded(x as f32 + inset, y as f32 + inset, w as f32 - 2.0 * inset, h as f32 - 2.0 * inset, round - 2.0) {
                dotted(pm, f, &p, alpha);
            }
        }
        if focus == Some(i) {
            let half = 1.4 * f.scale as f32;
            if let Some(p) = rounded(x as f32 + half, y as f32 + half, w as f32 - 2.0 * half, h as f32 - 2.0 * half, round) {
                pm.stroke_path(&p, &paint(f.palette.contrast.map_or(f.palette.mark, |c| c.high), 1.0), &Stroke { width: 2.0 * half, ..Stroke::default() }, Transform::identity(), None);
            }
        }
    }
}
/// Whether `from` is the arc `to` or sits on it, however far out.
fn above(arcs: &[Arc], mut from: usize, to: usize) -> bool {
    loop {
        if from == to {
            return true;
        }
        match arcs[from].parent {
            Some(p) => from = p,
            None => return false,
        }
    }
}

/// The width, up to `want`, of a one-line label of height `h` centred on the arc, or None when hardly any fits.
pub fn label_width(a: &Arc, r: &Radii, want: f64, h: f64) -> Option<f64> {
    let (angle, d) = ((a.start + a.end) / 2.0, r.mid(a.ring));
    let (x, y) = (d * angle.sin(), -d * angle.cos());
    let (inner, outer, half) = (r.inner(a.ring as f64) + 3.0, r.inner(a.ring as f64 + 1.0) - 3.0, (a.end - a.start) / 2.0);
    let inside = |px: f64, py: f64| {
        let dist = px.hypot(py);
        let off = (px.atan2(-py) - angle + 3.0 * TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
        dist > inner && dist < outer && off.abs() < half - 3.0 / dist
    };
    let fits = |w: f64| (0..=4).all(|i| {
        let px = x - w / 2.0 + w * i as f64 / 4.0;
        inside(px, y - h / 2.0) && inside(px, y + h / 2.0)
    });
    if fits(want) {
        return Some(want);
    }
    let (mut lo, mut hi) = (0.0, want);
    for _ in 0..10 {
        let m = (lo + hi) / 2.0;
        if fits(m) { lo = m } else { hi = m }
    }
    (lo >= 40.0).then_some(lo)
}
