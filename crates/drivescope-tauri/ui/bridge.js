/* window.driveScope: the interface between this page and the app's Rust side (crates/drivescope-tauri). Same names and shapes the
   page has always used; each call is a Tauri command, and scan progress arrives as events. The page can only name
   files and folders the current scan produced: the Rust side checks every request against its own copy of the scan.
   Two jobs stay in the page because they hold no privilege: scan history (the file is read and written by three fixed
   commands) and the Space Explainer (the matching runs here; the Rust side supplies the scan's data and says which
   marker files exist inside the scan). */
(() => {
const {invoke} = window.__TAURI__.core, {listen} = window.__TAURI__.event;
const call = async (command, args) => {
  try {return await invoke(command, args);}
  catch (e) {throw new Error(typeof e === 'string' ? e : (e && e.message) || String(e));}
};
const history = driveHistoryStore.createStore({
  read: () => call('history_read'),
  write: text => call('history_write', {text}),
  aside: () => call('history_aside')
});
let knownDrives = [], recording = Promise.resolve(), lastScan = null, scanSeq = 0, scanRoot = null;
const find = async root => knownDrives.find(x => x.root === root) || (knownDrives = await call('known_drives')).find(x => x.root === root);
const available = async root => {const d = await find(root); if (!d) throw new Error('Choose an available drive.'); return d;};

// Scan events: one listener, fanned out to whoever asked.
const progress = new Set(), browseProgress = new Set();
let job = 0; // numbers each scan and folder review, so Stop names the one it is for
const ready = Promise.all([
  listen('progress', e => {
    const data = e.payload;
    // A finished scan (not a stopped or failed one) is remembered. The history request waits for this to settle.
    if (data.done && !data.error && !data.cancelled && scanRoot) {const seq = scanSeq, root = scanRoot; recording = recording.then(() => recordScan(seq, root, data)).catch(() => {});}
    for (const fn of [...progress]) fn(data);
  }),
  listen('browse-progress', e => {for (const fn of [...browseProgress]) fn(e.payload);})
]);

async function recordScan(seq, root, data) {
  const known = (await call('known_drives')).find(d => d.root === root); if (!known) return;
  try {if (!(await history.enabled())) return;} catch {return;}   // switched off in the scan settings (or unreadable): nothing is remembered
  // "Free then" should be free space at the end of this scan, so ask Windows again (the listing may be old), but not for long.
  let drive = known;
  try {drive = (await Promise.race([call('list_drives'), new Promise((_, no) => setTimeout(no, 4000))])).find(d => d.root === root) || known;} catch {}
  const entry = driveHistory.summarize(data, drive); if (!entry) return;
  const key = driveSettings.settingsKey(drive), current = {key, entry, saved: false, error: ''};
  if (seq === scanSeq) lastScan = current;
  try {const stored = await history.record(key, drive.root, entry); current.entry = stored.entry; current.saved = true;}
  catch (e) {current.error = e.message;}
}

// Ctrl + / - / 0 zoom the page in the steps it always had.
let zoom = 1;
const levels = [.75, .9, 1, 1.1, 1.25, 1.5, 1.75, 2];
window.addEventListener('keydown', event => {
  if (!event.ctrlKey || event.altKey || event.metaKey || !['+', '=', '-', '0'].includes(event.key)) return;
  event.preventDefault();
  const next = event.key === '0' ? 1 : event.key === '-' ? [...levels].reverse().find(n => n < zoom - .01) : levels.find(n => n > zoom + .01);
  if (next) {zoom = next; call('set_zoom', {factor: next}).catch(() => {});}
});

window.driveScope = {
  drives: async () => (knownDrives = await call('drives')),
  applications: root => call('applications', {root}),
  manageApps: () => call('manage_apps'),
  settings: root => call('settings', {root}),
  pickFolder: root => call('pick_folder', {root}),
  saveExclusions: config => call('save_exclusions', {config}),
  browse: path => call('browse', {path, job: ++job}),
  export: request => call('export', {request}),
  browseProgress: fn => {browseProgress.add(fn); return () => browseProgress.delete(fn);},
  start: async config => {
    await ready;
    // Noted before asking: a small scan can finish before the call returns. A refused start changes nothing.
    const before = {scanSeq, lastScan, scanRoot};
    scanSeq++; lastScan = null; scanRoot = config.root;
    try {return await call('start', {config, job: ++job});}
    catch (e) {({scanSeq, lastScan, scanRoot} = before); throw e;}
  },
  // Stops the newest scan or folder review, even if this call reaches the app before that one has started.
  cancel: () => call('cancel', {job}),
  pause: paused => call('pause', {paused: Boolean(paused)}),
  reveal: path => call('reveal', {path}),
  trash: paths => call('trash', {paths}),
  binInfo: root => call('bin_info', {root}),
  openRecycleBin: () => call('open_recycle_bin'),
  showCleanupLog: () => call('show_cleanup_log'),
  explain: async () => {
    const input = await call('explain_input');
    const tree = input.tree ? driveTree.expand(input.tree) : null;
    const scan = {tree, folders: input.folders, files: input.files};
    const {paths, limited} = driveExplainer.markersNeeded(scan);
    const present = new Set(paths.length ? await call('markers_present', {paths}) : []);
    return {findings: driveExplainer.explain(scan, p => present.has(p)), tree: Boolean(tree), mode: input.mode || null, markersLimited: limited};
  },
  // A step's command goes to the clipboard by catalog id and step number; no text from the interface is copied.
  copyStep: async (id, step) => {
    const command = driveExplainer.signature(id)?.steps[step]?.command;
    if (typeof command !== 'string') throw new Error('Choose a command from the explanation.');
    await navigator.clipboard.writeText(command);
    return true;
  },
  openTool: id => call('open_tool', {id}),
  history: async root => {
    const drive = await available(root); await recording;
    const key = driveSettings.settingsKey(drive), current = lastScan?.key === key ? lastScan : null;
    let entries = [], enabled = true; try {entries = await history.read(key); enabled = await history.enabled();} catch {}
    return {...driveHistory.overview(entries, current?.entry), enabled, saved: Boolean(current?.saved), saveError: current?.error || ''};
  },
  clearHistory: async root => {
    const drive = await available(root); await recording;
    const key = driveSettings.settingsKey(drive); const removed = await history.clear(key);
    if (lastScan?.key === key) lastScan = null;
    return {removed};
  },
  historyEnabled: async () => {try {return await history.enabled();} catch {return true;}},
  setHistoryEnabled: async enabled => history.setEnabled(Boolean(enabled)),
  progress: fn => {progress.add(fn); return () => progress.delete(fn);}
};
})();
