'use strict';
const fs=require('node:fs/promises');
const path=require('node:path');
const crypto=require('node:crypto');
const {spawnSync}=require('node:child_process');
const root=path.resolve(__dirname,'..');
const cli=require.resolve('electron-builder/cli.js');
// This script only builds. electron-builder otherwise publishes to GitHub on its own when it detects CI (a push, not a
// pull request) and then fails for lack of a token, so say so explicitly.
function build(args) {const r=spawnSync(process.execPath,[cli,...args,'--publish','never'],{cwd:root,stdio:'inherit',windowsHide:true});if(r.status!==0) throw new Error('Build failed: '+r.status);}
// The native scan helper must exist before packaging, because package.json ships it as an extra resource.
// Release builds should use the MSVC toolchain (the default on Windows CI). On a machine without the MSVC
// linker, set DRIVESCOPE_CARGO_TOOLCHAIN (for example stable-x86_64-pc-windows-gnu) for a local-only build.
function buildNative() {
  const crate=path.join(root,'native','drivescope-scan');
  const toolchain=process.env.DRIVESCOPE_CARGO_TOOLCHAIN;
  if(toolchain && !/^[A-Za-z0-9._-]+$/.test(toolchain)) throw new Error('Invalid DRIVESCOPE_CARGO_TOOLCHAIN.');
  const args=[...(toolchain?['+'+toolchain]:[]),'build','--release','--locked'];
  const r=spawnSync('cargo',args,{cwd:crate,stdio:'inherit',windowsHide:true});
  if(r.error||r.status!==0) throw new Error('Native helper build failed. Install Rust (https://rustup.rs) with the MSVC build tools, or see DRIVESCOPE_CARGO_TOOLCHAIN in build/build-release.js.');
  const exe=path.join(crate,'target','release','drivescope-scan.exe');
  const r2=spawnSync(exe,['--version'],{encoding:'utf8',windowsHide:true,timeout:10000});
  if(r2.status!==0||!/"protocol":\s*1\b/.test(r2.stdout)) throw new Error('The built native helper failed its version handshake.');
  // The shipped helper must not need the Visual C++ Redistributable, which a clean Windows install may lack.
  if(require('node:fs').readFileSync(exe).includes('VCRUNTIME140')) throw new Error('The native helper imports VCRUNTIME140.dll; build it with the static C runtime (see .cargo/config.toml).');
}
async function manifest() {
  const files=[];const out=path.join(root,'release','win-unpacked');
  async function visit(dir) {for(const e of await fs.readdir(dir,{withFileTypes:true})) {const p=path.join(dir,e.name);if(e.isSymbolicLink()) throw new Error('Linked packaged path: '+p);if(e.isDirectory()) await visit(p);else files.push({path:path.relative(out,p).split(path.sep).join('/'),sha256:crypto.createHash('sha256').update(await fs.readFile(p)).digest('hex')});}}
  await visit(out);
  files.push({path:'uninstallerIcon.ico',sha256:crypto.createHash('sha256').update(await fs.readFile(path.join(root,'src/assets/icon.ico'))).digest('hex')});
  const pkg=require('../package.json');
  await fs.writeFile(path.join(__dirname,'owned-files.json'),JSON.stringify({appId:pkg.build.appId,version:pkg.version,files},null,2));
}
(async()=>{buildNative();build(['--win','--dir','--x64']);await manifest();build(['--prepackaged','release/win-unpacked','--win','nsis','portable','--x64']);})().catch(e=>{console.error(e);process.exitCode=1;});
