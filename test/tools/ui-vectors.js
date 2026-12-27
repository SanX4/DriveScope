'use strict';
// Records what the JavaScript interface logic answers (filters, breakdown, treemap, history, explainer), so the Rust
// port in crates/drivescope-app can be checked against it, and copies the explainer's catalogue to drivescope-app/src/catalog.json.
//   node test/tools/ui-vectors.js      rewrites test/vectors/ui.json (the same file every time: the inputs are seeded)
const fs = require('node:fs'), path = require('node:path');
const ui = f => require(path.resolve(__dirname, '../../crates/drivescope-tauri/ui', f));
const {filterRows} = ui('filters.js'), breakdown = ui('breakdown.js'), treemap = ui('treemap.js'), tree = ui('folder-tree.js');
const history = ui('scan-history.js'), bars = ui('history-bars.js'), explainer = ui('space-explainer.js');
let seed = 20261225;
const random = () => {seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648;};
const pick = n => Math.floor(random() * n), one = a => a[pick(a.length)], bytes = max => Math.floor(Math.exp(random() * Math.log(max)));
const plain = v => JSON.parse(JSON.stringify(v));
const NOW = Date.UTC(2026, 11, 25, 12), GB = 1024 ** 3;

// Filters: rows as the lists hold them. Names stay in plain letters, where every collation agrees.
const kinds = ['Video', 'Archives', 'Images', 'Audio', 'Other'], stems = ['alpha', 'Bravo', 'charlie', 'delta', 'Echo', 'foxtrot', 'golf'];
const rows = Array.from({length: 60}, (_, i) => {
  const name = `${one(stems)}${pick(4)}.${one(['mp4', 'zip', 'bin'])}`;
  return {name, path: `D:\\${one(stems)}\\${i}\\${name}`, size: random() < .1 ? null : pick(8) * 104857600 + pick(2), kind: one(kinds), publisher: random() < .3 ? 'Contoso' : '', modified: random() < .1 ? null : NOW - pick(800) * 86400000 - 43200000, missing: random() < .1};
});
const filters = [];
for (const sort of ['size', 'size-smallest', 'name-asc', 'name-desc', 'modified-oldest', 'modified-newest']) for (const config of [{}, {query: 'ECHO'}, {query: 'contoso', minimum: 104857600}, {minimum: 209715201, kind: 'Video'}, {olderMonths: 6}, {olderMonths: 12, minimum: 1}])
  filters.push({config: {query: '', minimum: 0, kind: 'all', olderMonths: 0, ...config, sort}, paths: filterRows(rows, {...config, sort, now: NOW}).map(r => r.path)});

// Where the space went, and file types.
const drive = {root: 'D:\\', total: 1000 * GB, free: 400 * GB};
const statsList = [
  {scope: 'D:\\', mode: 'full', done: true, bytes: 550 * GB, skipped: 1200, links: 3, excluded: 0, hardlinks: 9, hardlinksUnchecked: 0, allocatedBytes: 551 * GB, cloudFiles: 2, cloudBytes: 5 * GB},
  {scope: 'd:', mode: 'full', done: true, bytes: 700 * GB, skipped: 0, links: 0, excluded: 4, hardlinks: 0, hardlinksUnchecked: 7},
  {scope: 'D:\\', mode: 'quick', done: true, bytes: 5, skipped: 0, links: 0}, {scope: 'D:\\x', mode: 'full', done: true, bytes: 5, skipped: 0, links: 0},
  {scope: 'D:\\', mode: 'full', done: true, cancelled: true, bytes: 5, skipped: 0, links: 0}, {scope: 'D:\\', mode: 'full', done: false, bytes: 5}
];
const reconcile = statsList.flatMap(stats => [null, {bytes: 3 * GB, items: 12}, {bytes: 0, items: 0}].map(bin => ({stats, bin, out: plain(breakdown.reconcile(drive, stats, bin))})));
const extensions = Array.from({length: 14}, (_, i) => ({ext: '.' + 'abcdefghijklmn'[i], bytes: i === 5 ? 0 : bytes(4e10), count: pick(9000)})).sort((a, b) => b.bytes - a.bytes);
const total = extensions.reduce((n, e) => n + e.bytes, 0);
const types = [[extensions, total + 12345], [extensions.slice(0, 3), total], [[], 0], [[], 7]].map(([list, sum]) => ({extensions: list, total: sum, out: plain(breakdown.typeShares(list, sum))}));

// Treemap: rectangles, and the tiles of a folder (at most 60).
const layouts = [];
for (const count of [1, 2, 3, 7, 25, 60]) for (const [w, h] of [[800, 500], [300, 700], [1, 1]]) {
  const values = Array.from({length: count}, () => random() < .05 ? 0 : bytes(1e10)).sort((a, b) => b - a);
  layouts.push({values, w, h, rects: treemap.layout(values, w, h).map(r => [r.x, r.y, r.w, r.h])});
}
const flat = {nodes: [[-1, 'D:\\', 0, 0, 5000, 0]], minSize: 0};
for (let i = 0; i < 80; i++) flat.nodes.push([0, `folder ${i}`, 1 + bytes(1e9), 1, 0, i % 9 ? 0 : 1]);
flat.nodes[0][2] = 5000 + 777 + flat.nodes.slice(1).reduce((n, r) => n + r[2], 0);
const big = [{name: 'x.iso', path: 'D:\\x.iso', size: 3000}];
const tiles = {tree: flat, files: big, out: treemap.tiles(tree.expand(flat), 0, {files: big}).items.map(t => [t.kind, t.name, t.size, t.share])};

// Scan history: two finished scans of one drive, a folder scan, a quick scan, and files a person (or a crash) damaged.
const folderList = (count, shift) => Array.from({length: count}, (_, i) => ({path: `D:\\${one(stems)}\\Folder ${(i + shift) % (count + 20)}`, size: 20971520 + bytes(9e10), files: pick(5000), partial: random() < .1 ? 1 : 0}));
const scan = (at, extra = {}) => ({now: at, stats: {done: true, cancelled: false, scope: 'D:\\', mode: 'full', engine: 'native', files: pick(1e6), folders: pick(1e5), bytes: 500 * GB + bytes(4e10), allocatedBytes: 501 * GB, skipped: pick(90), folderMinSize: 10485760, folderResults: folderList(12, 0), extensions, exclusions: ['D:\\Skip', 'd:\\skip', 'D:\\Other'], ...extra}, drive: {root: 'D:\\', total: 1000 * GB, free: 400 * GB - bytes(3e10)}});
const scans = [
  scan(NOW - 9e8), scan(NOW - 8e8, {folderResults: folderList(260, 3)}), scan(NOW - 7e8, {folderResults: folderList(230, 9), exclusions: []}), scan(NOW - 6e8, {mode: 'quick'}), scan(NOW - 5e8, {scope: 'D:\\alpha', allocatedBytes: undefined}),
  scan(NOW - 4e8), {...scan(NOW - 3e8), drive: null}, scan(NOW - 2e8, {cancelled: true}), scan(NOW - 1e8, {done: false}), scan(NOW, {scope: 'd:'})
];
for (const s of scans) s.out = history.summarize(s.stats, s.drive, s.now);
let entries = [];
const overviews = [];
for (const s of scans.filter(s => s.out)) {
  const added = history.withEntry(entries, s.out); entries = added.entries;
  const o = history.overview(entries, added.entry), bar = o.comparison && bars.capacityBar(o.previous, o.current, o.comparison);
  const size = n => String(n), changes = o.comparison ? [...o.comparison.growing, ...o.comparison.shrinking] : [];
  overviews.push({entry: added.entry, ats: o.entries.map(e => e.at), previous: o.previous?.at ?? null, comparison: o.comparison, bar, barText: bars.describeBar(bar, size), rows: changes.map(r => ({...bars.rowBar(r), text: bars.describeRow(r, size), amount: bars.amount(r.delta, size, r.atLeast)})), used: bars.usedShare(o.current)});
}
const many = Array.from({length: 26}, (_, i) => ({...entries[0], at: 1000 + i}));
const stored = [null, 5, [], {volumes: []}, {enabled: false, volumes: {}}, {enabled: 0, volumes: {'vol:1': {root: 'D:\\', entries}}}, {volumes: {'vol:1': {root: 7, entries: [...many, {...many[3]}, {at: -1}, 'x', {...entries[1], total: -5, top: [{path: 'D:\\a', size: 1.5}, {path: 'D:\\b', size: 2}], types: 'no', exclusions: [5, 'B', 'a'], engine: 9}]}, '': {entries}, bad: {entries: [{}]}, 'E:\\': {root: 'E:\\', entries: entries.slice(0, 1)}}}]
  .map(raw => ({raw: plain(raw), out: plain({...history.sanitize(raw), volumes: {...history.sanitize(raw).volumes}})}));

// Explainer: every catalogue entry at least once, in three users' folders, with nested matches and missing marker files.
const example = pattern => pattern.replace(/\{([^{}]|\{[^{}]*\})*\}/g, m => one(m.slice(1, -1).split(','))).replace('**', 'C:\\Users\\' + one(['Ann', 'bob'])).replace('<root>', 'C:').replaceAll('*', 'x1');
const folders = [], files = [];
for (let round = 0; round < 3; round++) for (const s of explainer.CATALOG) (s.folder ? folders : files).push({path: round === 2 ? example(s.folder || s.file).toUpperCase() : example(s.folder || s.file), size: bytes(9e9), partial: random() < .2});
folders.push({path: 'C:\\Users\\Ann\\node_modules\\x\\node_modules', size: 5e8}, {path: 'C:\\Users\\Ann\\target', size: 6e8}, {path: 'C:\\nothing\\here', size: 7e9}, {path: 'C:\\', size: 9e11}, {path: 'D:\\MEMORY.DMP', size: 4});
files.push({path: 'C:\\hiberfil.sys', size: 6e9, cloud: true}, {path: 'C:\\a\\hiberfil.sys', size: 6e9});
const markers = explainer.markersNeeded({folders, files}).paths, present = markers.filter((_, i) => i % 2 === 0);
const explained = {folders, files, markers, present, findings: explainer.explain({folders, files}, p => present.includes(p))};

const out = path.resolve(__dirname, '../vectors/ui.json');
fs.writeFileSync(out, JSON.stringify({now: NOW, rows, filters, drive, reconcile, types, layouts, tiles, scans, overviews, stored, explained}) + '\n');
// One signature per line keeps the catalogue readable and its changes reviewable.
const catalog = path.resolve(__dirname, '../../crates/drivescope-app/src/catalog.json');
fs.writeFileSync(catalog, `{"tools": ${JSON.stringify(Object.fromEntries(Object.entries(explainer.TOOLS).map(([id, t]) => [id, t.label])))},\n"advice": ${JSON.stringify(explainer.ADVICE)},\n"catalog": [\n${explainer.CATALOG.map(s => JSON.stringify(s)).join(',\n')}\n]}\n`);
console.log(`${out}: ${fs.statSync(out).size} bytes; ${explainer.CATALOG.length} signatures; ${explained.findings.length} findings, ${markers.length} markers, ${overviews.filter(o => o.comparison).length} comparisons`);
