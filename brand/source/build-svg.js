'use strict';
// Builds every SVG in the DriveScope brand kit from the geometry in geometry.js and the outlined wordmark
// in wordmark.json. Plain Node, no dependencies:   node brand/source/build-svg.js
// Also copies the on-dark symbol into both programs (the mark at the top of the sidebar).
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

// Metallic black tile: near-black with a soft sheen from the top-left corner and a faint lit rim. All stops stay
// close to black (the brightest is #1d1f24), so it reads as polished black metal, not grey.
function metalTile(inset, side, rx, rim) {
  const defs = '<defs><linearGradient id="m" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#1d1f24"/><stop offset=".35" stop-color="#050506"/><stop offset=".7" stop-color="#000000"/><stop offset="1" stop-color="#0c0d10"/></linearGradient>' +
    (rim ? '<linearGradient id="r" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ffffff" stop-opacity=".28"/><stop offset=".5" stop-color="#ffffff" stop-opacity=".03"/><stop offset="1" stop-color="#ffffff" stop-opacity=".1"/></linearGradient>' : '') + '</defs>';
  const body = `<rect x="${inset}" y="${inset}" width="${side}" height="${side}" rx="${rx}" fill="url(#m)"/>`;
  const edge = rim ? `<rect x="${inset + 1}" y="${inset + 1}" width="${side - 2}" height="${side - 2}" rx="${f(rx - 1)}" fill="none" stroke="url(#r)" stroke-width="2"/>` : '';
  return defs + body + edge;
}

// App icon: rounded metallic black tile with the dark-variant mark scaled about the centre.
function appIconSvg({ cut = 'full', inset = 8, k = 0.7 } = {}) {
  const side = 256 - 2 * inset, rx = f(side * 0.225);
  const tile = metalTile(inset, side, rx, true);
  return svgDoc(256, 256, tile + markBody('on-dark', cut, `translate(128 128) scale(${k}) translate(-128 -128)`));
}

// Small app icons are drawn on their own pixel grid (see geometry.js pinwheelPx) with a tile that runs to the edge.
const PX_ICONS = {
  16: { inset: 0, rx: 3.5, a: 7, b: 9, gap: 1, R: 7, r: 0.6 },
  24: { inset: 0, rx: 5, a: 11, b: 13, gap: 1, R: 10, r: 0.9 },
  32: { inset: 1, rx: 6.5, a: 14, b: 18, gap: 2, R: 11, r: 1.3 },
  48: { inset: 3, rx: 9.5, a: 21, b: 27, gap: 2, R: 16, r: 1.6 }
};
function appIconPxSvg(size) {
  const { inset, rx, ...cut } = PX_ICONS[size], v = VARIANTS['on-dark'], side = size - 2 * inset;
  const tile = metalTile(inset, side, rx, false);
  const blocks = pinwheelPx(size, cut).map((d, i) => `<path fill="${i === LIT ? v.lit : v.rest}" d="${d}"/>`).join('');
  return svgDoc(size, size, tile + blocks);
}

function build() {
  const out = path.join(root, 'brand', 'svg');
  fs.mkdirSync(out, { recursive: true });
  const write = (name, svg) => fs.writeFileSync(path.join(out, name), svg);
  for (const v of NAMES) {
    write(`drivescope-symbol-${v}.svg`, svgDoc(256, 256, markBody(v)));
    write(`drivescope-symbol-small-${v}.svg`, svgDoc(256, 256, markBody(v, 'small')));
    write(`drivescope-wordmark-${v}.svg`, wordmarkSvg(v));
    write(`drivescope-horizontal-${v}.svg`, lockupHorizontal(v));
    write(`drivescope-stacked-${v}.svg`, lockupStacked(v));
  }
  write('drivescope-app-icon.svg', appIconSvg());
  for (const size of Object.keys(PX_ICONS)) write(`drivescope-app-icon-${size}.svg`, appIconPxSvg(size));
  for (const copy of ['crates/drivescope-app/ui/mark.svg', 'crates/drivescope-tauri/ui/assets/drivescope-mark.svg']) fs.copyFileSync(path.join(out, 'drivescope-symbol-on-dark.svg'), path.join(root, copy));
  console.log('SVGs written to brand/svg');
}

module.exports = { appIconSvg, appIconPxSvg, PX_ICONS, markBody, build, U };
if (require.main === module) build();
