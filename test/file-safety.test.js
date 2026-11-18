'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs/promises');
const path=require('node:path');
const os=require('node:os');
const crypto=require('node:crypto');
const {Worker}=require('node:worker_threads');
const {execFile}=require('node:child_process');
const {promisify}=require('node:util');
const run=promisify(execFile);
const {scan}=require('../src/scanner');
const metadata=require('../src/scan-fs');
const {identity,validateRecycle,createReport,protectedPath}=require('../src/file-actions');
const {exact}=require('../src/file-identity');
async function fixture(t,parent=os.tmpdir()) {
  const root=await fs.mkdtemp(path.join(parent,'ds-read-only-'));
  t.after(async()=>{await fs.chmod(path.join(root,'Downloads','read-only.txt'),0o666).catch(()=>{});await fs.rm(root,{recursive:true,force:true});});
  for(const [name,n] of [['root.txt',20],['Downloads/read-only.txt',70],['Downloads/nested/notes.txt',99],['Documents/info.txt',50],['unusual/other.bin',80]]) {const p=path.join(root,name);await fs.mkdir(path.dirname(p),{recursive:true});await fs.writeFile(p,Buffer.alloc(n,42));}
  await fs.chmod(path.join(root,'Downloads','read-only.txt'),0o444);
  if(process.platform==='win32') await run('attrib.exe',['+H',path.join(root,'Documents','info.txt')],{windowsHide:true});
  await fs.symlink(path.join(root,'unusual'),path.join(root,'Downloads','linked'),'junction');
  return root;
}
async function snapshot(root) {
  const result=[];
  async function visit(p) {const s=await fs.lstat(p);const row={path:path.relative(root,p),mode:s.mode,mtime:s.mtimeMs,birth:s.birthtimeMs,size:s.isFile()?s.size:null,type:s.isSymbolicLink()?'link':s.isDirectory()?'directory':'file'};if(s.isFile()) row.hash=crypto.createHash('sha256').update(await fs.readFile(p)).digest('hex');if(s.isSymbolicLink()) row.target=await fs.readlink(p);result.push(row);if(s.isDirectory()) for(const name of (await fs.readdir(p)).sort()) await visit(path.join(p,name));}
  await visit(root);
  if(process.platform==='win32') {
    const encoded=Buffer.from(JSON.stringify(result.map(row=>path.join(root,row.path)))).toString('base64');
    const script=`$paths=ConvertFrom-Json -InputObject ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('${encoded}')));@($paths | ForEach-Object {[int](Get-Item -Force -LiteralPath $_).Attributes}) | ConvertTo-Json -Compress`;
    const {stdout}=await run('powershell.exe',['-NoProfile','-NonInteractive','-EncodedCommand',Buffer.from(script,'utf16le').toString('base64')],{windowsHide:true});
    const attributes=JSON.parse(stdout);result.forEach((row,i)=>row.attributes=attributes[i]);
  }
  return result;
}
test('scan capabilities expose only immutable directory and metadata reads',()=>{
  assert.deepEqual(Object.keys(metadata).sort(),['lstat','readdir','realpath']);assert.ok(Object.isFrozen(metadata));
});
test('all scan modes, repeated scans, exclusions, application measurement and cancellation preserve files and attributes',async t=>{
  const root=await fixture(t),before=await snapshot(root);
  for(const options of [{mode:'quick'},{mode:'full'},{root:path.join(root,'Downloads'),mode:'full'},{mode:'full',browse:true,minSize:0},{mode:'full',applications:[{name:'App',path:path.join(root,'Downloads'),size:123}]},{mode:'full',exclusions:[path.join(root,'unusual')]}]) {
    await scan({root,minSize:0,...options});assert.deepEqual(await snapshot(root),before);
  }
  let stopped=false;
  await scan({root,mode:'full',concurrency:1,progressInterval:0,onProgress:p=>{if(!p.done) stopped=true;},cancelled:()=>stopped});
  assert.deepEqual(await snapshot(root),before);
});
test('inaccessible metadata and scanner exceptions leave all fixture files untouched',async t=>{
  const root=await fixture(t),before=await snapshot(root);
  const denied={...metadata,readdir:async(p,o)=>{if(p===path.join(root,'Downloads')) throw Object.assign(new Error('Access denied'),{code:'EACCES'});return metadata.readdir(p,o);}};
  const result=await scan({root,mode:'full',metadataFS:denied});assert.ok(result.skipped>0);
  await assert.rejects(scan({root,mode:'full',onProgress:()=>{throw new Error('Simulated worker failure');}}),/Simulated/);
  assert.deepEqual(await snapshot(root),before);
});
test('actual worker scans and forced worker termination never invoke content reads or mutations',async t=>{
  const root=await fixture(t),before=await snapshot(root);
  const scanner=require.resolve('../src/scanner');
  const code=`const {parentPort,workerData}=require('node:worker_threads');const fs=require('node:fs/promises');for(const method of ['writeFile','appendFile','open','readFile','rename','unlink','rm','rmdir','mkdir','copyFile','cp','truncate','chmod','chown','utimes','link','symlink']) fs[method]=()=>{throw new Error('Forbidden scan operation: '+method)};require(workerData.scanner).scan({root:workerData.root,mode:'full',minSize:0,progressInterval:0,concurrency:1,onProgress:d=>parentPort.postMessage(d)}).then(()=>parentPort.close()).catch(e=>{parentPort.postMessage({error:e.message});parentPort.close()});`;
  for(const terminate of [false,true]) {
    await new Promise((resolve,reject)=>{const worker=new Worker(code,{eval:true,workerData:{root,scanner}});let failed=false;worker.on('message',data=>{if(data.error) {failed=true;reject(new Error(data.error));}if(terminate) worker.terminate();});worker.on('error',reject);worker.on('exit',()=>{if(!failed) resolve();});});
    assert.deepEqual(await snapshot(root),before);
  }
});
test('queued folders replaced with junctions are not traversed',async t=>{
  const root=await fixture(t);let swapped=false;
  const queued=path.join(root,'unusual'),moved=path.join(root,'saved-original');
  const adapter={...metadata,lstat:async p=>{if(p===queued && !swapped) {swapped=true;await fs.rename(queued,moved);await fs.symlink(path.join(root,'Documents'),queued,'junction');}return metadata.lstat(p);}};
  const result=await scan({root,mode:'full',metadataFS:adapter,minSize:0});assert.ok(result.links>=2);assert.ok(!result.results.some(f=>f.path===path.join(queued,'info.txt')));
  await fs.unlink(queued);await fs.rename(moved,queued);
});
test('report collisions and links preserve existing destination contents',async t=>{
  const root=await fixture(t),p=path.join(root,'report.csv');await createReport(p,'first');
  await assert.rejects(createReport(p,'second'),/already exists/);assert.equal(await fs.readFile(p,'utf8'),'first');
  const link=path.join(root,'report-link.csv');await fs.link(p,link);await assert.rejects(createReport(link,'second'),/already exists/);assert.equal(await fs.readFile(p,'utf8'),'first');
});
test('recycling rejects changed file identity, modified metadata, protected locations and linked parents',async t=>{
  const root=await fixture(t,path.resolve(__dirname,'../..')),p=path.join(root,'Documents','info.txt'),s=exact(await fs.lstat(p,{bigint:true}));
  const item={path:p,scope:root,size:s.size,modified:s.mtimeMs,identity:identity(s)};
  await validateRecycle(item);
  assert.ok(protectedPath('C:\\Windows\\system32\\example.dll'));assert.ok(protectedPath('C:\\Users\\person\\AppData\\file'));
  await assert.rejects(validateRecycle({...item,identity:{...item.identity,ino:-1}}),/changed/);
  await assert.rejects(validateRecycle({...item,modified:0}),/changed/);
  await assert.rejects(validateRecycle({...item,path:path.join(root,'Downloads','linked','other.bin')}));
  await assert.rejects(validateRecycle({...item,scope:path.join(root,'Downloads')}));
  assert.equal(await fs.readFile(p,'utf8'),'*'.repeat(50));
});
test('external file changes and disappearing entries do not trigger repair or affect other files',async t=>{
  const root=await fixture(t),target=path.join(root,'root.txt');let expected;
  const adapter={...metadata,lstat:async p=>{if(p===target && !expected) {await fs.writeFile(target,'Changed by another application');expected=await snapshot(root);}return metadata.lstat(p);}};
  await scan({root,mode:'full',minSize:0,metadataFS:adapter});assert.deepEqual(await snapshot(root),expected);
  let removed=false;
  const missing={...metadata,lstat:async p=>{if(p===target && !removed) {removed=true;await fs.unlink(target);expected=await snapshot(root);}return metadata.lstat(p);}};
  const result=await scan({root,mode:'full',minSize:0,metadataFS:missing});assert.ok(result.skipped>0);assert.deepEqual(await snapshot(root),expected);
});
