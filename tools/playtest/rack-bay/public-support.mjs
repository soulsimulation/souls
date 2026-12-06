// Read-only verification of the public boot support supplied beside a capture.
import {createHash} from 'node:crypto';
export const publicEntryName = name => /^[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*\.json$/.test(name);
const raw = (v, name) => { if (!(v instanceof Uint8Array)) throw new Error(`${name} missing`); return Buffer.from(v); };
const digest = b => createHash('sha256').update(b).digest();
const exact = (a,b,name) => { if (!raw(a,name).equals(raw(b,name))) throw new Error(`${name} mismatch`); };
export function verifyPublicSupport({header,boot,facts,entries,catalogue}) {
  if (!(header instanceof Map) || !(boot instanceof Map) || !(entries instanceof Map)) throw new Error('public support records missing');
  exact(boot.get(1),Buffer.from('souls/public-boot/1'),'boot format');
  exact(boot.get(2),digest(raw(facts,'facts')),'facts fingerprint');
  if (!Array.isArray(boot.get(3)) || JSON.stringify(boot.get(3))!==JSON.stringify(header.get(6))) throw new Error('public kind pins mismatch');
  if (!Array.isArray(boot.get(4))) throw new Error('public entry manifest missing');
  const out=Object.create(null), seen=new Set();
  for (const row of boot.get(4)) {
    if (!Array.isArray(row) || row.length!==2) throw new Error('public entry manifest invalid');
    const name=raw(row[0],'entry name').toString('utf8');
    if (!publicEntryName(name) || seen.has(name)) throw new Error('public entry name invalid');
    seen.add(name);
    const content=raw(entries.get(name),'entry bytes');
    exact(row[1],digest(content),'entry fingerprint');
    const entry=JSON.parse(content.toString('utf8'));
    if (typeof entry.kind!=='string' || Object.hasOwn(out,entry.kind)) throw new Error('public entry kind invalid');
    out[entry.kind]=entry;
  }
  if (entries.size!==seen.size) throw new Error('unlisted public entry');
  if (boot.has(7)) exact(boot.get(7),digest(raw(catalogue,'catalogue')),'catalogue fingerprint');
  else if (catalogue!=null) throw new Error('unlisted public catalogue');
  return {entries:Object.fromEntries(Object.entries(out)),catalogue:catalogue==null?null:raw(catalogue,'catalogue').toString('utf8')};
}
