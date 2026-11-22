const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const {normalizeApplications, onDrive, markMissing} = require('../src/applications');
test('application inventory deduplicates entries and distinguishes missing sizes and locations', () => {
  const result = normalizeApplications([{Name:'Editor',Location:'C:\\Apps\\Editor',Size:1000},{Name:'Editor',Location:'C:\\Apps\\Editor',Size:0},{Name:'Tool',Location:'D:\\Tools',Size:0},{Name:'No location',Location:'relative',Size:50},{Location:'C:\\Empty'}]);
  assert.equal(result.length,3); assert.equal(result[0].size,1000); assert.equal(result[1].size,null); assert.equal(result[2].path,'');
  assert.deepEqual(onDrive(result,'C:\\').map(a=>a.name),['Editor']);
  assert.deepEqual(onDrive(result,'D:\\').map(a=>a.name),['Tool']);
});
test('entries whose install folder is gone are marked, and nothing else is',async()=>{
  const apps=normalizeApplications([{Name:'Installed',Location:'F:\\Games\\Installed',Size:5000},{Name:'Removed',Location:'F:\\Games\\Removed',Size:9000},{Name:'Removed, no estimate',Location:'F:\\Games\\Gone2',Size:0},{Name:'Locked',Location:'C:\\Program Files\\WindowsApps\\Locked',Size:0},{Name:'Under a file',Location:'F:\\Games\\file.txt\\inside',Size:7},{Name:'Odd error',Location:'F:\\Games\\Odd',Size:7},{Name:'No location',Location:'',Size:3}]);
  const stat=async p=>{
    const fail=code=>Object.assign(new Error(code+': '+p),{code});
    // Like the real call, an empty path does not exist.
    if(!p||/Removed$|Gone2$/.test(p)) throw fail('ENOENT'); if(/Locked$/.test(p)) throw fail('EACCES'); if(/inside$/.test(p)) throw fail('ENOTDIR'); if(/Odd$/.test(p)) throw fail('EIO');
    return {isDirectory:()=>true};
  };
  const result=await markMissing(apps,stat), by=name=>result.find(a=>a.name===name);
  assert.equal(result.length,apps.length,'no entry is dropped');
  assert.deepEqual(result.filter(a=>a.missing).map(a=>a.name),['Removed','Removed, no estimate','Under a file']);
  assert.equal(by('Removed').sizeSource,'Estimated · folder not found'); assert.equal(by('Removed').size,9000,'the installer\'s figure is kept, only labelled');
  assert.equal(by('Removed, no estimate').sizeSource,'Unknown · folder not found'); assert.equal(by('Removed, no estimate').size,null);
  for(const name of ['Installed','Locked','Odd error','No location']) {assert.equal(by(name).missing,undefined,name+' is not called missing'); assert.ok(!/folder not found/.test(by(name).sizeSource));}
  assert.equal(apps.find(a=>a.name==='Removed').missing,undefined,'the input entries are not changed');
});
test('markMissing against the real file system: an existing folder stays, a removed one is marked',async()=>{
  const dir=await fs.mkdtemp(path.join(os.tmpdir(),'ds-apps-')), gone=path.join(dir,'was-installed'), here=path.join(dir,'installed');
  try {
    await fs.mkdir(here); await fs.mkdir(gone); await fs.rmdir(gone);
    const result=await markMissing([{name:'Here',path:here,sizeSource:'Estimated'},{name:'Gone',path:gone,sizeSource:'Estimated'}]);
    assert.deepEqual(result.map(a=>[a.name,Boolean(a.missing)]),[['Here',false],['Gone',true]]);
  } finally {await fs.rm(dir,{recursive:true,force:true});}
});
test('hardware driver packages are separated without misclassifying vendor apps and driver tools',()=>{
  const names=['NVIDIA Graphics Driver 580','AMD Chipset Drivers','Intel(R) Chipset Device Software','Realtek High Definition Audio Driver','Editor','NVIDIA Control Panel','Intel Driver & Support Assistant','Driver Booster','MongoDB ODBC Driver','Realtek Audio Console'];
  const rows=normalizeApplications(names.map(Name=>({Name,Location:'C:\\Apps\\'+Name,Size:100})));
  assert.deepEqual(rows.filter(r=>r.isDriver).map(r=>r.name),names.slice(0,4));
  assert.ok(rows.filter(r=>r.isDriver).every(r=>r.itemType==='driver' && r.kind==='Driver package'));
  assert.ok(normalizeApplications([{Name:'Vendor package',Location:'C:\\Windows\\System32\\DriverStore\\FileRepository\\sample',Size:0}])[0].isDriver);
});
