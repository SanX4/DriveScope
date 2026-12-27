'use strict';
// The interface checks, run against the real app: a build with the `verify-hooks` feature (scripted dialogs, fixture
// drives, a simulated recycle) is started with a debugging port on its WebView2 window and driven over that port.
// Scans, the history and settings files, the cleanup journal and the file checks are all real.
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const assert = require('node:assert/strict');
const {spawn, spawnSync} = require('node:child_process');
const {connect, delay} = require('./cdp');

async function main() {
  const root = path.resolve(__dirname, '../..');
  let exe = process.env.DRIVESCOPE_VERIFY_EXE;
  if (!exe) {
    const built = spawnSync('cargo', ['build', '--locked', '--features', 'verify-hooks'], {cwd: path.join(root, 'crates/drivescope-tauri'), stdio: 'inherit'});
    if (built.status !== 0) throw new Error('The test build failed.');
    exe = path.join(root, 'crates/drivescope-tauri/target/debug/drivescope.exe');
  }
  const data = await fs.mkdtemp(path.join(os.tmpdir(), 'drivescope-ui-verification-'));
  const child = spawn(exe, [], {stdio: 'inherit', env: {...process.env, DRIVESCOPE_DATA_DIR: data, DRIVESCOPE_DEBUG_PORT: '0'}});
  const gone = new Promise(resolve => child.once('exit', resolve));
  try {
    const page = await connect(path.join(data, 'webview', 'EBWebView', 'DevToolsActivePort'));
    try {await verifyUI(page, data);} finally {page.close();}
  } finally {
    child.kill(); await gone;
    // WebView2's processes let go of the profile a moment after the app ends.
    await fs.rm(data, {recursive: true, force: true, maxRetries: 20, retryDelay: 250}).catch(() => {});
  }
}

async function verifyUI(page, dataDir) {
  // Review screenshots go to a temporary folder (override with DRIVESCOPE_UI_SHOTS), never next to the app.
  const shots = process.env.DRIVESCOPE_UI_SHOTS || path.join(os.tmpdir(), 'drivescope-ui-screenshots');
  await fs.mkdir(shots, {recursive: true});
  const evaluate = page.evaluate;
  const invoke = (command, args = {}) => evaluate(`window.__TAURI__.core.invoke(${JSON.stringify(command)},${JSON.stringify(args)})`);
  // A window of `size` at `zoom`, as the layout sees it. Messages go over one socket, so order is kept without waiting.
  let size = [1280, 960], zoom = 1;
  const applySize = () => page.send('Emulation.setDeviceMetricsOverride', {width: Math.round((size[0] - 16) / zoom), height: Math.round((size[1] - 39) / zoom), deviceScaleFactor: zoom, mobile: false});
  const win = {
    setSize: (w, h) => {size = [w, h]; applySize();},
    webContents: {
      setZoomFactor: z => {zoom = z; applySize();},
      capturePage: async () => {const png = await page.screenshot(); return {toPNG: () => png};},
      debugger: {isAttached: () => true, attach() {}, detach() {}, sendCommand: (method, params) => page.send(method, params)}
    }
  };
  // What the next dialogs answer and how the recycle behaves; replacing the script also clears what was recorded.
  const script = next => invoke('test_script', {script: next});
  const seen = () => invoke('test_seen');
  const addTestDrive = (root, apps = []) => invoke('test_add_drive', {root, apps});
  const setFree = (root, free) => invoke('test_set_free', {root, free});
  // The checks assume animations are on. Windows Server and remote sessions (such as CI runners) turn "Show
  // animations" off, which makes Chromium report reduced motion and snap every spring. Pin the preference so
  // the result does not depend on the machine; the reduced-motion checks below switch it explicitly.
  applySize();
  await page.send('Emulation.setEmulatedMedia', {features: [{name: 'prefers-reduced-motion', value: 'no-preference'}]});
  const settle = async () => {await evaluate('driveMotion.finish();document.getAnimations().filter(a=>Number.isFinite(a.effect.getComputedTiming().endTime)).forEach(a=>a.finish());'); await delay(350);};
  for (let i = 0; i < 100; i++) {if (await evaluate('typeof state !== "undefined" && state.drives.length > 0')) break; await delay(250);}
  assert.ok(await evaluate('state.drives.length > 0'), 'Real drive discovery');
  // The verification profile keeps what earlier runs stored; the checks start from the defaults (treemap, three rings).
  await evaluate('try{localStorage.removeItem("drivescope.mapStyle");localStorage.removeItem("drivescope.sunburstDepth");}catch{}state.mapStyle="treemap";state.sunburstDepth=3;');
  for(let i=0;i<100;i++) {if(await evaluate('!state.operating')) break;await delay(50);}
  assert.ok(await evaluate('!document.getElementById("scan").disabled'), 'Scan enabled');
    assert.equal(await evaluate('document.getElementById("used-percent").firstChild.nodeValue'), await evaluate('Math.round((state.drive.total-state.drive.free)/state.drive.total*100)+"%"'), 'Capacity summary reflects the selected drive');
  assert.ok(await evaluate('window.driveScope.start({root:"invalid", mode:"full"}).then(()=>false,()=>true)'), 'Invalid scan root rejected');
  assert.ok(await evaluate('window.driveScope.reveal("C:\\invalid").then(()=>false,()=>true)'), 'Unscanned paths rejected');
  // Not under %TEMP%: that is inside AppData, which the cleanup step protects, so its rows could not be selected.
  const root = await fs.mkdtemp(path.join(os.homedir(),'DriveScope-ui-fixture-'));
  try {
    for (const [name,bytes] of [['Downloads/holiday-film.mp4',224*1024**2],['Downloads/photo-library.zip',217*1024**2],['Documents/project-notes.txt',212*1024**2]]) {
      const p = path.join(root,name); await fs.mkdir(path.dirname(p),{recursive:true}); const file = await fs.open(p,'w'); await file.truncate(bytes); await file.close();
    }
    await addTestDrive(root, [{name:'Sample media application',path:path.join(root,'Downloads'),size:900*1024**2,sizeSource:'Estimated',publisher:'Test publisher',version:'1.0',kind:'Desktop app'}, {name:'Sample graphics driver',path:path.join(root,'Downloads'),size:1000*1024**2,sizeSource:'Estimated',kind:'Driver package',isDriver:true,itemType:'driver'}]);
    await evaluate('state.running=true;state.stats=null;');
    const config = JSON.stringify({root, mode:'full'});
    const startResults = await evaluate(`Promise.all([window.driveScope.start(${config}).then(()=>true),window.driveScope.start(${config}).then(()=>false,()=>true)])`);
    assert.deepEqual(startResults,[true,true], 'Only one worker scan can run');
    for (let i=0;i<100;i++) {if(await evaluate('state.stats?.done === true')) break; await delay(100);}
    assert.ok(await evaluate('state.stats?.done === true'), 'Real scan worker completes');
    assert.equal(await evaluate('document.querySelectorAll("#files tr").length'),3);
    await evaluate('document.getElementById("kind").value="Video";document.getElementById("kind").dispatchEvent(new Event("change"));');
    assert.equal(await evaluate('document.querySelectorAll("#files tr").length'),1);
    await evaluate('document.getElementById("kind").value="all";document.getElementById("kind").dispatchEvent(new Event("change"));document.getElementById("search").value="photo";document.getElementById("search").dispatchEvent(new Event("input"));');
    assert.equal(await evaluate('document.querySelectorAll("#files tr").length'),1);
    await evaluate('document.getElementById("search").value="";document.getElementById("search").dispatchEvent(new Event("input"));document.querySelector("#files input").click();');
    assert.equal(await evaluate('state.selected.size'),1);
    assert.equal(await evaluate('document.getElementById("trash").disabled'),false);
    assert.equal(await evaluate('document.body.classList.contains("has-selection")'),true);
    assert.ok(await evaluate('document.querySelector(".cleanup").getBoundingClientRect().bottom<=window.innerHeight'), 'Selected-file actions stay visible');
    await evaluate('document.getElementById("full").click();');
    assert.equal(await evaluate('state.mode'), 'full');
    await evaluate('document.getElementById("view-folders").click();');
    await delay(50);
    assert.equal(await evaluate('(()=>{const position=[...viewIndicator.spring.value],velocity=[...viewIndicator.spring.velocity];view("applications");return position.every((n,i)=>n===viewIndicator.spring.value[i])&&velocity.every((n,i)=>n===viewIndicator.spring.velocity[i]);})()'),true,'Retargeting preserves the presentation value and velocity');
    await evaluate('view("folders");');
    assert.equal(await evaluate('state.view'),'folders');
    assert.equal(await evaluate('document.querySelectorAll("#files tr").length'),2);
    assert.equal(await evaluate('state.folderResults[0].size'),441*1024**2);
    // Reproduce the reported non-file sorting failure using actual keyboard input.
    await evaluate('document.getElementById("sort").value="size";document.getElementById("sort").focus();');
    await page.key('Down');await delay(100);
    assert.equal(await evaluate('document.getElementById("sort").value'),'size-smallest','Sort remains selectable in Folders');
    assert.equal(await evaluate('filtered()[0].name'),'Documents','Folder ordering follows the selected sort');
    await evaluate('renderFiles();');assert.equal(await evaluate('document.getElementById("sort").value'),'size-smallest','Rendering preserves the sort choice');
    await evaluate('document.getElementById("sort").value="size";document.getElementById("sort").dispatchEvent(new Event("change"));');
    assert.equal(await evaluate('document.getElementById("trash").hidden'),true);
    assert.equal(await evaluate('document.getElementById("kind").hidden'),true);
    await settle();
    await fs.writeFile(path.join(shots,'DriveScope-folders.png'),(await win.webContents.capturePage()).toPNG());
    await evaluate('document.getElementById("view-folders").dispatchEvent(new KeyboardEvent("keydown",{key:"ArrowRight",bubbles:true}));');
    assert.equal(await evaluate('state.view'),'map');
    assert.equal(await evaluate('document.activeElement.id'),'view-map');
    await evaluate('document.getElementById("view-map").dispatchEvent(new KeyboardEvent("keydown",{key:"ArrowRight",bubbles:true}));');
    assert.equal(await evaluate('state.view'),'applications');
    assert.equal(await evaluate('document.activeElement.id'),'view-applications');
    assert.equal(await evaluate('document.querySelectorAll("#files tr").length'),1);
    assert.equal(await evaluate('state.applications[0].sizeSource'),'Scanned folder');
    assert.equal(await evaluate('state.drivers.length'),1);assert.ok(await evaluate('state.applications.every(a=>!a.isDriver)'));
    await evaluate('view("drivers");');assert.equal(await evaluate('document.getElementById("manage-apps").hidden'),true);assert.equal(await evaluate('state.drivers[0].sizeSource'),'Scanned folder');
    await evaluate('view("applications");');
    assert.equal(await evaluate('document.getElementById("manage-apps").hidden'),false);
    await settle();
    await fs.writeFile(path.join(shots,'DriveScope-applications.png'),(await win.webContents.capturePage()).toPNG());
    await evaluate('document.getElementById("view-files").click();document.querySelector("#files input").click();');
    // Running state locks drive switches, selections and cleanup while Stop remains available.
    await evaluate('state.running=true;controls();drawDrives();renderFiles();');
    assert.equal(await evaluate('document.getElementById("trash").disabled'),true);
    assert.equal(await evaluate('[...document.querySelectorAll(".drive")].every(b=>b.disabled)'),true);
    assert.equal(await evaluate('document.querySelector("#files input").disabled'),true);
    assert.equal(await evaluate('document.getElementById("scan").disabled'),false);
    await evaluate('state.running=false;controls();drawDrives();renderFiles();document.getElementById("scan").focus();');
    assert.equal(await evaluate('document.activeElement.id'),'scan');
    assert.equal(await evaluate('document.documentElement.scrollWidth <= window.innerWidth'),true);
    await evaluate('window.savedVerificationResults=state.results;state.results=Array.from({length:71},(_,i)=>({...savedVerificationResults[i%3],name:"list-test-"+i,path:savedVerificationResults[i%3].path+"-"+i}));state.selected.clear();renderFiles();');
    assert.equal(await evaluate('document.querySelectorAll("#files tr").length'),60,'Results remain paginated');
    await evaluate('document.getElementById("next").click();');
    assert.equal(await evaluate('document.querySelectorAll("#files tr").length'),11);
    await evaluate('document.getElementById("previous").click();window.scrollTo(0,document.querySelector(".results-panel").offsetTop+100);');
    await delay(100);
    assert.ok(await evaluate('Math.abs(document.querySelector(".results-chrome").getBoundingClientRect().top)<=1'),'Floating results controls remain anchored on scroll');
    await evaluate('state.results=savedVerificationResults;state.page=0;renderFiles();window.scrollTo(0,0);');
    await evaluate('view("folders");view("applications");view("files");');
    // A critically damped spring needs roughly 0.9 s to settle, and slower machines run fewer frames per second, so
    // wait for the condition (up to 6 s) instead of a fixed delay.
    for (let i=0;i<60 && await evaluate('driveMotion.active()')>0;i++) await delay(100);
    assert.equal(await evaluate('driveMotion.active()'),0,'Spring motion settles and stops scheduling frames');
    assert.ok(await evaluate('Math.abs(viewIndicator.spring.value[0]-viewIndicator.spring.target[0])<.01'));
    win.setSize(1280,1000); await settle();
    const out = path.join(shots,'DriveScope-preview.png');
    await fs.writeFile(out,(await win.webContents.capturePage()).toPNG());
    if (!win.webContents.debugger.isAttached()) win.webContents.debugger.attach('1.3');
    await win.webContents.debugger.sendCommand('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]});
    await delay(100);
    assert.equal(await evaluate('reducedMotion.matches'),true);
    await evaluate('view("folders");');
    assert.equal(await evaluate('document.getElementById("results-body").getAnimations().length'),0,'Reduced motion disables view animations');
    assert.equal(await evaluate('driveMotion.active()'),0,'Reduced motion snaps springs without motion');
    assert.equal(await evaluate('contentSpring.value[1]'),0);
    assert.equal(await evaluate('getComputedStyle(document.getElementById("view-folders"),"::after").transitionDuration'),'0s');
    await evaluate('view("files");');
    await win.webContents.debugger.sendCommand('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-transparency',value:'reduce'},{name:'prefers-contrast',value:'more'}]});
    await delay(100);
    assert.equal(await evaluate('getComputedStyle(document.querySelector(".sidebar")).backdropFilter'),'none','Reduced transparency removes blur');
    assert.equal(await evaluate('getComputedStyle(document.querySelector(".results-panel")).borderTopColor'),'rgb(119, 133, 154)','Increased contrast defines surface boundaries');
    await win.webContents.debugger.sendCommand('Emulation.setEmulatedMedia',{features:[]});
    win.webContents.debugger.detach();
    win.setSize(780,760); await delay(350);
    await evaluate(`document.getElementById("status").textContent=${JSON.stringify('Scanning… C:\\' + 'very-long-folder-name\\'.repeat(30))};`);
    await delay(150);
    assert.equal(await evaluate('document.documentElement.scrollWidth <= window.innerWidth'),true,'Narrow layout overflow');
    for (const viewMode of ['folders','applications','drivers','files']) {
      await evaluate(`view(${JSON.stringify(viewMode)});`); await settle();
      assert.equal(await evaluate('document.documentElement.scrollWidth <= window.innerWidth'),true,`Narrow ${viewMode} view overflow`);
    }
    await evaluate('document.querySelector("#files input").click();');
    assert.equal(await evaluate('document.documentElement.scrollWidth <= window.innerWidth'),true,'Narrow selection bar fits');
    await fs.writeFile(path.join(shots,'DriveScope-narrow.png'),(await win.webContents.capturePage()).toPNG());
    // The real zoom shortcuts, without the emulated size so the window's own zoom shows in the pixel ratio.
    await page.send('Emulation.clearDeviceMetricsOverride');
    const ratio = await evaluate('devicePixelRatio');
    await page.key('=', {ctrl: true}); await delay(300);
    assert.ok(await evaluate('devicePixelRatio') > ratio, 'Keyboard shortcut increases interface scale');
    await page.key('0', {ctrl: true}); await delay(300);
    assert.equal(await evaluate('devicePixelRatio'), ratio, 'Keyboard shortcut resets interface scale');
    win.webContents.setZoomFactor(2);
    await delay(400);
    for (const viewMode of ['files','folders','applications','drivers']) {
      await evaluate(`view(${JSON.stringify(viewMode)});`); await settle();
      assert.equal(await evaluate('document.documentElement.scrollWidth <= window.innerWidth'),true,`200 percent zoom ${viewMode} layout`);
    }
    await evaluate('view("files");document.querySelector("#files input").click();'); await settle();
    assert.equal(await evaluate('document.documentElement.scrollWidth <= window.innerWidth'),true,'200 percent zoom selection actions');
    await fs.writeFile(path.join(shots,'DriveScope-zoom.png'),(await win.webContents.capturePage()).toPNG());
    win.webContents.setZoomFactor(1);
    win.setSize(1280,1000);
    const waitFor = async condition => {for(let i=0;i<150;i++) {if(await evaluate(condition)) return;await delay(50);} assert.fail('Timed out: '+condition);};
    const downloads=path.join(root,'Downloads'),keep=path.join(downloads,'keep'),nested=path.join(downloads,'nested');
    await fs.mkdir(keep);await fs.mkdir(nested);await fs.writeFile(path.join(nested,'small-notes.txt'),'Small files matter too.');
    const skippedFile=await fs.open(path.join(keep,'kept.bin'),'w');await skippedFile.truncate(15*1024**2);await skippedFile.close();
    await fs.utimes(path.join(downloads,'holiday-film.mp4'),new Date('2024-01-01'),new Date('2024-01-01'));
    await fs.symlink(path.join(root,'Documents'),path.join(downloads,'linked'),'junction');
    await addTestDrive(root,[{name:'Media editor',path:downloads,size:999,sizeSource:'Estimated',kind:'Desktop app'},{name:'Media tools',path:downloads,size:888,sizeSource:'Estimated',kind:'Desktop app'},{name:'Removed game',path:path.join(downloads,'Removed game'),size:700*1024**2,sizeSource:'Estimated',kind:'Desktop app'},{name:'Sample graphics driver',path:downloads,size:555,sizeSource:'Estimated',kind:'Driver package',isDriver:true,itemType:'driver'},{name:'Sample audio driver',path:nested,size:444,sizeSource:'Estimated',kind:'Driver package',isDriver:true,itemType:'driver'}]);
    await evaluate(`choose({root:${JSON.stringify(root)},label:'Test drive',free:1024**3,total:2*1024**3});`);
    await waitFor('!state.operating');
    {
      await script({folders:[keep]});
      await evaluate('document.getElementById("add-exclusion").click();');
      await waitFor('!state.operating && state.exclusions.length===1');
      const saved=JSON.parse(await fs.readFile(path.join(dataDir,'scan-settings.json'),'utf8'));
      assert.deepEqual(saved[root].exclusions,[keep],'Exclusions persisted locally');
      assert.deepEqual(await evaluate(`window.driveScope.settings(${JSON.stringify(root)}).then(d=>d.exclusions)`),[keep]);
      await script({folders:[null]});
      await evaluate('document.getElementById("choose-folder").click();');await waitFor('!state.operating');
      assert.equal(await evaluate('state.scope'),null,'Cancelled picker preserves scan scope');
      await script({folders:[downloads]});
      await evaluate('document.getElementById("choose-folder").click();');await waitFor('!state.operating');
      assert.equal(await evaluate('state.scope'),downloads);
      assert.ok(await evaluate(`window.driveScope.start({root:${JSON.stringify(root)},scope:${JSON.stringify(path.dirname(root))},mode:'full'}).then(()=>false,()=>true)`),'Out-of-scope scan rejected');
      assert.ok(await evaluate(`window.driveScope.start({root:${JSON.stringify(root)},scope:${JSON.stringify(path.join(downloads,'linked'))},mode:'full'}).then(()=>false,()=>true)`),'Junction scope rejected');
      await evaluate('view("files");document.getElementById("full").click();document.getElementById("scan").click();');
      await waitFor('state.stats?.done===true && !state.running');
      assert.equal(await evaluate('state.stats.scope'),downloads,'Custom scope reaches the real worker');
      assert.equal(await evaluate('state.stats.files'),3,'Excluded branch and junction not scanned');
      assert.equal(await evaluate('state.stats.excluded'),1);
      assert.ok(await evaluate('state.results.every(f=>!f.path.includes("kept.bin"))'));
      await evaluate('document.getElementById("age").value="12";document.getElementById("age").dispatchEvent(new Event("change"));');
      assert.equal(await evaluate('filtered().length'),1,'Modified-date filter uses real file metadata');
      assert.equal(await evaluate('filtered()[0].name'),'holiday-film.mp4');
      await evaluate('document.getElementById("age").value="0";document.getElementById("sort").value="modified-oldest";document.getElementById("sort").dispatchEvent(new Event("change"));');
      assert.equal(await evaluate('filtered()[0].name'),'holiday-film.mp4');
      const csvPath=path.join(root,'selected-report.csv');await script({saves:[csvPath]});
      await evaluate('document.querySelector("#files input").click();document.getElementById("export").click();');
      await waitFor('!state.operating');
      const csv=await fs.readFile(csvPath,'utf8');assert.ok(csv.includes('holiday-film.mp4'));assert.ok(!csv.includes('photo-library.zip'));assert.ok(csv.includes(downloads));assert.ok(csv.includes(keep));assert.ok(csv.includes('2024-01-01T00:00:00.000Z'));assert.ok(csv.includes('2000'));
      assert.ok(await evaluate('window.driveScope.export({view:"files",paths:["invalid"]}).then(()=>false,()=>true)'),'Export rejects fabricated rows');
      await script({saves:[null]});await evaluate('document.getElementById("export").click();');await waitFor('!state.operating');
      assert.equal(await evaluate('state.selected.size'),1,'Cancelled export preserves selection');
      const appsPath=path.join(root,'apps-report.csv');await script({saves:[appsPath]});
      await evaluate('view("applications");document.getElementById("export").click();');await waitFor('!state.operating');
      const appsCSV=await fs.readFile(appsPath,'utf8');assert.ok(appsCSV.includes('Media editor') && appsCSV.includes('Media tools'),'Apps sharing one folder remain separate report rows');
      assert.ok(appsCSV.includes('Estimated · folder not found'),'The report says which entries have no folder');
      await evaluate('document.getElementById("sort").value="name-desc";document.getElementById("sort").dispatchEvent(new Event("change"));');
      assert.equal(await evaluate('filtered()[0].name'),'Media tools','Applications can be sorted by name');
      await evaluate('view("drivers");view("applications");');assert.equal(await evaluate('document.getElementById("sort").value'),'name-desc','Per-view sort selection is retained');
      // A registry entry whose install folder is gone ("Removed game", 700 MiB as the installer recorded it) is labelled,
      // listed after the real ones in every sort order, and cannot open Explorer.
      for(const order of ['size','size-smallest','name-asc','name-desc']) {
        await evaluate(`document.getElementById("sort").value=${JSON.stringify(order)};document.getElementById("sort").dispatchEvent(new Event("change"));`);
        assert.equal(await evaluate('filtered().at(-1).name'),'Removed game',`A missing folder sorts last (${order})`);
      }
      const gone=await evaluate(`(()=>{const rows=[...document.querySelectorAll('#files tr')],mine=rows.find(r=>r.textContent.includes('Removed game'));return {flag:mine.querySelector('.missing-flag')?.textContent,link:mine.querySelector('.file-link').disabled,open:mine.querySelector('.folder-button').disabled,openLabel:mine.querySelector('.folder-button').getAttribute('aria-label'),hint:mine.querySelector('.file-size small').textContent,others:rows.filter(r=>r!==mine).map(r=>({flag:!!r.querySelector('.missing-flag'),link:r.querySelector('.file-link').disabled,open:r.querySelector('.folder-button').disabled}))}})()`);
      assert.equal(gone.flag,'Folder not found');assert.equal(gone.link,true);assert.equal(gone.open,true);assert.equal(gone.openLabel,'Folder not found for Removed game');assert.equal(gone.hint,'Estimated','The size column keeps saying where the figure comes from, without repeating the label');
      assert.equal(gone.others.length,2);assert.ok(gone.others.every(r=>!r.flag&&!r.link&&!r.open),'Entries whose folder exists are not labelled and can open Explorer');
      assert.match(await evaluate('document.getElementById("results-note").textContent'),/1 entry points to a folder that no longer exists \(marked Folder not found\)/);
      assert.equal(await evaluate('state.applications.find(a=>a.name==="Removed game").size'),700*1024**2,'The installer\'s recorded size is kept, not replaced by a guess');
      assert.equal(await evaluate('document.getElementById("results-note").textContent.includes("no longer exists")'),true);
      await evaluate('view("drivers");');assert.equal(await evaluate('document.getElementById("results-note").textContent.includes("no longer exists")'),false,'The note is only about the entries of the view');
      await evaluate('view("applications");document.getElementById("sort").value="name-desc";document.getElementById("sort").dispatchEvent(new Event("change"));');
      await evaluate('view("drivers");document.getElementById("sort").value="name-asc";document.getElementById("sort").dispatchEvent(new Event("change"));');
      assert.equal(await evaluate('filtered()[0].name'),'Sample audio driver','Driver sorting is selectable');assert.equal(await evaluate('state.applications.length'),3,'Driver entries are excluded from Applications');assert.equal(await evaluate('state.drivers.length'),2);
      const driversPath=path.join(root,'drivers-report.csv');await script({saves:[driversPath]});
      await evaluate('document.getElementById("export").click();');await waitFor('!state.operating');
      const driversCSV=await fs.readFile(driversPath,'utf8');assert.ok(driversCSV.includes('Sample audio driver') && driversCSV.includes('"driver"'));assert.ok(!driversCSV.includes('Media editor'),'Driver report is separate');
      // With the scan's folder tree the scan folder opens at once; the exact review of every file is one more click.
      await evaluate('view("folders");document.getElementById("browse-scope").click();');
      assert.equal(await evaluate('state.node'),0,'Explore scan folder opens the tree at its root');assert.equal(await evaluate('state.detail'),null,'No folder scan is needed to open the tree');
      // The scan folder holds two large files (listed from the scan's largest-files list) and a 22-byte subfolder (a summary row).
      assert.deepEqual(await evaluate('filtered().map(r=>r.name)'),['holiday-film.mp4','photo-library.zip','Smaller folders']);
      assert.equal(await evaluate('filtered().reduce((n,r)=>n+r.size,0)'),await evaluate('state.stats.bytes'),'The rows add up to everything the scan counted');
      assert.equal(await evaluate('[...document.querySelectorAll("#files input")].every(i=>i.disabled)'),true,'Files shown in the tree view are for review, not selection');
      // The same level on the map: the two large files are tiles that show them in Explorer; the 22-byte folder is too small to draw.
      await evaluate('view("map");');
      assert.deepEqual(await evaluate('[...document.querySelectorAll("#map .tile")].map(t=>t.tagName+":"+t.getAttribute("aria-label").split(",")[0])'),['BUTTON:holiday-film.mp4','BUTTON:photo-library.zip'],'Large files are tiles, and a tile too small to see is not drawn');
      assert.match(await evaluate('document.getElementById("map-note").textContent'),/1 more is too small to draw/);
      await evaluate('view("folders");');
      await evaluate('document.getElementById("review-folder").click();');await waitFor('!state.browsing && !!state.detail');
      assert.equal(await evaluate('state.detail.scope'),downloads);
      assert.equal(await evaluate('state.detail.childCount'),3);
      assert.ok(await evaluate('state.detail.children.some(f=>f.name==="nested" && f.size<10485760)'),'Small folders available beyond largest-folder list');
      assert.ok(await evaluate('document.getElementById("folder-summary").textContent.includes("Partial")'),'Skipped/excluded contents are labeled');
      await evaluate('document.querySelector("#files .file-link[title*=nested]").click();');await waitFor(`!state.browsing && state.detail?.scope===${JSON.stringify(nested)}`);
      assert.equal(await evaluate('filtered()[0].name'),'small-notes.txt','Small files included in drill-down');
      assert.ok(await evaluate('document.getElementById("page-info").textContent.includes("items")'),'Contents count describes files and folders');
      await evaluate('document.getElementById("search").value="no-match-here";renderFiles();');
      assert.equal(await evaluate('document.querySelector("#empty h2").textContent'),'No matching items');
      await evaluate('document.getElementById("search").value="";renderFiles();');
      assert.equal(await evaluate('document.querySelector("#files input").disabled'),false,'Drill-down files can be selected');
      assert.equal(await evaluate('state.trail.length'),2);
      await evaluate('document.getElementById("dismiss-notice").click();');await settle();await fs.writeFile(path.join(shots,'DriveScope-drilldown.png'),(await win.webContents.capturePage()).toPNG());
      const contentsPath=path.join(root,'contents-report.csv');await script({saves:[contentsPath]});
      await evaluate('document.getElementById("export").click();');await waitFor('!state.operating');
      assert.ok((await fs.readFile(contentsPath,'utf8')).includes('small-notes.txt'),'Contents export uses actual child rows');
      await evaluate('document.querySelectorAll("#breadcrumbs button")[1].click();');await waitFor(`!state.browsing && state.detail?.scope===${JSON.stringify(downloads)}`);
      assert.equal(await evaluate('state.trail.length'),1,'Breadcrumb returns to parent');
      await evaluate('document.getElementById("view-folders").click();');assert.equal(await evaluate('state.detail'),null,'Folder tab returns to overview');
      assert.ok(await evaluate(`window.driveScope.browse(${JSON.stringify(path.join(downloads,'keep'))}).then(()=>false,()=>true)`),'Excluded folders cannot be browsed');
      await evaluate('document.getElementById("browse-scope").click();document.getElementById("review-folder").click();document.getElementById("scan").click();');await waitFor('!state.browsing && !!state.detail');
      assert.equal(await evaluate('state.detail.cancelled'),true,'Folder scans can be stopped');
      await evaluate(`(async()=>{await explore(${JSON.stringify(downloads)});document.getElementById('scan-settings').open=true;document.getElementById('dismiss-notice').click();})()`);
      await settle();await fs.writeFile(path.join(shots,'DriveScope-features.png'),(await win.webContents.capturePage()).toPNG());
      win.setSize(780,760);await settle();
      assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),'New settings and details fit narrow windows');
      win.webContents.setZoomFactor(2);await settle();
      assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),'New controls fit 200% zoom');
      win.webContents.setZoomFactor(1);
      await evaluate('leaveFolder();document.querySelector("#exclusion-list button").click();');await waitFor('!state.operating && state.exclusions.length===0');
      assert.deepEqual(JSON.parse(await fs.readFile(path.join(dataDir,'scan-settings.json'),'utf8'))[root].exclusions,[],'Exclusions can be removed');
    }
    // Folder tree and map. A purpose-built tree outside %TEMP% (AppData is protected, which would disable rows): 24 MiB Big,
    // 24 MiB Media (Films 12, Music 9, 3 of its own), 15 MiB Games (pak 14, 1 of its own), 6 MiB Docs (a 10-byte subfolder).
    const mapRoot=await fs.mkdtemp(path.join(os.homedir(),'DriveScope-map-'));
    try {
      const MiB=1024**2;
      for(const [name,bytes] of [['Big/video.bin',24*MiB],['Media/Films/film.bin',12*MiB],['Media/Music/song.bin',9*MiB],['Media/cover.bin',3*MiB],['Games/pak/a.bin',14*MiB],['Games/readme.bin',MiB],['Docs/report.bin',6*MiB],['Docs/tiny/note.txt',10]]) {
        const p=path.join(mapRoot,name);await fs.mkdir(path.dirname(p),{recursive:true});const fd=await fs.open(p,'w');await fd.truncate(bytes);await fd.close();
      }
      await addTestDrive(mapRoot,[]);
      win.setSize(1280,1000);await settle();
      // Count folder scans: the tree must open folders without one. explore() is the only caller of browse.
      await evaluate('window.__explores=0;if(!window.__wrapped){const original=explore;window.explore=(...a)=>{window.__explores++;return original(...a);};window.__wrapped=true;}');
      await evaluate('state.detail=null;state.trail=[];view("files");');
      await evaluate(`state.running=true;state.stats=null;window.driveScope.start({root:${JSON.stringify(mapRoot)},mode:'full'});`);await waitFor('state.stats?.done===true && !state.running');
      assert.equal(await evaluate('state.tree.nodes.length'),8,'The scan sent a tree: root, five folders of 1 MiB or more, and Films and Music');
      assert.equal(await evaluate('"tree" in state.stats'),false,'The raw tree is not kept beside the expanded one');
      // Map tab.
      await evaluate('document.getElementById("view-map").click();');
      assert.equal(await evaluate('document.getElementById("map-panel").hidden'),false);
      assert.equal(await evaluate('getComputedStyle(document.querySelector(".table-wrap")).display'),'none','The table gives way to the map');
      assert.equal(await evaluate('document.getElementById("view-map").getAttribute("aria-selected")'),'true');
      const tilesAt=()=>evaluate(`(()=>{const box=document.getElementById('map').getBoundingClientRect();return {w:box.width,h:box.height,label:document.getElementById('map').getAttribute('aria-label'),tiles:[...document.querySelectorAll('#map .tile')].map(t=>{const r=t.getBoundingClientRect();return {x:r.left-box.left,y:r.top-box.top,w:r.width,h:r.height,label:t.getAttribute('aria-label'),tag:t.tagName,text:t.textContent}})}})()`);
      let level=await tilesAt();
      assert.deepEqual(level.tiles.map(t=>t.label.split(',')[0]),['Big','Media','Games','Docs'],'Tiles run largest first, equal sizes by name');
      assert.deepEqual(level.tiles.map(t=>t.tag),['BUTTON','BUTTON','BUTTON','BUTTON'],'Every folder tile is a real button, in size order');
      assert.match(level.tiles[0].label,/^Big, 24\.0 MB, 35%$/);assert.match(level.label,/^Folder map of /);
      const inside=level.tiles.every(t=>t.x>=-1&&t.y>=-1&&t.x+t.w<=level.w+1&&t.y+t.h<=level.h+1);assert.ok(inside,'Tiles stay inside the map');
      const overlap=level.tiles.some((a,i)=>level.tiles.some((b,j)=>j>i&&Math.min(a.x+a.w,b.x+b.w)-Math.max(a.x,b.x)>1&&Math.min(a.y+a.h,b.y+b.h)-Math.max(a.y,b.y)>1));assert.ok(!overlap,'Tiles do not overlap');
      assert.ok(level.tiles.reduce((n,t)=>n+t.w*t.h,0)>level.w*level.h*.95,'Tiles fill the map');
      assert.ok(level.tiles[0].text.includes('Big'),'A large tile shows its name');
      await evaluate('document.getElementById("dismiss-notice").click();document.querySelector(".view-tabs").scrollIntoView({block:"start"});');
      await settle();await fs.writeFile(path.join(shots,'DriveScope-map.png'),(await win.webContents.capturePage()).toPNG());
      // Opening a folder tile is instant (no folder scan) and the breadcrumbs follow.
      await evaluate('document.querySelectorAll("#map button")[1].click();');
      assert.equal(await evaluate('state.tree.nodes[state.node].name'),'Media');
      level=await tilesAt();
      assert.deepEqual(level.tiles.map(t=>t.label.split(',')[0]),['Films','Music','Files in this folder'],'A level shows its subfolders and the bytes of its own files');
      assert.deepEqual(level.tiles.map(t=>t.tag),['BUTTON','BUTTON','DIV'],'The files tile is not a button');
      assert.equal(await evaluate('document.activeElement.id'),'map','Focus moves to the map so the new location is announced');
      assert.equal(await evaluate('[...document.querySelectorAll("#breadcrumbs button")].map(b=>b.textContent).join("|")'),mapRoot+'|Media');
      assert.equal(await evaluate('document.querySelector("#breadcrumbs [aria-current=location]").textContent'),'Media');
      assert.equal(await evaluate('document.getElementById("folder-title").textContent'),path.join(mapRoot,'Media'));
      assert.match(await evaluate('document.getElementById("folder-summary").textContent'),/^24\.0 MB · 3 files including subfolders · 3\.0 MB directly in this folder · 2 subfolders shown · From the scan$/);
      assert.equal(await evaluate('window.__explores'),0,'No folder scan was started');
      // The Folders tab shows the same location as rows that add up to the folder, without the size filter.
      await evaluate('view("folders");');
      assert.equal(await evaluate('state.node!==null && treeMode()'),true,'The location carries over to the Folders tab');
      assert.equal(await evaluate('document.getElementById("minimum").disabled'),true,'The size filter is off while a tree folder is shown');
      assert.deepEqual(await evaluate('filtered().map(r=>r.name)'),['Films','Music','Files in this folder']);
      assert.equal(await evaluate('filtered().reduce((n,r)=>n+r.size,0)'),24*1024**2,'Rows add up to the folder');
      assert.equal(await evaluate('[...document.querySelectorAll("#files input")].every(i=>i.disabled)'),true,'Tree rows cannot be selected for recycling');
      assert.equal(await evaluate('document.getElementById("export").disabled'),true);
      assert.equal(await evaluate('document.getElementById("review-folder").hidden'),false);
      // A folder's row opens it at once; a folder with a tiny subfolder shows that as one summary row.
      await evaluate('document.querySelector("#breadcrumbs button").click();');assert.equal(await evaluate('state.node'),null,'All folders leaves the tree');
      await evaluate('document.getElementById("browse-scope").click();');assert.equal(await evaluate('state.node'),0);
      assert.deepEqual(await evaluate('filtered().map(r=>r.name)'),['Big','Media','Games','Docs']);
      await evaluate('[...document.querySelectorAll("#files .file-link")].find(b=>b.textContent==="Docs").click();');
      assert.equal(await evaluate('state.tree.nodes[state.node].name'),'Docs');
      assert.deepEqual(await evaluate('filtered().map(r=>[r.name,r.size])'),[['Files in this folder',6*1024**2],['Smaller folders',10]]);
      assert.equal(await evaluate('document.querySelectorAll("#files .folder-button").length'),0,'Summary rows have nothing to open');
      assert.equal(await evaluate('window.__explores'),0,'Still no folder scan');
      // "Review every file here" is the exact, selectable review, and it is a real folder scan.
      await evaluate('document.getElementById("review-folder").click();');await waitFor('!state.browsing && !!state.detail');
      assert.equal(await evaluate('state.detail.scope'),path.join(mapRoot,'Docs'));assert.equal(await evaluate('window.__explores'),1);
      assert.equal(await evaluate('document.getElementById("review-folder").hidden'),true,'The exact review has its own controls');
      await evaluate('document.querySelector("#breadcrumbs button").click();');assert.equal(await evaluate('state.detail'),null);assert.equal(await evaluate('state.node'),null,'All folders returns to the overview');
      // The map from the Map tab can also start the exact review: it switches to the Folders tab first.
      await evaluate('view("map");');await evaluate('document.querySelectorAll("#map button")[0].click();');
      await evaluate('document.getElementById("review-folder").click();');await waitFor('!state.browsing && !!state.detail');
      assert.equal(await evaluate('state.view'),'folders');assert.equal(await evaluate('state.detail.scope'),path.join(mapRoot,'Big'));
      await evaluate('leaveFolder();view("map");');
      // Sunburst: a second way to draw the same tree, with a depth control. Opening folders is still instant.
      await evaluate('try{localStorage.removeItem("drivescope.mapStyle");localStorage.removeItem("drivescope.sunburstDepth");}catch{}');
      assert.equal(await evaluate('document.getElementById("map-style-treemap").getAttribute("aria-pressed")'),'true','The treemap is the default style');
      assert.equal(await evaluate('document.getElementById("sunburst-depth").hidden'),true,'The ring control belongs to the sunburst');
      await evaluate('document.getElementById("map-style-sunburst").click();');
      assert.equal(await evaluate('state.mapStyle'),'sunburst');
      assert.equal(await evaluate('document.getElementById("map-style-sunburst").getAttribute("aria-pressed")+document.getElementById("map-style-treemap").getAttribute("aria-pressed")'),'truefalse');
      assert.equal(await evaluate('document.getElementById("sunburst-depth").hidden'),false);
      assert.equal(await evaluate('document.querySelectorAll("#map .tile").length'),0,'The tiles give way to the chart');
      assert.equal(await evaluate('localStorage.getItem("drivescope.mapStyle")'),'sunburst','The choice is remembered for next time');
      assert.match(await evaluate('document.getElementById("map").getAttribute("aria-label")'),/^Sunburst map of /);
      const ringOf='Number(g.getAttribute("class").match(/sb-r(\\d)/)[1])';
      const arcsAt=()=>evaluate(`(()=>{const box=document.getElementById('map').getBoundingClientRect();return {w:box.width,h:box.height,centre:document.querySelector('#map .sb-centre')?.getAttribute('aria-label')||'',arcs:[...document.querySelectorAll('#map .sb-arc')].map(g=>{const r=g.getBoundingClientRect();return {id:g.dataset.id,ring:${ringOf},label:g.getAttribute('aria-label'),role:g.getAttribute('role'),tab:g.getAttribute('tabindex'),d:g.querySelector('path').getAttribute('d'),inside:r.left>=box.left-1&&r.top>=box.top-1&&r.right<=box.right+1&&r.bottom<=box.bottom+1}})}})()`);
      let burst=await arcsAt();
      assert.deepEqual(burst.arcs.filter(a=>a.ring===1).map(a=>a.label),['Big, 24.0 MB, 35%','Media, 24.0 MB, 35%','Games, 15.0 MB, 22%','Docs, 6.0 MB, 9%'],'Ring 1 runs largest first, equal sizes by name');
      assert.deepEqual(burst.arcs.filter(a=>a.ring===1).map(a=>a.role),['button','button','button','button']);
      assert.deepEqual(burst.arcs.filter(a=>a.ring===2).map(a=>a.label.split(',')[0]+'>'+a.label.split(', in ')[1]),['Files in this folder>Big','Films>Media','Music>Media','Files in this folder>Media','pak>Games','Files in this folder>Games','Files in this folder>Docs','1 smaller item>Docs'],'Ring 2 is the contents of ring 1, parent by parent');
      assert.ok(burst.arcs.every(a=>a.d&&!/NaN/.test(a.d)&&a.inside),'Every arc is a real shape inside the chart');
      assert.equal(await evaluate('document.querySelectorAll("#map .sb-arcs [tabindex=\'0\']").length'),1,'One arc is the tab stop');
      assert.equal(await evaluate('document.querySelector("#map .sb-arcs [tabindex=\'0\']").getAttribute("aria-label")'),'Big, 24.0 MB, 35%','It is the largest');
      assert.equal(await evaluate('document.querySelectorAll("#map .sb-arc:not([role=button])").length'),await evaluate('[...document.querySelectorAll("#map .sb-arc")].filter(g=>/Files in this folder|Smaller folders|smaller item/.test(g.getAttribute("aria-label"))).length'),'Only folders and files are buttons; the summary arcs are labelled images');
      assert.ok(await evaluate('document.querySelectorAll("#map .sb-labels text").length')>=2,'Arcs that are large enough carry their names');
      assert.match(burst.centre,/^[^,]+, 69\.0 MB$/,'The centre names the folder and its size');
      assert.equal(await evaluate('document.getElementById("sunburst-depth").querySelector("[aria-pressed=true]").dataset.depth'),'3','Three rings by default');
      assert.match(await evaluate('document.getElementById("map-note").textContent'),/arcs in 3 rings for 69\.0 MB/);
      await evaluate('document.getElementById("dismiss-notice").click();document.querySelector(".view-tabs").scrollIntoView({block:"start"});');
      await settle();await fs.writeFile(path.join(shots,'DriveScope-sunburst.png'),(await win.webContents.capturePage()).toPNG());
      // The depth control: one ring up to the most the tree has.
      for(const [depth,rings] of [[1,1],[2,2],[3,3],[4,3]]) {
        await evaluate(`(()=>{const b=document.querySelector('#sunburst-depth [data-depth="${depth}"]');b.focus();b.click();})()`);
        assert.equal(await evaluate(`Math.max(...[...document.querySelectorAll("#map .sb-arc")].map(g=>${ringOf}))`),rings,`Depth ${depth} draws ${rings} ring(s)`);
        assert.equal(await evaluate('document.querySelector("#sunburst-depth [aria-pressed=true]").dataset.depth'),String(depth));
        assert.equal(await evaluate('localStorage.getItem("drivescope.sunburstDepth")'),String(depth));
      }
      assert.equal(await evaluate('document.activeElement.dataset.depth'),'4','Focus stays on the control that was used');
      await evaluate('document.querySelector("#sunburst-depth [data-depth=\'2\']").click();');
      assert.equal(await evaluate('window.__explores'),2,'Changing the view and depth started no folder scan (the two before were the exact reviews)');
      // Clicking an arc opens that folder at once; the centre goes up; the breadcrumbs and summary follow.
      // Earlier checks detach the debugger, which drops the pinned motion preference; a CI runner then reports reduced motion.
      const emulateMotion=async value=>{if(!win.webContents.debugger.isAttached()) win.webContents.debugger.attach('1.3');await win.webContents.debugger.sendCommand('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value}]});};
      await emulateMotion('no-preference');
      assert.equal(await evaluate('(()=>{document.querySelector("#map .sb-arc[data-id=\'1\']").dispatchEvent(new MouseEvent("click",{bubbles:true}));return document.querySelector("#map .sb-arcs").hasAttribute("transform");})()'),true,'The chart grows in');
      assert.equal(await evaluate('state.tree.nodes[state.node].name'),'Media');
      assert.deepEqual((await arcsAt()).arcs.filter(a=>a.ring===1).map(a=>a.label.split(',')[0]),['Films','Music','Files in this folder']);
      assert.equal(await evaluate('document.activeElement.id'),'map','Focus moves to the map so the new location is announced');
      assert.match((await arcsAt()).centre,/^Up to .+\. Current folder Media, 24\.0 MB$/,'The centre names where it goes');
      assert.equal(await evaluate('[...document.querySelectorAll("#breadcrumbs button")].map(b=>b.textContent).join("|")'),mapRoot+'|Media');
      assert.equal(await evaluate('window.__explores'),2,'Opening an arc starts no folder scan');
      await evaluate('document.querySelector("#map .sb-centre").dispatchEvent(new MouseEvent("click",{bubbles:true}));');
      assert.equal(await evaluate('state.node'),0,'The centre goes up one level');
      assert.equal(await evaluate('document.querySelector("#map .sb-centre").getAttribute("role")'),'img','The scan root has nowhere to go up to');
      // Keyboard: the arrow keys walk the arcs, Enter opens, Escape goes up.
      const press=key=>evaluate(`document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{key:${JSON.stringify(key)},bubbles:true,cancelable:true}));document.activeElement.getAttribute('aria-label')`);
      await evaluate('document.querySelector("#map .sb-arcs [tabindex=\'0\']").focus();');
      assert.match(await evaluate('document.activeElement.getAttribute("aria-label")'),/^Big,/);
      assert.match(await press('ArrowRight'),/^Media,/);assert.match(await press('ArrowRight'),/^Games,/);assert.match(await press('ArrowLeft'),/^Media,/);
      assert.match(await press('ArrowDown'),/^Films,/,'Down goes to the largest folder inside');
      assert.match(await press('ArrowRight'),/^Music,/);
      assert.match(await press('ArrowUp'),/^Media,/,'Up goes back to the folder it is in');
      assert.match(await press('End'),/^Docs,/);assert.match(await press('Home'),/^Big,/);assert.match(await press('ArrowLeft'),/^Docs,/,'The ring wraps round');
      assert.equal(await evaluate('document.querySelectorAll("#map .sb-arcs [tabindex=\'0\']").length+":"+document.activeElement.getAttribute("tabindex")'),'1:0','The tab stop follows the focus');
      assert.match(await press('Home'),/^Big,/);await press('ArrowRight');
      assert.ok(await evaluate('document.querySelector("#map .sb-focus").getAttribute("d").length>10'),'The focused arc gets a visible outline');
      assert.equal(await evaluate('document.querySelector("#map .sb-centre-name").textContent'),'Media','The centre shows the focused arc');
      await evaluate('document.querySelector("#map svg").dispatchEvent(new PointerEvent("pointerover",{bubbles:true}));');
      assert.equal(await evaluate('document.querySelector("#map .sb-centre-name").textContent'),'Media','A pointer resting beside the arcs does not take that away');
      await press('Enter');assert.equal(await evaluate('state.tree.nodes[state.node].name'),'Media','Enter opens the folder');
      assert.equal(await evaluate('document.activeElement.id'),'map');
      await evaluate('document.querySelector("#map .sb-arcs [tabindex=\'0\']").focus();');await press('Escape');
      assert.equal(await evaluate('state.node'),0,'Escape goes up a level');
      // Reduced motion: no growing in, so nothing is left half-drawn.
      await emulateMotion('reduce');
      assert.equal(await evaluate('(()=>{document.querySelector("#map .sb-arc[data-id=\'1\']").dispatchEvent(new MouseEvent("click",{bubbles:true}));return document.querySelector("#map .sb-arcs").hasAttribute("transform");})()'),false,'With reduced motion the chart does not animate');
      await emulateMotion('no-preference');
      await evaluate('openNode(0);');await settle();
      assert.equal(await evaluate('document.querySelector("#map .sb-arcs").hasAttribute("transform")'),false,'The animation ends at the exact size');
      // Narrow windows and 200% zoom, at the most rings.
      await evaluate('document.querySelector("#sunburst-depth [data-depth=\'4\']").click();');
      win.setSize(780,760);await settle();
      assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),'The sunburst fits narrow windows');
      burst=await arcsAt();assert.ok(burst.arcs.length>=8&&burst.arcs.every(a=>a.inside),'The sunburst is redrawn inside the narrow box');
      await fs.writeFile(path.join(shots,'DriveScope-sunburst-narrow.png'),(await win.webContents.capturePage()).toPNG());
      win.webContents.setZoomFactor(2);await settle();assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),'The sunburst fits 200% zoom');
      assert.ok((await arcsAt()).arcs.every(a=>a.inside),'The sunburst stays inside the box at 200% zoom');win.webContents.setZoomFactor(1);
      win.setSize(1280,1000);await settle();
      await evaluate('document.getElementById("map-style-treemap").click();');
      assert.equal(await evaluate('document.querySelectorAll("#map svg").length+":"+(document.querySelectorAll("#map .tile").length>0)'),'0:true','Switching back draws the tiles');
      assert.equal(await evaluate('localStorage.getItem("drivescope.mapStyle")'),'treemap');
      await evaluate('document.querySelector("#sunburst-depth [data-depth=\'3\']").click();');
      // Narrow windows and large text keep the map inside the page.
      win.setSize(780,760);await settle();
      assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),'The map fits narrow windows');
      assert.ok((await tilesAt()).tiles.length>0,'The map is redrawn at the new size');
      win.webContents.setZoomFactor(2);await settle();assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),'The map fits 200% zoom');win.webContents.setZoomFactor(1);
      win.setSize(1280,1000);await settle();
      // A Quick scan has no tree, so the map says what it needs instead of showing something wrong.
      await evaluate(`state.tree=null;state.node=null;state.running=true;state.stats=null;window.driveScope.start({root:${JSON.stringify(mapRoot)},mode:'quick'});`);await waitFor('state.stats?.done===true && !state.running');
      assert.equal(await evaluate('state.tree'),null,'A Quick scan sends no tree');
      assert.equal(await evaluate('document.querySelectorAll("#map .tile").length'),0);
      assert.match(await evaluate('document.getElementById("map-note").textContent'),/Full scan/);
      await evaluate('document.getElementById("map-style-sunburst").click();');
      assert.equal(await evaluate('document.querySelectorAll("#map svg").length+":"+document.getElementById("sunburst-depth").hidden'),'0:true','Without a tree the sunburst draws nothing and offers no rings');
      assert.match(await evaluate('document.getElementById("map-note").textContent'),/Full scan/);
      await evaluate('document.getElementById("map-style-treemap").click();');
      // Starting a scan forgets the old tree at once (this one scans the small test drive and scope used above).
      await evaluate(`state.running=true;state.stats=null;window.driveScope.start({root:${JSON.stringify(mapRoot)},mode:'full'});`);await waitFor('state.stats?.done===true && !state.running');
      assert.notEqual(await evaluate('state.tree'),null);
      assert.equal(await evaluate('document.getElementById("scan").click();state.tree===null'),true,'Starting a scan clears the old tree');
      await waitFor('state.stats?.done===true && !state.running');
      await evaluate('view("files");');
    } finally {await fs.rm(mapRoot,{recursive:true,force:true});}
    // Scan history: the second scan of a folder is compared with the first, a scan of another folder is not, and
    // "Clear history" forgets them. Real scans, real history file; only the two-click confirmation is driven by clicks.
    // The block is bars first: the drive's used space (growth red, freed space green), one bar per folder, and the same
    // figures as text, tooltips and accessible names.
    const historyRoot=await fs.mkdtemp(path.join(os.homedir(),'DriveScope-history-'));
    try {
      const MiB=1024**2,historyFile=path.join(dataDir,'scan-history.json');
      await fs.rm(historyFile,{force:true});   // the verification profile persists between runs: start from the default (remembering on, nothing stored)
      const put=async(name,bytes)=>{const p=path.join(historyRoot,name);await fs.mkdir(path.dirname(p),{recursive:true});const fd=await fs.open(p,'w');await fd.truncate(bytes);await fd.close();};
      await put('Media/film.bin',20*MiB);await put('Games/pak.bin',30*MiB);await put('Docs/report.bin',12*MiB);
      await addTestDrive(historyRoot,[]);
      await setFree(historyRoot,960*MiB);   // Windows' figures for the fixture drive (1 GiB): 64 MiB used
      win.setSize(1280,1000);await settle();
      await evaluate(`state.detail=null;state.trail=[];view("files");choose({root:${JSON.stringify(historyRoot)},label:'Test drive',free:1024**3,total:2*1024**3});`);await waitFor('!state.operating');
      assert.equal(await evaluate('state.scope'),null,'A new drive starts with no scan folder');
      const texts=selector=>evaluate(`[...document.querySelectorAll(${JSON.stringify(selector)})].map(e=>e.textContent)`);
      const scanAgain=async()=>{await evaluate('document.getElementById("full").click();document.getElementById("scan").click();');await waitFor('state.stats?.done===true && !state.running');await waitFor('!document.getElementById("history").hidden');};
      // The bars wait until the block is on screen; bring it into view and let the motion finish.
      const seen=async()=>{await evaluate('document.getElementById("history").scrollIntoView();');await delay(150);await settle();};
      const capWidths=()=>evaluate('[...document.getElementById("cap-bar").children].map(i=>i.style.width)');
      await scanAgain();
      assert.equal(await evaluate('document.getElementById("since").children.length'),0,'The first scan has nothing to compare with');
      assert.equal(await evaluate('document.getElementById("since-folders").hidden'),true);
      assert.equal(await evaluate('document.getElementById("since-details").hidden'),true,'No Details row without a comparison');
      assert.equal(await evaluate('document.getElementById("since-headline").textContent'),'First Full scan on record');
      assert.match(await evaluate('document.getElementById("since-note").textContent'),/Scan this drive again later to see what changed/);
      assert.equal(await evaluate('document.getElementById("cap-bar").getAttribute("aria-label")'),'Used 64.0 MB of 1.0 GB','The first scan still shows how full the drive is');
      assert.equal((await texts('#past li')).length,1);
      assert.equal((await texts('#past .tag'))[0],'this scan');
      await seen();
      assert.deepEqual(await capWidths(),['6.25%','0%','0%'],'The drive bar is the used share of the drive');
      // Media grows by 15 MiB, Games shrinks by 20, Fresh appears (25), Docs stays: 62 MiB becomes 82. Windows reports 20 MiB more used.
      await put('Media/more.bin',15*MiB);await fs.truncate(path.join(historyRoot,'Games','pak.bin'),10*MiB);await put('Fresh/new.bin',25*MiB);
      await setFree(historyRoot,940*MiB);
      await scanAgain();await seen();
      assert.match(await evaluate('document.getElementById("since-headline").textContent'),/^\+20\.0 MB since /,'The headline is the growth of the used space, with the time of the last scan');
      assert.equal(await evaluate('document.getElementById("since-headline").className'),'up','Growth is red');
      assert.deepEqual(await capWidths(),['6.25%','1.95%','0%'],'The old fill stays, the growth is added after it');
      assert.equal(await evaluate('document.getElementById("cap-bar").getAttribute("aria-label")'),'Used 84.0 MB of 1.0 GB, 20.0 MB more than the last scan');
      assert.deepEqual(await texts('#cap-left, #cap-right'),['Used 84.0 MB of 1.0 GB','940.0 MB free']);
      assert.equal(await evaluate('document.getElementById("since-details").open'),false,'Details stay closed until asked for');
      const since=await texts('#since dt, #since dd');
      assert.deepEqual(since.slice(0,2),['Data found by the scan','+20.0 MB · now 82.0 MB'],'Total change since the first scan');
      assert.equal(since[2],'Files');assert.equal(since[3],'+2 · now 5');
      assert.ok(since.includes('Free space on the drive'),'Free space then and now is compared');
      assert.ok(since.includes('Used on the drive (Windows)'));
      const grew=await texts('#grew li'),shrank=await texts('#shrank li');
      const titleOf=(list,name)=>evaluate(`[...document.querySelectorAll(${JSON.stringify(list+' li')})].find(li=>li.firstChild.textContent===${JSON.stringify(name)})?.title`);
      assert.ok(grew.includes('Media+15.0 MB'),'Media grew by exactly 15 MB: '+grew.join(' | '));
      assert.match(await titleOf('#grew','Media'),/20\.0 MB → 35\.0 MB, grew by 15\.0 MB/,'The before and after sizes are in the tooltip');
      assert.ok(grew.includes('Fresh≥ +15.0 MB'),'A folder new to the list is a lower bound: '+grew.join(' | '));
      assert.match(await titleOf('#grew','Fresh'),/new among the largest folders.*grew by at least 15\.0 MB/);
      const bound=name=>evaluate(`[...document.querySelectorAll("#grew li")].find(li=>li.firstChild.textContent===${JSON.stringify(name)}).querySelector(".rb").classList.contains("bound")`);
      assert.equal(await bound('Fresh'),true,'A lower bound is drawn striped');
      assert.equal(await bound('Media'),false,'An exact change is drawn solid');
      assert.ok(shrank.includes('Games−20.0 MB'),'Games shrank by exactly 20 MB: '+shrank.join(' | '));
      assert.match(await titleOf('#shrank','Games'),/30\.0 MB → 10\.0 MB, shrank by 20\.0 MB/);
      assert.ok(!grew.concat(shrank).some(t=>t.startsWith('Docs')),'An unchanged folder is not listed');
      const mediaBar=`[...document.querySelectorAll("#grew li")].find(li=>li.firstChild.textContent==="Media").querySelector(".rb")`;
      assert.equal(await evaluate(`${mediaBar}.getAttribute("role")`),'img');
      assert.match(await evaluate(`${mediaBar}.getAttribute("aria-label")`),/^Media: 20\.0 MB → 35\.0 MB/,'A bar has an accessible name that carries the numbers');
      assert.equal(await evaluate('document.getElementById("more-changes").hidden'),true,'Three rows or fewer need no "Show more"');
      assert.match(await evaluate('document.getElementById("since-fine").textContent'),/Compared with the Full scan of the whole drive of .*≥ and ≤ mark a limit/);
      assert.equal((await texts('#past li')).length,2);
      assert.deepEqual(await texts('#past .tag'),['this scan']);
      assert.ok((await texts('#past li'))[0].includes('this scan')&&!(await texts('#past li'))[1].includes('this scan'));
      assert.equal(await evaluate('document.getElementById("clear-history").disabled'),false);
      await settle();await fs.writeFile(path.join(shots,'DriveScope-history.png'),(await win.webContents.capturePage()).toPNG());
      win.setSize(780,760);await settle();assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),'The history panel fits narrow windows');
      win.setSize(1280,1000);await settle();
      // Freed space is green and its own share, and the bar starts from the old fill.
      await fs.rm(path.join(historyRoot,'Fresh'),{recursive:true,force:true});await fs.rm(path.join(historyRoot,'Media','more.bin'));
      await setFree(historyRoot,1000*MiB);
      await scanAgain();await seen();
      assert.match(await evaluate('document.getElementById("since-headline").textContent'),/^−60\.0 MB since /);
      assert.equal(await evaluate('document.getElementById("since-headline").className'),'down','Freed space is green');
      assert.deepEqual(await capWidths(),['2.34%','0%','5.86%'],'What is left stays, the freed part is its own share');
      assert.match(await evaluate('document.getElementById("cap-bar").getAttribute("aria-label")'),/^Used 24\.0 MB of 1\.0 GB, 60\.0 MB less than the last scan$/);
      const shrank3=await texts('#shrank li');
      assert.ok(shrank3.includes('Media−15.0 MB')&&shrank3.some(t=>t.startsWith('Fresh≤ −')),'Shrinking folders, with the dropped one as a lower bound: '+shrank3.join(' | '));
      assert.match(await titleOf('#shrank','Fresh'),/no longer among the largest folders.*shrank by at least/);
      assert.equal((await texts('#past li')).length,3);
      // The bar starts from the old fill and flows to the new one while the block is on screen (here it recedes from 8.2% to 2.3%).
      const real=await evaluate(`window.driveScope.history(${JSON.stringify(historyRoot)})`);
      const samples=await evaluate(`(async()=>{renderHistory(${JSON.stringify(real)});document.getElementById('history').scrollIntoView();const out=[];for(let i=0;i<14;i++){out.push(parseFloat(document.getElementById('cap-bar').children[0].style.width));await new Promise(r=>requestAnimationFrame(()=>setTimeout(r,25)));}return out;})()`);
      assert.ok(Math.max(...samples)>5,'The bar starts near the old fill: '+samples.join(' '));
      await settle();assert.deepEqual(await capWidths(),['2.34%','0%','5.86%'],'and ends exactly on the new one');
      // Reduced motion: the final state at once, nothing left running.
      const emulate=async value=>{if(!win.webContents.debugger.isAttached()) win.webContents.debugger.attach('1.3');await win.webContents.debugger.sendCommand('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value}]});await delay(100);};
      await emulate('reduce');
      await evaluate(`renderHistory(${JSON.stringify(real)});document.getElementById('history').scrollIntoView();`);await delay(60);
      assert.deepEqual(await capWidths(),['2.34%','0%','5.86%'],'Reduced motion shows the final bar at once');
      assert.equal(await evaluate('driveMotion.active()'),0);
      assert.equal(await evaluate('getComputedStyle(document.querySelector("#shrank li")).animationName'),'none','Rows do not animate in with reduced motion');
      assert.match(await evaluate('document.querySelector("#shrank .rb .change").style.width'),/%$/);
      await emulate('no-preference');
      // Many rows: three show, the rest wait behind "Show more"; the first scan of its kind, bounds and partial folders are marked.
      const fake=(name,delta,extra={})=>({path:'C:\\Fake\\'+name,before:delta>0?10*MiB:100*MiB,after:delta>0?10*MiB+delta:100*MiB+delta,delta,status:delta>0?'grew':'shrank',partial:false,...extra});
      const synthetic={enabled:true,saved:true,saveError:'',previous:{at:1000,scope:'Z:\\',mode:'full',whole:true,bytes:10*MiB,total:1024*MiB,free:900*MiB,files:1},
        current:{at:864e5*3,scope:'Z:\\',mode:'full',whole:true,bytes:10*MiB,total:1024*MiB,free:800*MiB,files:1},
        comparison:{since:1000,now:864e5*3,bytes:0,files:0,allocated:null,used:100*MiB,free:-100*MiB,sameExclusions:false,
          growing:[1,2,3,4,5].map(i=>fake('Grow'+i,(60-i)*MiB,i===2?{partial:true}:i===3?{status:'new',before:null,atLeast:true}:{})),shrinking:[1,2,3,4].map(i=>fake('Shrink'+i,-(30-i)*MiB))},
        entries:[1,2,3,4,5,6].map(i=>({at:864e5*3-i*1000,scope:i===5?'Z:\\Media':'Z:\\',mode:i%2?'full':'quick',whole:i!==5,engine:'',files:1,bytes:(10+i)*MiB,total:1024*MiB,free:(900-i*10)*MiB}))};
      synthetic.entries.unshift({...synthetic.current,engine:''});
      await evaluate(`renderHistory(${JSON.stringify(synthetic)});document.getElementById("history").scrollIntoView();`);await delay(150);await settle();
      assert.equal((await texts('#grew li')).length,5);assert.equal(await evaluate('[...document.querySelectorAll("#grew li, #shrank li")].filter(li=>!li.hidden).length'),6,'Three rows per direction show at first');
      assert.equal(await evaluate('document.getElementById("more-changes").textContent'),'Show 3 more');
      assert.equal(await evaluate('document.getElementById("since-note").textContent'),'The excluded folders are not the same as in that scan, which can change the figures.','A different set of exclusions is said plainly');
      assert.equal(await evaluate('document.getElementById("since-headline").className'),'up');
      assert.equal(await evaluate('document.querySelectorAll("#grew .name.partial").length'),1,'A folder that was not fully read is marked');
      assert.match(await titleOf('#grew','Grow2'),/not fully read, so its size may be higher/);
      assert.equal(await evaluate('document.querySelectorAll("#grew .rb.bound").length'),1);
      await evaluate('document.getElementById("more-changes").click();');
      assert.equal(await evaluate('[...document.querySelectorAll("#grew li, #shrank li")].filter(li=>li.hidden).length'),0,'Show more reveals every row');
      assert.equal(await evaluate('document.getElementById("more-changes").textContent'),'Show fewer');assert.equal(await evaluate('document.getElementById("more-changes").getAttribute("aria-expanded")'),'true');
      assert.equal(await evaluate('[...document.querySelectorAll("#past li")].filter(li=>!li.hidden).length'),4,'Four earlier scans show at first');
      assert.equal(await evaluate('document.getElementById("more-past").textContent'),'Show all 7');
      await evaluate('document.getElementById("more-past").click();');assert.equal(await evaluate('[...document.querySelectorAll("#past li")].filter(li=>li.hidden).length'),0);
      assert.ok((await texts('#past .kind')).includes('Full · Media'),'A scan of a folder says which folder');
      await settle();await fs.writeFile(path.join(shots,'DriveScope-history-many.png'),(await win.webContents.capturePage()).toPNG());
      // A scan of another folder is only compared with scans of that folder.
      await evaluate(`state.running=true;state.stats=null;window.driveScope.start({root:${JSON.stringify(historyRoot)},scope:${JSON.stringify(path.join(historyRoot,'Media'))},mode:'full'});`);
      await waitFor('state.stats?.done===true && !state.running');await waitFor('!document.getElementById("history").hidden && document.querySelectorAll("#past li").length===4');
      assert.equal(await evaluate('document.getElementById("since-headline").textContent'),'First Full scan of Media on record','A scan of a folder is not compared with scans of the whole drive');
      assert.equal(await evaluate('document.getElementById("cap-bar").hidden'),true,'A folder has no drive bar before it has a comparison');
      assert.equal(await evaluate('document.getElementById("since").children.length'),0);
      // The history is on disk, per volume, and nothing but finished scans of this volume are in it.
      const stored=JSON.parse(await fs.readFile(historyFile,'utf8'));
      assert.equal(stored.volumes[historyRoot].entries.length,4);
      assert.ok(stored.volumes[historyRoot].entries.every(e=>e.top.length<=200&&e.at>0));
      assert.equal((await fs.readdir(path.dirname(historyFile))).filter(n=>n.startsWith('scan-history.json.')).length,0,'No temporary or damaged history files are left');
      // Clear history takes two clicks, then forgets this drive's history.
      await evaluate('document.getElementById("clear-history").click();');
      assert.equal(await evaluate('document.getElementById("clear-history").textContent'),'Click again to clear');
      assert.equal((await evaluate(`window.driveScope.history(${JSON.stringify(historyRoot)})`)).entries.length,4,'The first click does not delete anything');
      await evaluate('document.getElementById("clear-history").click();');await waitFor('document.getElementById("history").hidden');
      assert.equal((await evaluate(`window.driveScope.history(${JSON.stringify(historyRoot)})`)).entries.length,0);
      assert.equal(JSON.parse(await fs.readFile(historyFile,'utf8')).volumes[historyRoot],undefined,'Cleared history is gone from disk');
      assert.match(await evaluate('document.getElementById("notice-text").textContent'),/Scan history cleared for this drive \(4 scans\)/);
      assert.ok(await evaluate(`window.driveScope.history("Z:\\\\not-a-drive").then(()=>false,()=>true)`),'History is only available for known drives');
      await evaluate('document.getElementById("dismiss-notice").click();');
      // The choice not to remember scans is made in the scan settings, is kept on disk, and stops new scans being stored.
      const enabledNow=()=>evaluate('window.driveScope.historyEnabled()');
      assert.equal(await enabledNow(),true,'Remembering scans is on by default');
      assert.equal(await evaluate('document.getElementById("remember-scans").checked'),true);
      await evaluate('document.getElementById("remember-scans").click();');for(let i=0;i<40&&await enabledNow();i++) await delay(50);
      assert.equal(await enabledNow(),false,'Switching it off is stored');
      assert.equal(JSON.parse(await fs.readFile(historyFile,'utf8')).enabled,false);
      await evaluate('view("files");document.getElementById("full").click();document.getElementById("scan").click();');await waitFor('state.stats?.done===true && !state.running');
      const off=await evaluate(`window.driveScope.history(${JSON.stringify(historyRoot)})`);
      assert.equal(off.enabled,false);assert.equal(off.current,null,'A scan made while it is off is not remembered');assert.equal(off.entries.length,0);
      assert.equal(await evaluate('document.getElementById("history").hidden'),true,'With nothing remembered the history block stays away');
      await evaluate('document.getElementById("remember-scans").click();');for(let i=0;i<40&&!await enabledNow();i++) await delay(50);
      assert.equal(await enabledNow(),true);
      await scanAgain();
      assert.equal(await evaluate('document.getElementById("since-headline").textContent'),'First Full scan on record','After clearing, the next scan starts a new history');
      assert.equal((await texts('#past li')).length,1);
    } finally {await fs.rm(historyRoot,{recursive:true,force:true});await fs.rm(path.join(dataDir,'scan-history.json'),{force:true});}
    // Main-process cleanup checks run on disposable files outside protected AppData.
    const cleanupRoot=await fs.mkdtemp(path.join(os.homedir(),'DriveScope-verification-'));
    try {
      const cleanupFile=path.join(cleanupRoot,'example.bin');const fd=await fs.open(cleanupFile,'wx');await fd.truncate(212*1024**2);await fd.close();
      await addTestDrive(cleanupRoot,[]);
      await evaluate(`state.running=true;state.stats=null;window.driveScope.start({root:${JSON.stringify(cleanupRoot)},mode:'full'});`);await waitFor('state.stats?.done===true && !state.running');
      const chosen=JSON.stringify([cleanupFile]);
      await script({confirms:[false],recycle:'delete'});   // any recycle would be recorded (and would delete the file)
      const cancelled=await evaluate(`window.driveScope.trash(${chosen})`);assert.equal(cancelled.cancelled,true);assert.equal((await seen()).recycled.length,0);assert.ok((await fs.stat(cleanupFile)).isFile());
      assert.ok(await evaluate('window.driveScope.trash(["not-from-the-scan"]).then(()=>false,()=>true)'),'Unscanned cleanup paths rejected');
      await fs.appendFile(cleanupFile,'changed after scan');await script({confirms:[true],recycle:'delete'});
      const changed=await evaluate(`window.driveScope.trash(${chosen})`);assert.equal(changed.removed.length,0);assert.ok(changed.failed[0].error.includes('changed'));assert.equal((await seen()).recycled.length,0,'Changed files never reach Recycle Bin API');
      // Existing report must survive even after the native chooser returns its path.
      const report=path.join(cleanupRoot,'existing.csv');await fs.writeFile(report,'Original report');await script({saves:[report]});
      assert.ok(await evaluate(`window.driveScope.export({view:'files',paths:${chosen}}).then(()=>false,e=>e.message.includes('already exists'))`));
      assert.equal(await fs.readFile(report,'utf8'),'Original report');
    } finally {await fs.rm(cleanupRoot,{recursive:true,force:true});}
    // Row-level protection, the confirmation text and the result card, driven through the real interface. Only the native
    // confirmation dialog and shell.trashItem are simulated (the "recycle" deletes the file so the scan state stays honest).
    const cardRoot=await fs.mkdtemp(path.join(os.homedir(),'DriveScope-verification-'));
    const journalFile=path.join(dataDir,'cleanup-journal.jsonl');
    try {
      const big=async(...parts)=>{const p=path.join(cardRoot,...parts);await fs.mkdir(path.dirname(p),{recursive:true});const fd=await fs.open(p,'wx');await fd.truncate(212*1024**2);await fd.close();return p;};
      const plain=await big('Videos','plain.bin'),synced=await big('Synced','synced.bin'),aborted=await big('Videos','aborted.bin'),linked=await big('Videos','linked.bin'),repo=await big('code','.git','objects','pack.pack');
      await fs.link(linked,path.join(cardRoot,'Videos','linked-twin.bin'));
      await addTestDrive(cardRoot,[]);
      await evaluate(`view('files');state.running=true;state.stats=null;window.driveScope.start({root:${JSON.stringify(cardRoot)},mode:'full'});`);await waitFor('state.stats?.done===true && !state.running');
      const rows=await evaluate(`[...document.querySelectorAll('#files tr')].map(tr=>({name:tr.querySelector('.file-link').textContent,disabled:tr.querySelector('input').disabled,title:tr.querySelector('input').title,flags:[...tr.querySelectorAll('.link-flag,.cloud-flag')].map(f=>f.textContent)}))`);
      const row=name=>rows.find(r=>r.name===name);
      assert.equal(row('plain.bin').disabled,false,'An ordinary file can be selected');
      assert.equal(row('pack.pack').disabled,true,'A file inside a Git repository cannot be selected');assert.match(row('pack.pack').title,/Git repository/);assert.ok(row('pack.pack').flags.includes('Protected'));
      const names=rows.filter(r=>/^linked/.test(r.name));assert.ok(names.length>=1,'The hardlinked file is listed');
      for(const r of names) {assert.equal(r.disabled,true,'A hardlinked name cannot be selected');assert.match(r.title,/other names/);assert.ok(r.flags.some(f=>/2 links/.test(f)));}
      // "Select visible files" only takes what the cleanup step would accept.
      await evaluate('document.getElementById("select-page").click();');
      assert.deepEqual((await evaluate('[...state.selected]')).sort(),[plain,synced,aborted].sort(),'Select-all skips protected and hardlinked rows');
      await evaluate('document.getElementById("select-page").click();');assert.equal(await evaluate('state.selected.size'),0);
      // Move one ordinary file: the dialog shows its total size, and the card shows the result and where the log is.
      const pick=p=>evaluate(`document.querySelectorAll('#files tr').forEach(tr=>{const i=tr.querySelector('input');if(!i.disabled&&tr.querySelector('.file-path').textContent===${JSON.stringify(p)}&&!i.checked) i.click();});`);
      const lastDialog=async()=>(await seen()).confirms.at(-1);
      await script({confirms:[true],recycle:'delete'});
      await fs.rm(journalFile,{force:true});await invoke('test_env',{name:'OneDrive',value:null});
      await pick(plain);await evaluate('document.getElementById("trash").click();');await waitFor('!state.cleaning && !document.getElementById("cleanup-result").hidden');
      assert.deepEqual((await seen()).recycled,[plain]);let asked=await lastDialog();assert.match(asked.detail,/Total size: 212\.0 MB/);assert.ok(!/OneDrive/.test(asked.detail),'No OneDrive line for an ordinary folder');
      assert.equal(await evaluate('document.getElementById("cleanup-result-title").textContent'),'Moved 1 file to the Recycle Bin');
      const labels=await evaluate('[...document.querySelectorAll("#cleanup-figures dt")].map(d=>d.textContent)');
      assert.ok(labels.includes('Size moved') && labels.some(l=>l.startsWith('Free space on ')),'Free space before and after are shown');
      assert.match(await evaluate('document.getElementById("cleanup-result-note").textContent'),/does not free space by itself/);
      assert.equal(await evaluate('document.getElementById("show-log").hidden'),false);
      const lines=(await fs.readFile(journalFile,'utf8')).trim().split('\n').map(l=>JSON.parse(l));
      assert.deepEqual(lines.map(l=>l.type),['batch-start','file','batch-end','closed'],'The cleanup journal records the batch');
      assert.equal(lines[1].result,'moved');assert.equal(lines[1].path,plain);assert.ok(lines.every(l=>!Number.isNaN(Date.parse(l.at))));
      assert.ok(!(await evaluate('state.results.some(f=>f.path===' + JSON.stringify(plain) + ')')),'The moved file leaves the list');
      // A file in a OneDrive folder: the dialog warns that online copies go too.
      await invoke('test_env',{name:'OneDrive',value:path.join(cardRoot,'Synced')});await script({confirms:[true],recycle:'delete'});
      await pick(synced);await evaluate('document.getElementById("trash").click();');await waitFor('!state.cleaning');
      asked=await lastDialog();assert.match(asked.detail,/is in OneDrive: moving it to the Recycle Bin also removes it from OneDrive online/);
      await invoke('test_env',{name:'OneDrive',value:null});
      // Windows refusing to recycle: the card says so, in plain words, and that the file was left alone.
      await script({confirms:[true],recycle:'fail'});
      await pick(aborted);await evaluate('document.getElementById("trash").click();');await waitFor('!state.cleaning');
      assert.equal(await evaluate('document.getElementById("cleanup-result-title").textContent'),'Nothing was moved');
      const failure=await evaluate('document.querySelector("#cleanup-figures dd.warn").textContent');assert.match(failure,/would not move this file to the Recycle Bin/);assert.match(failure,/left where it is/);
      assert.ok((await fs.stat(aborted)).isFile(),'A refused recycle leaves the file in place');
      // The bin check warning, and the card going away again.
      await evaluate(`showCleanupResult({removed:['D:\\\\a.bin','D:\\\\b.bin'],failed:[],summary:{root:'D:\\\\',bytes:2097152,before:{free:50*2**30,bin:{bytes:0,items:4}},after:{free:50*2**30,bin:{bytes:0,items:4}},binCheck:'short',journal:'x',journalError:'disk full'}})`);
      assert.ok((await evaluate('document.querySelector("#cleanup-figures dd.warn").textContent')).includes('4 items'),'A Recycle Bin that did not grow is flagged');
      const warnNote=await evaluate('document.getElementById("cleanup-result-note").textContent');assert.match(warnNote,/fewer items than files were moved/);assert.match(warnNote,/cleanup log could not be written: disk full/);
      await evaluate('document.getElementById("dismiss-notice").click();document.getElementById("cleanup-result").scrollIntoView({block:"center"});');
      await settle();await fs.writeFile(path.join(shots,'DriveScope-cleanup-result.png'),(await win.webContents.capturePage()).toPNG());
      win.setSize(780,760);await settle();assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),'The result card fits narrow windows');
      await evaluate('document.getElementById("dismiss-result").click();');assert.equal(await evaluate('document.getElementById("cleanup-result").hidden'),true);
      assert.ok((await fs.stat(repo)).isFile() && (await fs.stat(linked)).isFile(),'Protected and hardlinked files were never touched');
    } finally {await fs.rm(cardRoot,{recursive:true,force:true});}
    // Space Explainer. A purpose-built tree: node_modules (3 MiB, with a nested 2 MiB node_modules inside that must not count
    // again), an npm cache under a profile-shaped AppData\Local, a Rust target next to its Cargo.toml, and a "target" with no
    // Cargo.toml that must not be called Rust build output. Copying and opening Windows pages are simulated.
    const explainRoot=await fs.mkdtemp(path.join(os.homedir(),'DriveScope-explain-'));
    await script({});
    await evaluate('window.__copied=[];navigator.clipboard.writeText=async text=>{window.__copied.push(text);};');
    const copied=()=>evaluate('window.__copied');
    try {
      const MiB=1024**2;
      for(const [name,bytes] of [['proj/node_modules/a.bin',3*MiB],['proj/node_modules/pkg/node_modules/b.bin',2*MiB],['proj/src/app.bin',2*MiB],['AppData/Local/npm-cache/c.bin',2*MiB],['rust/Cargo.toml',10],['rust/target/out.bin',2*MiB],['shop/target/x.bin',2*MiB]]) {
        const p=path.join(explainRoot,name);await fs.mkdir(path.dirname(p),{recursive:true});const fd=await fs.open(p,'w');await fd.truncate(bytes);await fd.close();
      }
      await addTestDrive(explainRoot,[]);
      win.setSize(1280,1000);await settle();
      await evaluate('state.detail=null;state.trail=[];state.explainOpen.clear();view("files");');
      await evaluate(`state.running=true;state.stats=null;state.explained=null;state.explainTags=null;window.driveScope.start({root:${JSON.stringify(explainRoot)},mode:'full'});`);await waitFor('state.stats?.done===true && !state.running');
      await waitFor('state.explained!==null');
      assert.deepEqual(await evaluate('state.explained.findings.map(g=>[g.id,g.count,g.total])'),[['node-modules',1,5*MiB],['npm-cache',1,2*MiB],['rust-target',1,2*MiB]],'Known places are found once each; the nested node_modules and the target without Cargo.toml are not listed');
      assert.equal(await evaluate('state.explained.tree'),true);
      assert.equal(await evaluate('document.getElementById("count-explained").textContent'),'3');
      await evaluate('document.getElementById("view-explained").click();');
      assert.equal(await evaluate('document.getElementById("explained-panel").hidden'),false);
      assert.equal(await evaluate('getComputedStyle(document.querySelector(".table-wrap")).display'),'none','The table gives way to the explanations');
      assert.equal(await evaluate('getComputedStyle(document.querySelector(".toolbar")).display'),'none');
      assert.equal(await evaluate('document.getElementById("export").disabled'),true,'Nothing to export from the Explained tab');
      const entries=await evaluate('[...document.querySelectorAll("#explained-list .finding")].map(d=>[d.dataset.id,d.querySelector(".finding-title").textContent,d.querySelector(".finding-badge").textContent,d.querySelector(".finding-size").textContent,d.open])');
      assert.deepEqual(entries,[['node-modules','JavaScript project packages','Safe to clear','5.0 MB',false],['npm-cache','npm download cache','Clear with its app','2.0 MB',false],['rust-target','Rust build files','Clear with its app','2.0 MB',false]]);
      assert.equal(await evaluate('document.getElementById("explained-note").textContent'),'Found 3 things using 9.0 MB. Click one to see how to free space.');
      // Expanding an entry shows the steps; Copy puts the catalog command on the clipboard (simulated) and nothing else.
      await evaluate('document.querySelector("#explained-list [data-id=npm-cache] summary").click();');
      assert.equal(await evaluate('document.querySelector("#explained-list [data-id=npm-cache]").open'),true);
      assert.equal(await evaluate('document.querySelector("#explained-list [data-id=npm-cache] code").textContent'),'npm cache clean --force');
      await evaluate('document.querySelector("#explained-list [data-id=npm-cache] .command button").click();');
      await waitFor('document.querySelector("#explained-list [data-id=npm-cache] .command button").textContent==="Copied"');
      assert.deepEqual(await copied(),['npm cache clean --force']);
      assert.equal(await evaluate('document.querySelector("#explained-list [data-id=npm-cache] .finding-where button").title'),path.join(explainRoot,'AppData','Local','npm-cache'),'One place is a single button');
      // The open entry stays open when the view redraws.
      await evaluate('renderFiles();');assert.equal(await evaluate('document.querySelector("#explained-list [data-id=npm-cache]").open'),true);
      // Only catalog commands and listed Windows pages cross the bridge.
      assert.ok(await evaluate('window.driveScope.copyStep("npm-cache",5).then(()=>false,()=>true)'),'A step without a command is refused');
      assert.ok(await evaluate('window.driveScope.copyStep("rm -rf",0).then(()=>false,()=>true)'),'An unknown entry is refused');
      assert.ok(await evaluate('window.driveScope.openTool("toString").then(()=>false,()=>true)'),'Only listed pages open');
      assert.ok(await evaluate('window.driveScope.openTool("https://example.com").then(()=>false,()=>true)'),'No URL from the interface opens');
      assert.equal(await evaluate('window.driveScope.openTool("disk-cleanup")'),true);
      assert.deepEqual((await seen()).launched,['run cleanmgr.exe']);
      assert.deepEqual(await copied(),['npm cache clean --force'],'Refused requests copied nothing');
      await settle();await fs.writeFile(path.join(shots,'DriveScope-explained.png'),(await win.webContents.capturePage()).toPNG());
      // The Folders tab tags the same places, and the tag opens their entry.
      await evaluate('view("folders");');await evaluate(`openNode(driveTree.lookup(state.tree,${JSON.stringify(path.join(explainRoot,'proj'))}));`);
      assert.deepEqual(await evaluate('[...document.querySelectorAll("#files tr")].map(r=>[r.querySelector(".file-link").textContent,!!r.querySelector(".explained-flag")])'),[['node_modules',true],['src',false]]);
      await evaluate('document.querySelector("#files .explained-flag").click();');
      assert.equal(await evaluate('state.view'),'explained');
      assert.equal(await evaluate('document.querySelector("#explained-list [data-id=node-modules]").open'),true,'The tag opens its entry');
      // Narrow windows and large text keep the entries inside the page.
      win.setSize(780,760);await settle();assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),'The Explained tab fits narrow windows');
      win.webContents.setZoomFactor(2);await settle();assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),'The Explained tab fits 200% zoom');win.webContents.setZoomFactor(1);
      win.setSize(1280,1000);await settle();
      // A Quick scan has no tree, so the tab says a Full scan may find more.
      await evaluate(`state.running=true;state.stats=null;state.explained=null;state.explainTags=null;window.driveScope.start({root:${JSON.stringify(explainRoot)},mode:'quick'});`);await waitFor('state.stats?.done===true && !state.running && state.explained!==null');
      assert.equal(await evaluate('state.explained.tree'),false);
      assert.match(await evaluate('document.getElementById("explained-note").textContent'),/Run a Full scan to find more\./);
      await evaluate('state.explainOpen.clear();view("files");');
    } finally {await fs.rm(explainRoot,{recursive:true,force:true});}
    console.log('UI verification passed: scan and browse workflows, filters, exports, accessibility, layouts, cancelled/denied cleanup, changed-file rejection, protected and hardlinked rows, cleanup result card and journal, folder tree drill-down and the treemap and sunburst maps, the Explained tab with simulated copy and Windows pages, scan history and comparison, and exclusive report creation. Native dialogs and recycle calls are simulated; scan traversal and file preservation checks are real.');
  } finally {await fs.rm(root,{recursive:true,force:true});}
}
main().catch(e => {console.error(e); process.exitCode = 1;});
