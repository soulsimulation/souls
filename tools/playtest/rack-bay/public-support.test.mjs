import assert from 'node:assert/strict';
import test from 'node:test';
import {createHash} from 'node:crypto';
import {verifyPublicSupport} from './public-support.mjs';
const bytes = s => Buffer.from(s), hash = b => new Uint8Array(createHash('sha256').update(b).digest());
function fixture() {
  const facts = bytes('{}'), entry = bytes('{"kind":"test:part"}');
  const catalogue = bytes('{"format":"souls/bodies/1","bodies":[]}');
  const pins = ['test:part@fixture'];
  return {header: new Map([[6,pins]]), boot:new Map([[1,bytes('souls/public-boot/1')],[2,hash(facts)],[3,pins],[4,[[bytes('part.json'),hash(entry)]]],[7,hash(catalogue)]]), facts, entries:new Map([['part.json',entry]]), catalogue};
}
test('public support accepts exact boot pins and fingerprints without guessing omitted files', () => {
  const f=fixture(), result=verifyPublicSupport(f);
  assert.deepEqual(result.entries, {'test:part':{kind:'test:part'}});
  assert.equal(result.catalogue, f.catalogue.toString());
  f.entries.clear(); assert.throws(()=>verifyPublicSupport(f), /entry.*missing/);
});
test('public support refuses mismatched catalogue, entries and header pins', () => {
  let f=fixture(); f.catalogue=bytes('{}'); assert.throws(()=>verifyPublicSupport(f), /catalogue.*mismatch/);
  f=fixture(); f.entries.set('part.json',bytes('{}')); assert.throws(()=>verifyPublicSupport(f), /entry.*mismatch/);
  f=fixture(); f.header.set(6,['other']); assert.throws(()=>verifyPublicSupport(f), /pins.*mismatch/);
  f=fixture(); f.catalogue=null; assert.throws(()=>verifyPublicSupport(f), /catalogue.*missing/);
});
test('declared absence of a catalogue preserves the authoritative default contract', () => {
  const f=fixture(); f.boot.delete(7); f.catalogue=null;
  assert.equal(verifyPublicSupport(f).catalogue,null);
});
test('public boot accepts served dotted basenames but refuses path traversal', () => {
  const f=fixture(), entry=f.entries.get('part.json');
  f.entries=new Map([['eden.abacus.json',entry]]);
  f.boot.set(4,[[bytes('eden.abacus.json'),hash(entry)]]);
  assert.deepEqual(verifyPublicSupport(f).entries, {'test:part':{kind:'test:part'}});
  for(const name of ['../part.json','sub/part.json','sub\\part.json','a..part.json']) {
    f.entries=new Map([[name,entry]]);f.boot.set(4,[[bytes(name),hash(entry)]]);
    assert.throws(()=>verifyPublicSupport(f),/entry name invalid/);
  }
});
