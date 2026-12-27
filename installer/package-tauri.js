'use strict';
// Builds the earlier WebView2 edition (crates/drivescope-tauri) into release/: the installer (Tauri's NSIS bundle) and the portable program (the
// same single executable, run from anywhere). This script only builds; nothing is uploaded.
const fs = require('node:fs/promises');
const path = require('node:path');
const {spawnSync} = require('node:child_process');
const root = path.resolve(__dirname, '..');
const {version} = require('../package.json');

(async () => {
  const conf = require('../crates/drivescope-tauri/tauri.conf.json');
  if (conf.version !== version) throw new Error(`package.json says ${version}, tauri.conf.json says ${conf.version}.`);
  const cli = require.resolve('@tauri-apps/cli/tauri.js');
  const built = spawnSync(process.execPath, [cli, 'build', '--bundles', 'nsis', '--', '--locked'], {cwd: root, stdio: 'inherit', windowsHide: true});
  if (built.status !== 0) throw new Error('Build failed: ' + built.status);
  const release = path.join(root, 'crates/drivescope-tauri/target/release');
  const exe = path.join(release, 'DriveScope.exe');
  // The program must not need the Visual C++ Redistributable, which a clean Windows install may lack.
  if ((await fs.readFile(exe)).includes('VCRUNTIME140')) throw new Error('DriveScope.exe imports VCRUNTIME140.dll; build it with the static C runtime (see .cargo/config.toml).');
  const out = path.join(root, 'release');
  await fs.mkdir(out, {recursive: true});
  const files = [[path.join(release, 'bundle/nsis', `DriveScope_${version}_x64-setup.exe`), `DriveScope-${version}-WebView2-Setup.exe`], [exe, `DriveScope-${version}-WebView2-Portable.exe`]];
  for (const [from, name] of files) {
    await fs.copyFile(from, path.join(out, name));
    const {size} = await fs.stat(path.join(out, name));
    console.log(`release/${name}: ${(size / 1e6).toFixed(1)} MB`);
  }
})().catch(e => {console.error(e); process.exitCode = 1;});
