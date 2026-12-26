'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {layout, tiles, MAX_TILES} = require('../crates/drivescope-tauri/ui/treemap');
const {expand} = require('../crates/drivescope-tauri/ui/folder-tree');

// A small deterministic generator, so a failure can be reproduced.
function random(seed) {let s = seed >>> 0; return () => {s = (s * 1664525 + 1013904223) >>> 0; return s / 2 ** 32;};}
const area = r => r.w * r.h;
const aspect = r => Math.max(r.w / r.h, r.h / r.w);
const EPS = 1e-6;
function assertTiling(values, width, height, label = '') {
  const rects = layout(values, width, height), total = values.reduce((n, v) => n + (v > 0 ? v : 0), 0);
  assert.equal(rects.length, values.length, `${label} one rectangle per value`);
  let covered = 0;
  rects.forEach((r, i) => {
    if (!(values[i] > 0)) {assert.equal(area(r), 0, `${label} no area for ${values[i]}`); return;}
    assert.ok(r.x >= -EPS && r.y >= -EPS && r.x + r.w <= width + EPS && r.y + r.h <= height + EPS, `${label} tile ${i} stays inside the box`);
    assert.ok(Math.abs(area(r) / (width * height) - values[i] / total) < 1e-9, `${label} tile ${i} has its share of the area`);
    covered += area(r);
  });
  assert.ok(Math.abs(covered - width * height) < EPS * width * height, `${label} the tiles fill the box`);
  for (let i = 0; i < rects.length; i++) for (let j = i + 1; j < rects.length; j++) {
    const a = rects[i], b = rects[j];
    if (!area(a) || !area(b)) continue;
    const overlapX = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x), overlapY = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
    assert.ok(!(overlapX > EPS && overlapY > EPS), `${label} tiles ${i} and ${j} do not overlap`);
  }
  return rects;
}

test('the layout fills the box exactly, with each tile in proportion and none overlapping', () => {
  const next = random(7);
  for (const [n, w, h] of [[1, 800, 400], [2, 800, 400], [5, 640, 480], [17, 900, 500], [60, 1200, 560], [60, 300, 700], [8, 120, 120]]) {
    const values = Array.from({length: n}, () => Math.round(1 + next() ** 3 * 1e6));
    assertTiling(values, w, h, `n=${n} ${w}x${h}`);
  }
});

test('tiles come back in the order of the input, and values that are not positive get nothing', () => {
  const rects = assertTiling([5, 0, 20, -3, NaN, 10], 500, 300, 'mixed');
  assert.ok(area(rects[2]) > area(rects[5]) && area(rects[5]) > area(rects[0]), 'larger values get larger tiles');
  assert.deepEqual(layout([], 100, 100), []);
  assert.deepEqual(layout([0, 0], 100, 100), [{x: 0, y: 0, w: 0, h: 0}, {x: 0, y: 0, w: 0, h: 0}]);
  assert.deepEqual(layout([1], 0, 100), [{x: 0, y: 0, w: 0, h: 0}]);
});

test('one value fills the box and two equal values halve it', () => {
  assert.deepEqual(layout([42], 300, 200), [{x: 0, y: 0, w: 300, h: 200}]);
  const [a, b] = assertTiling([1, 1], 300, 200, 'halves');
  assert.ok(Math.abs(area(a) - 30000) < EPS && Math.abs(area(b) - 30000) < EPS);
});

test('tiles stay close to square for realistic folder sizes', () => {
  const next = random(11);
  let worst = 0;
  for (let run = 0; run < 40; run++) {
    const n = 5 + Math.floor(next() * 55);
    // Sizes spread over about two orders of magnitude, like the folders of one level.
    const values = Array.from({length: n}, () => 10 ** (6 + next() * 2));
    const rects = layout(values, 900, 520);
    for (const r of rects) worst = Math.max(worst, aspect(r));
  }
  assert.ok(worst < 8, `the thinnest tile has an aspect ratio of ${worst.toFixed(1)}`);
});

// C:\ (950): Users 700 (own 50, me 400, other 100, 150 left out), Windows 150, own files 100, Temp 0
const tree = expand({nodes: [
  [-1, 'C:\\', 950, 9, 100, 0],
  [0, 'Users', 700, 5, 50, 0], [0, 'Windows', 150, 3, 150, 1], [0, 'Temp', 0, 0, 0, 0],
  [1, 'me', 400, 2, 400, 0], [1, 'other', 100, 1, 100, 0]
]});

test('a level shows its subfolders, its own files and what the tree left out, largest first, with their shares', () => {
  const {total, items} = tiles(tree, 0);
  assert.equal(total, 950);
  assert.deepEqual(items.map(t => [t.kind, t.name, t.size]), [['folder', 'Users', 700], ['folder', 'Windows', 150], ['files', 'Files in this folder', 100]]);
  assert.equal(items[0].index, 1);
  assert.equal(items[1].partial, true);
  assert.ok(Math.abs(items.reduce((n, t) => n + t.share, 0) - 1) < 1e-12, 'the shares add up to the whole');
  const users = tiles(tree, 1).items;
  assert.deepEqual(users.map(t => [t.kind, t.size]), [['folder', 400], ['rest', 150], ['folder', 100], ['files', 50]]);
  assert.equal(users.find(t => t.kind === 'rest').name, 'Smaller folders');
});

test('the scan\'s largest files in a folder get tiles of their own, and the rest of its own files one more', () => {
  const files = [{name: 'a.mkv', size: 60, path: 'C:\\a.mkv'}, {name: 'b.zip', size: 25, path: 'C:\\b.zip'}];
  const {items} = tiles(tree, 0, {files});
  assert.deepEqual(items.map(t => [t.kind, t.name, t.size]), [['folder', 'Users', 700], ['folder', 'Windows', 150], ['file', 'a.mkv', 60], ['file', 'b.zip', 25], ['files', 'Other files in this folder', 15]]);
  assert.equal(items[2].path, 'C:\\a.mkv');
  assert.ok(Math.abs(items.reduce((n, t) => n + t.share, 0) - 1) < 1e-12, 'the named files do not make the shares add up to more than the whole');
  // Named files that account for all of the folder's own files leave no "other files" tile.
  assert.ok(!tiles(tree, 0, {files: [{name: 'all.bin', size: 100, path: 'C:\\all.bin'}]}).items.some(t => t.kind === 'files'));
  // A file the scan counted at a larger size than the folder's own bytes (a stale listing) cannot make a negative tile.
  assert.ok(tiles(tree, 0, {files: [{name: 'x.bin', size: 400, path: 'C:\\x.bin'}]}).items.every(t => t.size > 0));
  assert.deepEqual(tiles(tree, 0, {files: [{name: 'zero.bin', size: 0, path: 'C:\\zero.bin'}]}).items.map(t => t.kind), ['folder', 'folder', 'files']);
});

test('a folder with nothing in it has no tiles', () => {
  assert.deepEqual(tiles(tree, 3), {total: 0, items: []});
});

test('a level with more than the limit keeps the largest and merges the rest into one last tile', () => {
  const rows = [[-1, 'C:\\', 0, 0, 0, 0]];
  let sum = 0;
  for (let i = 1; i <= 100; i++) {rows.push([0, 'f' + String(i).padStart(3, '0'), i * 10, 1, i * 10, 0]); sum += i * 10;}
  rows[0][2] = sum;
  const x = expand({nodes: rows});
  const {items, total} = tiles(x, 0);
  assert.equal(total, sum);
  assert.equal(items.length, MAX_TILES);
  assert.equal(items[0].name, 'f100');
  const more = items.at(-1);
  assert.equal(more.kind, 'more');
  assert.equal(more.count, 100 - (MAX_TILES - 1));
  assert.equal(more.name, `${more.count} smaller items`);
  assert.equal(items.reduce((n, t) => n + t.size, 0), sum, 'nothing is lost in the merge');
  assert.equal(tiles(x, 0, {max: 3}).items.length, 3);
  // Fewer than the limit: no merged tile.
  assert.ok(!tiles(tree, 0).items.some(t => t.kind === 'more'));
});

test('tile areas follow the sizes they were made from', () => {
  const {items} = tiles(tree, 0);
  const rects = assertTiling(items.map(t => t.size), 800, 400, 'level');
  assert.ok(area(rects[0]) > area(rects[1]) && area(rects[1]) > area(rects[2]));
});
