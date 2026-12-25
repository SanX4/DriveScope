//! Draws the round chart (the drive's gauge, or the sunburst map) into an image. No window code here.
use crate::sunburst::{Arc, Radii, TAU};
use crate::tree::Kind;
use tiny_skia::{Color, FillRule, LineCap, Paint, Path, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};

pub type Rgb = [u8; 3];
/// One hue per top-level item, repeated after six. Outer rings use the same hue, darker.
pub const HUES: [Rgb; 6] = [[72, 122, 222], [46, 148, 142], [128, 104, 208], [184, 98, 142], [182, 142, 62], [82, 152, 98]];
const SHADE: [f32; 4] = [1.0, 0.76, 0.58, 0.45];
const TRACK: Rgb = [30, 32, 36];
const ACCENT: Rgb = [169, 201, 255];

pub fn hue(kind: Kind, branch: usize) -> Rgb {
    match kind {
        Kind::Folder => HUES[branch % HUES.len()],
        Kind::File => [122, 128, 140],
        Kind::Files => [84, 88, 98],
        Kind::Rest | Kind::More => [56, 59, 66],
    }
}

fn paint(c: Rgb, alpha: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, alpha.clamp(0.0, 1.0)).unwrap_or(Color::BLACK));
    p
}

/// Where the chart sits in its image, in image pixels.
#[derive(Clone, Copy)]
pub struct Frame {
    pub cx: f64,
    pub cy: f64,
    pub r: Radii,
    pub scale: f64,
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

/// A ring segment, `gap` pixels narrower all round so neighbours are kept apart by an even black line.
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
pub fn gauge(pm: &mut Pixmap, f: &Frame, share: f64, colour: Rgb) {
    let outer = f.r.outer * 0.86;
    let inner = outer - 12.0 * f.scale;
    if let Some(p) = segment(f, inner, outer, 0.0, TAU, 0.0) {
        pm.fill_path(&p, &paint(TRACK, 1.0), FillRule::Winding, Transform::identity(), None);
    }
    if let Some(p) = segment(f, inner, outer, 0.0, TAU * share.clamp(0.0, 1.0), 0.0) {
        pm.fill_path(&p, &paint(colour, 1.0), FillRule::Winding, Transform::identity(), None);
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
pub fn map(pm: &mut Pixmap, f: &Frame, arcs: &[Arc], lens: Lens, alpha: f32, lit: Option<usize>, focus: Option<usize>) {
    let gap = 0.9 * f.scale;
    for (i, a) in arcs.iter().enumerate() {
        let (a0, a1, ring) = lens.place(a);
        let (inner, outer) = (f.r.inner(ring), f.r.inner(ring + 1.0));
        let Some(path) = segment(f, inner, outer, a0, a1, gap) else { continue };
        let shade = SHADE[(a.ring - 1).min(3)];
        let base = hue(a.tile.kind, a.branch).map(|c| (c as f32 * shade) as u8);
        let colour = match lit {
            Some(l) if l == i => base.map(|c| c.saturating_add(38)),
            Some(l) if !on_the_way(arcs, l, i) => base.map(|c| (c as f32 * 0.62) as u8),
            _ => base,
        };
        pm.fill_path(&path, &paint(colour, alpha), FillRule::Winding, Transform::identity(), None);
        if a.tile.partial && matches!(lens, Lens::Still) {
            // A folder that was not fully read has a dotted outer edge.
            let mut b = PathBuilder::new();
            let r = outer - gap - 2.0 * f.scale;
            line_arc(&mut b, f, r, a0 + 2.0 * gap / r, (a1 - 2.0 * gap / r).max(a0 + 2.0 * gap / r), true);
            if let Some(p) = b.finish() {
                let s = f.scale as f32;
                let stroke = Stroke { width: 1.4 * s, line_cap: LineCap::Butt, dash: StrokeDash::new(vec![3.0 * s, 3.0 * s], 0.0), ..Stroke::default() };
                pm.stroke_path(&p, &paint([255, 255, 255], 0.32 * alpha), &stroke, Transform::identity(), None);
            }
        }
    }
    if let Some(a) = focus.and_then(|i| arcs.get(i)) {
        if let Some(p) = segment(f, f.r.inner(a.ring as f64), f.r.inner(a.ring as f64 + 1.0), a.start, a.end, gap) {
            pm.stroke_path(&p, &paint(ACCENT, 1.0), &Stroke { width: 2.4 * f.scale as f32, ..Stroke::default() }, Transform::identity(), None);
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
