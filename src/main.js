const {app, BrowserWindow, ipcMain, shell, dialog, Menu, nativeTheme} = require('electron');
const path = require('node:path');
const fs = require('node:fs/promises');
const os = require('node:os');
const {execFile} = require('node:child_process');
const {promisify} = require('node:util');
const {Worker} = require('node:worker_threads');
const {inventory, onDrive} = require('./applications');
const {within, directoryIn, reportCSV} = require('./features');
const {protectedPath,validateRecycle,createReport} = require('./file-actions');
const {readExclusions,withExclusions} = require('./settings-store');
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
  const apps = onDrive(all, root);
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
async function drives() {
  if (process.platform !== 'win32') return [];
  const command = 'Get-CimInstance Win32_LogicalDisk | Where-Object {$_.DriveType -in 2,3} | Select-Object DeviceID,VolumeName,VolumeSerialNumber,Size,FreeSpace,DriveType | ConvertTo-Json -Compress';
  const {stdout} = await run('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', command], {windowsHide: true, timeout: 20000});
  const raw = JSON.parse(stdout.trim() || '[]');
  knownDrives = (Array.isArray(raw) ? raw : [raw]).filter(d => Number(d.Size) > 0).map(d => ({root: d.DeviceID + '\\', label: d.VolumeName || (d.DriveType === 2 ? 'Removable drive' : 'Local disk'), serial: typeof d.VolumeSerialNumber === 'string' ? d.VolumeSerialNumber.trim() : '', total: Number(d.Size), free: Number(d.FreeSpace)}));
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
  let applications = [], inventoryError = '', unlocated = 0, unlocatedDrivers=0;
  try {const data = await appsFor(config.root); applications = [...data.apps,...data.drivers]; unlocated = data.unlocated;unlocatedDrivers=data.unlocatedDrivers;} catch(e) {inventoryError = 'Application inventory unavailable: ' + e.message;}
  let worker;
  applications = applications.filter(a => a.path && within(scope,a.path) && !exclusions.some(e=>within(e,a.path)));
  const wholeDrive = scope === path.resolve(config.root);
  try {worker = new Worker(workerPath(), {workerData: {root: scope, mode: config.mode, home: wholeDrive ? os.homedir() : null, quickRoots: wholeDrive ? windowsKnownFolders() : [], exclusions, applications, nativePath: nativePath(), engine: engineChoice()}});} catch(e) {active = null; throw e;}
  job.worker = worker;
  if (job.cancelled) worker.postMessage('cancel');
  worker.on('message', data => {
    if(data.results) snapshot = {...data,drive:config.root};
    if (data.results) {knownFiles = new Map(data.results.map(f => [f.path, f]));}
    if (data.folderResults) knownFolders = new Set(data.folderResults.map(f => f.path));
    if (inventoryError) data.inventoryError = inventoryError;
    data.unlocated = unlocated;data.unlocatedDrivers=unlocatedDrivers;
    // A helper that dies mid-scan is not trusted again this session; the next scan uses the JS scanner.
    if (data.error && data.engine === 'native') {nativeFailed = true; data.error += ' The next scan will use the compatibility scanner.';}
    if (!win.isDestroyed()) win.webContents.send('progress', data);
    if (data.done && active === job) active = null;
  });
  worker.on('error', e => {if (active === job) active = null; if (!win.isDestroyed()) win.webContents.send('progress', {error: e.message, done: true});});
  worker.on('exit', code => {if (active === job) {active = null; if (!win.isDestroyed()) win.webContents.send('progress', {done: true, error: `Scanner exited unexpectedly (${code}).`});}});
  return {started: true};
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
ipcMain.handle('trash', async (_, paths) => {
  if (active || busy) throw new Error('Wait for the scan to finish before cleaning up.');
  if (!Array.isArray(paths) || !paths.length || paths.length > 2000) throw new Error('Select files first.');
  paths = [...new Set(paths)];
  const items = paths.map(p => allowed(p));
  if (items.some(i => i.cloud)) throw new Error('Cloud-only files are not stored on this PC and cannot be moved to the Recycle Bin here. Deselect them.');
  // System paths can be inspected but never removed through this app.
  if (paths.some(protectedPath)) throw new Error('Windows, application data, and drive-root files are protected. Open their folder to review them.');
  busy = true;
  try {
    const answer = await dialog.showMessageBox(win, {type: 'warning', title: 'Move selected files to Recycle Bin?', message: `Move ${paths.length} selected file${paths.length === 1 ? '' : 's'} to Recycle Bin?`, detail: 'Only files you selected will be moved. Review them before continuing.\n\n' + paths.slice(0, 5).join('\n') + (paths.length > 5 ? '\n…' : ''), buttons: ['Cancel', 'Move to Recycle Bin'], defaultId: 0, cancelId: 0, noLink: true});
    if (answer.response !== 1) return {cancelled: true, removed: [], failed: []};
    const removed = [], failed = [];
    for (const item of items) {
      try {
        await validateRecycle(item);
        await shell.trashItem(item.path); removed.push(item.path); knownFiles.delete(item.path); detailFiles.delete(item.path);
        if(snapshot) {snapshot.results=snapshot.results.filter(f=>f.path!==item.path); snapshot.folderResults=snapshot.folderResults.map(f=>({...f,partial:true})); snapshot.applications=snapshot.applications.map(f=>({...f,sizeSource:f.sizeSource==='Scanned folder'?'Previous scan':f.sizeSource}));}
        if(detailSnapshot) {detailSnapshot.children=detailSnapshot.children.filter(f=>f.path!==item.path).map(f=>({...f,partial:true})); detailSnapshot.cancelled=true;}
      } catch (e) {failed.push({path: item.path, error: e.message});}
    }
    return {removed, failed};
  } finally {busy = false;}
});
app.whenReady().then(async () => {
  if(!primaryInstance) return;
  nativeTheme.themeSource = 'dark';
  Menu.setApplicationMenu(null);
  win = new BrowserWindow({width: 1280, height: 960, minWidth: 760, minHeight: 620, backgroundColor: '#0b0c0f', title: 'DriveScope', icon: path.join(__dirname,'assets','icon.ico'), show: !verify, webPreferences: {preload: path.join(__dirname, 'preload.js'), contextIsolation: true, nodeIntegration: false, sandbox: true, backgroundThrottling: !verify, offscreen: verify}});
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
      await verifyUI(win, app, {dialog, shell, addTestDrive: (root, apps = []) => {knownDrives.push({root, label: 'Test fixture', total: 1024 ** 3, free: 1024 ** 3}); testApplications.set(root, apps);}});
      app.exit(0);
    } catch (e) {console.error(e); app.exit(1);}
  }
});
app.on('window-all-closed', () => {active?.worker?.terminate(); app.quit();});
