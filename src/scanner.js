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
class LargestFiles {
  constructor(limit = LIMIT) { this.limit = limit; this.heap = []; }
  add(file) {
    const h = this.heap;
    if (h.length === this.limit) {
      if (file.size <= h[0].size) return;
      h[0] = file;
      let i = 0;
      while (true) {
        let j = i * 2 + 1;
        if (j >= h.length) break;
        if (j + 1 < h.length && h[j + 1].size < h[j].size) j++;
        if (h[i].size <= h[j].size) break;
        [h[i], h[j]] = [h[j], h[i]]; i = j;
      }
    } else {
      h.push(file); let i = h.length - 1;
      while (i > 0) {
        const p = (i - 1) >> 1;
        if (h[p].size <= h[i].size) break;
        [h[p], h[i]] = [h[i], h[p]]; i = p;
      }
    }
  }
  sorted() { return [...this.heap].sort((a, b) => b.size - a.size || a.path.localeCompare(b.path)); }
}
async function scan({root, mode, home, exclusions = [], browse = false, applications = [], minSize = 200 * 1024 ** 2 + 1, folderMinSize = 10 * 1024 ** 2, concurrency = 8, progressInterval = 700, fullInterval = progressInterval === 0 ? 0 : 3000, quickRoots = [], engineNote = '', onProgress = () => {}, cancelled = () => false, paused = () => false, metadataFS = metadata}) {
  const fs = Object.freeze({readdir:metadataFS.readdir,lstat:metadataFS.lstat,realpath:metadataFS.realpath});
  root = path.resolve(root);
  if (!['quick', 'full'].includes(mode)) throw new Error('Unknown scan mode');
  const largest = new LargestFiles();
  const largestFolders = new LargestFiles();
  const children = new LargestFiles();
  let childCount = 0;
  const normalize = p => process.platform === 'win32' ? path.resolve(p).toLowerCase() : path.resolve(p);
  const exclusionKeys = exclusions.map(normalize);
  const excluded = p => {
    if (!exclusionKeys.length) return false;
    const key = normalize(p);
    return exclusionKeys.some(e => key === e || key.startsWith(e.endsWith(path.sep) ? e : e + path.sep));
  };
  const pending = new Map();
  const measuredApps = new Map();
  const appPaths = new Set(applications.filter(a => a.path).map(a => path.resolve(a.path).toLowerCase()));
  let folderCount = 0;
  const enqueue = (dir, shallow, parent = null) => {
    const node = {dir, parent, size: 0, files: 0, waiting: 0, scanned: false, incomplete: shallow, shallow};
    pending.set(dir, node);
    if (parent) parent.waiting++;
    return {dir, shallow, node};
  };
  const finish = node => {
    if (!pending.has(node.dir) || !node.scanned || node.waiting) return;
    const folder = {path: node.dir, name: path.basename(node.dir), size: node.size, files: node.files, kind: 'Folder', partial: node.incomplete, itemType: 'folder'};
    if (browse && node.parent?.dir === root) {children.add(folder); childCount++;}
    if (node.dir !== root && node.size >= folderMinSize) {largestFolders.add(folder); folderCount++;}
    const k = path.resolve(node.dir).toLowerCase();
    if (appPaths.has(k)) measuredApps.set(k, folder);
    pending.delete(node.dir);
    if (node.parent) {
      node.parent.size += node.size; node.parent.files += node.files;
      node.parent.incomplete ||= node.incomplete; node.parent.waiting--;
      finish(node.parent);
    }
  };
  const stats = {files: 0, folders: 0, bytes: 0, skipped: 0, links: 0, excluded: 0, hardlinks: 0, hardlinkBytes: 0, hardlinksUnchecked: false, largeCount: 0, largeBytes: 0, current: root, started: Date.now()};
  let actualRoot;
  try {actualRoot = await fs.realpath(root);} catch {}
  const category = {};
  const linkSeen = new Set();
  const extensions = new Map();
  const addExtension = (ext, bytes) => {
    let key = ext || '(none)';
    if (!extensions.has(key) && extensions.size >= EXTENSION_CAP) key = '(other)';
    const entry = extensions.get(key) || {bytes: 0, count: 0};
    entry.bytes += bytes; entry.count++; extensions.set(key, entry);
  };
  const topExtensions = () => [...extensions].sort((a, b) => b[1].bytes - a[1].bytes || a[0].localeCompare(b[0])).slice(0, 50).map(([ext, v]) => ({ext, bytes: v.bytes, count: v.count}));
  // Pausing keeps the scan's place; time spent paused is not counted as elapsed scan time.
  let pausing = false, pauseStart = 0, pausedMs = 0;
  const waitWhilePaused = async () => {
    if (!paused() || cancelled()) return;
    if (!pausing) {pausing = true; pauseStart = Date.now(); emit(false, true);}
    while (paused() && !cancelled()) await new Promise(resolve => setTimeout(resolve, 100));
    if (pausing) {pausedMs += Date.now() - pauseStart; pausing = false;}
  };
  const queue = [enqueue(root, mode === 'quick')];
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
      try { const s = await fs.lstat(dir); if (s.isDirectory() && !s.isSymbolicLink()) queue.push(enqueue(dir, false)); } catch {}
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
    onProgress({...base, categories: {...category}, results: largest.sorted(), folderResults: largestFolders.sorted(), folderCount, applications: apps.filter(a=>!a.isDriver), drivers:apps.filter(a=>a.isDriver), ...(final ? {extensions: topExtensions(), extensionCount: extensions.size} : {}), ...(browse && final ? {children: children.sorted(), childCount} : {})});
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
          await Promise.all(entries.slice(offset, offset + concurrency).map(async entry => {
            if (cancelled()) return;
            const p = path.join(dir, entry.name);
            if (excluded(p)) {stats.excluded++; node.incomplete = true; return;}
            if (entry.isSymbolicLink()) {stats.links++; node.incomplete = true; return;}
            if (entry.isDirectory()) {if (!shallow) queue.push(enqueue(p, false, node)); return;}
            if (!entry.isFile()) return;
            try {
              const s = exact(await fs.lstat(p, {bigint: true}));
              if (!s.isFile() || s.isSymbolicLink()) {stats.links++; return;}
              // A hardlinked file has several names but occupies space once: count its bytes at the first name.
              let counted = s.size, repeated = false;
              if (s.nlink > 1) {
                const key = s.dev + ':' + s.ino;
                if (linkSeen.has(key)) {repeated = true; counted = 0; stats.hardlinks++; stats.hardlinkBytes += s.size;}
                else if (linkSeen.size < LINK_CAP) linkSeen.add(key);
                else stats.hardlinksUnchecked = true;
              }
              stats.files++; stats.bytes += counted;
              node.size += counted; node.files++;
              const ext = path.extname(entry.name).toLowerCase();
              const kind = /\.(mp4|mkv|mov|avi|webm|m4v)$/.test(ext) ? 'Video' : /\.(zip|rar|7z|tar|gz|iso)$/.test(ext) ? 'Archives' : /\.(jpg|jpeg|png|webp|gif|heic|raw|psd)$/.test(ext) ? 'Images' : /\.(mp3|wav|flac|aac|m4a)$/.test(ext) ? 'Audio' : 'Other';
              category[kind] = (category[kind] || 0) + counted;
              addExtension(ext, counted);
              const file = {path: p, name: entry.name, size: s.size, modified: s.mtimeMs, kind, itemType: 'file',scope:root,identity:{dev:s.dev,ino:s.ino,birthtime:s.birthtimeMs},...(s.nlink > 1 ? {links: s.nlink} : {})};
              if (browse && dir === root) {children.add(file); childCount++;}
              if (s.size >= minSize && !repeated) {
                stats.largeCount++; stats.largeBytes += s.size;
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
  emit(true);
  return {...stats, results: largest.sorted(), folderResults: largestFolders.sorted(), folderCount, categories: category, extensions: topExtensions()};
}
module.exports = {scan, LargestFiles};
