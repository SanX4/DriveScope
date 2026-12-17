'use strict';
const metadata = require('./scan-fs');
const path = require('node:path');
const {within} = require('./path-safety');
const {exact} = require('./file-identity');
const {mergeApplications} = require('./app-measure');

// Metadata only: no file contents, hashes, junction traversal or unbounded file list.
const LIMIT = 2000;
// Hardlinked files are counted once. Only files with more than one link are remembered, and the
// set is bounded; past the cap further links are counted normally and the result says so.
const LINK_CAP = 1_000_000;
// Distinct extensions tracked for the type breakdown; the rest share one bucket.
const EXTENSION_CAP = 5000;
// Larger files rank first; files of equal size rank by path (plain code-unit order, as in the native engine), so which
// of many equal-sized files make the list does not depend on the order the walk met them.
const ranksBefore = (a, b) => a.size !== b.size ? a.size > b.size : a.path < b.path;
class LargestFiles {
  constructor(limit = LIMIT) { this.limit = limit; this.heap = []; }
  // A min-heap on rank: the root is the entry that would be dropped first.
  add(file) {
    const h = this.heap;
    if (h.length === this.limit) {
      if (!ranksBefore(file, h[0])) return;
      h[0] = file;
      let i = 0;
      while (true) {
        let j = i * 2 + 1;
        if (j >= h.length) break;
        if (j + 1 < h.length && ranksBefore(h[j], h[j + 1])) j++;
        if (ranksBefore(h[j], h[i])) break;
        [h[i], h[j]] = [h[j], h[i]]; i = j;
      }
    } else {
      h.push(file); let i = h.length - 1;
      while (i > 0) {
        const p = (i - 1) >> 1;
        if (ranksBefore(h[i], h[p])) break;
        [h[p], h[i]] = [h[i], h[p]]; i = p;
      }
    }
  }
  sorted() { return [...this.heap].sort((a, b) => ranksBefore(a, b) ? -1 : ranksBefore(b, a) ? 1 : 0); }
  removeWhere(doomed) {
    const kept = this.heap.filter(item => !doomed(item));
    this.heap = [];
    for (const item of kept) this.add(item);
  }
}
// A hardlinked file is counted once, at the name in the folder whose path sorts first (case-insensitive, then
// exact, by UTF-16 code units, like the native engine); inside one folder, at the name the listing shows first.
const folderOrder = (a, b) => {
  const la = a.toLowerCase(), lb = b.toLowerCase();
  return la < lb ? -1 : la > lb ? 1 : a < b ? -1 : a > b ? 1 : 0;
};
const comesFirst = (x, y) => (folderOrder(x.node.dir, y.node.dir) || x.index - y.index) < 0;
// The folder tree sent with a finished full scan (for instant drill-down and the map): folders of at least 1 MiB, and
// never more than TREE_CAP of them. (Measured: 12,776 folders, 608 KB of JSON, for the 229,000 folders of a 1.06-million-file
// system drive.) When the cap bites, only folders strictly larger than the first one that did not fit are kept: that cut
// needs no tie-break between equal sizes, so both engines keep the same folders, and a kept folder's parents (never
// smaller than it) are always kept too.
const TREE_CAP = 20000;
const TREE_FLOOR = 1024 ** 2;
async function scan({root, mode, home, exclusions = [], browse = false, tree = false, treeMinSize, treeCap = TREE_CAP, applications = [], minSize = 200 * 1024 ** 2 + 1, folderMinSize = 10 * 1024 ** 2, concurrency = 8, progressInterval = 700, fullInterval = progressInterval === 0 ? 0 : 3000, quickRoots = [], engineNote = '', onProgress = () => {}, cancelled = () => false, paused = () => false, metadataFS = metadata}) {
  const fs = Object.freeze({readdir:metadataFS.readdir,lstat:metadataFS.lstat,realpath:metadataFS.realpath});
  root = path.resolve(root);
  if (!['quick', 'full'].includes(mode)) throw new Error('Unknown scan mode');
  const largest = new LargestFiles();
  let largestFolders = new LargestFiles();
  // Browse mode: direct children of the root. Files and folders are kept apart so the folder rows can be rebuilt
  // after hardlink attribution; they are merged when the result is sent.
  const childFiles = new LargestFiles();
  let childFolders = new LargestFiles();
  let childFileCount = 0, childFolderCount = 0;
  const mergedChildren = () => {
    const merged = new LargestFiles();
    for (const item of [...childFiles.sorted(), ...childFolders.sorted()]) merged.add(item);
    return merged.sorted();
  };
  const normalize = p => process.platform === 'win32' ? path.resolve(p).toLowerCase() : path.resolve(p);
  const exclusionKeys = exclusions.map(normalize);
  const excluded = p => {
    if (!exclusionKeys.length) return false;
    const key = normalize(p);
    return exclusionKeys.some(e => key === e || key.startsWith(e.endsWith(path.sep) ? e : e + path.sep));
  };
  const pending = new Map();
  // Every folder node is kept so folder sizes can be corrected once hardlink attribution is settled.
  const allNodes = [];
  const measuredApps = new Map();
  const appPaths = new Set(applications.filter(a => a.path).map(a => path.resolve(a.path).toLowerCase()));
  let folderCount = 0;
  // Windows lists a cloud-sync folder (OneDrive, Phone Link) as a link although it is an ordinary folder. Whether
  // `dir` is one: the listing of its parent calls it a link while stat on it says directory. Cached per folder.
  const cloudFolders = new Map();
  const isCloudFolder = async dir => {
    const parent = path.dirname(dir);
    if (parent === dir) return false;
    const key = normalize(dir);
    if (cloudFolders.has(key)) return cloudFolders.get(key);
    let cloud = false;
    try {
      const listed = (await fs.readdir(parent, {withFileTypes: true})).find(e => normalize(path.join(parent, e.name)) === key);
      if (listed?.isSymbolicLink()) { const s = await fs.lstat(dir); cloud = s.isDirectory() && !s.isSymbolicLink(); }
    } catch {}
    cloudFolders.set(key, cloud);
    return cloud;
  };
  // A scanned folder is in cloud scope when it, or any folder above it, is a cloud-sync folder.
  const inCloudScope = async dir => {
    for (let d = dir; path.dirname(d) !== d; d = path.dirname(d)) if (await isCloudFolder(d)) return true;
    return false;
  };
  const enqueue = (dir, shallow, parent = null, cloud = false) => {
    // `size` and `files` cover the whole subtree once the folder is finished; `direct` is the bytes of its own files.
    const node = {dir, parent, size: 0, direct: 0, files: 0, waiting: 0, scanned: false, incomplete: shallow, shallow, cloud};
    pending.set(dir, node);
    allNodes.push(node);
    if (parent) parent.waiting++;
    return {dir, shallow, node};
  };
  const record = node => {
    const folder = {path: node.dir, name: path.basename(node.dir), size: node.size, files: node.files, kind: 'Folder', partial: node.incomplete, itemType: 'folder'};
    if (browse && node.parent?.dir === root) {childFolders.add(folder); childFolderCount++;}
    if (node.dir !== root && node.size >= folderMinSize) {largestFolders.add(folder); folderCount++;}
    const k = path.resolve(node.dir).toLowerCase();
    if (appPaths.has(k)) measuredApps.set(k, folder);
  };
  const finish = node => {
    if (!pending.has(node.dir) || !node.scanned || node.waiting) return;
    record(node);
    pending.delete(node.dir);
    if (node.parent) {
      node.parent.size += node.size; node.parent.files += node.files;
      node.parent.incomplete ||= node.incomplete; node.parent.waiting--;
      finish(node.parent);
    }
  };
  const stats = {files: 0, folders: 0, bytes: 0, skipped: 0, links: 0, excluded: 0, hardlinks: 0, hardlinkBytes: 0, hardlinksUnchecked: false, cloudFiles: 0, cloudBytes: 0, largeCount: 0, largeBytes: 0, current: root, started: Date.now()};
  let actualRoot;
  try {actualRoot = await fs.realpath(root);} catch {}
  const category = {};
  // File identity -> {first, best}: the name that carries the bytes while the scan runs, and the name that
  // should carry them (see `comesFirst`). They are the same unless a later-met name sorts ahead.
  const linkSeen = new Map();
  const extensions = new Map();
  const addExtension = (ext, bytes) => {
    let key = ext || '(none)';
    if (!extensions.has(key) && extensions.size >= EXTENSION_CAP) key = '(other)';
    const entry = extensions.get(key) || {bytes: 0, count: 0};
    entry.bytes += bytes; entry.count++; extensions.set(key, entry);
    return key;
  };
  // Moves each hardlinked file's bytes to the name that sorts first, so results do not depend on the order in
  // which the asynchronous walk met the names. Runs once, after the walk, and rebuilds the folder rows.
  const resolveLinks = () => {
    const doomed = new Set(), added = [];
    let moved = false;
    for (const {first, best} of linkSeen.values()) {
      if (best === first) continue;
      moved = true;
      const before = first.size, after = best.size;
      for (let n = first.node; n; n = n.parent) n.size -= before;
      for (let n = best.node; n; n = n.parent) n.size += after;
      first.node.direct -= before; best.node.direct += after;
      stats.bytes += after - before; stats.hardlinkBytes += before - after;
      category[first.kind] -= before; category[best.kind] += after;
      extensions.get(first.ext).bytes -= before; extensions.get(best.ext).bytes += after;
      if (before >= minSize) {stats.largeCount--; stats.largeBytes -= before; doomed.add(first.file);}
      if (after >= minSize) {stats.largeCount++; stats.largeBytes += after; added.push(best.file);}
    }
    if (!moved) return;
    largest.removeWhere(file => doomed.has(file));
    for (const file of added) largest.add(file);
    largestFolders = new LargestFiles(); childFolders = new LargestFiles();
    folderCount = 0; childFolderCount = 0; measuredApps.clear();
    for (const node of allNodes) record(node);
  };
  const topExtensions = () => [...extensions].sort((a, b) => b[1].bytes - a[1].bytes || a[0].localeCompare(b[0])).slice(0, 50).map(([ext, v]) => ({ext, bytes: v.bytes, count: v.count}));
  // Flat rows [parent index, name, size, files, own-files bytes, partial (0/1)]; row 0 is the scan root, named by its
  // full path, and every parent comes before its children.
  const buildTree = () => {
    const top = allNodes[0];
    const floor = treeMinSize ?? TREE_FLOOR;
    const candidates = allNodes.filter(n => n !== top && n.size >= floor);
    let cut = -1;
    if (candidates.length + 1 > treeCap) cut = candidates.map(n => n.size).sort((a, b) => b - a)[treeCap - 1];
    const index = new Map([[top, 0]]);
    const rows = [[-1, root, top.size, top.files, top.direct, top.incomplete ? 1 : 0]];
    for (const n of allNodes) {
      if (n === top || n.size < floor || n.size <= cut || !index.has(n.parent)) continue;
      index.set(n, rows.length);
      rows.push([index.get(n.parent), path.basename(n.dir), n.size, n.files, n.direct, n.incomplete ? 1 : 0]);
    }
    return {nodes: rows, minSize: floor, folders: allNodes.length};
  };
  // Pausing keeps the scan's place; time spent paused is not counted as elapsed scan time.
  let pausing = false, pauseStart = 0, pausedMs = 0;
  const waitWhilePaused = async () => {
    if (!paused() || cancelled()) return;
    if (!pausing) {pausing = true; pauseStart = Date.now(); emit(false, true);}
    while (paused() && !cancelled()) await new Promise(resolve => setTimeout(resolve, 100));
    if (pausing) {pausedMs += Date.now() - pauseStart; pausing = false;}
  };
  const queue = [enqueue(root, mode === 'quick', null, mode !== 'quick' && await inCloudScope(root))];
  if (mode === 'quick') {
    const names = ['Downloads', 'Documents', 'Desktop', 'Videos', 'Pictures', 'Music'];
    const roots = names.map(n => path.join(root, n));
    if (home && within(root, home)) {
      for (const n of names) roots.push(path.join(home, n));
      // Discover other profiles without recursively walking all of Users.
      try {
        for (const d of await fs.readdir(path.join(root, 'Users'), {withFileTypes: true})) {
          if (d.isDirectory() && !d.isSymbolicLink()) for (const n of names) roots.push(path.join(root, 'Users', d.name, n));
        }
      } catch {}
    }
    // Known Folders resolved by Windows (redirected or localized) on the whole-drive scan.
    for (const known of quickRoots) if (typeof known === 'string' && path.isAbsolute(known) && within(root, known)) roots.push(known);
    // A personal folder nested inside another quick root is already walked there; never count it twice.
    const chosen = [];
    for (const dir of [...new Set(roots.map(r => path.resolve(r)))].sort((a, b) => a.length - b.length)) {
      if (normalize(dir) === normalize(root) || chosen.some(c => normalize(c) === normalize(dir) || within(c, dir))) continue;
      chosen.push(dir);
    }
    for (const dir of chosen) {
      if (excluded(dir)) {stats.excluded++; continue;}
      try { const s = await fs.lstat(dir); if (s.isDirectory() && !s.isSymbolicLink()) queue.push(enqueue(dir, false, null, await inCloudScope(dir))); } catch {}
    }
  }
  let last = 0, lastFull = -Infinity;
  // Interim ticks are "light" (counters and current folder only); the sorted result lists are sent
  // at most every `fullInterval` ms, when forced (pause), and always in the final message.
  const emit = (final = false, force = false) => {
    const now = Date.now();
    if (!final && !force && now - last < progressInterval) return;
    last = now;
    const base = {...stats, engine: 'js', engineNote, elapsed: now - stats.started - pausedMs, scope: root, mode, exclusions, done: final, cancelled: cancelled(), paused: !final && paused(), limit: LIMIT, minSize, folderMinSize};
    if (!final && !force && now - lastFull < fullInterval) {onProgress({...base, light: true}); return;}
    lastFull = now;
    const apps = mergeApplications(applications, measuredApps);
    const categories = Object.fromEntries(Object.entries(category).filter(([, bytes]) => bytes > 0));
    onProgress({...base, categories, results: largest.sorted(), folderResults: largestFolders.sorted(), folderCount, applications: apps.filter(a=>!a.isDriver), drivers:apps.filter(a=>a.isDriver), ...(final ? {extensions: topExtensions(), extensionCount: extensions.size} : {}), ...(tree && final && mode === 'full' ? {tree: buildTree()} : {}), ...(browse && final ?{children: mergedChildren(), childCount: childFileCount + childFolderCount} : {})});
  };
  // One coordinator and bounded batches prevent idle-worker races and disk overload.
  while (queue.length && !cancelled()) {
    await waitWhilePaused();
    if (cancelled()) break;
    const dirs = queue.splice(Math.max(0, queue.length - concurrency), concurrency);
    await Promise.all(dirs.map(async ({dir, shallow, node}) => {
      if (cancelled()) return;
      stats.current = dir;
      try {
        if(excluded(dir) || !within(root,dir)) {stats.excluded++;node.incomplete=true;node.scanned=true;finish(node);return;}
        // A queued folder (or an ancestor) may have become a junction. Resolve again.
        const stat=await fs.lstat(dir), actual=await fs.realpath(dir);
        const expected=actualRoot && path.join(actualRoot,path.relative(root,dir));
        if(!stat.isDirectory() || stat.isSymbolicLink() || !expected || normalize(actual)!==normalize(expected)) {stats.links++;node.incomplete=true;node.scanned=true;finish(node);return;}
        const entries = await fs.readdir(dir, {withFileTypes: true}); stats.folders++;
        for (let offset = 0; offset < entries.length && !cancelled(); offset += concurrency) {
          await waitWhilePaused();
          if (cancelled()) break;
          await Promise.all(entries.slice(offset, offset + concurrency).map(async (entry, position) => {
            if (cancelled()) return;
            const p = path.join(dir, entry.name);
            if (excluded(p)) {stats.excluded++; node.incomplete = true; return;}
            let isDirectory = entry.isDirectory(), isFile = entry.isFile(), cloudFolder = false;
            // On Windows Node lists every reparse point as a link, including cloud-sync folders (OneDrive, Phone Link)
            // and online-only files, which are ordinary to every other tool. Real links, junctions and app-execution
            // aliases are still links to stat; anything stat shows as an ordinary folder or file is read, and a
            // folder of that kind opens a cloud scope in which online-only files are recognised: this scanner cannot
            // read file attributes, so inside that scope a file that has a size but no space allocated on disk is
            // taken to be online-only. That also catches a tiny local file kept inside its directory record; it is
            // then wrongly called cloud-only, which only keeps it out of the totals and out of the Recycle Bin,
            // while the opposite mistake would offer a cloud file for deletion.
            if (entry.isSymbolicLink()) {
              let real;
              try {real = await fs.lstat(p);} catch {}
              if (!real || real.isSymbolicLink() || !(real.isDirectory() || real.isFile())) {stats.links++; node.incomplete = true; return;}
              isDirectory = real.isDirectory(); isFile = real.isFile(); cloudFolder = isDirectory;
            }
            if (isDirectory) {if (!shallow) queue.push(enqueue(p, false, node, node.cloud || cloudFolder)); return;}
            if (!isFile) return;
            try {
              const s = exact(await fs.lstat(p, {bigint: true}));
              if (!s.isFile() || s.isSymbolicLink()) {stats.links++; return;}
              const cloud = node.cloud && s.blocks === 0 && s.size > 0;
              // A hardlinked file has several names but occupies space once. The bytes sit at the first name met
              // while the scan runs; resolveLinks() moves them to the name that sorts first when the walk is done.
              let counted = cloud ? 0 : s.size, repeated = false;
              const key = !cloud && s.nlink > 1 ? s.dev + ':' + s.ino : null;
              const claim = key && linkSeen.get(key);
              const track = key && !claim && linkSeen.size < LINK_CAP;
              if (claim) {repeated = true; counted = 0; stats.hardlinks++; stats.hardlinkBytes += s.size;}
              else if (key && !track) stats.hardlinksUnchecked = true;
              // An online-only file is not stored on this PC: it is listed, but counts toward no total.
              if (cloud) {stats.cloudFiles++; stats.cloudBytes += s.size;}
              stats.files++; stats.bytes += counted;
              node.size += counted; node.direct += counted; node.files++;
              const ext = path.extname(entry.name).toLowerCase();
              const kind = /\.(mp4|mkv|mov|avi|webm|m4v)$/.test(ext) ? 'Video' : /\.(zip|rar|7z|tar|gz|iso)$/.test(ext) ? 'Archives' : /\.(jpg|jpeg|png|webp|gif|heic|raw|psd)$/.test(ext) ? 'Images' : /\.(mp3|wav|flac|aac|m4a)$/.test(ext) ? 'Audio' : 'Other';
              category[kind] = (category[kind] || 0) + counted;
              const bucket = addExtension(ext, counted);
              const file = {path: p, name: entry.name, size: s.size, modified: s.mtimeMs, kind, itemType: 'file',scope:root,identity:{dev:s.dev,ino:s.ino,birthtime:s.birthtimeMs},...(s.nlink > 1 ? {links: s.nlink} : {}),...(cloud ? {cloud: true} : {})};
              if (key && (claim || track)) {
                const sighting = {node, index: offset + position, size: s.size, kind, ext: bucket, file};
                if (track) linkSeen.set(key, {first: sighting, best: sighting});
                else if (comesFirst(sighting, claim.best)) claim.best = sighting;
              }
              if (browse && dir === root) {childFiles.add(file); childFileCount++;}
              if (s.size >= minSize && !repeated) {
                if (!cloud) {stats.largeCount++; stats.largeBytes += s.size;}
                largest.add(file);
              }
            } catch {stats.skipped++; node.incomplete = true;}
          }));
          emit();
        }
      } catch {stats.skipped++; node.incomplete = true;}
      node.incomplete ||= cancelled();
      node.scanned = true;
      finish(node);
      emit();
    }));
  }
  // Fold unfinished branches upward on cancellation; ancestors are explicitly partial.
  for (const node of [...pending.values()].reverse()) {node.incomplete = true; node.scanned = true; finish(node);}
  if (!cancelled()) resolveLinks();
  emit(true);
  return {...stats, results: largest.sorted(), folderResults: largestFolders.sorted(), folderCount, categories: category, extensions: topExtensions()};
}
module.exports = {scan, LargestFiles};
