'use strict';
// Records what the JavaScript map code answers, so the Rust port in crates/drivescope-app can be checked against it.
//   node test/tools/map-vectors.js      rewrites test/vectors/map.json (the same file every time: the inputs are seeded)
const fs = require('node:fs'), path = require('node:path'), vm = require('node:vm');
const ui = f => path.resolve(__dirname, '../../crates/drivescope-tauri/ui', f);
const tree = require(ui('folder-tree.js')), sunburst = require(ui('sunburst.js'));
// size() and percent() live in interface files that need a page, so their own source lines are run on their own.
const line = (file, start) => fs.readFileSync(ui(file), 'utf8').split('\n').find(l => l.startsWith(start));
const sandbox = {}; vm.createContext(sandbox);
vm.runInContext(line('renderer.js', 'function size(') + '\n' + line('map-view.js', 'const percent').replace('const percent', 'percent'), sandbox);
let seed = 20261225;
const random = () => {seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648;};
const pick = n => Math.floor(random() * n);
const words = ['Users', 'Windows', 'données', 'پروژه', 'node_modules', 'ß', 'Zebra', 'apple', '日本', '😀 pics', 'a', 'A', '～wide'];
function makeTree(count) {
  const nodes = [{parent: -1, name: 'S:\\', direct: pick(5e9), extra: pick(3e6), files: 3, partial: 0}];
  for (let i = 1; i < count; i++) nodes.push({parent: pick(Math.min(i, 1 + i / 2)), name: words[pick(words.length)] + (random() < .5 ? '' : ' ' + pick(40)), direct: random() < .2 ? 0 : Math.floor(Math.exp(random() * 23)), extra: random() < .4 ? pick(1e7) : 0, files: pick(900), partial: random() < .1 ? 1 : 0});
  for (let i = 5; i < count; i += 9) Object.assign(nodes[i], {direct: 1 << 20, extra: 0}); // equal sizes: the name decides
  const size = nodes.map(n => n.direct + n.extra);
  for (let i = count - 1; i > 0; i--) size[nodes[i].parent] += size[i];
  return {nodes: nodes.map((n, i) => [n.parent, n.name, size[i], n.files, n.direct, n.partial]), minSize: 1048576, folders: count};
}
const maps = [1, 2, 9, 40, 120].map((count, k) => {
  const t = makeTree(count), e = tree.expand(t);
  const files = k % 2 ? [['big.iso', 3], ['film.mp4', 5]].map(([name, part]) => ({name, path: 'S:\\' + name, size: Math.floor(t.nodes[0][4] / part)})) : [];
  const calls = [];
  for (const index of new Set([0, 1, pick(count), pick(count)].filter(i => i < count))) for (const minAngle of [[.035], [.09, .06, .035], [.2, .05, .04, .035]]) {
    const {items} = sunburst.arcs(e, index, {depth: minAngle.length, files: index ? [] : files, minAngle});
    const moves = [];
    for (const a of items.filter(() => random() < .12)) for (const key of ['ArrowRight', 'ArrowLeft', 'Home', 'End', 'ArrowUp', 'ArrowDown']) moves.push([a.id, key, sunburst.neighbour(items, a.id, key)]);
    calls.push({index, path: e.nodes[index].path, minAngle, items: items.map(({id, kind, name, size, ring, parent, branch, start, end, share}) => ({id, kind, name, size, ring, parent, branch, start, end, share})), moves});
  }
  return {tree: t, files, calls};
});
const radii = [];
for (const size of [0, 60, 200, 431.5, 700, 1400]) for (const depth of [1, 2, 3, 4]) {const {outer, centre, width} = sunburst.radii(size, depth); radii.push({size, depth, outer, centre, width});}
const amounts = [0, 1, 512, 1023, 1024, 1535, 1536, 1048575, 1048576, 1310720, 209715200, 1073741823, 1073741824, 1342177280, 5e12, 1099511627776, 9e15];
for (let i = 0; i < 80; i++) amounts.push(Math.floor(Math.exp(random() * 32)));
const shares = [0, .0001, .00999, .01, .005, .125, .145, .5, .995, 1]; for (let i = 0; i < 30; i++) shares.push(random());
const out = path.resolve(__dirname, '../vectors/map.json');
fs.writeFileSync(out, JSON.stringify({maps, radii, sizes: amounts.map(n => [n, sandbox.size(n)]), percents: shares.map(s => [s, sandbox.percent(s)])}) + '\n');
console.log(`${out}: ${fs.statSync(out).size} bytes, ${maps.reduce((n, m) => n + m.calls.reduce((k, c) => k + c.items.length, 0), 0)} arcs`);
