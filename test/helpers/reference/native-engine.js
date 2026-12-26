'use strict';
// Runs the optional native scan helper (crates/drivescope-scan) and presents its output in exactly
// the shape src/scanner.js produces, so the rest of the app cannot tell the two engines apart.
// The helper only lists directories. File identities used by the recycle safety check are read
// here, afterwards, with ordinary metadata queries for the few retained rows.
const {spawn, execFile} = require('node:child_process');
const readline = require('node:readline');
const path = require('node:path');
const fs = require('node:fs/promises');
const metadata = require('./scan-fs');
const {exact, identity} = require('./file-identity');
const {mergeApplications} = require('./app-measure');
const LIMIT = 2000;
const PROTOCOL = 1;
// Largest first; equal sizes by path in plain code-unit order (the helper's order, and the JavaScript scanner's), not
// by locale, so the order is the same on every machine.
const byRank = (a, b) => b.size - a.size || (a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
const sortRows = rows => rows.sort(byRank);

// True when the helper exists and answers the version handshake with a protocol we understand.
async function nativeAvailable(nativePath) {
  if (!nativePath) return false;
  try {await fs.access(nativePath);} catch {return false;}
  return new Promise(resolve => {
    execFile(nativePath, ['--version'], {timeout: 5000, windowsHide: true}, (error, stdout) => {
      if (error) return resolve(false);
      try {resolve(JSON.parse(stdout.trim()).protocol === PROTOCOL);} catch {resolve(false);}
    });
  });
}

async function stampIdentity(rows, metadataFS) {
  const files = rows.filter(r => r.itemType === 'file');
  let next = 0;
  await Promise.all(Array.from({length: Math.min(16, files.length)}, async () => {
    while (next < files.length) {
      const row = files[next++];
      try {
        const s = exact(await metadataFS.lstat(row.path, {bigint: true}));
        // A listing can lag behind a file that is still being written; such a row stays unidentified,
        // and the recycle check refuses it until the next scan.
        if (s.isFile() && !s.isSymbolicLink() && s.size === row.size && s.mtimeMs === row.modified) {
          row.identity = identity(s);
          if (s.nlink > 1) row.links = s.nlink;
        }
      } catch {}
    }
  }));
}

async function scanNative({root, mode, home = null, exclusions = [], browse = false, tree = false, treeMinSize, treeCap, applications = [], minSize = 200 * 1024 ** 2 + 1, folderMinSize = 10 * 1024 ** 2, quickRoots = [], threads, nativePath, engineNote = '', onProgress = () => {}, cancelled = () => false, paused = () => false, metadataFS = metadata}) {
  root = path.resolve(root);
  if (!['quick', 'full'].includes(mode)) throw new Error('Unknown scan mode');
  const request = {root, mode, home, quickRoots, browse, tree, treeMinSize, treeCap, minSize, folderMinSize, threads,
    exclusions: exclusions.map(e => path.resolve(e)),
    appPaths: applications.filter(a => a.path).map(a => path.resolve(a.path))};
  const child = spawn(nativePath, [], {stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true});
  child.stdin.on('error', () => {});
  const send = line => {try {child.stdin.write(line + '\n');} catch {}};
  send(JSON.stringify(request));
  let sentCancel = false, sentPause = false;
  const relay = setInterval(() => {
    if (!sentCancel && cancelled()) {sentCancel = true; send('cancel');}
    const wantPause = paused() && !sentCancel;
    if (wantPause !== sentPause) {sentPause = wantPause; send(wantPause ? 'pause' : 'resume');}
  }, 40);

  let last = null, measured = new Map(), stderr = '';
  child.stderr.on('data', d => {stderr = (stderr + d).slice(-2000);});
  const shape = msg => {
    const base = {files: msg.files, folders: msg.folders, bytes: msg.bytes, skipped: msg.skipped, links: msg.links, excluded: msg.excluded,
      hardlinks: msg.hardlinks, hardlinkBytes: msg.hardlinkBytes, hardlinksUnchecked: msg.hardlinksUnchecked, largeCount: msg.largeCount, largeBytes: msg.largeBytes,
      cloudFiles: msg.cloudFiles, cloudBytes: msg.cloudBytes, allocatedBytes: msg.allocatedBytes, current: msg.current,
      engine: 'native', engineNote, elapsed: msg.elapsed, scope: root, mode, exclusions, done: msg.done, cancelled: msg.cancelled || cancelled(), paused: msg.paused, limit: LIMIT, minSize, folderMinSize};
    if (msg.light) return {...base, light: true};
    measured = new Map(msg.measured.map(m => [m.path, m]));
    const results = sortRows(msg.results), folderResults = [...msg.folderResults].sort(byRank);
    const apps = mergeApplications(applications, measured);
    return {...base, categories: msg.categories, results, folderResults, folderCount: msg.folderCount, applications: apps.filter(a => !a.isDriver), drivers: apps.filter(a => a.isDriver),
      ...(msg.done ? {extensions: msg.extensions, extensionCount: msg.extensionCount} : {}),
      ...(msg.done && msg.tree ? {tree: msg.tree} : {}),
      ...(browse && msg.done ? {children: sortRows(msg.children), childCount: msg.childCount} : {})};
  };

  try {
    await new Promise((resolve, reject) => {
      let settled = false;
      const fail = error => {if (!settled) {settled = true; reject(error);}};
      let chain = Promise.resolve();
      child.on('error', error => {error.engineUnavailable = true; fail(error);});
      // 'close' can arrive while the final message is still being processed, so wait for the chain.
      child.on('close', code => chain.then(() => {
        if (settled) return;
        if (last?.done) {settled = true; return resolve();}
        fail(new Error(`Native scanner exited unexpectedly (${code}).${stderr ? ' ' + stderr.trim() : ''}`));
      }));
      readline.createInterface({input: child.stdout}).on('line', line => {
        // Serialized so the final message (which stamps identities) is always delivered last.
        chain = chain.then(async () => {
          if (settled) return;
          let msg;
          try {msg = JSON.parse(line);} catch {throw new Error('Native scanner returned an unreadable message.');}
          if (msg.error) throw new Error(msg.error);
          const progress = shape(msg);
          if (msg.done) {await stampIdentity(progress.results, metadataFS); if (browse) await stampIdentity(progress.children, metadataFS);}
          last = progress;
          onProgress(progress);
        }).catch(error => {child.kill(); fail(error);});
      });
    });
  } finally {
    clearInterval(relay);
    if (child.exitCode === null) child.kill();
  }
  return last;
}
module.exports = {scanNative, nativeAvailable, PROTOCOL};
