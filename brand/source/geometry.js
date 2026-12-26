'use strict';
// Geometry of the DriveScope mark ("Disc Map"): a drive disc cut into four folder blocks that
// pinwheel around an open central square. Every block is rect ∩ disc with rounded corners, written as
// exact lines and arcs (no boolean library, no clip paths). Canvas is 256 x 256, disc centre (128,128).

const f = n => String(+n.toFixed(2));
const hyp = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);

// Convex region rect ∩ disc(C, Rs): boundary edges in clockwise order (screen coordinates, y down).
function clipRectDisc(x0, y0, x1, y1, C, Rs) {
  const corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
  const lines = [];
  for (let i = 0; i < 4; i++) {
    const A = corners[i], B = corners[(i + 1) % 4];
    const d = [B[0] - A[0], B[1] - A[1]], q = [A[0] - C[0], A[1] - C[1]];
    const a = d[0] * d[0] + d[1] * d[1], b = 2 * (q[0] * d[0] + q[1] * d[1]), c = q[0] * q[0] + q[1] * q[1] - Rs * Rs;
    const disc = b * b - 4 * a * c;
    if (disc <= 0) continue;
    const t0 = Math.max(0, (-b - Math.sqrt(disc)) / (2 * a)), t1 = Math.min(1, (-b + Math.sqrt(disc)) / (2 * a));
    if (t1 - t0 < 1e-9) continue;
    lines.push({ type: 'line', p0: [A[0] + d[0] * t0, A[1] + d[1] * t0], p1: [A[0] + d[0] * t1, A[1] + d[1] * t1] });
  }
  if (!lines.length) return null;
  const edges = [];
  lines.forEach((l, i) => {
    edges.push(l);
    const next = lines[(i + 1) % lines.length];
    if (hyp(l.p1, next.p0) > 1e-6) edges.push({ type: 'arc', p0: l.p1, p1: next.p0 });
  });
  return edges;
}

// Grow the convex region by r: straight edges shift out, disc arcs get radius Rs + r, corners become r-arcs.
function offsetPath(edges, C, Rs, r) {
  const R = Rs + r;
  const radial = p => { const v = [p[0] - C[0], p[1] - C[1]], l = Math.hypot(v[0], v[1]); return [v[0] / l, v[1] / l]; };
  const normals = e => {
    if (e.type === 'line') {
      const l = hyp(e.p0, e.p1), u = [(e.p1[0] - e.p0[0]) / l, (e.p1[1] - e.p0[1]) / l], n = [u[1], -u[0]];
      return [n, n];
    }
    return [radial(e.p0), radial(e.p1)];
  };
  const shift = (p, n) => [p[0] + n[0] * r, p[1] + n[1] * r];
  const angle = p => Math.atan2(p[1] - C[1], p[0] - C[0]);
  let d = '';
  edges.forEach((e, i) => {
    const [n0, n1] = normals(e), s = shift(e.p0, n0), t = shift(e.p1, n1);
    if (i === 0) d += `M${f(s[0])} ${f(s[1])}`;
    if (e.type === 'line') d += `L${f(t[0])} ${f(t[1])}`;
    else {
      let da = angle(e.p1) - angle(e.p0); while (da < 0) da += 2 * Math.PI;
      d += `A${f(R)} ${f(R)} 0 ${da > Math.PI ? 1 : 0} 1 ${f(t[0])} ${f(t[1])}`;
    }
    const next = edges[(i + 1) % edges.length], ns = shift(next.p0, normals(next)[0]);
    if (hyp(t, ns) > 1e-6) d += `A${f(r)} ${f(r)} 0 0 1 ${f(ns[0])} ${f(ns[1])}`;
  });
  return d + 'Z';
}

function block(x0, y0, x1, y1, C, R, r) {
  const Rs = R - r, edges = clipRectDisc(x0 + r, y0 + r, x1 - r, y1 - r, C, Rs);
  return edges ? offsetPath(edges, C, Rs, r) : '';
}

// The four blocks, in pinwheel order: top, right, bottom, left. The right block is the "lit" one.
// Full cut: for 32 px and up. Small cut: wider gaps and a larger open centre for 16 and 24 px.
const CUTS = {
  full: { a: 108, b: 148, gap: 14, R: 118, r: 9 },
  small: { a: 104, b: 152, gap: 22, R: 118, r: 8 }
};
const LIT = 1;
function pinwheel(cut = 'full') {
  const { a, b, gap, R, r } = CUTS[cut], C = [128, 128], lo = -300, big = 300;
  return [[lo, lo, b, a - gap], [b + gap, lo, big, b], [a, b + gap, big, big], [lo, a, a - gap, big]]
    .map(([x0, y0, x1, y1]) => block(x0, y0, x1, y1, C, R, r));
}

// Pixel-grid drawings for the small app icons: canvas is `size` px, every cut line falls on a whole pixel so the
// gaps stay crisp. `a`/`b` bound the open centre, `gap` is the width of the cuts, `R` the disc radius (all in px).
function pinwheelPx(size, { a, b, gap, R, r }) {
  const C = [size / 2, size / 2], lo = -size, big = 2 * size;
  return [[lo, lo, b, a - gap], [b + gap, lo, big, b], [a, b + gap, big, big], [lo, a, a - gap, big]]
    .map(([x0, y0, x1, y1]) => block(x0, y0, x1, y1, C, R, r));
}

// Colour roles. STEEL is the app's accent (see ui/style.css). The app icon tile is metallic black (a gradient, see
// build-svg.js metalTile); `ink` is true black for text and blocks on light backgrounds. No grey anywhere in the mark.
const COLOR = {
  ink: '#000000',
  steel: '#a9c9ff',      // lit block on dark backgrounds
  blue: '#4474dc',       // other blocks on dark backgrounds
  steelDeep: '#2f5fb8',  // lit block on light backgrounds
  paper: '#f2f3f6',      // text and one-colour mark on dark
  black: '#000000',
  white: '#ffffff'
};
// Variant -> fill per block (lit index gets `lit`), plus text colour.
const VARIANTS = {
  'on-dark': { lit: COLOR.steel, rest: COLOR.blue, text: COLOR.paper },
  'on-light': { lit: COLOR.steelDeep, rest: COLOR.ink, text: COLOR.ink },
  black: { lit: COLOR.black, rest: COLOR.black, text: COLOR.black },
  white: { lit: COLOR.white, rest: COLOR.white, text: COLOR.white }
};

module.exports = { f, block, pinwheel, pinwheelPx, CUTS, LIT, COLOR, VARIANTS };
