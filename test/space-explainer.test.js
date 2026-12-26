'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {CATALOG, TOOLS, ADVICE, explain, markersNeeded, tagged, signature, MAX_MARKER_CHECKS, MAX_LOCATIONS} = require('../crates/drivescope-tauri/ui/space-explainer');

const MB = 1024 ** 2;
const folders = list => ({folders: list.map(([p, size, partial]) => ({path: p, size, partial: Boolean(partial)}))});
const idOf = (p, kind = 'folder', marker = () => true) => {
  const input = kind === 'folder' ? folders([[p, 5 * MB]]) : {files: [{path: p, size: 500 * MB}]};
  return explain(input, marker)[0]?.id ?? null;
};

test('every signature is complete and only opens pages from the fixed list', () => {
  const ids = new Set();
  for (const s of CATALOG) {
    assert.ok(!ids.has(s.id), 'unique id ' + s.id); ids.add(s.id);
    for (const k of ['title', 'group', 'what']) assert.ok(typeof s[k] === 'string' && s[k].length > 3, s.id + ' ' + k);
    assert.ok(['yes', 'partly', 'no'].includes(s.rebuilds), s.id + ' rebuilds');
    assert.ok(Object.hasOwn(ADVICE, s.advice), s.id + ' advice');
    assert.ok(['full', 'upTo', 'unknown'].includes(s.estimate), s.id + ' estimate');
    assert.ok(Boolean(s.folder) !== Boolean(s.file), s.id + ' matches a folder or a file');
    assert.ok(Array.isArray(s.steps) && s.steps.length > 0, s.id + ' steps');
    for (const step of s.steps) {
      assert.ok(typeof step.text === 'string' && step.text.length > 3);
      if (step.open !== undefined) assert.ok(Object.hasOwn(TOOLS, step.open), s.id + ' opens a listed page');
      if (step.command !== undefined) assert.ok(typeof step.command === 'string' && !/[\r\n]/.test(step.command));
    }
    if (s.marker) assert.ok(['self', 'parent'].includes(s.marker.at) && /^[\w.]+$/.test(s.marker.name));
  }
});

test('the pages list holds only Windows settings, the Recycle Bin and bare System32 program names', () => {
  for (const [id, t] of Object.entries(TOOLS)) {
    assert.ok(t.label, id);
    if (t.uri) assert.match(t.uri, /^(ms-settings:[a-z-]+|shell:RecycleBinFolder)$/, id);
    else assert.match(t.exe, /^[A-Za-z]+\.exe$/, id);
  }
  // The main process looks pages up by own key only.
  assert.equal(Object.hasOwn(TOOLS, 'toString'), false);
});

test('known places match on any drive letter and in any user profile, case-insensitively', () => {
  const cases = [
    ['D:\\code\\site\\node_modules', 'node-modules'],
    ['C:\\Users\\me\\AppData\\Local\\npm-cache', 'npm-cache'],
    ['E:\\Users\\Other.Person\\appdata\\local\\NPM-CACHE', 'npm-cache'],
    ['C:\\Users\\me\\AppData\\Local\\Yarn\\Cache', 'yarn-cache'],
    ['C:\\Users\\me\\AppData\\Local\\pnpm\\store', 'pnpm-store'],
    ['C:\\Users\\me\\AppData\\Local\\pip\\cache', 'pip-cache'],
    ['C:\\Users\\me\\miniconda3\\pkgs', 'conda-pkgs'],
    ['C:\\Users\\me\\.nuget\\packages', 'nuget-packages'],
    ['C:\\Users\\me\\.cargo\\registry', 'cargo-registry'],
    ['C:\\Users\\me\\.gradle\\caches', 'gradle-caches'],
    ['C:\\Users\\me\\.android\\avd', 'android-avd'],
    ['C:\\Users\\me\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Cache', 'browser-cache'],
    ['C:\\Users\\me\\AppData\\Local\\Microsoft\\Edge\\User Data\\Profile 2\\Code Cache', 'browser-cache'],
    ['C:\\Users\\me\\AppData\\Local\\Mozilla\\Firefox\\Profiles\\ab12.default\\cache2', 'firefox-cache'],
    ['C:\\Users\\me\\AppData\\Local\\NVIDIA\\DXCache', 'shader-cache'],
    ['C:\\Users\\me\\AppData\\Local\\D3DSCache', 'shader-cache'],
    ['C:\\$Recycle.Bin', 'recycle-bin'],
    ['C:\\Windows\\SoftwareDistribution\\Download', 'windows-update'],
    ['C:\\Windows.old', 'windows-old'],
    ['C:\\$WINDOWS.~BT', 'windows-old'],
    ['C:\\Windows\\Temp', 'temp'],
    ['C:\\Users\\me\\AppData\\Local\\Temp', 'temp'],
    ['C:\\ProgramData\\Microsoft\\Windows\\WER', 'error-reports'],
    ['C:\\Users\\me\\AppData\\Local\\CrashDumps', 'error-reports'],
    ['C:\\Windows\\WinSxS', 'winsxs'],
    ['C:\\Windows\\Installer', 'windows-installer'],
    ['C:\\System Volume Information', 'restore-points'],
    ['D:\\SteamLibrary\\steamapps\\downloading', 'steam-downloading'],
    ['C:\\Program Files (x86)\\Steam\\steamapps\\shadercache', 'steam-shadercache'],
    ['C:\\Users\\me\\AppData\\Roaming\\Adobe\\Common\\Media Cache Files', 'adobe-media-cache']
  ];
  for (const [p, id] of cases) assert.equal(idOf(p), id, p);
  const files = [
    ['C:\\Users\\me\\AppData\\Local\\Packages\\CanonicalGroupLimited.Ubuntu_79rhkp1fndgsc\\LocalState\\ext4.vhdx', 'wsl-disk'],
    ['C:\\Users\\me\\AppData\\Local\\wsl\\{4a5b6c}\\ext4.vhdx', 'wsl-disk'],
    ['C:\\Users\\me\\AppData\\Local\\Docker\\wsl\\disk\\docker_data.vhdx', 'docker-disk'],
    ['C:\\Users\\me\\AppData\\Local\\Docker\\wsl\\data\\ext4.vhdx', 'docker-disk'],
    ['C:\\hiberfil.sys', 'hiberfil'], ['c:\\PAGEFILE.SYS', 'pagefile'], ['C:\\swapfile.sys', 'pagefile'],
    ['C:\\Windows\\MEMORY.DMP', 'memory-dump']
  ];
  for (const [p, id] of files) assert.equal(idOf(p, 'file'), id, p);
});

test('look-alikes do not match', () => {
  for (const p of ['D:\\Windows\\Temp\\x', 'D:\\Backup\\Windows\\WinSxS', 'C:\\Users\\me\\npm-cache', 'C:\\Users\\me\\Temp',
    'C:\\Users\\me\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Cache Backup', 'C:\\data\\hiberfil.sys', 'D:\\code\\node_modules_old']) {
    assert.equal(idOf(p), null, p);
  }
  // Root-anchored places are only at a drive root, and files never match folder signatures (or the other way round).
  assert.equal(idOf('C:\\old\\Windows.old'), null);
  assert.equal(idOf('C:\\hiberfil.sys'), null, 'a folder named hiberfil.sys is not the hibernation file');
  assert.equal(idOf('C:\\code\\node_modules', 'file'), null);
  assert.equal(idOf('C:\\Users\\me\\docs\\ext4.vhdx', 'file'), null);
});

test('a match inside a matched folder is not counted again', () => {
  const r = explain(folders([
    ['D:\\code\\a\\node_modules', 50 * MB],
    ['D:\\code\\a\\node_modules\\pkg\\node_modules', 20 * MB],
    ['D:\\code\\b\\node_modules', 30 * MB],
    ['C:\\Users\\me\\AppData\\Local\\Temp', 40 * MB],
    ['C:\\Users\\me\\AppData\\Local\\Temp\\job\\node_modules', 10 * MB]
  ]));
  const nm = r.find(g => g.id === 'node-modules');
  assert.equal(nm.count, 2); assert.equal(nm.total, 80 * MB);
  assert.deepEqual(nm.locations.map(l => l.path), ['D:\\code\\a\\node_modules', 'D:\\code\\b\\node_modules']);
  assert.equal(r.find(g => g.id === 'temp').total, 40 * MB, 'the node_modules under Temp belongs to Temp');
  assert.deepEqual(r.map(g => g.id), ['node-modules', 'temp'], 'largest first');
});

test('a large file inside a matched folder is not counted again', () => {
  // A user folder that went to the Recycle Bin still holds a Docker disk; on its own the file would match.
  const file = {path: 'C:\\$Recycle.Bin\\S-1-5-21\\$R1\\AppData\\Local\\Docker\\wsl\\data\\ext4.vhdx', size: 600 * MB};
  assert.deepEqual(explain({files: [file]}).map(g => g.id), ['docker-disk']);
  const r = explain({folders: [{path: 'C:\\$Recycle.Bin', size: 900 * MB}], files: [file]});
  assert.deepEqual(r.map(g => [g.id, g.total]), [['recycle-bin', 900 * MB]]);
});

test('signatures with a marker count only when the marker file exists, and say which files to check', () => {
  const input = folders([['D:\\code\\tool\\target', 80 * MB], ['D:\\shop\\target', 60 * MB], ['D:\\code\\py\\.venv', 40 * MB], ['D:\\code\\env', 5 * MB]]);
  const {paths, limited} = markersNeeded(input);
  assert.deepEqual(paths, ['D:\\code\\tool\\Cargo.toml', 'D:\\shop\\Cargo.toml', 'D:\\code\\py\\.venv\\pyvenv.cfg', 'D:\\code\\env\\pyvenv.cfg']);
  assert.equal(limited, false);
  const present = new Set(['D:\\code\\tool\\Cargo.toml', 'D:\\code\\py\\.venv\\pyvenv.cfg']);
  const r = explain(input, p => present.has(p));
  assert.deepEqual(r.map(g => [g.id, g.count, g.total]), [['rust-target', 1, 80 * MB], ['python-venv', 1, 40 * MB]]);
  assert.deepEqual(explain(input), [], 'with no marker check, marker signatures never match');
});

test('marker checks are capped, largest folders first', () => {
  const list = Array.from({length: MAX_MARKER_CHECKS + 20}, (_, i) => [`D:\\p${i}\\target`, (i + 1) * MB]);
  const {paths, limited} = markersNeeded(folders(list));
  assert.equal(paths.length, MAX_MARKER_CHECKS); assert.equal(limited, true);
  assert.equal(paths[0], `D:\\p${MAX_MARKER_CHECKS + 19}\\Cargo.toml`);
});

test('the folder tree is used when there is one, partial folders are flagged and cloud-only files are ignored', () => {
  const tree = {nodes: [{path: 'C:\\', size: 900, partial: false}, {path: 'C:\\Windows', size: 500, partial: false}, {path: 'C:\\Windows\\WinSxS', size: 300, partial: true}]};
  const r = explain({tree, folders: [{path: 'C:\\Windows\\Temp', size: 50}], files: [{path: 'C:\\hiberfil.sys', size: 400, cloud: true}]});
  assert.deepEqual(r.map(g => [g.id, g.total, g.partial]), [['winsxs', 300, true]]);
});

test('locations are capped per finding but the total and count cover all of them', () => {
  const list = Array.from({length: MAX_LOCATIONS + 5}, (_, i) => [`D:\\p${String(i).padStart(3, '0')}\\node_modules`, MB]);
  const [g] = explain(folders(list));
  assert.equal(g.count, MAX_LOCATIONS + 5); assert.equal(g.total, (MAX_LOCATIONS + 5) * MB); assert.equal(g.locations.length, MAX_LOCATIONS);
});

test('tagged rows are keyed by path, case-insensitively', () => {
  const t = tagged(explain(folders([['D:\\Code\\node_modules', MB]])));
  assert.equal(t.get('d:\\code\\node_modules'), 'node-modules');
  assert.equal(signature('node-modules').title, 'JavaScript project packages');
  assert.equal(signature('nope'), undefined);
});

test('bad input gives no findings instead of failing', () => {
  assert.deepEqual(explain({}), []);
  assert.deepEqual(explain({folders: [null, {path: 5, size: 1}, {path: 'C:\\x', size: NaN}], files: 'no'}), []);
});

test('the app opens pages only through the TOOLS list and copies only catalog commands', () => {
  const read = f => fs.readFileSync(path.join(__dirname, '..', f), 'utf8');
  // The Rust side has its own fixed table: the same ids, the same targets, nothing built from the page's text.
  const commands = read('crates/drivescope-tauri/src/actions.rs');
  const table = commands.slice(commands.indexOf('pub fn open_tool'), commands.indexOf('Choose a Windows page from the explanation.'));
  const arms = [...table.matchAll(/"([a-z-]+)" => shell::\w+\("([^"]+)"\)/g)].map(m => [m[1], m[2]]).sort();
  assert.deepEqual(arms, Object.entries(require('../crates/drivescope-tauri/ui/space-explainer').TOOLS).map(([id, t]) => [id, t.uri || t.exe]).sort());
  assert.match(read('crates/drivescope-tauri/ui/bridge.js'), /driveExplainer\.signature\(id\)\?\.steps\[step\]\?\.command/);
});
