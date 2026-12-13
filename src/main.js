const {app, BrowserWindow, ipcMain, shell, dialog, Menu, nativeTheme, clipboard} = require('electron');
const path = require('node:path');
const fs = require('node:fs/promises');
const os = require('node:os');
const {execFile} = require('node:child_process');
const {promisify} = require('node:util');
const {Worker} = require('node:worker_threads');
const {inventory, onDrive, markMissing} = require('./applications');
const {within, directoryIn, reportCSV} = require('./features');
const {refusalReason,validateRecycle,createReport} = require('./file-actions');
const {binInfo,checkBin} = require('./recycle-bin');
const {openJournal} = require('./cleanup-journal');
const {expand: expandTree, paths: treePaths} = require('./folder-tree');
const {settingsKey,readExclusions,withExclusions} = require('./settings-store');
const {summarize,overview} = require('./scan-history');
const {createStore} = require('./history-store');
const explainer = require('./space-explainer');
const run = promisify(execFile);
let win, active, knownDrives = [], knownFiles = new Map(), knownFolders = new Set(), appFolders = new Set(), busy = false, inventoryPromise;
const testApplications = new Map();
let snapshot = null, detailSnapshot = null, detailFiles = new Map(), detailFolders = new Set();
let preferences = {}, preferencesLoaded = false;
const workerPath = () => app.isPackaged ? path.join(process.resourcesPath, 'app.asar.unpacked', 'src', 'scan-worker.js') : path.join(__dirname, 'scan-worker.js');
function available(root) {const drive = knownDrives.find(d => d.root === root); if (!drive) throw new Error('Choose an available drive.'); return drive;}
async function settings(root) {
  const drive = available(root);
  if (!preferencesLoaded) {
    try {preferences = JSON.parse(await fs.readFile(path.join(app.getPath('userData'),'scan-settings.json'),'utf8')); if (!preferences || Array.isArray(preferences) || typeof preferences !== 'object') preferences = {};}
    catch (e) {if (e.code !== 'ENOENT' && !(e instanceof SyntaxError)) throw e; preferences = {};}
    preferencesLoaded = true;
  }
  return {exclusions: readExclusions(preferences, drive)};
}
async function saveSettings(root, exclusions) {
  await settings(root);
  const next = withExclusions(preferences, available(root), exclusions);
  const file = path.join(app.getPath('userData'),'scan-settings.json');
  await fs.mkdir(path.dirname(file), {recursive:true});
  await fs.writeFile(file+'.tmp', JSON.stringify(next,null,2)); await fs.rename(file+'.tmp',file);
  preferences = next; return {exclusions};
}
// Folders Windows reports for this user (follows redirection, e.g. OneDrive or a second drive).
function windowsKnownFolders() {
  const found = [];
  for (const name of ['downloads','documents','desktop','videos','pictures','music']) {try {found.push(app.getPath(name));} catch {}}
  return found.filter(p => typeof p === 'string' && path.isAbsolute(p));
}
// The optional native scan helper (see native/drivescope-scan). Absent or failing, the JS scanner is used.
const nativePath = () => app.isPackaged ? path.join(process.resourcesPath, 'native', 'drivescope-scan.exe') : path.join(__dirname, '..', 'native', 'drivescope-scan', 'target', 'release', 'drivescope-scan.exe');
let nativeFailed = false;
const engineChoice = () => nativeFailed ? 'js' : undefined;
const getInventory = () => inventoryPromise ||= inventory().catch(e => {inventoryPromise = null; throw e;});
async function appsFor(root) {
  if (!knownDrives.some(d => d.root === root)) throw new Error('Choose an available drive.');
  const all = testApplications.has(root) ? testApplications.get(root) : await getInventory();
  const apps = await markMissing(onDrive(all, root));
  appFolders = new Set(apps.map(a => a.path));
  return {apps:apps.filter(a=>!a.isDriver),drivers:apps.filter(a=>a.isDriver),unlocated:all.filter(a=>!a.path && !a.isDriver).length,unlocatedDrivers:all.filter(a=>!a.path && a.isDriver).length};
}
const verify = process.argv.includes('--verify-ui');
if (verify) app.setPath('userData', path.join(os.tmpdir(), 'drivescope-ui-verification'));
app.setAppUserModelId('local.drivescope.desktop');
let primaryInstance=true;
if(!verify) {
  primaryInstance=app.requestSingleInstanceLock();
  if(!primaryInstance) {app.quit();}
  else app.on('second-instance',()=>{if(win && !win.isDestroyed()) {if(win.isMinimized()) win.restore();win.show();win.focus();}});
}
// The drives Windows lists now, without touching the list the rest of the app has checked paths against.
async function listDrives() {
  if (process.platform !== 'win32') return [];
  const command = 'Get-CimInstance Win32_LogicalDisk | Where-Object {$_.DriveType -in 2,3} | Select-Object DeviceID,VolumeName,VolumeSerialNumber,Size,FreeSpace,DriveType | ConvertTo-Json -Compress';
  const {stdout} = await run('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', command], {windowsHide: true, timeout: 20000});
  const raw = JSON.parse(stdout.trim() || '[]');
  return (Array.isArray(raw) ? raw : [raw]).filter(d => Number(d.Size) > 0).map(d => ({root: d.DeviceID + '\\', label: d.VolumeName || (d.DriveType === 2 ? 'Removable drive' : 'Local disk'), serial: typeof d.VolumeSerialNumber === 'string' ? d.VolumeSerialNumber.trim() : '', total: Number(d.Size), free: Number(d.FreeSpace)}));
}
async function drives() {
  if (process.platform !== 'win32') return [];
  knownDrives = await listDrives();
  return knownDrives;
}
function allowed(p) {if (typeof p !== 'string' || (!knownFiles.has(p) && !detailFiles.has(p))) throw new Error('Choose a file from the current scan.'); return detailFiles.get(p) || knownFiles.get(p);}
ipcMain.handle('drives', () => drives());
ipcMain.handle('applications', (_, root) => appsFor(root));
ipcMain.handle('manage-apps', () => shell.openExternal('ms-settings:appsfeatures'));
ipcMain.handle('settings', (_, root) => settings(root));
ipcMain.handle('pick-folder', async (_, root) => {
  available(root); if (active || busy) throw new Error('Wait for the current operation to finish.');
  busy = true;
  try {const result = await dialog.showOpenDialog(win,{title:'Choose a folder on '+root,defaultPath:root,properties:['openDirectory','dontAddToRecent']}); if(result.canceled) return null; return await directoryIn(root,result.filePaths[0]);}
  finally {busy = false;}
});
ipcMain.handle('save-exclusions', async (_, {root, exclusions} = {}) => {
  available(root); if(active || busy) throw new Error('Wait for the current operation to finish.');
  if(!Array.isArray(exclusions) || exclusions.length > 100 || exclusions.some(p => typeof p !== 'string' || !path.isAbsolute(p) || !within(root,p) || path.resolve(p) === path.resolve(root))) throw new Error('Choose up to 100 folders within this drive; the whole drive cannot be excluded.');
  busy = true;
  try {for (const p of exclusions) {try {await directoryIn(root,p);} catch(e) {if (e.code !== 'ENOENT') throw e;}} return await saveSettings(root,[...new Set(exclusions.map(p=>path.resolve(p)))]);}
  finally {busy = false;}
});
ipcMain.handle('start', async (_, config) => {
  if (active || busy) throw new Error('A scan or cleanup is already running.');
  if (!config || !knownDrives.some(d => d.root === config.root) || !['quick', 'full'].includes(config.mode)) throw new Error('Choose an available drive and scan mode.');
  const job = {worker: null, cancelled: false, kind: 'scan'};
  active = job;
  let scope, exclusions;
  try {scope = await directoryIn(config.root,config.scope || config.root); exclusions = (await settings(config.root)).exclusions; if(exclusions.some(e=>within(e,scope))) throw new Error('This scan folder is excluded. Remove its exclusion first.');}
  catch(e) {active = null; throw e;}
  knownFiles.clear(); knownFolders.clear(); detailFiles.clear(); detailFolders.clear(); detailSnapshot = null; snapshot = null;
  const seq = ++scanSeq; lastScan = null;
  let applications = [], inventoryError = '', unlocated = 0, unlocatedDrivers=0;
  try {const data = await appsFor(config.root); applications = [...data.apps,...data.drivers]; unlocated = data.unlocated;unlocatedDrivers=data.unlocatedDrivers;} catch(e) {inventoryError = 'Application inventory unavailable: ' + e.message;}
  let worker;
  applications = applications.filter(a => a.path && within(scope,a.path) && !exclusions.some(e=>within(e,a.path)));
  const wholeDrive = scope === path.resolve(config.root);
  try {worker = new Worker(workerPath(), {workerData: {root: scope, mode: config.mode, tree: config.mode === 'full', home: wholeDrive ? os.homedir() : null, quickRoots: wholeDrive ? windowsKnownFolders() : [], exclusions, applications, nativePath: nativePath(), engine: engineChoice()}});} catch(e) {active = null; throw e;}
  job.worker = worker;
  if (job.cancelled) worker.postMessage('cancel');
  worker.on('message', data => {
    if(data.results) snapshot = {...data,drive:config.root};
    if (data.results) {knownFiles = new Map(data.results.map(f => [f.path, f]));}
    if (data.folderResults) knownFolders = new Set(data.folderResults.map(f => f.path));
    // Folders in the scan's tree can be opened in Explorer and reviewed, like the largest-folders list.
    if (data.tree) {const x = expandTree(data.tree); if (x) for (const p of treePaths(x)) knownFolders.add(p);}
    if (inventoryError) data.inventoryError = inventoryError;
    data.unlocated = unlocated;data.unlocatedDrivers=unlocatedDrivers;
    // A helper that dies mid-scan is not trusted again this session; the next scan uses the JS scanner.
    if (data.error && data.engine === 'native') {nativeFailed = true; data.error += ' The next scan will use the compatibility scanner.';}
    if (!win.isDestroyed()) win.webContents.send('progress', data);
    if (data.done && active === job) active = null;
    // A finished scan (not a stopped or failed one) is remembered. The history request waits for this to settle.
    if (data.done && !data.error && !data.cancelled) recording = recording.then(() => recordScan(seq, config.root, data)).catch(() => {});
  });
  worker.on('error', e => {if (active === job) active = null; if (!win.isDestroyed()) win.webContents.send('progress', {error: e.message, done: true});});
  worker.on('exit', code => {if (active === job) {active = null; if (!win.isDestroyed()) win.webContents.send('progress', {done: true, error: `Scanner exited unexpectedly (${code}).`});}});
  return {started: true};
});
// Scan history (see scan-history.js): a summary of each finished scan, kept on this PC, newest 20 per volume.
let historyStore, recording = Promise.resolve(), lastScan = null, scanSeq = 0;
const history = () => historyStore ||= createStore(path.join(app.getPath('userData'), 'scan-history.json'));
async function recordScan(seq, root, data) {
  const known = knownDrives.find(d => d.root === root); if (!known) return;
  try {if (!(await history().enabled())) return;} catch {return;}   // switched off in the scan settings (or unreadable): nothing is remembered
  // "Free then" should be free space at the end of this scan, so ask Windows again (the listing may be old), but not for long.
  let drive = known;
  try {drive = (await Promise.race([listDrives(), new Promise((_, no) => setTimeout(no, 4000).unref())])).find(d => d.root === root) || known;} catch {}
  const entry = summarize(data, drive); if (!entry) return;
  const key = settingsKey(drive), current = {key, entry, saved: false, error: ''};
  if (seq === scanSeq) lastScan = current;
  try {const stored = await history().record(key, drive.root, entry); current.entry = stored.entry; current.saved = true;}
  catch (e) {current.error = e.message;}
}
ipcMain.handle('history', async (_, root) => {
  const drive = available(root); await recording;
  const key = settingsKey(drive), current = lastScan?.key === key ? lastScan : null;
  let entries = [], enabled = true; try {entries = await history().read(key); enabled = await history().enabled();} catch {}
  return {...overview(entries, current?.entry), enabled, saved: Boolean(current?.saved), saveError: current?.error || ''};
});
ipcMain.handle('history-enabled', async () => {try {return await history().enabled();} catch {return true;}});
ipcMain.handle('set-history-enabled', async (_, enabled) => {
  if (typeof enabled !== 'boolean') throw new Error('Choose on or off.');
  return history().setEnabled(enabled);
});
ipcMain.handle('clear-history', async (_, root) => {
  const drive = available(root); await recording;
  const key = settingsKey(drive); const removed = await history().clear(key);
  if (lastScan?.key === key) lastScan = null;
  return {removed};
});
ipcMain.handle('browse', async (_, p) => {
  if(active || busy) throw new Error('Wait for the current scan or cleanup to finish.');
  if(!snapshot || typeof p !== 'string' || (!knownFolders.has(p) && !detailFolders.has(p) && p !== snapshot.scope && !(detailSnapshot && within(snapshot.scope,p) && within(p,detailSnapshot.scope)))) throw new Error('Choose a folder from the current scan.');
  const job = {worker:null,cancelled:false}; active = job;
  try {
    const scope = await directoryIn(snapshot.scope,p);
    if(snapshot.exclusions.some(e=>within(e,scope))) throw new Error('This folder is excluded.');
    const data = await new Promise((resolve,reject) => {
      const worker = new Worker(workerPath(),{workerData:{root:scope,mode:'full',exclusions:snapshot.exclusions,browse:true,minSize:0,nativePath:nativePath(),engine:engineChoice()}}); job.worker = worker;
      if(job.cancelled) worker.postMessage('cancel');
      let finished = false;
      worker.on('message', d => {if(d.done) {finished=true; d.error ? reject(new Error(d.error)) : resolve(d);} else if(!win.isDestroyed()) win.webContents.send('browse-progress',{current:d.current,files:d.files});});
      worker.on('error',reject); worker.on('exit',code=>{if(!finished) reject(new Error('Folder scan ended unexpectedly ('+code+').'));});
    });
    detailSnapshot = data; detailFiles = new Map(data.children.filter(f=>f.itemType==='file').map(f=>[f.path,f])); detailFolders = new Set(data.children.filter(f=>f.itemType==='folder').map(f=>f.path));
    return data;
  } finally {if(active===job) active=null;}
});
ipcMain.handle('export', async (_, request = {}) => {
  if(active || busy) throw new Error('Wait for the scan to finish before exporting.');
  if(!['files','folders','applications','drivers','contents'].includes(request.view) || !Array.isArray(request.paths) || !request.paths.length || request.paths.length>(['applications','drivers'].includes(request.view) ? 20000 : 2000)) throw new Error('Choose results to export.');
  const data = request.view==='contents' ? detailSnapshot : snapshot;
  if(!data) throw new Error('Run a scan first.');
  const rows = request.view==='contents' ? data.children : request.view==='files' ? data.results : request.view==='folders' ? data.folderResults : request.view==='drivers' ? data.drivers : data.applications;
  if(['applications','drivers'].includes(request.view) && (!Array.isArray(request.names) || request.names.length!==request.paths.length || request.names.some(n=>typeof n!=='string'))) throw new Error('Choose applications from the current view.');
  const key = f => ['applications','drivers'].includes(request.view) ? f.path+'\0'+f.name : f.path;
  const map = new Map(rows.map(f=>[key(f),f]));
  const requested = request.paths.map((p,i)=>['applications','drivers'].includes(request.view) ? p+'\0'+request.names[i] : p);
  const selected = [...new Set(requested)].map(p=>{if(!map.has(p)) throw new Error('The results changed. Review the current view.'); return map.get(p);});
  const context = {...data,coverage:request.view==='contents' ? `Direct children, largest ${data.limit} retained; ${data.childCount} found` : ['applications','drivers'].includes(request.view) ? 'Located Windows application/driver entries; estimates and shared install folders may overlap' : `Largest ${data.limit} retained; files below ${data.minSize} bytes excluded from file list; nested folder totals overlap`};
  busy = true;
  try {
    const result = await dialog.showSaveDialog(win,{title:'Export storage report',defaultPath:'DriveScope-'+request.view+'.csv',filters:[{name:'CSV report',extensions:['csv']}],properties:['dontAddToRecent']});
    if(result.canceled || !result.filePath) return {cancelled:true};
    await createReport(result.filePath,reportCSV(selected,context)); return {count:selected.length,path:result.filePath};
  } finally {busy=false;}
});
ipcMain.handle('cancel', () => {if (active) {active.cancelled = true; active.worker?.postMessage('cancel');}});
// Pausing only applies to the main scan, not to a folder review.
ipcMain.handle('pause', (_, paused) => {if (active?.kind === 'scan' && active.worker) active.worker.postMessage(paused ? 'pause' : 'resume');});
ipcMain.handle('reveal', async (_, p) => {
  if (knownFolders.has(p) || detailFolders.has(p) || appFolders.has(p) || p === detailSnapshot?.scope) {
    const s = await fs.lstat(p); if (!s.isDirectory()) throw new Error('Folder is no longer available.');
    const error = await shell.openPath(p); if (error) throw new Error(error);
  } else {allowed(p); await fs.access(p); shell.showItemInFolder(p);}
  return true;
});
const journalPath = () => path.join(app.getPath('userData'), 'cleanup-journal.jsonl');
const humanSize = n => {if (!n) return '0 B'; const units = ['B', 'KB', 'MB', 'GB', 'TB']; const i = Math.min(4, Math.floor(Math.log(n) / Math.log(1024))); return `${(n / 1024 ** i).toFixed(i < 2 ? 0 : 1)} ${units[i]}`;};
const oneDriveRoots = () => ['OneDrive', 'OneDriveConsumer', 'OneDriveCommercial'].map(k => process.env[k]).filter(p => typeof p === 'string' && path.isAbsolute(p));
// Free bytes on the volume holding `root`, for the before/after figures of a cleanup (null if Windows cannot say).
async function freeBytes(root) {try {const s = await fs.statfs(root); return Number(s.bavail) * Number(s.bsize);} catch {return null;}}
// Electron aborts, rather than deleting permanently, when Windows will not recycle an item (the Recycle Bin is off for
// the drive or too small for the file). Say that in plain words, and say whether the file is still where it was.
async function recycleFailure(item, error) {
  let left = true;
  try {await fs.lstat(item.path);} catch (e) {if (e.code === 'ENOENT') left = false;}
  const why = /abort/i.test(error.message) ? 'Windows would not move this file to the Recycle Bin (the bin may be turned off for this drive, or too small for the file).' : error.message;
  return {leftInPlace: left, error: why + (left ? ' It was left where it is.' : ' It is no longer at its original path: check the Recycle Bin.')};
}
ipcMain.handle('trash', async (_, paths) => {
  if (active || busy) throw new Error('Wait for the scan to finish before cleaning up.');
  if (!Array.isArray(paths) || !paths.length || paths.length > 2000) throw new Error('Select files first.');
  paths = [...new Set(paths)];
  const items = paths.map(p => allowed(p));
  // Cloud-only files, hardlinked names and protected places can be inspected but never removed through this app.
  for (const item of items) {const why = refusalReason(item); if (why) throw new Error(items.length > 1 ? `${path.basename(item.path)}: ${why} Deselect it.` : why);}
  busy = true;
  try {
    const totalBytes = items.reduce((n, i) => n + (Number.isFinite(i.size) ? i.size : 0), 0);
    const inOneDrive = items.filter(i => oneDriveRoots().some(r => within(r, i.path))).length;
    const detail = ['Only files you selected will be moved. Review them before continuing.', `Total size: ${humanSize(totalBytes)}`];
    if (inOneDrive) detail.push(`${inOneDrive} of these ${inOneDrive === 1 ? 'is' : 'are'} in OneDrive: moving ${inOneDrive === 1 ? 'it' : 'them'} to the Recycle Bin also removes ${inOneDrive === 1 ? 'it' : 'them'} from OneDrive online.`);
    const answer = await dialog.showMessageBox(win, {type: 'warning', title: 'Move selected files to Recycle Bin?', message: `Move ${paths.length} selected file${paths.length === 1 ? '' : 's'} to Recycle Bin?`, detail: detail.join('\n') + '\n\n' + paths.slice(0, 5).join('\n') + (paths.length > 5 ? '\n…' : ''), buttons: ['Cancel', 'Move to Recycle Bin'], defaultId: 0, cancelId: 0, noLink: true});
    if (answer.response !== 1) return {cancelled: true, removed: [], failed: []};
    const root = snapshot?.drive || path.parse(items[0].path).root;
    const before = {free: await freeBytes(root), bin: await binInfo(root)};
    // A journal that cannot be written (a full drive is when people clean up) must not stop the cleanup; say so instead.
    let journal = null, journalError = '';
    try {journal = await openJournal(journalPath()); await journal.write({type: 'batch-start', count: items.length, bytes: totalBytes, root}, true);} catch (e) {journal = null; journalError = e.message;}
    const note = async entry => {if (journal) try {await journal.write(entry);} catch {}};
    const removed = [], failed = []; let removedBytes = 0;
    try {
      for (const item of items) {
        const record = {type: 'file', path: item.path, size: item.size, identity: item.identity};
        try {
          await validateRecycle(item);
        } catch (e) {failed.push({path: item.path, error: e.message, leftInPlace: true}); await note({...record, result: 'refused', error: e.message}); continue;
        }
        try {
          await shell.trashItem(item.path);
        } catch (e) {const f = await recycleFailure(item, e); failed.push({path: item.path, ...f}); await note({...record, result: 'failed', error: e.message, leftInPlace: f.leftInPlace}); continue;}
        // Moved. What follows only updates this session's copy of the scan and must never turn a move into a failure.
        removed.push(item.path); removedBytes += Number.isFinite(item.size) ? item.size : 0; await note({...record, result: 'moved'});
        try {
          knownFiles.delete(item.path); detailFiles.delete(item.path);
          if(snapshot) {snapshot.results=snapshot.results.filter(f=>f.path!==item.path); snapshot.folderResults=snapshot.folderResults.map(f=>({...f,partial:true})); snapshot.applications=snapshot.applications.map(f=>({...f,sizeSource:f.sizeSource==='Scanned folder'?'Previous scan':f.sizeSource}));}
          if(detailSnapshot) {detailSnapshot.children=detailSnapshot.children.filter(f=>f.path!==item.path).map(f=>({...f,partial:true})); detailSnapshot.cancelled=true;}
        } catch {}
      }
    } finally {
      await note({type: 'batch-end', moved: removed.length, failed: failed.length});
      if (journal) try {await journal.write({type: 'closed'}, true);} catch {} finally {await journal.close().catch(() => {});}
    }
    const after = {free: await freeBytes(root), bin: await binInfo(root)};
    // The Recycle Bin must have grown by what was moved; if not, Windows may not have kept those files.
    const binCheck = checkBin(before.bin, after.bin, removed.length);
    return {removed, failed, summary: {root, bytes: removedBytes, before, after, binCheck, journal: journal ? journalPath() : null, journalError}};
  } finally {busy = false;}
});
// Space Explainer (see space-explainer.js): what the known space consumers in the current scan are. Reads nothing but the
// scan's own results and, for the few signatures that need one, whether a marker file (Cargo.toml, pyvenv.cfg) exists.
ipcMain.handle('explain', async () => {
  if (!snapshot) return {findings: [], tree: false, mode: null, markersLimited: false};
  const x = snapshot.tree ? expandTree(snapshot.tree) : null;
  const input = {tree: x, folders: snapshot.folderResults, files: snapshot.results};
  const {paths: markers, limited} = explainer.markersNeeded(input);
  const present = new Set();
  for (let i = 0; i < markers.length; i += 16) {
    await Promise.all(markers.slice(i, i + 16).map(async p => {try {if ((await fs.lstat(p)).isFile()) present.add(p);} catch {}}));
  }
  return {findings: explainer.explain(input, p => present.has(p)), tree: Boolean(x), mode: snapshot.mode || null, markersLimited: limited};
});
// A step's command goes to the clipboard by catalog id and step number; no text from the interface is copied.
let copyText = text => clipboard.writeText(text);
ipcMain.handle('copy-step', (_, {id, step} = {}) => {
  const command = explainer.signature(id)?.steps[step]?.command;
  if (typeof command !== 'string') throw new Error('Choose a command from the explanation.');
  copyText(command); return true;
});
// Only the fixed Windows pages and programs in space-explainer.js TOOLS can be opened, and programs only from System32.
let launchTool = tool => {
  if (tool.uri?.startsWith('shell:')) run('explorer.exe', [tool.uri], {windowsHide: false}).catch(() => {});
  else if (tool.uri) return shell.openExternal(tool.uri);
  else run(path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', tool.exe), [], {windowsHide: false}).catch(() => {});
};
ipcMain.handle('open-tool', async (_, id) => {
  const tool = typeof id === 'string' && Object.hasOwn(explainer.TOOLS, id) ? explainer.TOOLS[id] : null;
  if (!tool) throw new Error('Choose a Windows page from the explanation.');
  await launchTool(tool); return true;
});
ipcMain.handle('bin-info', (_, root) => {available(root); return binInfo(root);});
// Fixed targets only: no path or URL comes from the interface.
ipcMain.handle('open-recycle-bin', () => {run('explorer.exe', ['shell:RecycleBinFolder'], {windowsHide: false}).catch(() => {}); return true;});
ipcMain.handle('show-cleanup-log', async () => {try {await fs.access(journalPath());} catch {throw new Error('No cleanup log has been written yet.');} shell.showItemInFolder(journalPath()); return true;});
app.whenReady().then(async () => {
  if(!primaryInstance) return;
  nativeTheme.themeSource = 'dark';
  Menu.setApplicationMenu(null);
  win = new BrowserWindow({width: 1280, height: 960, minWidth: 760, minHeight: 620, backgroundColor: '#000000', title: 'DriveScope', icon: path.join(__dirname,'assets','icon.ico'), show: !verify, webPreferences: {preload: path.join(__dirname, 'preload.js'), contextIsolation: true, nodeIntegration: false, sandbox: true, backgroundThrottling: !verify, offscreen: verify}});
  win.webContents.setWindowOpenHandler(() => ({action: 'deny'}));
  win.webContents.on('will-navigate', e => e.preventDefault());
  win.webContents.on('before-input-event', (event,input) => {
    if (input.type !== 'keyDown' || !input.control || input.alt || input.meta) return;
    if (!['+','=','-','0'].includes(input.key)) return;
    event.preventDefault();
    if (input.key === '0') {win.webContents.setZoomFactor(1); return;}
    const levels = [.75,.9,1,1.1,1.25,1.5,1.75,2];
    const current = win.webContents.getZoomFactor();
    const next = input.key === '-' ? [...levels].reverse().find(n => n < current-.01) : levels.find(n => n > current+.01);
    if (next) win.webContents.setZoomFactor(next);
  });
  await win.loadFile(path.join(__dirname, 'index.html'));
  if (verify) {
    try {
      const {verifyUI} = require('./verify-ui');
      await verifyUI(win, app, {dialog, shell, setCopy: fn => {copyText = fn;}, setLauncher: fn => {launchTool = fn;}, addTestDrive: (root, apps = []) => {const drive = {root, label: 'Test fixture', total: 1024 ** 3, free: 1024 ** 3}; knownDrives.push(drive); testApplications.set(root, apps); return drive;}});
      app.exit(0);
    } catch (e) {console.error(e); app.exit(1);}
  }
});
app.on('window-all-closed', () => {active?.worker?.terminate(); app.quit();});
