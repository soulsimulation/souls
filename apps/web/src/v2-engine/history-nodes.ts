// A node record of a world's public history, as the replica's `historyTimeline` gives it, read into the fields the
// bridge reads (v2/web/src/source/source.ts NodeRec). Moved out of history-worker.ts unchanged (#5783), so the page's
// history worker and the notable-moments tool (tools/recording-meta/moments.mjs) read a node one way: no DOM, no
// worker globals, no replica.
import { encode } from './source/profile.ts';
import {nativeId as key,carryFields} from './source/carry-fields.ts';
import {fieldsOf} from './source/kinds-state.ts';
import {defaultFamilyOf} from './source/family-record.ts';
import type {NodeRec} from './source/source.ts';

const num = (v: unknown): number => (typeof v === 'bigint' ? Number(v) : (v as number));
const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
type IdValue = [Uint8Array, number];
const rows = (v: unknown) => (v as unknown[][] | undefined)?.map((r) => r.map(num));
const text = new TextDecoder();

export function nodeRec(v: Map<number, unknown>): NodeRec {
  const pose = v.get(7) as Map<number, unknown> | undefined;
  const moved = v.get(8) as Map<number, unknown> | undefined;
  const f = (v.get(6) as Map<number, unknown>) ?? new Map();
  const rec: NodeRec = {
    id: key(v.get(1) as IdValue),
    kind: v.get(2) as string,
    parent: v.has(3) ? key(v.get(3) as IdValue) : null,
    slot: v.has(4) ? num(v.get(4)) : null,
    pos: ((pose?.get(2) as unknown[]) ?? [0, 0, 0]).map(num) as NodeRec['pos'],
    rot: ((pose?.get(3) as unknown[]) ?? [1 << 30, 0, 0, 0]).map(num) as NodeRec['rot'],
    at: moved ? num(moved.get(1)) : null,
  };
  rec.fields=fieldsOf(f);
  const origin=f.get(1),definition=f.get(2);
  if(typeof origin==='string'&&definition instanceof Uint8Array){rec.defines=origin;rec.entry=definition;}
  if(origin instanceof Uint8Array&&(typeof definition==='string'||definition instanceof Uint8Array))rec.def=typeof definition==='string'?definition:text.decode(definition);
  if(f.get(19) instanceof Uint8Array)try{rec.params=JSON.parse(text.decode(f.get(19) as Uint8Array));}catch{ /* retained canonical defaults */ }
  if(Array.isArray(f.get(102)))rec.defBodies=(f.get(102) as unknown[][]).flatMap(r=>r[0] instanceof Uint8Array&&r[1] instanceof Uint8Array?[[text.decode(r[0]),text.decode(r[1])] as [string,string]]:[]);
  if (f.get(1) instanceof Uint8Array) rec.origin = text.decode(f.get(1) as Uint8Array);
  if (f.has(13)) rec.slots = rows(f.get(13));
  carryFields(rec,f); // membership, holds and (#5134) where an activity's node holds its slots' riders
  if (f.has(32)) rec.body = hex(f.get(32) as Uint8Array);
  if (f.has(80)) rec.course = encode(f.get(80));
  // the world node's calendar (fields 60, 61), which dates each take as the live bridge dates it
  if (f.has(60) && f.has(61)) rec.sky = { 60: num(f.get(60)), 61: num(f.get(61)) };
  const family = defaultFamilyOf(f); // #5068: which slot of a default body is which hand, as the live reader reads it
  if (family) rec.family = family;
  return rec;
}
