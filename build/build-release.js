'use strict';
const fs=require('node:fs/promises');
const path=require('node:path');
const crypto=require('node:crypto');
const {spawnSync}=require('node:child_process');
const root=path.resolve(__dirname,'..');
const cli=require.resolve('electron-builder/cli.js');
function build(args) {const r=spawnSync(process.execPath,[cli,...args],{cwd:root,stdio:'inherit',windowsHide:true});if(r.status!==0) throw new Error('Build failed: '+r.status);}
async function manifest() {
  const files=[];const out=path.join(root,'release','win-unpacked');
  async function visit(dir) {for(const e of await fs.readdir(dir,{withFileTypes:true})) {const p=path.join(dir,e.name);if(e.isSymbolicLink()) throw new Error('Linked packaged path: '+p);if(e.isDirectory()) await visit(p);else files.push({path:path.relative(out,p).split(path.sep).join('/'),sha256:crypto.createHash('sha256').update(await fs.readFile(p)).digest('hex')});}}
  await visit(out);
  files.push({path:'uninstallerIcon.ico',sha256:crypto.createHash('sha256').update(await fs.readFile(path.join(root,'src/assets/icon.ico'))).digest('hex')});
  const pkg=require('../package.json');
  await fs.writeFile(path.join(__dirname,'owned-files.json'),JSON.stringify({appId:pkg.build.appId,version:pkg.version,files},null,2));
}
(async()=>{build(['--win','--dir','--x64']);await manifest();build(['--prepackaged','release/win-unpacked','--win','nsis','portable','--x64']);})().catch(e=>{console.error(e);process.exitCode=1;});
