const $ = id => document.getElementById(id);
const views = ['files', 'folders', 'map', 'applications','drivers','explained'];
const state = {tree: null, node: null, bin: null, drives: [], drive: null, mode: 'quick', view: 'files', running: false, stopping: false, cleaning: false, results: [], folderResults: [], applications: [], selected: new Set(), page: 0, stats: null, appLoading: false, appError: '', unlocated: 0, minimum: {files: '209715201', folders: '10485760', map: '0', applications: '0',drivers:'0',explained:'0'}, explained: null, explainTags: null, explainOpen: new Set()};
Object.assign(state,{scope:null,exclusions:[],operating:false,browsing:false,detail:null,trail:[],drivers:[],unlocatedDrivers:0,sorts:{files:'size',folders:'size',map:'size',applications:'size',drivers:'size',explained:'size'}});
const PAGE = 60;
const plural = (n, one, many = one + 's') => `${n.toLocaleString()} ${n === 1 ? one : many}`;
// The map's style and ring count are per-viewer conveniences: remembered in this browser profile if it allows it, and the
// map works the same (treemap, 3 rings) when it does not.
const pref = {
  get(key, fallback) {try {return localStorage.getItem('drivescope.' + key) ?? fallback;} catch {return fallback;}},
  set(key, value) {try {localStorage.setItem('drivescope.' + key, value);} catch {}}
};
state.mapStyle = pref.get('mapStyle', 'treemap') === 'sunburst' ? 'sunburst' : 'treemap';
state.sunburstDepth = Math.min(driveSunburst.MAX_DEPTH, Math.max(1, Math.floor(Number(pref.get('sunburstDepth', 3))) || 3));
let mapDrawn = {style: null, node: null};
const inventoryView=()=>['applications','drivers'].includes(state.view);
const fileView = () => state.view === 'files' || !!state.detail;
const mapView = () => state.view === 'map';
const explainedView = () => state.view === 'explained';
// Folders tab showing one folder of the scan's folder tree (instantly, with no new scan) instead of the largest-folders list.
const treeMode = () => state.view === 'folders' && state.node !== null && !state.detail && !!state.tree;
const currentFiles = () => source().filter(f=>f.itemType === 'file');
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
const viewIndicator = driveMotion.indicator($('view-indicator'), document.querySelector('.view-tabs'), () => $('view-'+state.view));
const modeIndicator = driveMotion.indicator($('mode-indicator'), document.querySelector('.scan-options'), () => $(state.mode));
const contentSpring = new driveMotion.Spring([1,0], ([opacity,y]) => {$('results-body').style.opacity = opacity; $('results-body').style.transform = `translateY(${y}px)`;});
// Drive switching: a highlight that glides between cards, bars that ease to their values, and a quick fade-in of the panel.
const driveIndicator = Object.assign(document.createElement('span'), {className: 'drive-indicator'}); driveIndicator.setAttribute('aria-hidden', 'true');
const driveHighlight = driveMotion.stretch(driveIndicator, $('drives'), () => document.querySelector('#drives .drive.chosen'));
const summarySpring = new driveMotion.Spring([1], ([opacity]) => {for (const el of [document.querySelector('main > header > div'), document.querySelector('.metrics')]) el.style.opacity = opacity;});
const ringSpring = new driveMotion.Spring([0], ([used]) => {const c = 2 * Math.PI * 42; $('usage-arc').setAttribute('stroke-dasharray', `${used * c} ${c}`);}, .3);
let driveSignature = null;
// Fade the panel in over the freshly swapped content (never from empty, so nothing flashes or shifts).
function panelEnter() {
  if (reducedMotion.matches) {contentSpring.to([1,0], true); summarySpring.to([1], true); return;}
  contentSpring.value = [.5,6]; contentSpring.velocity = [0,0]; contentSpring.paint(contentSpring.value); contentSpring.to([1,0]);
  summarySpring.value = [.5]; summarySpring.velocity = [0]; summarySpring.paint(summarySpring.value); summarySpring.to([1]);
}
const noticeSpring = new driveMotion.Spring([1,0], ([opacity,y]) => {$('notice').style.opacity = opacity; $('notice').style.transform = `translateY(${y}px)`;});
const paths = {drive: 'M4 5h16v14H4zM4 14h16M8 17h1M12 17h4', file: 'M5 3h9l5 5v13H5zM14 3v6h5M8 13h8M8 17h6', folder: 'M3 7h7l2 2h9v11H3zM3 7V4h7l2 3', application: 'M4 4h16v16H4zM4 9h16M8 6.5h.1M11 6.5h.1', open: 'M3 7h7l2 2h9v11H3zM3 7V4h7l2 3'};
function icon(name, cls = '') {const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); svg.setAttribute('viewBox', '0 0 24 24'); svg.setAttribute('aria-hidden', 'true'); svg.setAttribute('class', cls); const p = document.createElementNS(svg.namespaceURI, 'path'); p.setAttribute('d', paths[name]); svg.append(p); return svg;}
function size(n) {if (!Number.isFinite(n)) return 'Unknown'; if (!n) return '0 B'; const units = ['B','KB','MB','GB','TB']; const i = Math.min(4, Math.floor(Math.log(n) / Math.log(1024))); return `${(n / 1024 ** i).toFixed(i < 2 ? 0 : 1)} ${units[i]}`;}
function notice(message) {const wasHidden = $('notice').hidden; $('notice-text').textContent = message; $('notice').hidden = false; if (wasHidden && !reducedMotion.matches) {noticeSpring.value = [.85,6]; noticeSpring.velocity = [0,0]; noticeSpring.paint(noticeSpring.value);} noticeSpring.to([1,0]);}
$('dismiss-notice').onclick = () => {$('notice').hidden = true;};
function drawDrives() {
  const box = $('drives'), signature = driveList.signature(state.drives), busy = state.running || state.cleaning || state.browsing || state.operating;
  // Keep the cards while the list is unchanged, so the highlight and the bars can animate instead of being rebuilt.
  if (signature !== driveSignature || !box.contains(driveIndicator)) {
    driveSignature = signature; box.replaceChildren(driveIndicator);
    for (const d of state.drives) {
      const b = document.createElement('button'); b.className = 'drive'; b.dataset.root = d.root;
      const top = document.createElement('div'); top.className = 'drive-top'; const title = document.createElement('span'); const strong = document.createElement('strong'); strong.textContent = d.root.slice(0,2); const label = document.createElement('span'); label.className = 'disk-label'; label.textContent = d.label; title.append(strong,label); top.append(icon('drive','disk-icon'),title);
      const cap = document.createElement('div'); cap.className = 'drive-capacity';
      const meter = document.createElement('progress'); meter.max = 1; meter.value = 0; meter.setAttribute('aria-label','Used capacity'); b.append(top,cap,meter);
      b.meter = new driveMotion.Spring([0], ([used]) => {meter.value = used;}, .3);
      b.onclick = () => choose(state.drives.find(x => x.root === d.root) || d); box.append(b);
    }
  }
  for (const d of state.drives) {
    const b = [...box.children].find(x => x.dataset?.root === d.root); if (!b) continue;
    const chosen = state.drive?.root === d.root;
    b.classList.toggle('chosen', chosen); b.disabled = busy; b.setAttribute('aria-pressed', String(chosen));
    b.querySelector('.drive-capacity').textContent = `${size(d.free)} free of ${size(d.total)}`; b.meter.to([driveList.usedFraction(d)]);
  }
  driveIndicator.hidden = driveList.selectedIndex(state.drives, state.drive) < 0; driveHighlight.update(false);
}
function capacity() {if (!state.drive) return; const d = state.drive; const used = Math.max(0,Math.min(1,(d.total-d.free)/d.total)); $('drive-crumb').textContent = `${d.label} (${d.root.slice(0,2)})`; $('free').textContent = size(d.free); $('free-note').textContent = `${size(d.total-d.free)} used of ${size(d.total)}`; $('used-percent').firstChild.nodeValue = `${Math.round(used*100)}%`; ringSpring.to([used]); $('usage-graphic').setAttribute('aria-label',`${Math.round(used*100)} percent of the selected drive used`);}
function choose(d) {
  if (state.running || state.cleaning || state.browsing || state.operating) return;
  const changed = state.drive?.root !== d.root; state.drive = d;
  if (changed) {state.results = []; state.folderResults = []; state.applications = [];state.drivers=[];state.unlocatedDrivers=0; state.stats = null; state.bin = null; state.tree = null; state.node = null; state.explained = null; state.explainTags = null; hideCleanupResult(); $('breakdown').hidden = true; hideHistory(); state.selected.clear(); state.page = 0; state.appError = ''; state.scope=null;state.detail=null;state.trail=[]; loadSettings(d.root); $('status').textContent = 'Ready to scan ' + d.root; $('elapsed').textContent = ''; renderStats(); loadApplications(d.root);}
  capacity(); drawDrives(); renderFiles(); if (changed) panelEnter();
}
async function loadApplications(root) {
  state.appLoading = true; renderFiles();
  try {const data = await window.driveScope.applications(root); if (state.drive?.root !== root || state.running || state.stats) return; state.applications = data.apps.sort((a,b) => (b.size ?? -1) - (a.size ?? -1)); state.drivers=data.drivers || [];state.unlocatedDrivers=data.unlocatedDrivers || 0;state.unlocated = data.unlocated; state.appError = '';}
  catch(e) {if (state.drive?.root === root) state.appError = 'Application inventory unavailable. ' + e.message;}
  finally {if (state.drive?.root === root) {state.appLoading = false; renderFiles();}}
}
async function loadDrives() {try {$('refresh').disabled = true; const previous = state.drive?.root; state.drives = await window.driveScope.drives(); if (!state.drives.length) {state.drive = null; $('drives').textContent = 'No local drives available.'; controls(); return;} choose(state.drives.find(d => d.root === previous) || state.drives[0]);} catch(e) {notice('Could not load drives: ' + e.message);} finally {controls();}}
function controls() {extraControls();const busy = state.running || state.cleaning || state.browsing || state.operating; $('pause').hidden = !state.running; $('pause').disabled = state.stopping; $('pause').textContent = state.paused ? 'Resume' : 'Pause'; $('pause').setAttribute('aria-pressed', String(Boolean(state.paused))); $('scan').disabled = !state.drive || state.cleaning || state.operating || state.stopping; $('scan').textContent = state.browsing ? (state.stopping ? 'Stopping…' : 'Stop folder scan') : state.running ? (state.stopping ? 'Stopping…' : 'Stop scan') : state.scope ? 'Scan folder' : 'Scan drive'; $('scan').classList.toggle('stop', state.running || state.browsing); $('quick').disabled = busy; $('full').disabled = busy; $('refresh').disabled = busy; $('trash').disabled = busy || !state.selected.size || !fileView(); $('select-page').disabled = busy || !filtered().length || !fileView(); for (const b of document.querySelectorAll('.drive')) b.disabled = busy;}
function scopeModeNote() {$('mode-note').textContent=state.mode==='quick' ? (state.scope ? 'Direct files and standard personal folders' : 'Personal folders and drive root') : (state.scope ? 'All accessible folders in this location' : 'All accessible folders on this drive');}
function mode(value) {state.mode = value; for (const m of ['quick','full']) {$(m).classList.toggle('selected',m === value); $(m).setAttribute('aria-pressed',String(m === value));} scopeModeNote(); modeIndicator.update();}
function view(value) {
  if(state.browsing || state.operating) return;
  if(state.detail && state.view===value) {leaveFolder();return;}
  if(state.detail) {state.detail=null;state.trail=[];$('minimum').value=state.minimum.folders;}
  if (state.view === value) return;
  state.minimum[state.view] = $('minimum').value; state.sorts[state.view]=$('sort').value;state.view = value;$('sort').value=state.sorts[value]; state.page = 0; state.selected.clear(); $('minimum').value = state.minimum[value]; $('search').value = ''; renderFiles();
  if (!contentSpring.active && !reducedMotion.matches) {contentSpring.value = [.94,4]; contentSpring.velocity = [0,0]; contentSpring.paint(contentSpring.value);}
  contentSpring.to([1,0]);
}
// One sentence for the note under the tabs when some listed applications are registry leftovers whose folder is gone.
const goneNote = () => {const n = source().filter(a => a.missing).length; return n ? ` ${n === 1 ? '1 entry points to a folder that no longer exists' : n.toLocaleString() + ' entries point to folders that no longer exist'} (marked Folder not found): Windows still lists ${n === 1 ? 'it' : 'them'}, and ${n === 1 ? 'its size is' : 'their sizes are'} what the installer recorded, not what is on disk.` : '';};
function source() {if(state.detail) return state.detail.children; if(treeMode()) return treeRows(); return state.view === 'files' ? state.results : state.view === 'folders' ? state.folderResults : state.view === 'map' || state.view === 'explained' ? [] : state.view==='drivers' ? state.drivers : state.applications;}
// The folder at state.node as rows: its subfolders in the tree, the largest files the scan kept for it, and two summary
// rows for the bytes that are in neither (its other files, and subfolders too small to list), so the rows add up to its size.
function treeRows() {
  const x = state.tree, node = x.nodes[state.node], rows = [];
  for (const c of node.children) {const k = x.nodes[c]; rows.push({path: k.path, name: k.name, size: k.size, files: k.files, kind: 'Folder', partial: k.partial, itemType: 'folder'});}
  const listed = nodeFiles(state.node);
  rows.push(...listed);
  const other = node.direct - listed.reduce((n, f) => n + (f.cloud ? 0 : f.size), 0);
  if (other > 0) rows.push({path: '', name: listed.length ? 'Other files in this folder' : 'Files in this folder', size: other, kind: 'Summary', itemType: 'summary', summary: 'files', note: 'Not listed one by one'});
  const small = driveTree.leftOut(x, state.node);
  if (small > 0) rows.push({path: '', name: 'Smaller folders', size: small, kind: 'Summary', itemType: 'summary', summary: 'folders', note: 'Too small to list one by one'});
  return rows;
}
// The scan's largest files (the ones it kept rows for) that sit directly in the tree folder `i`.
const nodeFiles = i => state.results.filter(f => driveTree.lookup(state.tree, dirOf(f.path)) === i);
const dirOf = p => {const i = p.lastIndexOf('\\'); return i <= 2 && /^[a-z]:/i.test(p) ? p.slice(0, i + 1) : p.slice(0, i);};
function filterConfig() {return {query:$('search').value,minimum:treeMode() ? 0 : Number($('minimum').value),kind:state.view==='files' ? $('kind').value : 'all',olderMonths:fileView() ? Number($('age').value) : 0,sort:$('sort').value};}
function filtered() {return driveFilters.filterRows(source(),filterConfig());}
async function reveal(p) {try {await window.driveScope.reveal(p);} catch(e) {notice('Could not open folder: ' + e.message);}}
function configureView() {
  for (const v of views) {const b = $('view-'+v); b.setAttribute('aria-selected', String(v === state.view)); b.tabIndex = v === state.view ? 0 : -1;}
  viewIndicator.update();
  $('count-drivers').textContent=state.drivers.length.toLocaleString();$('count-files').textContent = state.results.length.toLocaleString(); $('count-folders').textContent = state.folderResults.length.toLocaleString(); $('count-applications').textContent = state.applications.length.toLocaleString();
  $('results-note').hidden = (mapView() && !state.tree) || (explainedView() && !state.explained?.findings.length);
  $('results-body').setAttribute('aria-labelledby', 'view-'+state.view); $('results-table').classList.toggle('readonly',!fileView()); $('kind').hidden = state.view !== 'files'; $('trash').hidden = !fileView(); $('manage-apps').hidden = state.view !== 'applications';
  document.querySelector('.results-panel').classList.toggle('map-mode', mapView()); $('map-panel').hidden = !mapView();
  document.querySelector('.results-panel').classList.toggle('explained-mode', explainedView()); $('explained-panel').hidden = !explainedView(); $('count-explained').textContent = (state.explained?.findings.length || 0).toLocaleString();
  $('search').placeholder = 'Search ' + (state.detail ? 'folder contents' : state.view) + ' or paths'; $('type-heading').textContent = state.detail ? 'Type / contents' : state.view === 'files' ? 'Type' : state.view === 'folders' ? 'Contents' : 'Publisher';
  configureExtras(); const cap = state.stats?.limit || 2000;
  if(state.detail) {$('results-note').textContent=`Everything directly in this folder, including small files. Click a folder to open it, or a file name to show it in Explorer.${state.detail.childCount>state.detail.limit ? ` Showing the largest ${state.detail.limit.toLocaleString()} items.` : ''}${Number($('age').value) ? ' The date filter shows files only.' : ''}`; return;}
  if(treeMode()) {$('results-note').textContent='Subfolders and the largest files directly in this folder, from the scan. To see every file, with checkboxes, choose Review every file here.';return;}
  if(mapView()) {$('results-note').textContent=state.mapStyle==='sunburst' ? 'Each arc is a folder; a wider arc uses more space, and outer rings are deeper folders. Click an arc to open it, or the centre to go up.' : 'Each tile is a folder, sized by the space it uses. Click a tile to open it.';return;}
  if(explainedView()) {$('results-note').textContent='Familiar things that use space, and how to free it. DriveScope never deletes them for you.';return;}
  if(state.view==='drivers') {$('results-note').textContent=`Driver packages that Windows lists with a location on this drive. Sizes may overlap. DriveScope does not remove drivers.${state.unlocatedDrivers ? ` ${plural(state.unlocatedDrivers,'package')} without a location ${state.unlocatedDrivers===1 ? 'is' : 'are'} not listed.` : ''}${goneNote()}`;return;}
  $('results-note').textContent = state.view === 'files' ? `Click a file name to show it in Explorer. The modified date is not the last time a file was used.${state.stats?.largeCount > cap ? ` Showing the largest ${cap.toLocaleString()} files.` : ''}` : state.view === 'folders' ? `A folder's size includes its subfolders, so rows overlap.${state.stats?.folderCount > cap ? ` Showing the largest ${cap.toLocaleString()} folders.` : ''}` : `${state.appError || 'Estimated sizes come from Windows. A Full scan measures the install folders it can read. Shared folders may overlap.'}${state.unlocated ? ` ${plural(state.unlocated,'entry','entries')} without a drive location ${state.unlocated===1 ? 'is' : 'are'} not listed.` : ''}${goneNote()}`;
}
// A row can be ticked only if it is a file the cleanup step could accept: not cloud-only, hardlinked or protected.
const selectable = f => f.itemType === 'file' && !driveProtection.refusalReason(f);
function renderFiles() {
  configureView();
  if (mapView()) {renderMap(); selection(); controls(); return;}
  if (explainedView()) {renderExplained(); selection(); controls(); return;}
  const list = filtered(); state.page = Math.min(state.page,Math.max(0,Math.ceil(list.length/PAGE)-1)); const slice = list.slice(state.page*PAGE,(state.page+1)*PAGE); const fragment = document.createDocumentFragment();
  for (const f of slice) {
    const isFile=f.itemType==='file'; const isFolder=f.itemType==='folder'; const isSummary=f.itemType==='summary'; const tr = document.createElement('tr'); tr.className = 'type-'+f.kind.toLowerCase().replace(/[^a-z]/g,''); tr.classList.toggle('selected-row',fileView() && state.selected.has(f.path)); const checkCell = document.createElement('td'); const check = document.createElement('input'); check.type = 'checkbox'; check.checked = state.selected.has(f.path); const refusal = isFile ? driveProtection.refusalReason(f) : null; check.disabled = state.running || state.cleaning || state.browsing || state.operating || !fileView() || !isFile || Boolean(refusal); check.title = refusal || ''; check.setAttribute('aria-label','Select '+f.name); check.onchange = () => {check.checked ? state.selected.add(f.path) : state.selected.delete(f.path); tr.classList.toggle('selected-row',check.checked); selection();}; checkCell.append(check);
    const nameCell = document.createElement('td'); const content = document.createElement('div'); content.className = 'name-content'; const text = document.createElement('div'); const link = document.createElement('button'); link.className = 'file-link'; link.textContent = f.name; link.title = f.missing ? 'Folder not found: '+f.path+'. Windows still lists this entry, but its folder no longer exists.' : isSummary ? f.name+'. '+f.note+'. Use Review every file here for the full list.' : (isFolder ? 'Explore contents: ' : 'Open folder: ')+f.path; link.disabled=isSummary || Boolean(f.missing) || (isFolder && (state.running || state.browsing || state.operating)); link.onclick = () => isFolder ? openFolder(f.path) : reveal(f.path); const loc = document.createElement('span'); loc.className = 'file-path'; loc.textContent = f.path; loc.title = f.path; text.append(link,loc);
    if (f.missing) {const gone = document.createElement('small'); gone.className = 'modified-date'; const flag = document.createElement('span'); flag.className = 'missing-flag'; flag.textContent = 'Folder not found'; flag.title = 'Windows still lists this entry, but its folder no longer exists. Its size is what the installer recorded, not what is on disk.'; gone.append(flag); text.append(gone);} if(isFile && Number.isFinite(f.modified)) {const date=document.createElement('small');date.className='modified-date';date.textContent='Modified '+new Date(f.modified).toLocaleDateString();date.title=new Date(f.modified).toLocaleString();if(f.links>1) {const flag=document.createElement('span');flag.className='link-flag';flag.textContent=f.links+' links';flag.title='This file has '+f.links+' names. Its space is counted once, and recycling one name would free no space, so it cannot be recycled here.';date.append(flag);}const why=driveProtection.protectedReason(f.path);if(why) {const flag=document.createElement('span');flag.className='link-flag';flag.textContent='Protected';flag.title='Protected: '+why+'. It is listed for review but cannot be recycled here.';date.append(flag);}if(f.cloud) {const flag=document.createElement('span');flag.className='cloud-flag';flag.textContent='Cloud only';flag.title='Not stored on this PC. It is listed for review but not counted in on-disk totals, and it cannot be recycled here.';date.append(flag);}text.append(date);} {const tag=explainedTag(f); if(tag) (text.querySelector('.modified-date') || text).append(tag);} content.append(icon(isFile || f.summary==='files' ? 'file' : isFolder || f.summary==='folders' ? 'folder' : 'application','item-icon'),text); nameCell.append(content);
    const type = document.createElement('td'); type.className = 'kind-pill'; type.textContent = isSummary ? f.note : isFile ? f.kind : isFolder ? plural(f.files,'file') : f.publisher || f.kind;
    if (inventoryView() && f.version) {const version = document.createElement('small'); version.textContent = f.version; type.append(version);}
    const bytes = document.createElement('td'); bytes.className = 'file-size'; bytes.textContent = size(f.size);
    if (inventoryView() || f.partial) {const hint = document.createElement('small'); hint.textContent = inventoryView() ? (f.missing ? f.sizeSource.replace(/ · folder not found$/, '') : f.sizeSource) + (f.inferred ? ' · path guessed' : '') : 'Partial contents'; bytes.append(hint); if (f.missing) bytes.title = 'The size the installer recorded. The folder no longer exists.';}
    const openCell = document.createElement('td'); openCell.className = 'open-col'; const open = document.createElement('button'); open.className = 'folder-button'; open.title = 'Open folder'; open.setAttribute('aria-label','Open folder for '+f.name); open.append(icon('open')); open.onclick = () => reveal(f.path); if (f.missing) {open.disabled = true; open.title = 'This folder no longer exists'; open.setAttribute('aria-label', 'Folder not found for '+f.name);} if (!isSummary) openCell.append(open); tr.append(checkCell,nameCell,type,bytes,openCell); fragment.append(tr);
  }
  $('files').replaceChildren(fragment); $('empty').hidden = !!list.length; $('page-info').textContent = list.length ? `${state.page*PAGE+1}–${Math.min((state.page+1)*PAGE,list.length)} of ${list.length.toLocaleString()} ${state.detail ? 'items' : state.view}` : 'No results'; $('previous').disabled = state.page === 0; $('next').disabled = (state.page+1)*PAGE >= list.length; $('previous').hidden = $('next').hidden = list.length <= PAGE;
  if (!list.length) {const [title, text] = emptyText(); $('empty').querySelector('h2').textContent = title; $('empty').querySelector('p').textContent = text;}
  selection(); controls();
}
// What an empty list says: the reason it is empty, and what to do about it.
function emptyText() {
  if (inventoryView()) return state.appLoading ? ['Loading ' + state.view + '…', ''] : ['No ' + state.view + ' to show', state.appError || (source().length ? 'Clear the search or choose a lower size.' : 'Windows lists none on this drive.')];
  if (state.browsing) return ['Reviewing folder…', 'The list appears when the review finishes.'];
  if (state.running) return ['Scanning…', 'Results appear when the scan finishes.'];
  if (state.detail) return ['No matching items', 'The folder is empty, or nothing in it matches your filters.'];
  if (state.stats) return ['No matching ' + state.view, 'Clear the search or choose a lower size.' + (state.stats.mode === 'quick' ? ' A Full scan covers more folders.' : '')];
  return ['No scan results', 'Choose a scan mode, then scan the drive.'];
}
function selection() {
  const chosen = currentFiles().filter(f => state.selected.has(f.path));
  document.body.classList.toggle('has-selection',fileView() && chosen.length>0);
  document.querySelector('.cleanup').hidden = !fileView() && state.view !== 'applications';
  $('selected-count').textContent = fileView() ? chosen.length ? `${chosen.length.toLocaleString()} selected · ${size(chosen.reduce((n,f) => n+f.size,0))}` : 'No files selected' : 'Remove applications in Windows';
  $('cleanup-note').textContent = fileView() ? 'Selected files move to the Recycle Bin after you confirm.' : 'DriveScope does not uninstall anything.';
  const slice = filtered().slice(state.page*PAGE,(state.page+1)*PAGE).filter(selectable); const n = slice.filter(f => state.selected.has(f.path)).length; $('select-page').checked = slice.length > 0 && n === slice.length; $('select-page').indeterminate = n > 0 && n < slice.length; $('trash').disabled = state.running || state.cleaning || state.browsing || state.operating || !chosen.length || !fileView();
}
function renderStats() {const s = state.stats; $('large-bytes').textContent = s ? size(s.largeBytes) : '—'; $('large-count').textContent = s ? `${plural(s.largeCount,'file')} over 200 MB` : 'Files over 200 MB'; $('file-count').textContent = s ? s.files.toLocaleString() : '—'; $('folders').textContent = s ? `${plural(s.folders,'folder')} · ${size(s.bytes)}` : 'No scan yet';}
window.driveScope.progress(data => {
  if (data.error) {state.running = false; state.stopping = false; $('activity').hidden = true; $('status').textContent = 'Scan failed'; notice(data.error); drawDrives(); renderFiles(); return;}
  // A "light" tick carries only counters; keep the lists from the last full update so nothing blinks away.
  if (data.light) {state.stats = {...state.stats, ...data}; delete state.stats.light;}
  else {state.stats = data; if (data.tree) {state.tree = driveTree.expand(data.tree); state.node = null; delete data.tree;} state.results = data.results || []; state.folderResults = data.folderResults || []; state.applications = data.applications || [];state.drivers=data.drivers || [];state.unlocatedDrivers=data.unlocatedDrivers || 0; state.unlocated = data.unlocated || 0; state.appLoading = false; state.appError = data.inventoryError || '';}
  state.paused = Boolean(data.paused) && !data.done;
  renderStats();
  const seconds = Math.floor(data.elapsed/1000); $('elapsed').textContent = `${Math.floor(seconds/60)}m ${seconds%60}s`;
  if (data.done) {state.running = false; state.stopping = false; state.paused = false; $('activity').hidden = true; $('status').textContent = `${data.cancelled ? 'Stopped · partial results' : 'Scan complete'} · ${plural(data.skipped,'item')} could not be read · ${plural(data.links,'link')} skipped${data.containers ? ' · Windows\' container copy left out' : ''}${data.hardlinks ? ` · ${plural(data.hardlinks,'hardlink name')} counted once` : ''}`; drawDrives(); renderBreakdown(); if (!data.cancelled) {refreshBin(); refreshHistory();} refreshExplained();}
  else if (state.paused) {$('status').textContent = 'Paused · '+data.current; $('status').title = data.current; $('activity').classList.add('paused');}
  else {$('activity').classList.remove('paused'); $('status').textContent = 'Scanning '+data.current; $('status').title = data.current;}
  if (data.light) {controls(); return;}
  renderFiles();
});
function renderBreakdown() {
  const s = state.stats, box = $('breakdown');
  if (!s || !s.done || !state.drive) {box.hidden = true; return;}
  const r = driveBreakdown.reconcile(state.drive, s, state.bin);
  const shares = driveBreakdown.typeShares(s.extensions, s.bytes);
  box.hidden = !shares.length && !(r && r.eligible);
  $('reconcile-block').hidden = !(r && r.eligible);
  if (r && r.eligible) {
    const rows = [['Used on the drive (Windows)', size(r.used), ''], ['Files found by this scan', size(r.scanned), '']];
    if (r.allocated != null) rows.push(['Space those files occupy on disk', size(r.allocated), '']);
    rows.push([r.gap >= 0 ? 'Not explained by the scan' : 'Scan is larger than Windows reports', size(Math.abs(r.gap)), 'gap']);
    if (r.bin) rows.push(['In the Recycle Bin (Windows)', `${size(r.bin.bytes)} · ${r.bin.items.toLocaleString()} item${r.bin.items === 1 ? '' : 's'}`, '']);
    $('reconcile').replaceChildren(...rows.flatMap(([label, value, cls]) => {const dt = document.createElement('dt'); dt.textContent = label; const dd = document.createElement('dd'); dd.textContent = value; if (cls) dd.className = cls; return [dt, dd];}));
    const reasons = [...r.reasons]; if (r.bin) reasons.push('files in the Recycle Bin still use space until the bin is emptied in Windows'); if (r.cloudFiles) reasons.push(`${plural(r.cloudFiles,'cloud-only file')} (${size(r.cloudBytes)}) not stored on this PC and not counted`);
    $('reconcile-note').textContent = `The scan accounts for ${Math.round(r.share*100)}% of used space. The rest is usually system data (restore points, the page and hibernation files, Windows update files), files this account cannot read${r.allocated == null ? ', and the difference between file length and space allocated on disk' : ', and space rounded up to whole allocation units'}.`;
    $('reconcile-reasons').replaceChildren(...reasons.map(x => node('li', '', x[0].toUpperCase() + x.slice(1))));
  }
  $('types').replaceChildren(...shares.map(t => {
    const li = document.createElement('li'); if (t.rest) li.className = 'rest';
    const name = document.createElement('span'); name.className = 'ext'; name.textContent = t.ext; name.title = t.ext + (t.count ? ' · '+t.count.toLocaleString()+' files' : '');
    const bar = document.createElement('span'); bar.className = 'bar'; bar.setAttribute('role', 'presentation'); const fill = document.createElement('i'); fill.style.width = Math.max(1, Math.round(t.share*100))+'%'; bar.append(fill);
    const amount = document.createElement('span'); amount.className = 'amount'; amount.textContent = `${size(t.bytes)} · ${Math.round(t.share*100)}%`;
    li.append(name, bar, amount); return li;
  }));
  $('types-note').textContent = `By file extension, across every file the scan read, not only large files.${s.extensionCount > 50 ? ' The largest 50 of '+s.extensionCount.toLocaleString()+' extensions are tracked.' : ''}`;
}
// The Recycle Bin size shown in "Where the space went". It is a courtesy figure: if Windows cannot say, the row is just absent.
async function refreshBin() {
  const root = state.drive?.root, stats = state.stats;
  if (!root || !stats?.done) return;
  try {
    const bin = await window.driveScope.binInfo(root);
    if (state.drive?.root !== root || state.stats !== stats) return;
    state.bin = bin; renderBreakdown();
  } catch {}
}
// "Since the last scan" and the list of earlier scans. The summaries are made and kept by the main process.
// The block is mostly bars: the change in the drive's used space (growth red, freed space green and hatched), and for each
// folder the share of it that grew or went away. Every figure is also text, and the details sit in tooltips and a Details row.
let historyView = {expandedChanges: false, expandedPast: false}, viewWatch = null, capSpring = null;
function hideHistory() {viewWatch?.disconnect(); viewWatch = null; $('history').hidden = true; resetClearHistory();}
const when = at => new Date(at).toLocaleString(undefined, {dateStyle: 'medium', timeStyle: 'short'});
const shortWhen = at => {const d = new Date(at); return d.toLocaleString(undefined, d.getFullYear() === new Date().getFullYear() ? {month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit'} : {dateStyle: 'medium', timeStyle: 'short'});};
const signed = n => n > 0 ? '+' + size(n) : n < 0 ? '−' + size(-n) : 'no change';
const signedCount = n => n > 0 ? '+' + n.toLocaleString() : n < 0 ? '−' + (-n).toLocaleString() : 'no change';
const baseName = p => p.slice(Math.max(p.lastIndexOf('\\'), p.lastIndexOf('/')) + 1) || p;
const scanKind = e => `${e.mode === 'full' ? 'Full' : 'Quick'} scan of ${e.whole ? 'the whole drive' : e.scope}`;
const percent = v => Math.round(Math.max(0, v) * 10000) / 100 + '%';
const part = (cls, share) => {const i = document.createElement('i'); i.className = cls; i.dataset.share = String(share); i.style.width = '0%'; return i;};
const node = (tag, cls, content) => {const e = document.createElement(tag); e.className = cls; e.textContent = content; return e;};
// Bars start empty (or at the old fill) and grow once the block is on screen. Reduced motion shows the final state at once.
function whenSeen(box, play) {
  viewWatch?.disconnect(); viewWatch = null;
  if (matchMedia('(prefers-reduced-motion: reduce)').matches || !('IntersectionObserver' in window)) {play(); return;}
  viewWatch = new IntersectionObserver(entries => {if (entries.some(e => e.isIntersecting)) {viewWatch.disconnect(); viewWatch = null; play();}}, {threshold: .15});
  viewWatch.observe(box);
}
function paintCap([kept, added, freed]) {const bar = $('cap-bar'); bar.children[0].style.width = percent(kept); bar.children[1].style.width = percent(added); bar.children[2].style.width = percent(freed);}
function playCapBar(shares, from) {
  capSpring ||= new driveMotion.Spring([0, 0, 0], paintCap, .55);
  capSpring.to([from, 0, 0], true);   // start at the old fill ...
  capSpring.to(shares);                // ... and flow to the new one
}
function playRows(list) {
  [...list.children].forEach((li, i) => li.style.setProperty('--d', Math.min(i, 5) * 60 + 'ms'));
  requestAnimationFrame(() => requestAnimationFrame(() => {for (const i of list.querySelectorAll('i[data-share]')) i.style.width = percent(Number(i.dataset.share));}));
}
function changeItem(r, index) {
  const li = document.createElement('li'), bar = historyBars.rowBar(r), label = historyBars.describeRow(r, size);
  li.className = bar.kind; li.title = label; li.dataset.extra = String(index >= historyBars.SHOWN);
  const track = document.createElement('span'); track.className = 'rb' + (bar.bound ? ' bound' : ''); track.setAttribute('role', 'img'); track.setAttribute('aria-label', label);
  track.append(part('keep', bar.keep), part('change', bar.change));
  li.append(node('span', 'name' + (r.partial ? ' partial' : ''), baseName(r.path)), track, node('span', 'amount', historyBars.amount(r.delta, size, bar.bound)));
  return li;
}
function pastItem(e, current) {
  const li = document.createElement('li'), used = historyBars.usedShare(e);
  li.title = `${scanKind(e)} · ${when(e.at)} · ${size(e.bytes)} scanned` + (Number.isFinite(e.free) ? ` · ${size(e.free)} free of ${size(e.total)}` : '');
  li.append(node('span', 'when', shortWhen(e.at)));
  if (current && e.at === current.at) li.append(node('span', 'tag', 'this scan'));
  li.append(node('span', 'kind', (e.mode === 'full' ? 'Full' : 'Quick') + (e.whole ? '' : ' · ' + baseName(e.scope))), node('span', 'amount', size(e.bytes) + (Number.isFinite(e.free) ? ' · ' + size(e.free) + ' free' : '')));
  if (used != null) {const track = document.createElement('span'); track.className = 'mini'; track.setAttribute('role', 'img'); track.setAttribute('aria-label', `Drive ${Math.round(used * 100)}% used then`); track.append(part('fill', used)); li.append(track);}
  return li;
}
const PAST_SHOWN = 4;
function applyExpansion() {
  const extra = [...$('grew').children, ...$('shrank').children].filter(li => li.dataset.extra === 'true');
  for (const li of extra) li.hidden = !historyView.expandedChanges;
  const more = $('more-changes'); more.hidden = !extra.length; more.setAttribute('aria-expanded', String(historyView.expandedChanges));
  more.textContent = historyView.expandedChanges ? 'Show fewer' : `Show ${extra.length} more`;
  const past = [...$('past').children].slice(PAST_SHOWN);
  for (const li of past) li.hidden = !historyView.expandedPast;
  const morePast = $('more-past'); morePast.hidden = !past.length; morePast.setAttribute('aria-expanded', String(historyView.expandedPast));
  morePast.textContent = historyView.expandedPast ? 'Show fewer' : `Show all ${past.length + PAST_SHOWN}`;
}
function renderHistory(h) {
  const box = $('history'), c = h.comparison, now = h.current;
  if (!now && !h.entries.length) {hideHistory(); return;}
  box.hidden = false; historyView = {expandedChanges: false, expandedPast: false};
  $('since-block').hidden = !now;
  const players = [];
  if (now) {
    const bar = c ? historyBars.capacityBar(h.previous, now, c) : null, head = $('since-headline'), notes = [];
    let shares = null, from = 0, used = null;
    if (bar) {
      const since = historyBars.sinceLabel(c.since, c.now);
      head.textContent = bar.delta ? `${historyBars.amount(bar.delta, size)} ${since}` : `No change ${since}`;
      head.className = bar.delta > 0 ? 'up' : bar.delta < 0 ? 'down' : '';
      shares = [bar.kept, bar.added, bar.freed]; from = bar.from;
      $('cap-left').textContent = bar.basis === 'drive' ? `Used ${size(bar.used)} of ${size(bar.total)}` : `${size(bar.used)} found`;
      $('cap-right').textContent = bar.basis === 'drive' ? `${size(bar.free)} free` : '';
      $('cap-bar').setAttribute('aria-label', historyBars.describeBar(bar, size));
    } else {
      // The first scan of this kind: nothing to compare, but a whole drive still shows how full it is.
      head.textContent = `First ${now.mode === 'full' ? 'Full' : 'Quick'} scan${now.whole ? '' : ' of ' + baseName(now.scope)} on record`; head.className = '';
      used = historyBars.usedShare(now);
      if (now.whole && used != null) {
        shares = [used, 0, 0];
        $('cap-left').textContent = `Used ${size(now.total - now.free)} of ${size(now.total)}`; $('cap-right').textContent = `${size(now.free)} free`;
        $('cap-bar').setAttribute('aria-label', `Used ${size(now.total - now.free)} of ${size(now.total)}`);
      }
      notes.push(`Scan ${now.whole ? 'this drive' : 'it'} again later to see what changed.`);
    }
    $('cap-bar').hidden = !shares; $('cap-legend').hidden = !shares;
    const rows = [];
    if (c) {
      rows.push(['Data found by the scan', `${signed(c.bytes)} · now ${size(now.bytes)}`], ['Files', `${signedCount(c.files)} · now ${now.files.toLocaleString()}`]);
      if (c.allocated != null) rows.push(['Space those files occupy on disk', signed(c.allocated)]);
      if (c.used != null) rows.push(['Used on the drive (Windows)', signed(c.used)]);
      if (c.free != null) rows.push(['Free space on the drive', `${signed(c.free)} · now ${size(now.free)}`]);
    }
    $('since').replaceChildren(...rows.flatMap(([label, value]) => [node('dt', '', label), node('dd', '', value)]));
    $('since-details').hidden = !c; $('since-details').open = false;
    $('since-fine').textContent = c ? `Compared with the ${scanKind(h.previous)} of ${when(c.since)}. Folder changes cover the 200 largest folders of each scan, and nested folders overlap. ≥ and ≤ mark a limit: that folder is among the largest in only one of the two scans, so it changed by at least that much. Dotted names were not fully read.` : '';
    $('since-folders').hidden = !c || !(c.growing.length || c.shrinking.length);
    $('grew-block').hidden = !c || !c.growing.length; $('shrank-block').hidden = !c || !c.shrinking.length;
    $('grew').replaceChildren(...(c ? c.growing : []).map(changeItem)); $('shrank').replaceChildren(...(c ? c.shrinking : []).map(changeItem));
    if (c && !c.growing.length && !c.shrinking.length) notes.push('No folder among the largest changed in size.');
    if (c && !c.sameExclusions) notes.push('The excluded folders are not the same as in that scan, which can change the figures.');
    if (!h.saved) notes.push(`This scan could not be added to the history${h.saveError ? ' (' + h.saveError + ')' : ''}, so the next scan cannot be compared with it.`);
    $('since-note').textContent = notes.join(' '); $('since-note').hidden = !notes.length;
    if (shares) {capSpring?.to([0, 0, 0], true); players.push(() => playCapBar(shares, from));}
    players.push(() => {playRows($('grew')); playRows($('shrank'));});
  }
  $('past').replaceChildren(...h.entries.map(e => pastItem(e, now)));
  players.push(() => playRows($('past')));
  applyExpansion();
  $('remember-scans').checked = h.enabled !== false;
  const pastNote = `${plural(h.entries.length,'scan')} kept on this PC with folder names, up to 20.${h.enabled === false ? ' New scans are not being remembered (see Scan scope & exclusions).' : ''}`;
  $('past-note').textContent = pastNote; $('past-note').dataset.text = pastNote; resetClearHistory();
  $('clear-history').disabled = !h.entries.length;
  whenSeen(box, () => players.forEach(play => play()));
}
$('more-changes').onclick = () => {historyView.expandedChanges = !historyView.expandedChanges; applyExpansion(); if (historyView.expandedChanges) {playRows($('grew')); playRows($('shrank'));}};
$('more-past').onclick = () => {historyView.expandedPast = !historyView.expandedPast; applyExpansion(); if (historyView.expandedPast) playRows($('past'));};
async function refreshHistory() {
  const root = state.drive?.root, stats = state.stats;
  if (!root || !stats?.done || stats.cancelled) return;
  try {
    const h = await window.driveScope.history(root);
    if (state.drive?.root !== root || state.stats !== stats) return;
    renderHistory(h);
  } catch {}
}
// Remembering finished scans is on unless switched off here, before or after any scan. Turning it off keeps what is already stored.
window.driveScope.historyEnabled().then(on => {$('remember-scans').checked = on;}).catch(() => {});
$('remember-scans').onchange = async () => {
  const box = $('remember-scans'), wanted = box.checked;
  try {box.checked = await window.driveScope.setHistoryEnabled(wanted);}
  catch(e) {box.checked = !wanted; notice('Could not change this setting: ' + e.message);}
};
// Clearing asks twice (the second click within a few seconds) instead of opening a dialog.
let clearTimer = null;
function resetClearHistory() {clearTimeout(clearTimer); clearTimer = null; const b = $('clear-history'); b.textContent = 'Clear history'; delete b.dataset.confirm;}
$('clear-history').onclick = async () => {
  const b = $('clear-history'), root = state.drive?.root; if (!root) return;
  if (!b.dataset.confirm) {
    b.dataset.confirm = '1'; b.textContent = 'Click again to clear';
    $('past-note').textContent = 'Click again to remove these summaries from this PC. This cannot be undone.';
    clearTimer = setTimeout(() => {resetClearHistory(); $('past-note').textContent = $('past-note').dataset.text || '';}, 5000); return;
  }
  resetClearHistory();
  try {const {removed} = await window.driveScope.clearHistory(root); if (state.drive?.root === root) {hideHistory(); notice(`Scan history cleared for this drive (${removed.toLocaleString()} scan${removed === 1 ? '' : 's'}).`);}}
  catch(e) {notice('Could not clear scan history: ' + e.message);}
};
function hideCleanupResult() {$('cleanup-result').hidden = true;}
// What a cleanup did, in figures: files moved, free space and Recycle Bin size before and after, and anything left behind.
function showCleanupResult(result) {
  const s = result.summary || {}, moved = result.removed.length, rows = [];
  $('cleanup-result-title').textContent = moved ? `Moved ${moved.toLocaleString()} file${moved === 1 ? '' : 's'} to the Recycle Bin` : 'Nothing was moved';
  if (moved) rows.push(['Size moved', size(s.bytes), '']);
  if (Number.isFinite(s.before?.free) && Number.isFinite(s.after?.free)) rows.push([`Free space on ${s.root}`, `${size(s.before.free)} → ${size(s.after.free)}`, '']);
  if (s.before?.bin && s.after?.bin) rows.push(['Recycle Bin', `${size(s.before.bin.bytes)} → ${size(s.after.bin.bytes)} · ${s.after.bin.items.toLocaleString()} item${s.after.bin.items === 1 ? '' : 's'}`, s.binCheck === 'short' ? 'warn' : '']);
  for (const f of result.failed.slice(0, 5)) rows.push([f.path.split('\\').pop(), f.error, 'warn']);
  if (result.failed.length > 5) rows.push(['…', `${(result.failed.length - 5).toLocaleString()} more were not moved`, 'warn']);
  $('cleanup-figures').replaceChildren(...rows.flatMap(([label, value, cls]) => {const dt = document.createElement('dt'); dt.textContent = label; const dd = document.createElement('dd'); dd.textContent = value; if (cls) dd.className = cls; return [dt, dd];}));
  const notes = [];
  if (moved) notes.push('Moving files to the Recycle Bin does not free space by itself: the space comes back when you empty the bin in Windows.');
  if (s.binCheck === 'short') notes.push('The Recycle Bin grew by fewer items than files were moved, so some may not have gone there. Open the Recycle Bin and check.');
  if (moved) notes.push('Scan again to refresh folder sizes.');
  if (s.journalError) notes.push(`The cleanup log could not be written: ${s.journalError}`);
  $('cleanup-result-note').textContent = notes.join(' ');
  $('show-log').hidden = !s.journal;
  $('cleanup-result').hidden = false;
}
$('open-bin').onclick = async () => {try {await window.driveScope.openRecycleBin();} catch(e) {notice('Could not open the Recycle Bin: ' + e.message);}};
$('show-log').onclick = async () => {try {await window.driveScope.showCleanupLog();} catch(e) {notice(e.message);}};
$('dismiss-result').onclick = hideCleanupResult;
$('scan').onclick = async () => {
  if (state.running || state.browsing) {state.stopping = true; controls(); try {await window.driveScope.cancel();} catch(e) {notice(e.message); state.stopping = false; controls();} return;}
  if (!state.drive) return; state.detail=null;state.trail=[];state.running = true; state.stopping = false; state.paused = false; state.stats = null; state.bin = null; state.tree = null; state.node = null; state.explained = null; state.explainTags = null; hideCleanupResult(); state.results = []; state.folderResults = []; state.selected.clear(); state.page = 0; $('breakdown').hidden = true; hideHistory(); $('elapsed').textContent = ''; $('activity').classList.remove('paused'); $('activity').hidden = false; $('status').textContent = `Starting ${state.mode} scan…`; renderStats(); renderFiles(); drawDrives();
  try {await window.driveScope.start({root:state.drive.root,scope:state.scope || state.drive.root,mode:state.mode});} catch(e) {state.running = false; $('activity').hidden = true; notice(e.message); drawDrives(); renderFiles();}
};
$('pause').onclick = async () => {
  const next = !state.paused; $('pause').disabled = true;
  try {await window.driveScope.pause(next); state.paused = next; if (next) {$('status').textContent = 'Pausing…';}}
  catch(e) {notice(e.message);}
  finally {controls();}
};
$('quick').onclick = () => mode('quick'); $('full').onclick = () => mode('full'); $('refresh').onclick = loadDrives;
for (const v of views) {$('view-'+v).onclick = () => view(v); $('view-'+v).onkeydown = e => {let i = views.indexOf(v); if (e.key === 'ArrowRight') i = (i+1)%views.length; else if(e.key === 'ArrowLeft') i = (i+views.length-1)%views.length; else if(e.key === 'Home') i = 0; else if(e.key === 'End') i = views.length-1; else return; e.preventDefault(); view(views[i]); $('view-'+views[i]).focus();};}
for (const id of ['search','kind','minimum','age','sort']) $(id).addEventListener(id === 'search' ? 'input' : 'change', () => {state.page = 0; renderFiles();});
$('previous').onclick = () => {state.page--; renderFiles();}; $('next').onclick = () => {state.page++; renderFiles();};
$('select-page').onchange = () => {for (const f of filtered().slice(state.page*PAGE,(state.page+1)*PAGE).filter(selectable)) {$('select-page').checked ? state.selected.add(f.path) : state.selected.delete(f.path);} renderFiles();};
$('manage-apps').onclick = async () => {try {await window.driveScope.manageApps();} catch(e) {notice(e.message);}};
$('trash').onclick = async () => {
  state.cleaning = true; renderFiles();
  try {
    const result = await window.driveScope.trash([...state.selected]);
    if (!result.cancelled) {
      const removed = new Set(result.removed); const removedFiles = state.results.filter(f => removed.has(f.path)); state.results = state.results.filter(f => !removed.has(f.path)); for (const p of removed) state.selected.delete(p);
      if(state.detail) {state.detail.children=state.detail.children.filter(f=>!removed.has(f.path)).map(f=>f.itemType==='folder' ? {...f,partial:true} : f);state.detail.cancelled=true;}
      if (state.stats) {state.stats.largeBytes -= removedFiles.reduce((n,f)=>n+f.size,0); state.stats.largeCount -= removedFiles.length; renderStats();}
      // Recycle Bin keeps the bytes on the drive; preserve measured sizes as historical scan data.
      if (removed.size) {state.folderResults = state.folderResults.map(f => ({...f, partial:true})); if (state.tree) for (const n of state.tree.nodes) n.partial = true; state.applications = state.applications.map(a => a.sizeSource === 'Scanned folder' ? {...a,sizeSource:'Previous scan'} : a);}
      showCleanupResult(result); refreshExplained();
      if (result.summary?.after?.bin) {state.bin = result.summary.after.bin; renderBreakdown();}
      state.drives = await window.driveScope.drives(); state.drive = state.drives.find(d=>d.root === state.drive.root) || state.drive; capacity();
    }
  } catch(e) {notice(e.message);} finally {state.cleaning = false; drawDrives(); renderFiles();}
};
function extraControls() {
  const busy=state.running || state.cleaning || state.browsing || state.operating;
  for(const id of ['choose-folder','reset-scope','add-exclusion']) $(id).disabled=busy || !state.drive;
  for(const b of document.querySelectorAll('#exclusion-list button,#breadcrumbs button')) b.disabled=busy;
  for(const v of views) $('view-'+v).disabled=state.browsing || state.operating;
  $('export').textContent=state.selected.size ? 'Export selected CSV' : 'Export view CSV';
  $('browse-scope').hidden=state.view!=='folders' || !!state.detail || treeMode() || !state.stats;
  $('review-folder').disabled=busy;
  $('browse-scope').disabled=busy;
  $('export').disabled=busy || (!filtered().length && !state.selected.size) || !(state.stats || state.detail) || treeMode() || mapView() || explainedView();
  $('minimum').disabled=treeMode();
  // Nothing to export from this view: no button, rather than a dead one.
  $('export').hidden=!(state.stats?.done || state.detail) || treeMode() || mapView() || explainedView();
}
function configureExtras() {
  $('age-control').hidden=!fileView();
  for(const option of $('sort').options) {option.disabled=false;option.hidden=option.value.startsWith('modified-') && !fileView();}
  if(!fileView() && $('sort').value.startsWith('modified-')) $('sort').value=state.sorts[state.view]?.startsWith('modified-') ? 'size' : state.sorts[state.view] || 'size';
  $('size-heading').textContent=$('sort').value==='size' ? 'Size ↓' : $('sort').value==='size-smallest' ? 'Size ↑' : 'Size';
  const excluded=(state.stats?.exclusions || []).length;
  $('scan-scope-note').textContent=state.stats ? `${(state.stats.mode || state.mode)==='full' ? 'Full' : 'Quick'} scan of ${state.stats.scope || state.drive?.root}${excluded ? ` · ${plural(excluded,'folder')} excluded` : ''}${state.stats.engineNote ? ' · '+state.stats.engineNote : ''}` : '';
  $('scan-scope-note').title=$('scan-scope-note').textContent;
  const inTree=!state.detail && !!state.tree && (treeMode() || mapView());
  $('breadcrumbs').hidden=!state.detail && !inTree; $('folder-details').hidden=!state.detail && !inTree; $('review-folder').hidden=!inTree;
  $('breadcrumbs').replaceChildren();
  if(inTree) {
    const x=state.tree, at=state.node ?? 0, here=x.nodes[at];
    if(treeMode()) {const back=document.createElement('button');back.className='small-button';back.textContent='All folders';back.onclick=()=>leaveNode();$('breadcrumbs').append(back);}
    const way=driveTree.trail(x,at);
    for(const [k,i] of way.entries()) {const b=document.createElement('button');b.className='small-button';b.textContent=i===0 ? x.nodes[0].path : x.nodes[i].name;b.title=x.nodes[i].path;b.setAttribute('aria-current',k===way.length-1?'location':'false');b.onclick=()=>openNode(i);$('breadcrumbs').append(b);}
    const small=driveTree.leftOut(x,at);
    $('folder-title').textContent=here.path;
    $('folder-summary').textContent=`${size(here.size)} · ${plural(here.files,'file')} including subfolders · ${size(here.direct)} directly in this folder · ${plural(here.children.length,'subfolder')} shown${small>0 ? ' · '+size(small)+' in smaller folders' : ''} · ${here.partial ? 'Partial contents' : 'From the scan'}`;
  }
  if(state.detail) {
    const back=document.createElement('button');back.className='small-button';back.textContent='All folders';back.onclick=()=>leaveFolder();$('breadcrumbs').append(back);
    for(const [i,p] of state.trail.entries()) {const b=document.createElement('button');b.className='small-button';b.textContent=p.split(/[\\/]/).filter(Boolean).at(-1) || p;b.title=p;b.setAttribute('aria-current',i===state.trail.length-1?'location':'false');b.onclick=()=>explore(p);$('breadcrumbs').append(b);}
    $('folder-title').textContent=state.detail.scope;
    $('folder-summary').textContent=`${size(state.detail.bytes)} · ${plural(state.detail.files,'file')} including subfolders · ${plural(state.detail.childCount,'item')} · ${state.detail.cancelled || state.detail.skipped || state.detail.links || state.detail.excluded ? 'Partial contents' : 'Complete'}${state.detail.excluded ? ` · ${state.detail.excluded.toLocaleString()} excluded` : ''}${state.detail.skipped ? ` · ${state.detail.skipped.toLocaleString()} could not be read` : ''}${state.detail.links ? ` · ${plural(state.detail.links,'link')} skipped` : ''}`;
  }
}
function leaveFolder() {if(state.browsing || state.operating) return;state.detail=null;state.trail=[];state.node=null;state.selected.clear();state.page=0;$('minimum').value=state.minimum.folders;$('age').value='0';renderFiles();}
// Folder tree navigation: no scan, no waiting; everything comes from the tree the finished scan sent.
function openNode(i) {if(state.browsing || state.operating || !state.tree || !state.tree.nodes[i]) return;state.node=i;state.page=0;state.selected.clear();$('search').value='';renderFiles();}
function leaveNode() {if(state.browsing || state.operating) return;state.node=null;state.page=0;state.selected.clear();$('search').value='';renderFiles();}
// A folder in a list: from the tree if the scan has it, otherwise a new scan of just that folder.
function openFolder(p) {const i=!state.detail && state.tree ? driveTree.lookup(state.tree,p) : undefined;if(i!==undefined) openNode(i);else explore(p);}
// The exact list of every file in the folder shown (the old way of opening a folder): a scan of that folder alone.
async function reviewFolder() {
  const p=state.tree?.nodes[state.node ?? 0]?.path;if(!p || state.browsing || state.operating) return;
  if(state.view==='map') view('folders');
  await explore(p);
}
// Space Explainer: what the known space consumers in this scan are (the findings come from the main process).
async function refreshExplained() {
  const stats = state.stats;
  try {const data = await window.driveScope.explain(); if (state.stats !== stats) return; state.explained = data; state.explainTags = driveExplainer.tagged(data.findings);}
  catch {if (state.stats !== stats) return; state.explained = null; state.explainTags = null;}
  if (!state.running) renderFiles();
}
function renderExplained() {
  const data = state.explained, box = $('explained-list'), note = $('explained-note');
  const fuller = data && !data.tree ? ' Run a Full scan to find more.' : '';
  if (!data || !data.findings.length) {
    box.replaceChildren();
    note.textContent = state.running ? 'Results appear when the scan finishes.' : !state.stats?.done ? 'Scan a drive to see what is using its space.' : 'Nothing familiar was found.' + fuller;
    return;
  }
  driveExplainedView.render(box, data, state.explainOpen, {format: size, reveal,
    copy: async (id, step) => {try {return await window.driveScope.copyStep(id, step);} catch(e) {notice('Could not copy: ' + e.message); return false;}},
    openTool: async id => {try {await window.driveScope.openTool(id);} catch(e) {notice('Could not open: ' + e.message);}},
    toggled: (id, open) => {open ? state.explainOpen.add(id) : state.explainOpen.delete(id);}});
  const total = data.findings.reduce((n, g) => n + g.total, 0), n = data.findings.length;
  note.textContent = `Found ${plural(n,'thing')} using ${size(total)}. Click one to see how to free space.${fuller}`;
}
// The small "Explained" tag on Folders and Files rows that are a listed place; it opens that entry in the Explained tab.
function explainedTag(f) {
  const id = f.path && state.explainTags?.get(driveExplainer.pathKey(f.path)); if (!id) return null;
  const s = driveExplainer.signature(id), b = document.createElement('button');
  b.type = 'button'; b.className = 'explained-flag'; b.textContent = 'Explained'; b.title = `${s.title}. Click to learn more.`;
  b.setAttribute('aria-label', 'Explained: ' + s.title);
  b.onclick = () => {state.explainOpen.add(id); view('explained'); requestAnimationFrame(() => document.querySelector(`#explained-list [data-id="${id}"] summary`)?.focus());};
  return b;
}
// The two switches above the map: treemap or sunburst, and how many rings the sunburst shows.
function mapControls() {
  const sun=state.mapStyle==='sunburst';
  $('map-style-treemap').setAttribute('aria-pressed',String(!sun));$('map-style-sunburst').setAttribute('aria-pressed',String(sun));
  $('sunburst-depth').hidden=!sun || !state.tree;
  for(const b of $('sunburst-depth').querySelectorAll('button')) b.setAttribute('aria-pressed',String(Number(b.dataset.depth)===state.sunburstDepth));
}
function setMapStyle(style) {if(state.mapStyle===style) return;state.mapStyle=style;pref.set('mapStyle',style);renderFiles();}
function setSunburstDepth(n) {if(state.sunburstDepth===n) return;state.sunburstDepth=n;pref.set('sunburstDepth',String(n));renderFiles();}
$('map-style-treemap').onclick=()=>setMapStyle('treemap');$('map-style-sunburst').onclick=()=>setMapStyle('sunburst');
for(const b of $('sunburst-depth').querySelectorAll('button')) b.onclick=()=>setSunburstDepth(Number(b.dataset.depth));
function renderMap() {
  const box=$('map'), note=$('map-note');
  mapControls();
  $('map-panel').classList.toggle('no-map',!state.tree);
  if(!state.tree) {box.replaceChildren();box.setAttribute('aria-label','Folder map');note.textContent=state.running ? 'The map appears when the scan finishes.' : state.stats?.done ? 'This scan has no folder map. Run a Full scan to make one.' : 'Run a Full scan to see a map of this drive.';return;}
  // Online-only files are not stored on this PC, so they take no space on the map.
  const at=state.node ?? 0, files=nodeFiles(at).filter(f=>!f.cloud);
  box.setAttribute('aria-label',(state.mapStyle==='sunburst' ? 'Sunburst map of ' : 'Folder map of ')+state.tree.nodes[at].path);
  box.classList.toggle('is-sunburst',state.mapStyle==='sunburst');
  if(state.mapStyle==='sunburst') {
    // The chart grows in when another folder is opened, not when it is only redrawn at a new size or depth.
    const animate=mapDrawn.style==='sunburst' && mapDrawn.node!==null && mapDrawn.node!==at;mapDrawn={style:'sunburst',node:at};
    const out=driveSunburstView.render(box,state.tree,at,{depth:state.sunburstDepth,files,format:size,percent:driveMap.percent,animate,
      onOpen:i=>{openNode(i);$('map').focus({preventScroll:true});},onReveal:reveal,onUp:()=>{openNode(state.tree.nodes[at].parent);$('map').focus({preventScroll:true});}});
    note.textContent=out.drawn ? `${plural(out.drawn,'arc')} in ${plural(out.depth,'ring')} for ${size(out.total)}. Folders under ${size(state.tree.minSize)} and arcs too thin to click are grouped; the Folders tab lists everything.${dashNote(out.items)}` : 'This folder has no files in the scan.';
    return;
  }
  mapDrawn={style:'treemap',node:at};
  const level=driveTreemap.tiles(state.tree,at,{files});
  const {drawn,omitted}=driveMap.render(box,level,{format:size,onOpen:i=>{openNode(i);$('map').focus({preventScroll:true});},onReveal:reveal});
  note.textContent=level.items.length ? `${plural(drawn,'tile')} for ${size(level.total)}. Folders under ${size(state.tree.minSize)} are grouped as smaller folders.${omitted ? ` ${omitted.toLocaleString()} more ${omitted===1 ? 'is' : 'are'} too small to draw: the Folders tab lists ${omitted===1 ? 'it' : 'them'}.` : ''}${dashNote(level.items)}` : 'This folder has no files in the scan.';
}
// Says what the dashed edge means, only when one is on screen.
const dashNote = items => items.some(t => t.partial) ? ' A dashed edge means the folder was not fully read.' : '';
new ResizeObserver(() => {if(mapView() && state.tree) requestAnimationFrame(renderMap);}).observe($('map'));
$('review-folder').onclick=reviewFolder;
async function explore(p) {
  if(state.running || state.browsing || state.cleaning || state.operating) return;
  state.browsing=true;state.stopping=false;state.selected.clear();$('activity').hidden=false;$('status').textContent='Reviewing folder…';drawDrives();renderFiles();
  try {
    const data=await window.driveScope.browse(p);
    if(!state.detail) {state.minimum.folders=$('minimum').value;state.trail=[data.scope];}
    else {const i=state.trail.indexOf(data.scope);state.trail=i>=0 ? state.trail.slice(0,i+1) : [...state.trail,data.scope];}
    state.detail=data;state.page=0;$('minimum').value='0';$('search').value='';$('age').value='0';$('sort').value='size';
    $('status').textContent=data.cancelled ? 'Folder scan stopped · partial contents' : 'Folder review complete';
  } catch(e) {notice('Could not review folder: '+e.message);$('status').textContent='Folder review failed';}
  finally {state.browsing=false;state.stopping=false;$('activity').hidden=true;drawDrives();renderFiles();}
}
window.driveScope.browseProgress(data=>{$('status').textContent='Reviewing '+data.current;$('status').title=data.current;});
function renderSettings() {
  scopeModeNote();
  $('scope-path').textContent=state.scope || 'Entire selected drive';$('scope-path').title=state.scope || state.drive?.root || '';$('reset-scope').hidden=!state.scope;
  $('exclusion-count').textContent=state.exclusions.length;$('exclusion-list').replaceChildren();
  for(const p of state.exclusions) {const li=document.createElement('li');const span=document.createElement('span');span.textContent=p;span.title=p;const b=document.createElement('button');b.className='small-button';b.textContent='Remove';b.setAttribute('aria-label','Remove exclusion '+p);b.onclick=()=>persistExclusions(state.exclusions.filter(e=>e!==p));li.append(span,b);$('exclusion-list').append(li);}
  controls();
}
async function loadSettings(root) {
  state.operating=true;state.exclusions=[];renderSettings();
  try {const data=await window.driveScope.settings(root);if(state.drive?.root===root) state.exclusions=data.exclusions;}
  catch(e) {notice('Could not load exclusions: '+e.message);}
  finally {state.operating=false;renderSettings();drawDrives();}
}
async function persistExclusions(exclusions) {
  state.operating=true;renderSettings();drawDrives();
  try {const data=await window.driveScope.saveExclusions({root:state.drive.root,exclusions});state.exclusions=data.exclusions;notice('Exclusions saved. They apply to the next scan.');}
  catch(e) {notice('Could not save exclusions: '+e.message);}
  finally {state.operating=false;renderSettings();drawDrives();}
}
async function pickFolder(exclusion) {
  state.operating=true;controls();drawDrives();
  let chosen;
  try {chosen=await window.driveScope.pickFolder(state.drive.root);if(chosen && !exclusion) state.scope=chosen;}
  catch(e) {notice(e.message);}
  finally {state.operating=false;renderSettings();drawDrives();}
  if(chosen && exclusion) await persistExclusions([...new Set([...state.exclusions,chosen])]);
}
$('choose-folder').onclick=()=>pickFolder(false);$('add-exclusion').onclick=()=>pickFolder(true);
$('reset-scope').onclick=()=>{state.scope=null;renderSettings();};
$('open-current-folder').onclick=()=>reveal(state.detail ? state.detail.scope : state.tree.nodes[state.node ?? 0].path);
$('browse-scope').onclick=()=>state.tree ? openNode(0) : explore(state.stats.scope);
$('export').onclick=async()=>{
  const rows=filtered();const selected=source().filter(f=>state.selected.has(f.path));
  state.operating=true;controls();drawDrives();
  try {const exporting=selected.length ? selected : rows;const result=await window.driveScope.export({view:state.detail ? 'contents' : state.view,paths:exporting.map(f=>f.path),names:inventoryView() ? exporting.map(f=>f.name) : undefined});if(!result.cancelled) notice(`Exported ${result.count} rows to ${result.path}`);}
  catch(e) {notice('Could not export report: '+e.message);}
  finally {state.operating=false;controls();drawDrives();}
};
loadDrives();
