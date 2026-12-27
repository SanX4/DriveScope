'use strict';
// Builds DriveScope (crates/drivescope-app) into release/: DriveScope-<version>-Setup.exe and -Portable.exe, the names the updater asks for.
// The setup program comes from Tauri's bundler, with the identity and hooks.nsh of the WebView2 edition, so it upgrades an
// installed DriveScope in place. Nothing is uploaded.
const fs = require('node:fs/promises');
const path = require('node:path');
const {spawnSync} = require('node:child_process');
const root = path.resolve(__dirname, '..');
const {version} = require('../package.json');

const run = (what, file, args) => {
  const done = spawnSync(file, args, {cwd: root, stdio: 'inherit', windowsHide: true});
  if (done.status !== 0) throw new Error(`${what} failed: ${done.status ?? done.error}`);
};

(async () => {
  const native = /^version = "(.+)"$/m.exec(await fs.readFile(path.join(root, 'crates/drivescope-app/Cargo.toml'), 'utf8'))[1];
  if (native !== version) throw new Error(`package.json says ${version}, crates/drivescope-app/Cargo.toml says ${native}.`);
  run('Build', 'cargo', ['build', '--release', '--locked', '-p', 'drivescope-app']);
  const exe = path.join(root, 'target/release/DriveScopeNative.exe');
  const bytes = await fs.readFile(exe);
  // The program must not need the Visual C++ Redistributable, which a clean Windows install may lack.
  if (bytes.includes('VCRUNTIME140')) throw new Error('The program imports VCRUNTIME140.dll; build it with the static C runtime (see .cargo/config.toml).');
  if (bytes.includes('DRIVESCOPE_TEST_')) throw new Error('The program contains the test hooks.');

  // The bundler packs whatever stands where a Tauri build would have put the program.
  const place = path.join(root, 'crates/drivescope-tauri/target/release');
  await fs.mkdir(place, {recursive: true});
  await fs.copyFile(exe, path.join(place, 'DriveScope.exe'));
  const config = {bundle: {
    resources: {'THIRD-PARTY-LICENSES.txt': null, '../../THIRD-PARTY-LICENSES.txt': 'THIRD-PARTY-LICENSES.txt', '../../installer/README.txt': 'README.txt'},
    windows: {webviewInstallMode: {type: 'skip'}},   // nothing here uses WebView2
  }};
  run('Installer', process.execPath, [require.resolve('@tauri-apps/cli/tauri.js'), 'bundle', '--bundles', 'nsis', '--config', JSON.stringify(config)]);

  const out = path.join(root, 'release');
  await fs.mkdir(out, {recursive: true});
  for (const [from, name] of [[path.join(place, 'bundle/nsis', `DriveScope_${version}_x64-setup.exe`), `DriveScope-${version}-Setup.exe`], [exe, `DriveScope-${version}-Portable.exe`]]) {
    await fs.copyFile(from, path.join(out, name));
    console.log(`release/${name}: ${((await fs.stat(path.join(out, name))).size / 1e6).toFixed(2)} MB`);
  }
})().catch(e => {console.error(e.message); process.exitCode = 1;});
