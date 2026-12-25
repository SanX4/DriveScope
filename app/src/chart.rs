//! Draws the round chart (the drive's gauge, or the sunburst map) into an image. No window code here.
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

/// A ring segment, `gap` pixels narrower all round so neighbours are kept apart by an even line of the island.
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
    let (go, gi) = (gap / outer, gap / inner);
    let mid = (a0 + a1) / 2.0;
    line_arc(&mut b, f, outer, (a0 + go).min(mid), (a1 - go).max(mid), true);
    line_arc(&mut b, f, inner, (a1 - gi).max(mid), (a0 + gi).min(mid), false);
    b.close();
    b.finish()
}

/// The drive as a ring: `share` of it filled.
pub fn gauge(pm: &mut PixmapMut, f: &Frame, share: f64) {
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
            pm.stroke_path(&p, &paint(c, 1.0), &Stroke { width: width as f32, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None);
        }
    };
    ring(TAU, track);
    if share > 0.002 {
        ring(TAU * share.min(1.0), colour);
    }
}

/// How a layout is placed while the map moves into or out of one of its folders.
#[derive(Clone, Copy)]
pub enum Lens {
    Still,
    /// Moving into the span `start..end` that sits on ring `ring`: at 1 it fills the chart.
    Into { start: f64, end: f64, ring: f64, t: f64 },
    /// The whole chart drawn small, inside that span: at 1 it is in its own place.
    From { start: f64, end: f64, ring: f64, t: f64 },
    /// Growing clockwise from the top.
    Sweep(f64),
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
impl Lens {
    fn place(&self, a: &Arc) -> (f64, f64, f64) {
        let ring = a.ring as f64;
        match *self {
            Lens::Still => (a.start, a.end, ring),
            Lens::Sweep(t) => (a.start * t, a.end * t, ring),
            Lens::Into { start, end, ring: k, t } => {
                let to = |x: f64| ((x - start) / (end - start)).clamp(0.0, 1.0) * TAU;
                (lerp(a.start, to(a.start), t), lerp(a.end, to(a.end), t), ring - k * t)
            }
            Lens::From { start, end, ring: k, t } => {
                let from = |x: f64| start + x / TAU * (end - start);
                (lerp(from(a.start), a.start, t), lerp(from(a.end), a.end, t), ring + k * (1.0 - t))
            }
        }
    }
}

/// Draws the arcs. `lit` is the arc pointed at (the rest step back), `focus` the one the keyboard is on.
pub fn map(pm: &mut PixmapMut, f: &Frame, arcs: &[Arc], lens: Lens, alpha: f32, lit: Option<usize>, focus: Option<usize>) {
    let gap = 1.0 * f.scale;
    for (i, a) in arcs.iter().enumerate() {
        let (a0, a1, ring) = lens.place(a);
        let (inner, outer) = (f.r.inner(ring), f.r.inner(ring + 1.0));
        let Some(path) = segment(f, inner, outer, a0, a1, gap) else { continue };
        let base = f.palette.on_ring(a.tile.kind, a.branch, a.ring);
        let colour = match lit {
            // The item pointed at shows its full colour, on which its name still reads.
            Some(l) if l == i => f.palette.hue(a.tile.kind, a.branch),
            Some(l) if !on_the_way(arcs, l, i) => mix(base, f.palette.back, 0.42),
            _ => base,
        };
        match f.palette.contrast {
            Some(c) => outline(pm, f, &path, c, alpha, lit == Some(i)),
            None => {
                pm.fill_path(&path, &paint(colour, alpha), FillRule::Winding, Transform::identity(), None);
            }
        }
        if a.tile.partial && matches!(lens, Lens::Still) {
            // A folder that was not fully read has a dotted outer edge.
            let mut b = PathBuilder::new();
            let r = outer - gap - 2.0 * f.scale;
            line_arc(&mut b, f, r, a0 + 2.0 * gap / r, (a1 - 2.0 * gap / r).max(a0 + 2.0 * gap / r), true);
            if let Some(p) = b.finish() {
                dotted(pm, f, &p, alpha);
            }
        }
    }
    if let Some(a) = focus.and_then(|i| arcs.get(i)) {
        if let Some(p) = segment(f, f.r.inner(a.ring as f64), f.r.inner(a.ring as f64 + 1.0), a.start, a.end, gap) {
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
pub fn tiles(pm: &mut PixmapMut, f: &Frame, arcs: &[Arc], rects: &[Rect], place: impl Fn(Rect) -> Rect, alpha: f32, lit: Option<usize>, focus: Option<usize>) {
    let gap = (3.0 * f.scale).round();
    for (i, (a, r)) in arcs.iter().zip(rects).enumerate() {
        if !r.shown() {
            continue;
        }
        let r = place(*r);
        // Whole pixels, so every gap is equally sharp.
        let (x, y) = ((r.x * f.scale).round(), (r.y * f.scale).round());
        let (w, h) = (((r.x + r.w) * f.scale).round() - x - gap, ((r.y + r.h) * f.scale).round() - y - gap);
        if w < 1.0 || h < 1.0 {
            continue;
        }
        let round = 8.0 * f.scale as f32;
        let Some(path) = rounded(x as f32, y as f32, w as f32, h as f32, round) else { continue };
        if let Some(c) = f.palette.contrast {
            outline(pm, f, &path, c, alpha, lit == Some(i));
        } else {
            let base = f.palette.hue(a.tile.kind, a.branch);
            let colour = if lit == Some(i) { base } else { mix(base, f.palette.back, 0.16) };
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
/// `i` is the arc `lit`, one it sits on, or one that sits on it.
fn on_the_way(arcs: &[Arc], lit: usize, i: usize) -> bool {
    let above = |mut from: usize, to: usize| loop {
        if from == to {
            return true;
        }
        match arcs[from].parent {
            Some(p) => from = p,
            None => return false,
        }
    };
    above(lit, i) || above(i, lit)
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
