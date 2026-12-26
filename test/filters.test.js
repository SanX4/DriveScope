const {test} = require('node:test');
const assert = require('node:assert/strict');
const {filterRows} = require('../crates/drivescope-tauri/ui/filters');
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
