const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const {scan} = require('../src/scanner');
const {within,directoryIn,filterRows,reportCSV} = require('../src/features');
async function fixture(t) {
  const root=await fs.mkdtemp(path.join(os.tmpdir(),'drivescope-feature-'));
  t.after(()=>fs.rm(root,{recursive:true,force:true}));
  for(const [name,n] of [['small.txt',3],['nested/deeper/a.bin',7],['keep/secret.bin',500]]) {const p=path.join(root,name);await fs.mkdir(path.dirname(p),{recursive:true});await fs.writeFile(p,Buffer.alloc(n));}
  return root;
}
test('exclusions skip entire branches, remove bytes and mark ancestor totals partial',async t=>{
  const root=await fixture(t);let data;
  await scan({root,mode:'full',minSize:0,exclusions:[path.join(root,'keep')],browse:true,onProgress:p=>data=p});
  assert.equal(data.bytes,10);assert.equal(data.files,2);assert.equal(data.excluded,1);
  assert.deepEqual(data.children.map(f=>f.name),['nested','small.txt']);
  assert.equal(data.children[0].size,7);assert.equal(data.children[0].files,1);
  assert.equal(data.children.some(f=>f.name==='deeper'),false);
  assert.equal(data.scope,root);assert.equal(data.childCount,2);
});
test('folder exploration includes empty folders and small direct files, never junction contents',async t=>{
  const root=await fixture(t);await fs.mkdir(path.join(root,'empty'));
  await fs.symlink(path.join(root,'keep'),path.join(root,'link'),'junction');let data;
  await scan({root,mode:'full',browse:true,minSize:0,onProgress:p=>data=p});
  assert.equal(data.links,1);assert.ok(data.children.some(f=>f.name==='empty' && f.size===0));
  assert.ok(data.children.some(f=>f.name==='small.txt' && f.modified>0));
  assert.ok(!data.children.some(f=>f.name==='link'));
});
test('custom quick scope cannot scan a home folder outside its root',async t=>{
  const root=await fixture(t);const scoped=path.join(root,'nested');
  const result=await scan({root:scoped,mode:'quick',home:root,minSize:0});
  assert.equal(result.files,0);assert.equal(result.bytes,0);
});
test('folder authorization rejects siblings, traversal and junctions at any ancestor',async t=>{
  const root=await fixture(t);
  assert.equal(await directoryIn(root,path.join(root,'nested','deeper')),path.join(root,'nested','deeper'));
  assert.equal(within(root,root+'-sibling'),false);
  await assert.rejects(directoryIn(root,path.join(root,'..')),/selected drive/);
  await fs.symlink(path.join(root,'nested'),path.join(root,'link'),'junction');
  await assert.rejects(directoryIn(root,path.join(root,'link','deeper')),/Linked/);
});
test('date filters use modification time and sort ties deterministically',()=>{
  const rows=[{name:'new',path:'b',size:5,modified:Date.UTC(2026,9,1),kind:'Other'},{name:'old',path:'a',size:5,modified:Date.UTC(2024,0,1),kind:'Video'},{name:'unknown',path:'c',size:null,kind:'Folder'}];
  assert.deepEqual(filterRows(rows,{olderMonths:12,now:Date.UTC(2026,9,10)}).map(f=>f.name),['old']);
  assert.deepEqual(filterRows(rows,{sort:'modified-oldest'}).map(f=>f.name),['old','new','unknown']);
  assert.deepEqual(filterRows(rows,{sort:'modified-newest'}).map(f=>f.name),['new','old','unknown']);
  assert.equal(filterRows(rows,{query:'OLD',kind:'Video',minimum:5}).length,1);
});
test('size and name sorting work for folders, applications and drivers, with unknown sizes last',()=>{
  const rows=[{name:'Zulu',path:'z',size:30},{name:'Alpha',path:'a',size:10},{name:'Unknown',path:'u',size:null}];
  assert.deepEqual(filterRows(rows,{sort:'size-smallest'}).map(r=>r.name),['Alpha','Zulu','Unknown']);
  assert.deepEqual(filterRows(rows,{sort:'name-asc'}).map(r=>r.name),['Alpha','Unknown','Zulu']);
  assert.deepEqual(filterRows(rows,{sort:'name-desc'}).map(r=>r.name),['Zulu','Unknown','Alpha']);
});
test('applications whose folder is gone come after the real ones in every order, however large their recorded size',()=>{
  const rows=[{name:'Gone big',path:'g',size:900,missing:true},{name:'Real small',path:'r',size:1},{name:'Real unknown',path:'u',size:null},{name:'Gone small',path:'h',size:2,missing:true},{name:'Real large',path:'l',size:500}];
  assert.deepEqual(filterRows(rows,{sort:'size'}).map(r=>r.name),['Real large','Real small','Real unknown','Gone big','Gone small']);
  assert.deepEqual(filterRows(rows,{sort:'size-smallest'}).map(r=>r.name),['Real small','Real large','Real unknown','Gone small','Gone big']);
  assert.deepEqual(filterRows(rows,{sort:'name-asc'}).map(r=>r.name),['Real large','Real small','Real unknown','Gone big','Gone small']);
  assert.deepEqual(filterRows(rows,{sort:'name-desc'}).map(r=>r.name),['Real unknown','Real small','Real large','Gone small','Gone big']);
  assert.deepEqual(filterRows(rows.map(({missing,...r})=>r),{sort:'size'}).map(r=>r.name),['Gone big','Real large','Gone small','Real small','Real unknown'],'rows without the mark sort as before');
});
test('CSV quotes multiline paths and formula-like names and records scan limits and scope',()=>{
  const csv=reportCSV([{name:'=SUM(1,2)',path:'folder/"quoted"\nfile',size:7,itemType:'file',modified:Date.UTC(2024,0,1),partial:true}],{scope:'C:\\Downloads',mode:'full',exclusions:['C:\\Downloads\\keep'],coverage:'Largest 2000 retained',limit:2000,cancelled:true});
  assert.ok(csv.startsWith('\uFEFF'));assert.ok(csv.includes('"\'=SUM(1,2)"'));assert.ok(csv.includes('"folder/""quoted""\nfile"'));
  assert.ok(csv.includes('2024-01-01T00:00:00.000Z'));assert.ok(csv.includes('Stopped / partial'));assert.ok(csv.includes('Largest 2000 retained'));assert.ok(csv.includes('C:\\Downloads\\keep'));
});
test('CSV reports the number of names for hardlinked files and leaves single-link files blank',()=>{
  const csv=reportCSV([{name:'a.bin',path:'C:\\a.bin',size:5,itemType:'file',links:3},{name:'b.bin',path:'C:\\b.bin',size:5,itemType:'file'}],{scope:'C:\\',mode:'full',coverage:'x',limit:2000});
  const [header,first,second]=csv.replace('\uFEFF','').trim().split('\r\n');
  const index=header.split(',').indexOf('"Hardlink names"');
  assert.ok(index>=0);
  assert.equal(first.split(',')[index],'"3"');assert.equal(second.split(',')[index],'""');
});
