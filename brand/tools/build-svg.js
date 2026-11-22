'use strict';
// Builds every SVG in the DriveScope brand kit from the geometry in geometry.js and the outlined wordmark
// in wordmark.json. Plain Node, no dependencies:   node brand/tools/build-svg.js
// Also copies the on-dark mark to src/assets/drivescope-mark.svg (the sidebar mark).
const fs = require('node:fs');
const path = require('node:path');
const { f, pinwheel, pinwheelPx, LIT, COLOR, VARIANTS } = require('./geometry');

const root = path.join(__dirname, '..', '..');
const wm = JSON.parse(fs.readFileSync(path.join(__dirname, 'wordmark.json'), 'utf8'));
const NAMES = Object.keys(VARIANTS);

// Disc outer edge sits at 10..246 on the 256 canvas; U is the width of the open central square.
const DISC_MIN = 10, DISC_MAX = 246, U = 40;

const svgDoc = (w, h, body) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img" aria-labelledby="t"><title id="t">DriveScope</title>${body}</svg>\n`;

// Mark paths for a variant. Colour variants keep four blocks (one lit); black and white merge into one path.
function markBody(variant, cut = 'full', transform = '') {
  const v = VARIANTS[variant], parts = pinwheel(cut);
  const g = body => (transform ? `<g transform="${transform}">${body}</g>` : body);
  if (v.lit === v.rest) return g(`<path fill="${v.lit}" d="${parts.join('')}"/>`);
  return g(parts.map((d, i) => `<path fill="${i === LIT ? v.lit : v.rest}" d="${d}"/>`).join(''));
}

// Wordmark outlines scaled to `size` px em, left ink edge at x, baseline at y.
function wordmarkPath(size, x, y, fill) {
  const s = size / wm.size, tx = x - wm.bbox.x1 * s, ty = y;
  const X = v => f(tx + v * s), Y = v => f(ty + v * s);
  const d = wm.commands.map(c => {
    switch (c.type) {
      case 'M': case 'L': return `${c.type}${X(c.x)} ${Y(c.y)}`;
      case 'Q': return `Q${X(c.x1)} ${Y(c.y1)} ${X(c.x)} ${Y(c.y)}`;
      case 'C': return `C${X(c.x1)} ${Y(c.y1)} ${X(c.x2)} ${Y(c.y2)} ${X(c.x)} ${Y(c.y)}`;
      default: return 'Z';
    }
  }).join('');
  return { d: `<path fill="${fill}" d="${d}"/>`, width: (wm.bbox.x2 - wm.bbox.x1) * s, cap: wm.capHeight * s, descent: wm.bbox.y2 * s };
}

// Cap height is 100 units against the 236-unit disc; baseline sits a little below the cap-height centre so the
// lowercase body (x-height) centres on the mark.
const H_SIZE = 100 / (wm.capHeight / wm.size), H_BASELINE = 172, H_GAP = 64;
const S_SIZE = 96, S_GAP = 54;

function wordmarkSvg(variant) {
  const s = H_SIZE / wm.size, pad = 10, top = -wm.bbox.y1 * s, bottom = wm.bbox.y2 * s;
  const p = wordmarkPath(H_SIZE, pad, top + pad, VARIANTS[variant].text);
  return svgDoc(Math.ceil(p.width + 2 * pad), Math.ceil(top + bottom + 2 * pad), p.d);
}

function lockupHorizontal(variant) {
  const x = DISC_MAX + H_GAP, w = wordmarkPath(H_SIZE, x, H_BASELINE, VARIANTS[variant].text);
  const width = Math.ceil(x + w.width + DISC_MIN);
  return svgDoc(width, 256, markBody(variant) + w.d);
}

function lockupStacked(variant) {
  const probe = wordmarkPath(S_SIZE, 0, 0, '#000');
  const width = Math.ceil(probe.width + 2 * DISC_MIN), markX = (width - 256) / 2;
  const baseline = DISC_MAX + S_GAP + probe.cap, w = wordmarkPath(S_SIZE, (width - probe.width) / 2, baseline, VARIANTS[variant].text);
  const height = Math.ceil(baseline + probe.descent + DISC_MIN);
  return svgDoc(width, height, markBody(variant, 'full', `translate(${f(markX)} 0)`) + w.d);
}

// App icon: rounded tile in ink with the dark-variant mark scaled about the centre.
function appIconSvg({ cut = 'full', inset = 8, k = 0.7 } = {}) {
  const side = 256 - 2 * inset, rx = f(side * 0.225);
  const tile = `<rect x="${inset}" y="${inset}" width="${side}" height="${side}" rx="${rx}" fill="${COLOR.ink}"/>`;
  return svgDoc(256, 256, tile + markBody('dark', cut, `translate(128 128) scale(${k}) translate(-128 -128)`));
}

// Small app icons are drawn on their own pixel grid (see geometry.js pinwheelPx) with a tile that runs to the edge.
const PX_ICONS = {
  16: { inset: 0, rx: 3.5, a: 7, b: 9, gap: 1, R: 7, r: 0.6 },
  24: { inset: 0, rx: 5, a: 11, b: 13, gap: 1, R: 10, r: 0.9 },
  32: { inset: 1, rx: 6.5, a: 14, b: 18, gap: 2, R: 11, r: 1.3 },
  48: { inset: 3, rx: 9.5, a: 21, b: 27, gap: 2, R: 16, r: 1.6 }
};
function appIconPxSvg(size) {
  const { inset, rx, ...cut } = PX_ICONS[size], v = VARIANTS.dark, side = size - 2 * inset;
  const tile = `<rect x="${inset}" y="${inset}" width="${side}" height="${side}" rx="${rx}" fill="${COLOR.ink}"/>`;
  const blocks = pinwheelPx(size, cut).map((d, i) => `<path fill="${i === LIT ? v.lit : v.rest}" d="${d}"/>`).join('');
  return svgDoc(size, size, tile + blocks);
}

function build() {
  const out = path.join(root, 'brand', 'svg');
  fs.mkdirSync(out, { recursive: true });
  const write = (name, svg) => fs.writeFileSync(path.join(out, name), svg);
  for (const v of NAMES) {
    write(`mark-${v}.svg`, svgDoc(256, 256, markBody(v)));
    write(`mark-small-${v}.svg`, svgDoc(256, 256, markBody(v, 'small')));
    write(`wordmark-${v}.svg`, wordmarkSvg(v));
    write(`lockup-horizontal-${v}.svg`, lockupHorizontal(v));
    write(`lockup-stacked-${v}.svg`, lockupStacked(v));
  }
  write('app-icon.svg', appIconSvg());
  for (const size of Object.keys(PX_ICONS)) write(`app-icon-${size}.svg`, appIconPxSvg(size));
  fs.copyFileSync(path.join(out, 'mark-dark.svg'), path.join(root, 'src', 'assets', 'drivescope-mark.svg'));
  console.log('SVG kit written to brand/svg and src/assets/drivescope-mark.svg');
}

module.exports = { appIconSvg, appIconPxSvg, PX_ICONS, markBody, build, U };
if (require.main === module) build();
