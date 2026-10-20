'use strict';
const metadata = require('./scan-fs');
const path = require('node:path');
const {within} = require('./path-safety');

// Metadata only: no file contents, hashes, junction traversal or unbounded file list.
const LIMIT = 2000;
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
async function scan({root, mode, home, exclusions = [], browse = false, applications = [], minSize = 200 * 1024 ** 2 + 1, folderMinSize = 10 * 1024 ** 2, concurrency = 8, progressInterval = 700, onProgress = () => {}, cancelled = () => false, metadataFS = metadata}) {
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
  const stats = {files: 0, folders: 0, bytes: 0, skipped: 0, links: 0, excluded: 0, largeCount: 0, largeBytes: 0, current: root, started: Date.now()};
  let actualRoot;
  try {actualRoot = await fs.realpath(root);} catch {}
  const category = {};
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
    for (const dir of new Set(roots)) {
      if (excluded(dir)) {stats.excluded++; continue;}
      try { const s = await fs.lstat(dir); if (s.isDirectory() && !s.isSymbolicLink()) queue.push(enqueue(dir, false)); } catch {}
    }
  }
  let last = 0;
  const emit = (final = false) => {
    const now = Date.now();
    if (final || now - last >= progressInterval) {
      last = now;
      const apps = applications.map(a => {
        const folder = measuredApps.get(path.resolve(a.path).toLowerCase());
        return folder && (!folder.partial || folder.files) ? {...a, size: folder.size, sizeSource: folder.partial ? 'Partial scan' : 'Scanned folder', files: folder.files} : a;
      }).sort((a,b) => (b.size ?? -1) - (a.size ?? -1) || a.name.localeCompare(b.name));
      onProgress({...stats, elapsed: now - stats.started, categories: {...category}, results: largest.sorted(), folderResults: largestFolders.sorted(), folderCount, applications: apps.filter(a=>!a.isDriver), drivers:apps.filter(a=>a.isDriver), scope: root, mode, exclusions, ...(browse && final ? {children: children.sorted(), childCount} : {}), done: final, cancelled: cancelled(), limit: LIMIT, minSize,folderMinSize});
    }
  };
  // One coordinator and bounded batches prevent idle-worker races and disk overload.
  while (queue.length && !cancelled()) {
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
          await Promise.all(entries.slice(offset, offset + concurrency).map(async entry => {
            if (cancelled()) return;
            const p = path.join(dir, entry.name);
            if (excluded(p)) {stats.excluded++; node.incomplete = true; return;}
            if (entry.isSymbolicLink()) {stats.links++; node.incomplete = true; return;}
            if (entry.isDirectory()) {if (!shallow) queue.push(enqueue(p, false, node)); return;}
            if (!entry.isFile()) return;
            try {
              const s = await fs.lstat(p);
              if (!s.isFile() || s.isSymbolicLink()) {stats.links++; return;}
              stats.files++; stats.bytes += s.size;
              node.size += s.size; node.files++;
              const ext = path.extname(entry.name).toLowerCase();
              const kind = /\.(mp4|mkv|mov|avi|webm|m4v)$/.test(ext) ? 'Video' : /\.(zip|rar|7z|tar|gz|iso)$/.test(ext) ? 'Archives' : /\.(jpg|jpeg|png|webp|gif|heic|raw|psd)$/.test(ext) ? 'Images' : /\.(mp3|wav|flac|aac|m4a)$/.test(ext) ? 'Audio' : 'Other';
              category[kind] = (category[kind] || 0) + s.size;
              const file = {path: p, name: entry.name, size: s.size, modified: s.mtimeMs, kind, itemType: 'file',scope:root,identity:{dev:s.dev,ino:s.ino,birthtime:s.birthtimeMs}};
              if (browse && dir === root) {children.add(file); childCount++;}
              if (s.size >= minSize) {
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
  return {...stats, results: largest.sorted(), folderResults: largestFolders.sorted(), folderCount, categories: category};
}
module.exports = {scan, LargestFiles};
