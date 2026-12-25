/* Space Explainer: recognises well-known space consumers (caches, build output, virtual disks, Windows leftovers) among the
   folders and large files a scan found, and says what each one is, whether it comes back by itself, and the official way
   to make it smaller. Pure (no file access), so the main process, the interface and the tests share one catalog.
   DriveScope never acts on these findings itself: commands are shown and copied, never run, and the only things it opens
   are the fixed Windows pages in TOOLS. */
(() => {
// Windows pages and programs the interface may open, by id. Nothing else can be opened from a finding.
// `uri` targets go to the shell as they are; `exe` targets are bare names, run from %SystemRoot%\System32 with no arguments.
const TOOLS = {
  'recycle-bin': {label: 'Open Recycle Bin', uri: 'shell:RecycleBinFolder'},
  'storage': {label: 'Open Storage', uri: 'ms-settings:storagesense'},
  'storage-sense': {label: 'Open Storage Sense', uri: 'ms-settings:storagepolicies'},
  'disk-cleanup': {label: 'Open Disk Cleanup', exe: 'cleanmgr.exe'},
  'system-protection': {label: 'Open System Protection', exe: 'SystemPropertiesProtection.exe'},
  'apps': {label: 'Open Installed apps', uri: 'ms-settings:appsfeatures'}
};

// What the badge says for each kind of advice, in the user's words.
const ADVICE = {
  rebuild: 'Safe to clear',
  tool: 'Clear with its app',
  windows: 'Windows can clear it',
  keep: 'Leave it'
};

/* Each signature (texts are kept short and plain on purpose: one sentence for `what`, one action per step):
   id, title, group; what: one short sentence.
   rebuilds: 'yes' (comes back by itself when needed) | 'partly' | 'no'.
   advice: a key of ADVICE.  estimate: 'full' (clearing it frees about this size) | 'upTo' (at most this) |
   'unknown' (Windows or the app decides; often much less).
   folder or file: a pattern of path segments, case-insensitive: `*` stands for any text inside one segment, `{a,b}`
   for one of several names, `**` for any number of folders, and `<root>` for the drive (`C:`).
   marker: {name, at: 'self'|'parent'}: a file that must exist (in the folder, or in its parent) for the match to count.
   steps: what to do, in order; `command` is text the user may copy, `open` an id of TOOLS. */
const CATALOG = [
  // Developer tools
  {id: 'node-modules', group: 'Developer tools', title: 'JavaScript project packages', folder: '**\\node_modules',
    what: 'Downloaded packages for coding projects. Each project has its own copy.',
    rebuilds: 'yes', advice: 'rebuild', estimate: 'full',
    steps: [{text: 'Delete it for projects you no longer use. "npm install" brings it back.'}]},
  {id: 'npm-cache', group: 'Developer tools', title: 'npm download cache', folder: '**\\AppData\\Local\\npm-cache',
    what: 'Saved downloads that make installing packages faster.',
    rebuilds: 'yes', advice: 'tool', estimate: 'full',
    steps: [{text: 'Run in a terminal:', command: 'npm cache clean --force'}]},
  {id: 'yarn-cache', group: 'Developer tools', title: 'Yarn download cache', folder: '**\\AppData\\Local\\Yarn\\Cache',
    what: 'Saved downloads that make installing packages faster.',
    rebuilds: 'yes', advice: 'tool', estimate: 'full',
    steps: [{text: 'Run in a terminal:', command: 'yarn cache clean'}]},
  {id: 'pnpm-store', group: 'Developer tools', title: 'pnpm package store', folder: '**\\AppData\\Local\\pnpm\\store',
    what: 'Packages shared by your coding projects.',
    rebuilds: 'yes', advice: 'tool', estimate: 'upTo',
    steps: [{text: 'Run in a terminal (removes only unused packages):', command: 'pnpm store prune'}]},
  {id: 'pip-cache', group: 'Developer tools', title: 'Python (pip) download cache', folder: '**\\AppData\\Local\\pip\\cache',
    what: 'Saved downloads that make installing Python packages faster.',
    rebuilds: 'yes', advice: 'tool', estimate: 'full',
    steps: [{text: 'Run in a terminal:', command: 'pip cache purge'}]},
  {id: 'conda-pkgs', group: 'Developer tools', title: 'Conda package cache', folder: '**\\{anaconda3,miniconda3,miniforge3}\\pkgs',
    what: 'Leftover package files from installing Python environments.',
    rebuilds: 'yes', advice: 'tool', estimate: 'upTo',
    steps: [{text: 'Run in an Anaconda prompt:', command: 'conda clean --all'}]},
  {id: 'nuget-packages', group: 'Developer tools', title: '.NET (NuGet) package cache', folder: '**\\.nuget\\packages',
    what: 'Downloaded packages for .NET projects.',
    rebuilds: 'yes', advice: 'tool', estimate: 'full',
    steps: [{text: 'Run in a terminal:', command: 'dotnet nuget locals all --clear'}]},
  {id: 'cargo-registry', group: 'Developer tools', title: 'Rust download cache', folder: '**\\.cargo\\registry',
    what: 'Downloaded packages for Rust projects.',
    rebuilds: 'yes', advice: 'rebuild', estimate: 'full',
    steps: [{text: 'Delete the "cache" and "src" folders inside it. Rust downloads them again when needed.'}]},
  {id: 'rust-target', group: 'Developer tools', title: 'Rust build files', folder: '**\\target', marker: {name: 'Cargo.toml', at: 'parent'},
    what: 'Temporary files from building a Rust project.',
    rebuilds: 'yes', advice: 'tool', estimate: 'full',
    steps: [{text: 'Run in the project folder:', command: 'cargo clean'}]},
  {id: 'gradle-caches', group: 'Developer tools', title: 'Gradle cache', folder: '**\\.gradle\\caches',
    what: 'Downloads and build files for Java and Android projects.',
    rebuilds: 'yes', advice: 'rebuild', estimate: 'full',
    steps: [{text: 'Run this first, then delete the folder:', command: 'gradle --stop'}]},
  {id: 'python-venv', group: 'Developer tools', title: 'Python project environment', folder: '**\\{.venv,venv,env}', marker: {name: 'pyvenv.cfg', at: 'self'},
    what: 'Python and packages installed for one project.',
    rebuilds: 'yes', advice: 'rebuild', estimate: 'full',
    steps: [{text: 'Delete it for projects you no longer use. It can be created again.'}]},
  {id: 'android-avd', group: 'Developer tools', title: 'Android emulator phones', folder: '**\\.android\\avd',
    what: 'Virtual phones used to test Android apps.',
    rebuilds: 'no', advice: 'tool', estimate: 'full',
    steps: [{text: 'Delete unused phones in Android Studio, under Device Manager.'}]},
  // Virtual disks
  {id: 'wsl-disk', group: 'Virtual disks', title: 'Linux (WSL) disk', file: '**\\AppData\\Local\\{Packages\\*\\LocalState,wsl\\*}\\ext4.vhdx',
    what: 'All the files of Linux running on Windows. It does not shrink on its own.',
    rebuilds: 'no', advice: 'tool', estimate: 'upTo',
    steps: [{text: 'Delete unneeded files inside Linux, then run (use your Linux name):', command: 'wsl --manage <distribution> --set-sparse true'}]},
  {id: 'docker-disk', group: 'Virtual disks', title: 'Docker disk', file: '**\\AppData\\Local\\Docker\\wsl\\{disk\\docker_data.vhdx,data\\ext4.vhdx}',
    what: 'Docker images and containers.',
    rebuilds: 'no', advice: 'tool', estimate: 'upTo',
    steps: [{text: 'Remove unused images and containers:', command: 'docker system prune'}]},
  // Browsers and graphics
  {id: 'browser-cache', group: 'Browsers and graphics', title: 'Chrome and Edge cache', folder: '**\\AppData\\Local\\{Google\\Chrome,Microsoft\\Edge}\\User Data\\*\\{Cache,Code Cache}',
    what: 'Saved website files that make pages load faster.',
    rebuilds: 'yes', advice: 'rebuild', estimate: 'full',
    steps: [{text: 'In the browser: Settings > Privacy > Clear browsing data > Cached images and files.'}]},
  {id: 'firefox-cache', group: 'Browsers and graphics', title: 'Firefox cache', folder: '**\\AppData\\Local\\Mozilla\\Firefox\\Profiles\\*\\cache2',
    what: 'Saved website files that make pages load faster.',
    rebuilds: 'yes', advice: 'rebuild', estimate: 'full',
    steps: [{text: 'In Firefox: Settings > Privacy & Security > Clear Data > Cached Web Content.'}]},
  {id: 'shader-cache', group: 'Browsers and graphics', title: 'Graphics cache', folder: '**\\AppData\\Local\\{D3DSCache,NVIDIA\\DXCache,NVIDIA\\GLCache,AMD\\DxCache,AMD\\GLCache}',
    what: 'Saved graphics data that helps games start faster.',
    rebuilds: 'yes', advice: 'windows', estimate: 'full',
    steps: [{text: 'In Disk Cleanup, tick "DirectX Shader Cache".', open: 'disk-cleanup'}]},
  // Windows
  {id: 'recycle-bin', group: 'Windows', title: 'Recycle Bin', folder: '<root>\\$Recycle.Bin',
    what: 'Deleted files. They still use space until you empty the bin.',
    rebuilds: 'no', advice: 'windows', estimate: 'full',
    steps: [{text: 'Check it, then empty it.', open: 'recycle-bin'}]},
  {id: 'windows-update', group: 'Windows', title: 'Windows Update files', folder: '<root>\\Windows\\SoftwareDistribution\\Download',
    what: 'Downloaded updates. Windows removes them over time.',
    rebuilds: 'partly', advice: 'windows', estimate: 'upTo',
    steps: [{text: 'In Storage > Temporary files, tick "Windows Update Cleanup".', open: 'storage'}]},
  {id: 'delivery-optimization', group: 'Windows', title: 'Update sharing files', folder: '<root>\\Windows\\ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache',
    what: 'Update pieces Windows shares with other PCs.',
    rebuilds: 'yes', advice: 'windows', estimate: 'full',
    steps: [{text: 'In Disk Cleanup, tick "Delivery Optimization Files".', open: 'disk-cleanup'}]},
  {id: 'windows-old', group: 'Windows', title: 'Old Windows version', folder: '<root>\\{Windows.old,$WINDOWS.~BT,$WINDOWS.~WS}',
    what: 'Your previous Windows, kept so you can go back. Removed after about 10 days.',
    rebuilds: 'no', advice: 'windows', estimate: 'full',
    steps: [{text: 'In Storage > Temporary files, tick "Previous Windows installation". You can no longer go back after this.', open: 'storage'}]},
  {id: 'temp', group: 'Windows', title: 'Temporary files', folder: '{<root>\\Windows\\Temp,**\\AppData\\Local\\Temp}',
    what: 'Files programs left behind.',
    rebuilds: 'partly', advice: 'windows', estimate: 'upTo',
    steps: [{text: 'In Storage > Temporary files, tick "Temporary files".', open: 'storage'}]},
  {id: 'error-reports', group: 'Windows', title: 'Crash reports', folder: '{<root>\\ProgramData\\Microsoft\\Windows\\WER,**\\AppData\\Local\\Microsoft\\Windows\\WER,**\\AppData\\Local\\CrashDumps,<root>\\Windows\\Minidump}',
    what: 'Reports saved when programs crashed.',
    rebuilds: 'no', advice: 'windows', estimate: 'full',
    steps: [{text: 'In Disk Cleanup, tick the error report and memory dump items.', open: 'disk-cleanup'}]},
  {id: 'memory-dump', group: 'Windows', title: 'Crash memory file', file: '<root>\\Windows\\MEMORY.DMP',
    what: 'Saved when Windows last crashed.',
    rebuilds: 'no', advice: 'windows', estimate: 'full',
    steps: [{text: 'In Disk Cleanup, tick "System error memory dump files".', open: 'disk-cleanup'}]},
  {id: 'hiberfil', group: 'Windows', title: 'Hibernation file', file: '<root>\\hiberfil.sys',
    what: 'Used for hibernate and fast startup.',
    rebuilds: 'no', advice: 'windows', estimate: 'upTo',
    steps: [{text: 'To make it smaller, run as administrator:', command: 'powercfg /h /type reduced'}, {text: 'Or remove it (turns off hibernate):', command: 'powercfg /h off'}]},
  {id: 'pagefile', group: 'Windows', title: 'Page file', file: '<root>\\{pagefile.sys,swapfile.sys}',
    what: 'Extra memory for Windows.',
    rebuilds: 'yes', advice: 'keep', estimate: 'unknown',
    steps: [{text: 'Leave it. Windows needs it.'}]},
  {id: 'restore-points', group: 'Windows', title: 'Restore points', folder: '<root>\\System Volume Information',
    what: 'Backups Windows uses to undo system changes.',
    rebuilds: 'partly', advice: 'windows', estimate: 'unknown',
    steps: [{text: 'In System Protection, choose Configure to use less space.', open: 'system-protection'}]},
  {id: 'winsxs', group: 'Windows', title: 'Windows components', folder: '<root>\\Windows\\WinSxS',
    what: 'Parts of Windows itself. Never delete files here.',
    rebuilds: 'no', advice: 'keep', estimate: 'unknown',
    steps: [{text: 'Windows can trim old versions. Run as administrator:', command: 'Dism.exe /Online /Cleanup-Image /StartComponentCleanup'}]},
  {id: 'windows-installer', group: 'Windows', title: 'Installer cache', folder: '<root>\\Windows\\Installer',
    what: 'Needed to update and uninstall programs. Never delete files here.',
    rebuilds: 'no', advice: 'keep', estimate: 'unknown',
    steps: [{text: 'Uninstall programs you do not use instead.', open: 'apps'}]},
  // Applications
  {id: 'steam-downloading', group: 'Applications', title: 'Steam unfinished downloads', folder: '**\\steamapps\\downloading',
    what: 'Game downloads that did not finish.',
    rebuilds: 'partly', advice: 'tool', estimate: 'full',
    steps: [{text: 'In Steam: Settings > Downloads > Clear Download Cache.'}]},
  {id: 'steam-shadercache', group: 'Applications', title: 'Steam graphics cache', folder: '**\\steamapps\\shadercache',
    what: 'Saved graphics data for your games.',
    rebuilds: 'yes', advice: 'rebuild', estimate: 'full',
    steps: [{text: 'With Steam closed, delete the folders of games you no longer play.'}]},
  {id: 'adobe-media-cache', group: 'Applications', title: 'Adobe media cache', folder: '**\\AppData\\Roaming\\Adobe\\Common\\{Media Cache Files,Media Cache}',
    what: 'Preview files made while editing video.',
    rebuilds: 'yes', advice: 'tool', estimate: 'full',
    steps: [{text: 'In Premiere Pro: Preferences > Media Cache > Delete.'}]}
];
const BY_ID = new Map(CATALOG.map(s => [s.id, s]));

// Patterns -------------------------------------------------------------------------------------------------------------
const escape = s => s.replace(/[.+^$()|[\]\\]/g, '\\$&');
// One pattern segment as a regular expression; `{a,b}` and `*` stay inside the segment.
function segmentRegex(seg) {
  let out = '';
  for (let i = 0; i < seg.length; i++) {
    const c = seg[i];
    if (c === '*') out += '[^\\\\]*';
    else if (c === '{') {const end = seg.indexOf('}', i); out += '(?:' + seg.slice(i + 1, end).split(',').map(escape).join('|') + ')'; i = end;}
    else out += escape(c);
  }
  return new RegExp('^' + out + '$', 'i');
}
// Expands top-level alternatives that span segments (`{a\b,c}`) into separate patterns, so each segment stays simple.
function alternatives(pattern) {
  let depth = 0, start = -1;
  for (let i = 0; i < pattern.length; i++) {
    if (pattern[i] === '{') {if (depth++ === 0) start = i;}
    else if (pattern[i] === '}' && --depth === 0) {
      const inner = pattern.slice(start + 1, i);
      if (!inner.includes('\\')) continue;
      const head = pattern.slice(0, start), tail = pattern.slice(i + 1);
      return inner.split(',').flatMap(choice => alternatives(head + choice + tail));
    }
  }
  return [pattern];
}
function compile(pattern) {
  return alternatives(pattern).map(p => p.split('\\').map(seg => seg === '**' ? '**' : seg === '<root>' ? '<root>' : segmentRegex(seg)));
}
// Does a path, split into segments (the first is the drive, "c:"), match a compiled pattern?
function matches(segs, pat, i = 0, j = 0) {
  if (j === pat.length) return i === segs.length;
  const p = pat[j];
  if (p === '**') {for (let k = i; k <= segs.length; k++) if (matches(segs, pat, k, j + 1)) return true; return false;}
  if (i >= segs.length) return false;
  if (p === '<root>') return i === 0 && /^[a-z]:$/i.test(segs[0]) && matches(segs, pat, 1, j + 1);
  return p.test(segs[i]) && matches(segs, pat, i + 1, j + 1);
}
const COMPILED = CATALOG.map(s => ({sig: s, kind: s.folder ? 'folder' : 'file', patterns: compile(s.folder || s.file)}));

// Paths ----------------------------------------------------------------------------------------------------------------
// Windows paths compare case-insensitively; a drive root keeps its backslash ("c:\"), other paths lose a trailing one.
const pathKey = p => {const k = String(p).toLowerCase().replace(/\//g, '\\'); return /^[a-z]:\\$/.test(k) ? k : k.replace(/\\+$/, '');};
const segmentsOf = p => String(p).replace(/\//g, '\\').split('\\').filter(Boolean);
const parentOf = p => {const k = String(p).replace(/[\\/]+$/, ''); const i = k.lastIndexOf('\\'); return i < 0 ? '' : i === 2 && /^[a-z]:/i.test(k) ? k.slice(0, 3) : k.slice(0, i);};
const join = (dir, name) => (/[\\/]$/.test(dir) ? dir : dir + '\\') + name;

// The folders and files a scan offers for matching: the folder tree after a Full scan (every folder of 1 MiB or more),
// otherwise the largest-folders list, and the large files (not cloud-only ones, which take no space here).
function candidates({tree, folders, files}) {
  const out = [];
  const folderRows = tree && Array.isArray(tree.nodes) ? tree.nodes : Array.isArray(folders) ? folders : [];
  for (const f of folderRows) if (f && typeof f.path === 'string' && Number.isFinite(f.size)) out.push({kind: 'folder', path: f.path, size: f.size, partial: Boolean(f.partial)});
  for (const f of Array.isArray(files) ? files : []) if (f && typeof f.path === 'string' && Number.isFinite(f.size) && !f.cloud) out.push({kind: 'file', path: f.path, size: f.size, partial: false});
  return out;
}
function rawMatches(list) {
  const out = [];
  for (const c of list) {
    const segs = segmentsOf(c.path);
    for (const {sig, kind, patterns} of COMPILED) {
      if (kind !== c.kind) continue;
      if (patterns.some(p => matches(segs, p))) {out.push({...c, sig}); break;}
    }
  }
  return out;
}
const markerPath = m => join(m.sig.marker.at === 'parent' ? parentOf(m.path) : m.path, m.sig.marker.name);
const MAX_MARKER_CHECKS = 500;

// The marker files a set of scan results depends on, largest folders first and at most MAX_MARKER_CHECKS of them.
function markersNeeded(input) {
  const need = rawMatches(candidates(input)).filter(m => m.sig.marker).sort((a, b) => b.size - a.size);
  return {paths: [...new Set(need.map(markerPath))].slice(0, MAX_MARKER_CHECKS), limited: need.length > MAX_MARKER_CHECKS};
}

const MAX_LOCATIONS = 100;
// Findings for a scan: one per signature, largest first, each with its locations (largest first, at most MAX_LOCATIONS).
// `hasMarker(path)` says whether a marker file exists (main checks markersNeeded() first); without it, matches that need
// a marker are left out. A match inside a folder that already matched is left out, so nothing is counted twice.
function explain(input, hasMarker = () => false) {
  const found = rawMatches(candidates(input)).filter(m => !m.sig.marker || hasMarker(markerPath(m)));
  found.sort((a, b) => pathKey(a.path).length - pathKey(b.path).length);
  const taken = new Set(), groups = new Map();
  for (const m of found) {
    let inside = false;
    for (let p = parentOf(m.path); p && !inside; p = parentOf(p) === p ? '' : parentOf(p)) if (taken.has(pathKey(p))) inside = true;
    if (inside) continue;
    taken.add(pathKey(m.path));
    const g = groups.get(m.sig.id) || {id: m.sig.id, total: 0, count: 0, partial: false, locations: []};
    g.total += m.size; g.count++; g.partial ||= m.partial; g.locations.push({path: m.path, size: m.size, kind: m.kind, partial: m.partial});
    groups.set(m.sig.id, g);
  }
  const out = [...groups.values()];
  for (const g of out) {g.locations.sort((a, b) => b.size - a.size || (a.path < b.path ? -1 : 1)); g.locations = g.locations.slice(0, MAX_LOCATIONS);}
  return out.sort((a, b) => b.total - a.total || (a.id < b.id ? -1 : 1));
}
// Folder and file paths that carry a finding, for tagging rows elsewhere: pathKey -> signature id.
function tagged(findings) {
  const out = new Map();
  for (const g of findings || []) for (const l of g.locations) out.set(pathKey(l.path), g.id);
  return out;
}
const api = {CATALOG, TOOLS, ADVICE, explain, markersNeeded, tagged, signature: id => BY_ID.get(id), pathKey, MAX_MARKER_CHECKS, MAX_LOCATIONS};
if (typeof module !== 'undefined') module.exports = api;
else window.driveExplainer = api;
})();
