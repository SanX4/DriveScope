const {test} = require('node:test');
const assert = require('node:assert/strict');
const {normalizeApplications, onDrive} = require('../src/applications');
test('application inventory deduplicates entries and distinguishes missing sizes and locations', () => {
  const result = normalizeApplications([{Name:'Editor',Location:'C:\\Apps\\Editor',Size:1000},{Name:'Editor',Location:'C:\\Apps\\Editor',Size:0},{Name:'Tool',Location:'D:\\Tools',Size:0},{Name:'No location',Location:'relative',Size:50},{Location:'C:\\Empty'}]);
  assert.equal(result.length,3); assert.equal(result[0].size,1000); assert.equal(result[1].size,null); assert.equal(result[2].path,'');
  assert.deepEqual(onDrive(result,'C:\\').map(a=>a.name),['Editor']);
  assert.deepEqual(onDrive(result,'D:\\').map(a=>a.name),['Tool']);
});
test('hardware driver packages are separated without misclassifying vendor apps and driver tools',()=>{
  const names=['NVIDIA Graphics Driver 580','AMD Chipset Drivers','Intel(R) Chipset Device Software','Realtek High Definition Audio Driver','Editor','NVIDIA Control Panel','Intel Driver & Support Assistant','Driver Booster','MongoDB ODBC Driver','Realtek Audio Console'];
  const rows=normalizeApplications(names.map(Name=>({Name,Location:'C:\\Apps\\'+Name,Size:100})));
  assert.deepEqual(rows.filter(r=>r.isDriver).map(r=>r.name),names.slice(0,4));
  assert.ok(rows.filter(r=>r.isDriver).every(r=>r.itemType==='driver' && r.kind==='Driver package'));
  assert.ok(normalizeApplications([{Name:'Vendor package',Location:'C:\\Windows\\System32\\DriverStore\\FileRepository\\sample',Size:0}])[0].isDriver);
});
