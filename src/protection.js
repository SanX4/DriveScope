/* Which places and files this app will never move to the Recycle Bin, and why. Pure (no file access), so the main
   process and the interface share one rule: a row says "Protected" before anyone selects it, and the cleanup step
   applies the same rule again. */
(() => {
// Folders directly under a drive root.
const ROOT_FOLDERS = new Map([
  ['windows', 'a Windows system folder'], ['windows.old', 'a previous Windows installation'], ['$windows.~bt', 'Windows upgrade files'],
  ['$windows.~ws', 'Windows upgrade files'], ['$sysreset', 'Windows reset files'], ['recovery', 'a Windows recovery folder'],
  ['system volume information', 'a Windows system folder'], ['$recycle.bin', 'the Recycle Bin'], ['documents and settings', 'a Windows system folder'],
  ['program files', 'an installed-program folder'], ['program files (x86)', 'an installed-program folder'], ['programdata', 'an installed-program folder']
]);
// Folders that hold secrets or whole repositories, wherever they are.
const FOLDERS = new Map([
  ['appdata', 'application data'], ['.git', 'a Git repository'], ['.ssh', 'SSH keys'], ['.gnupg', 'GPG keys'],
  ['.aws', 'cloud credentials'], ['.azure', 'cloud credentials'], ['.kube', 'cluster credentials']
]);
const FILES = [
  [/^\.env(\..+)?$/i, 'an environment (secrets) file'],
  [/^id_(rsa|dsa|ecdsa|ed25519)(\.pub)?$/i, 'an SSH key'],
  [/\.(kdbx|pfx|p12)$/i, 'a password or certificate file']
];
// The reason a path is protected, or null when it may be offered for the Recycle Bin.
function protectedReason(p) {
  if (typeof p !== 'string') return 'not a file path';
  const parts = p.replace(/\//g, '\\').split('\\');
  if (parts.length < 2 || !/^[a-z]:$/i.test(parts[0])) return null;
  const name = parts.at(-1), folders = parts.slice(1, -1).map(f => f.toLowerCase());
  if (!folders.length) return 'a file in the drive root';
  if (ROOT_FOLDERS.has(folders[0])) return ROOT_FOLDERS.get(folders[0]);
  for (const folder of folders) if (FOLDERS.has(folder)) return FOLDERS.get(folder);
  for (const [pattern, reason] of FILES) if (pattern.test(name)) return reason;
  return null;
}
const HARDLINK_NOTE = 'This file has other names (hardlinks), so moving this one to the Recycle Bin would free no space. It was left alone.';
// Why a scan row can never be offered for the Recycle Bin, or null. The interface and the cleanup step both use it.
function refusalReason(item) {
  if (item.cloud) return 'Cloud-only: it is not stored on this PC, so it cannot be recycled here.';
  if (item.links > 1) return HARDLINK_NOTE;
  const why = protectedReason(item.path);
  return why ? 'Protected: ' + why + '. Open its folder to review it.' : null;
}
if (typeof module !== 'undefined') module.exports = {protectedReason, refusalReason, HARDLINK_NOTE};
else window.driveProtection = {protectedReason, refusalReason, HARDLINK_NOTE};
})();
