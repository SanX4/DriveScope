'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {arcs, arcPath, point, radii, neighbour, MAX_DEPTH, MIN_ANGLE, TAU} = require('../crates/drivescope-tauri/ui/sunburst');
const {expand} = require('../crates/drivescope-tauri/ui/folder-tree');

const EPS = 1e-9;
// A small deterministic generator, so a failure can be reproduced.
function random(seed) {let s = seed >>> 0; return () => {s = (s * 1664525 + 1013904223) >>> 0; return s / 2 ** 32;};}

// C:\ (1000): Users 600 (own 50, me 300, other 100, 150 left out), Windows 250 (partial), own files 100, Temp 0.
//   Games 50: tiny folders inside it are worth 2, 1 and 1 bytes.
const tree = expand({nodes: [
  [-1, 'C:\\', 1000, 9, 100, 0],
  [0, 'Users', 600, 5, 50, 0], [0, 'Windows', 250, 3, 250, 1], [0, 'Temp', 0, 0, 0, 0], [0, 'Games', 50, 4, 46, 0],
  [1, 'me', 300, 2, 300, 0], [1, 'other', 100, 1, 100, 0],
  [4, 'a', 2, 1, 2, 0], [4, 'b', 1, 1, 1, 0], [4, 'c', 1, 1, 1, 0]
]});

const byId = out => new Map(out.items.map(a => [a.id, a]));
const children = (out, id) => out.items.filter(a => a.parent === id);
// Every ring-1 arc together fill the circle; the arcs on top of an arc together fill exactly the span of that arc (when
// it has any), in order, with no gap and no overlap.
function assertFilled(out, label = '') {
  const ids = byId(out);
  assert.equal(ids.size, out.items.length, `${label} ids are unique`);
  const check = (parent, start, end) => {
    const list = children(out, parent);
    if (!list.length) return;
    assert.ok(Math.abs(list[0].start - start) < EPS, `${label} the first arc under ${parent} starts where its parent does`);
    assert.equal(list[list.length - 1].end, end, `${label} the last arc under ${parent} ends exactly where its parent does`);
    list.forEach((a, i) => {
      assert.ok(a.end > a.start, `${label} arc ${a.id} has an angle`);
      if (i) assert.ok(Math.abs(a.start - list[i - 1].end) < EPS, `${label} arcs ${list[i - 1].id} and ${a.id} neither gap nor overlap`);
    });
  };
  check(null, 0, TAU);
  for (const a of out.items) {
    if (a.parent) assert.ok(a.ring === ids.get(a.parent).ring + 1 && ids.get(a.parent).kind === 'folder', `${label} ${a.id} sits on a folder one ring in`);
    check(a.id, a.start, a.end);
  }
}

test('ring 1 fills the circle and every arc on top of an arc fills exactly its angle', () => {
  const out = arcs(tree, 0, {depth: 3});
  assertFilled(out, 'C:');
  assert.equal(out.total, 1000);
  assert.deepEqual(out.items.filter(a => a.ring === 1).map(a => [a.kind, a.name, a.size]), [['folder', 'Users', 600], ['folder', 'Windows', 250], ['files', 'Files in this folder', 100], ['folder', 'Games', 50]]);
  const users = out.items.find(a => a.name === 'Users');
  assert.ok(Math.abs((users.end - users.start) - TAU * 0.6) < EPS, 'an arc has the angle of its share');
  assert.ok(Math.abs(users.start) < EPS, 'the largest arc starts at the top');
  assert.ok(Math.abs(out.items.filter(a => a.ring === 1).reduce((n, a) => n + a.share, 0) - 1) < EPS, 'the shares of a ring add up to the whole');
  assert.deepEqual(children(out, users.id).map(a => [a.kind, a.name, a.size]), [['folder', 'me', 300], ['rest', 'Smaller folders', 150], ['folder', 'other', 100], ['files', 'Files in this folder', 50]]);
});

test('arcs fill their parents for many random trees, rings and angles', () => {
  const next = random(21);
  for (let run = 0; run < 60; run++) {
    // A random tree: each folder has some of its parent's bytes, an own-files part and a little the tree left out.
    const rows = [[-1, 'root', 0, 0, 0, 0]];
    const build = (parent, bytes, level) => {
      let left = bytes, kids = level < 5 ? Math.floor(next() ** 2 * 14) : 0, own = Math.floor(left * next() * 0.4);
      left -= own;
      const sizes = [];
      for (let k = 0; k < kids; k++) {const s = Math.floor(left * next() ** 3 * 0.8); sizes.push(s); left -= s;}
      sizes.forEach((s, k) => {rows.push([parent, `d${rows.length}`, s, 1, 0, next() < 0.1 ? 1 : 0]); build(rows.length - 1, s, level + 1);});
      return own;
    };
    const total = Math.floor(1e3 + next() * 1e9);
    rows[0][2] = total;
    // Fill in each folder's own-files bytes after its subfolders exist: own = size - kept children.
    build(0, total, 0);
    for (let i = rows.length - 1; i >= 0; i--) {const kids = rows.filter(r => r[0] === i); rows[i][4] = Math.max(0, Math.floor((rows[i][2] - kids.reduce((n, r) => n + r[2], 0)) * 0.6));}
    const x = expand({nodes: rows});
    assert.ok(x, 'a well-formed tree');
    for (const depth of [1, 2, 3, 4]) for (const minAngle of [0, MIN_ANGLE, 0.2, [0.3, 0.1, 0.05, 0.02]]) {
      assertFilled(arcs(x, 0, {depth, minAngle}), `run ${run} depth ${depth} min ${JSON.stringify(minAngle)}`);
    }
  }
});

test('the depth limit is respected and clamped to 1 through 4', () => {
  assert.equal(Math.max(...arcs(tree, 0, {depth: 1}).items.map(a => a.ring)), 1);
  assert.equal(Math.max(...arcs(tree, 0, {depth: 2}).items.map(a => a.ring)), 2);
  assert.equal(arcs(tree, 0, {depth: 3}).depth, 3);
  assert.equal(arcs(tree, 0, {depth: 99}).depth, MAX_DEPTH);
  assert.equal(arcs(tree, 0, {depth: 0}).depth, 1);
  assert.equal(arcs(tree, 0, {depth: -5}).depth, 1);
  assert.equal(arcs(tree, 0, {depth: 2.9}).depth, 2);
  assert.equal(arcs(tree, 0, {depth: NaN}).depth, 3, 'a depth that is not a number gets the default');
  assert.equal(arcs(tree, 0).depth, 3);
  // Ring 2 exists only on top of folders, so a depth beyond the tree adds nothing.
  assert.equal(Math.max(...arcs(tree, 0, {depth: 4}).items.map(a => a.ring)), 3, 'the tree is only three folders deep');
  assert.ok(arcs(tree, 0, {depth: 1}).items.every(a => a.parent === null));
});

test('arcs are largest first, equal sizes by name, and the same every time', () => {
  const t = expand({nodes: [[-1, 'R', 90, 0, 0, 0], [0, 'b', 30, 1, 30, 0], [0, 'a', 30, 1, 30, 0], [0, 'c', 30, 1, 30, 0]]});
  const out = arcs(t, 0, {depth: 1});
  assert.deepEqual(out.items.map(a => a.name), ['a', 'b', 'c']);
  assert.deepEqual(arcs(t, 0, {depth: 1}), out, 'no dependence on anything but the tree');
  const again = arcs(tree, 0, {depth: 4});
  assert.deepEqual(again, arcs(tree, 0, {depth: 4}));
  // Within a parent the sizes never grow, apart from the merged "smaller items" arc, which comes last.
  for (const a of again.items) {
    const sibs = children(again, a.parent).filter(s => s.kind !== 'more');
    sibs.forEach((s, i) => {if (i) assert.ok(s.size <= sibs[i - 1].size, `${s.id} is not larger than the arc before it`);});
  }
  assert.deepEqual(again.items.map(a => a.ring), [...again.items.map(a => a.ring)].sort((p, q) => p - q), 'rings come in order');
});

test('arcs below the minimum angle join one "smaller items" arc, which comes last and keeps their bytes', () => {
  // Games has three folders of 2, 1 and 1 bytes inside 50: each is about 0.05 of a 0.31 rad arc; with a 0.2 rad minimum
  // for ring 2 they merge.
  const out = arcs(tree, 0, {depth: 2, minAngle: [0, 0.2]});
  const games = out.items.find(a => a.name === 'Games');
  const kids = children(out, games.id);
  assert.deepEqual(kids.map(a => [a.kind, a.size]), [['files', 46], ['more', 4]]);
  assert.equal(kids[1].name, '3 smaller items');
  assert.equal(kids[1].count, 3);
  assert.equal(kids[1].index, undefined, 'the merged arc is not a folder, so nothing opens it');
  assertFilled(out);
  // A single small arc merges too, so no arc narrower than the minimum can be clicked.
  const lone = arcs(tree, 0, {depth: 1, minAngle: [0.4]});
  assert.deepEqual(lone.items.map(a => [a.kind, a.name]), [['folder', 'Users'], ['folder', 'Windows'], ['files', 'Files in this folder'], ['more', '1 smaller item']]);
  // Every arc that can be acted on is at least as wide as the minimum.
  for (const min of [0.05, 0.1, 0.3]) for (const a of arcs(tree, 0, {depth: 3, minAngle: min}).items) if (a.kind === 'folder' || a.kind === 'file') assert.ok(a.end - a.start >= min - EPS, `${a.id} at ${min}`);
  // With a minimum of zero nothing merges.
  assert.ok(!arcs(tree, 0, {depth: 3, minAngle: 0}).items.some(a => a.kind === 'more'));
  // Everything is tiny: one arc takes the whole circle.
  const all = arcs(tree, 0, {depth: 1, minAngle: 7});
  assert.deepEqual(all.items.map(a => [a.kind, a.size, a.start, a.end]), [['more', 1000, 0, TAU]]);
  // The default minimum is applied.
  const many = expand({nodes: [[-1, 'R', 100000, 0, 0, 0], ...Array.from({length: 400}, (_, i) => [0, `f${String(i).padStart(3, '0')}`, 250, 1, 250, 0])]});
  const wide = arcs(many, 0, {depth: 1});
  assert.ok(wide.items.length < 400 && wide.items.at(-1).kind === 'more', 'hundreds of equal slivers become one arc');
  assert.ok(wide.items.length <= TAU / MIN_ANGLE + 1);
  assertFilled(wide);
});

test('a partial or cut-down tree still adds up: left-out bytes get their own arc and partial folders are marked', () => {
  const out = arcs(tree, 0, {depth: 3});
  assert.equal(out.items.find(a => a.name === 'Windows').partial, true);
  assert.equal(out.items.find(a => a.name === 'Users').partial, false);
  const rest = out.items.find(a => a.kind === 'rest');
  assert.equal(rest.size, 150);
  assert.equal(rest.parent, out.items.find(a => a.name === 'Users').id);
  assert.equal(children(out, rest.id).length, 0, 'only folders have arcs on top of them');
  // The empty folder has nothing to draw, and a missing size does not break the chart.
  assert.deepEqual(arcs(tree, 3, {depth: 3}), {total: 0, depth: 3, items: []});
  // A tree whose kept folders are larger than their parent (inconsistent data) still fills the circle exactly.
  const odd = expand({nodes: [[-1, 'R', 100, 0, 10, 0], [0, 'a', 90, 1, 90, 0], [0, 'b', 70, 1, 70, 0]]});
  assertFilled(arcs(odd, 0, {depth: 2}));
  // Deeper folders can be shown on their own: the arcs of the Users folder fill the circle.
  const users = arcs(tree, 1, {depth: 2});
  assert.equal(users.total, 600);
  assertFilled(users);
  assert.ok(Math.abs(users.items[0].share - 0.5) < EPS, 'shares are of the folder shown');
});

test('the scan\'s largest files get arcs of their own in ring 1 only', () => {
  const files = [{name: 'a.mkv', size: 60, path: 'C:\\a.mkv'}, {name: 'b.zip', size: 25, path: 'C:\\b.zip'}, {name: 'zero', size: 0, path: 'C:\\zero'}];
  const out = arcs(tree, 0, {depth: 2, files});
  assert.deepEqual(out.items.filter(a => a.ring === 1).map(a => [a.kind, a.name]), [['folder', 'Users'], ['folder', 'Windows'], ['file', 'a.mkv'], ['folder', 'Games'], ['file', 'b.zip'], ['files', 'Other files in this folder']]);
  assert.equal(out.items.find(a => a.kind === 'file').path, 'C:\\a.mkv');
  assertFilled(out);
  assert.ok(!out.items.some(a => a.ring === 2 && a.kind === 'file'));
});

test('arcs keep the colour branch of their ring-1 ancestor', () => {
  const out = arcs(tree, 0, {depth: 3});
  const ids = byId(out);
  for (const a of out.items) {
    let top = a;
    while (top.parent) top = ids.get(top.parent);
    assert.equal(a.branch, top.branch);
  }
  assert.deepEqual(out.items.filter(a => a.ring === 1).map(a => a.branch), [0, 1, 2, 3]);
});

test('an arc path is a closed ring segment, a wedge in the middle and two halves for a full circle', () => {
  const cx = 100, cy = 100;
  const d = arcPath(cx, cy, 40, 80, 0, Math.PI / 2);
  assert.equal(d, 'M 100 20 A 80 80 0 0 1 180 100 L 140 100 A 40 40 0 0 0 100 60 Z');
  assert.equal(arcPath(cx, cy, 0, 80, 0, Math.PI / 2), 'M 100 100 L 100 20 A 80 80 0 0 1 180 100 Z');
  assert.match(arcPath(cx, cy, 40, 80, 0, Math.PI * 1.5), /A 80 80 0 1 1/, 'more than half a circle takes the large arc');
  const full = arcPath(cx, cy, 40, 80, 0, TAU);
  assert.equal((full.match(/A/g) || []).length, 4, 'a full ring is four half arcs');
  assert.ok(full.endsWith('Z'));
  // Nothing to draw gives an empty path rather than NaN.
  assert.equal(arcPath(cx, cy, 40, 80, 1, 1), '');
  assert.equal(arcPath(cx, cy, 80, 40, 0, 1), '');
  assert.ok(!/NaN/.test(arcPath(cx, cy, 40, 80, 0, 1e-12)));
  // Points: 0 is the top and angles grow clockwise.
  const top = point(cx, cy, 10, 0), right = point(cx, cy, 10, Math.PI / 2);
  assert.ok(Math.abs(top.x - 100) < EPS && Math.abs(top.y - 90) < EPS);
  assert.ok(Math.abs(right.x - 110) < EPS && Math.abs(right.y - 100) < EPS);
});

test('radii give equal rings round a hole and stay inside the box', () => {
  const r = radii(600, 3);
  assert.equal(r.outer, 296);
  assert.ok(r.centre >= 38 && r.centre < r.outer);
  assert.equal(r.rings.length, 3);
  assert.ok(Math.abs(r.rings[2].outer - r.outer) < EPS && Math.abs(r.rings[0].inner - r.centre) < EPS);
  r.rings.forEach((ring, i) => {assert.ok(Math.abs(ring.outer - ring.inner - r.width) < EPS); if (i) assert.ok(Math.abs(ring.inner - r.rings[i - 1].outer) < EPS);});
  assert.equal(radii(600, 9).rings.length, MAX_DEPTH);
  // A very small box shrinks the hole rather than leaving rings of negative width.
  const tiny = radii(60, 4);
  assert.ok(tiny.width > 0 && tiny.centre < tiny.outer);
  assert.deepEqual(radii(0, 2).rings.map(x => x.outer - x.inner), [0, 0]);
});

test('arrow keys walk the arcs: along a ring, in to the parent, out to the largest child', () => {
  const out = arcs(tree, 0, {depth: 3});
  const id = name => out.items.find(a => a.name === name).id;
  const me = id('me'), other = id('other'), users = id('Users'), windows = id('Windows'), games = id('Games');
  assert.equal(neighbour(out.items, users, 'ArrowRight'), windows);
  assert.equal(neighbour(out.items, windows, 'ArrowRight'), games, 'a block of files in between cannot be acted on, so it is skipped');
  assert.equal(neighbour(out.items, games, 'ArrowRight'), users, 'the ring wraps');
  assert.equal(neighbour(out.items, users, 'ArrowLeft'), games);
  assert.equal(neighbour(out.items, me, 'ArrowRight'), other, 'the smaller folders arc is skipped');
  assert.equal(neighbour(out.items, users, 'ArrowDown'), me);
  assert.equal(neighbour(out.items, other, 'ArrowUp'), users);
  assert.equal(neighbour(out.items, users, 'ArrowUp'), null, 'there is nothing below ring 1 but the centre');
  assert.equal(neighbour(out.items, windows, 'ArrowDown'), null, 'a folder with no folders on top of it');
  assert.equal(neighbour(out.items, other, 'Home'), me);
  assert.equal(neighbour(out.items, me, 'End'), other);
  assert.equal(neighbour(out.items, users, 'Enter'), null);
  assert.equal(neighbour(out.items, 'no-such-arc', 'ArrowRight'), null);
  // A ring with one actionable arc stays on it.
  assert.equal(neighbour(out.items, windows, 'Home'), users);
  const one = arcs(expand({nodes: [[-1, 'R', 10, 0, 0, 0], [0, 'only', 10, 1, 10, 0]]}), 0, {depth: 1});
  assert.equal(neighbour(one.items, '0', 'ArrowRight'), null);
});
