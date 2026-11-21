const path = require('node:path');
const fs = require('node:fs/promises');
const {execFile} = require('node:child_process');
const {promisify} = require('node:util');
const run = promisify(execFile);
const key = p => path.resolve(p).toLowerCase();
function isDriverPackage(entry) {
  if(entry.IsDriver === true || entry.isDriver === true || /driver package/i.test(entry.Kind || entry.kind || '')) return true;
  if(/store app/i.test(entry.Kind || entry.kind || '')) return false;
  const name=String(entry.Name || entry.name || '');
  const location=String(entry.Location || entry.path || '');
  if(/\\Windows\\(?:System32\\)?(?:DriverStore|drivers)(?:\\|$)/i.test(location)) return true;
  // Driver-management utilities, SDKs and database connectors are applications.
  if(/\b(?:ODBC|JDBC|SDK)\b|\bdriver\s*&?\s*support\s*assistant\b|\bdriver\s*(?:booster|easy|updater|support|genius|talent|magician|cleaner|fusion|verifier)\b|\bsnappy driver installer\b/i.test(name)) return false;
  return /\bdrivers?\b/i.test(name) || /^Intel(?:\(R\))?\s+Chipset Device Software\b/i.test(name) || /^AMD (?:Chipset Software|Software(?::|$))/i.test(name) || /^Realtek(?:\s+\w+)*\s+(?:High Definition Audio|USB Card Reader|Card Reader)\b/i.test(name);
}
function normalizeApplications(entries) {
  const unique = new Map();
  for (const entry of entries) {
    if (!entry.Name) continue;
    let location = typeof entry.Location === 'string' ? entry.Location.trim().replace(/^"|"$/g, '') : '';
    if (!path.win32.isAbsolute(location) || !/^[a-z]:\\/i.test(location)) location = '';
    if (location) location = path.win32.normalize(location);
    const estimated = Number(entry.Size);
    const isDriver=isDriverPackage(entry);
    const app = {name: entry.Name, path: location, publisher: entry.Publisher || '', version: entry.Version || '', size: estimated > 0 && Number.isFinite(estimated) ? estimated : null, sizeSource: estimated > 0 ? 'Estimated' : 'Unknown', kind: isDriver ? 'Driver package' : entry.Kind || 'Desktop app', itemType:isDriver ? 'driver' : 'application', isDriver, inferred: !!entry.Inferred};
    const id = `${app.name.toLowerCase()}|${location.toLowerCase()}`;
    if (!unique.has(id) || (!unique.get(id).size && app.size)) unique.set(id, app);
  }
  return [...unique.values()];
}
function onDrive(apps, root) {
  const normalized = key(root);
  return apps.filter(a => a.path && (key(a.path) === normalized || key(a.path).startsWith(normalized.endsWith(path.sep) ? normalized : normalized + path.sep)));
}
// Registry entries outlive the folders they describe: a game folder deleted by hand, a drive that was wiped, a Steam
// library that moved. Marks the entries whose install folder is gone, so they can be labelled instead of passing as
// installed. Only "no such file or directory" counts: a folder that exists but cannot be read (access denied, as for
// some Store app folders) is not called missing. `stat` is injectable for tests.
async function markMissing(apps, stat = fs.lstat) {
  return Promise.all(apps.map(async a => {
    if (!a.path) return a;
    try {await stat(a.path); return a;}
    catch (e) {return e && (e.code === 'ENOENT' || e.code === 'ENOTDIR') ? {...a, missing: true, sizeSource: `${a.sizeSource} · folder not found`} : a;}
  }));
}
async function inventory() {
  const script = await fs.readFile(path.join(__dirname, 'inventory.ps1'), 'utf8');
  const {stdout} = await run('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], {windowsHide: true, timeout: 25000, maxBuffer: 8 * 1024 ** 2});
  const parsed = JSON.parse(stdout.trim() || '[]');
  return normalizeApplications(Array.isArray(parsed) ? parsed : [parsed]);
}
module.exports = {inventory, normalizeApplications, onDrive, isDriverPackage, markMissing};
