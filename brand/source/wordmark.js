'use strict';
// One-time extraction of the "DriveScope" wordmark outlines from Inter SemiBold (SIL Open Font License 1.1)
// into wordmark.json. Needs opentype.js, which is not a project dependency:
//   npm install --prefix <tmpdir> opentype.js@1.3.4 @fontsource/inter@5.3.0
//   NODE_PATH=<tmpdir>/node_modules node brand/source/wordmark.js <tmpdir>/node_modules/@fontsource/inter/files/inter-latin-600-normal.woff
// build-svg.js only reads wordmark.json, so this script is not needed to rebuild the kit.
const fs = require('node:fs');
const path = require('node:path');
const opentype = require('opentype.js');

const fontFile = process.argv[2];
if (!fontFile) { console.error('usage: node wordmark.js <inter-600.woff>'); process.exit(2); }
const buf = fs.readFileSync(fontFile);
const font = opentype.parse(buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.byteLength));
const TEXT = 'DriveScope', SIZE = 1000, TRACKING = -18; // tracking in 1/1000 em
const p = font.getPath(TEXT, 0, 0, SIZE, { kerning: true, tracking: TRACKING });
const bb = p.getBoundingBox();
const cap = font.charToGlyph('D').getBoundingBox(), xh = font.charToGlyph('e').getBoundingBox();
const k = SIZE / font.unitsPerEm;
const out = {
  font: 'Inter SemiBold (SIL OFL 1.1), converted to outlines',
  text: TEXT, size: SIZE, tracking: TRACKING,
  capHeight: cap.y2 * k, xHeight: xh.y2 * k,
  // Path coordinates are y-down with the baseline at y = 0, so bbox.y1 is negative (top) and bbox.y2 is the descender depth.
  bbox: { x1: bb.x1, y1: bb.y1, x2: bb.x2, y2: bb.y2 },
  commands: p.commands.map(c => c.type === 'Z' ? { type: 'Z' } : Object.fromEntries(Object.entries(c).map(([key, v]) => [key, typeof v === 'number' ? +v.toFixed(2) : v])))
};
fs.writeFileSync(path.join(__dirname, 'wordmark.json'), JSON.stringify(out));
console.log('wordmark.json', JSON.stringify({ bbox: out.bbox, capHeight: out.capHeight, xHeight: out.xHeight, commands: out.commands.length }));
