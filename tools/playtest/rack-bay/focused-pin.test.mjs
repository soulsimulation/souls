import assert from 'node:assert/strict';
import test from 'node:test';
import {mkdtempSync,mkdirSync,writeFileSync,rmSync} from 'node:fs';
import {join} from 'node:path';
import {focusedPin,sha256} from './focused-pin.mjs';

function fixture(t) {
  const root=mkdtempSync(new URL('../../../.local/focused-pin-',import.meta.url).pathname);
  t.after(()=>rmSync(root,{recursive:true,force:true}));
  const checkout=join(root,'.local/checkout'),bin=join(root,'.local/bin'),pkg=join(root,'.local/pkg');
  const put=(file,text='fixture')=>{mkdirSync(join(file,'..'),{recursive:true});writeFileSync(file,text);return sha256(text);};
  const pin={format:'rack-focused-artifacts/1',engineHead:'a'.repeat(40),rendererHead:'b'.repeat(40),checkout,engine:{},replica:{},renderer:{}};
  for(const name of ['worldd','gatewayd','directoryd','testworld','assets-check','register-world'])pin.engine[name]=put(join(bin,name));
  for(const name of ['replica.js','replica_bg.wasm'])pin.replica[name]=put(join(pkg,name));
  for(const name of ['apps/web/dist/index.html','apps/web/dist/assets/main.js','v2/web/dist/index.html','mars/viewer/dist/client/modular/humanoid/kit.json','content/kinds/construction/deck_bay.json'])pin.renderer[name]=put(join(checkout,name));
  pin.frame={file:'.local/frame.json',sha256:put(join(root,'.local/frame.json'),'{"kind":"mars:rack_upright_12ft"}'),sourceHead:pin.engineHead};
  const path=join(root,'.local/pin.json');
  const read=()=>{writeFileSync(path,JSON.stringify(pin));return focusedPin(root,path,{bin,pkg});};
  return {root,pin,read,put,checkout};
}

test('focused artifacts require exact complete assets and owner entry provenance',t=>{
  const f=fixture(t),loaded=f.read();assert.equal(loaded.frame.kind,'mars:rack_upright_12ft');
  f.put(join(f.checkout,'apps/web/dist/assets/main.js'),'changed');assert.throws(()=>loaded.check(),/changed/);
  f.pin.renderer['apps/web/dist/assets/main.js']=sha256('changed');f.read();
  delete f.pin.renderer['apps/web/dist/assets/main.js'];assert.throws(f.read,/incomplete/);
  f.pin.renderer['apps/web/dist/assets/main.js']=sha256('changed');
  f.pin.frame.sourceHead='c'.repeat(40);assert.throws(f.read,/provenance/);
});

test('focused pin rejects private and traversal names before resolving files',t=>{
  const f=fixture(t);
  for(const name of ['apps/web/dist/../../_PrIvAtE/no.json','apps/web/dist/.env','content/kinds/CREDENTIALS.json','apps/web/dist/STRANGERS-CONFERENCE-TESTS/no.json']) {
    f.pin.renderer[name]='0'.repeat(64);assert.throws(f.read,/forbidden|invalid/,name);delete f.pin.renderer[name];
  }
});
