// #8167: one read of a world's public stream for its Souls' names (soul-names.mjs), on a thread of its own: the
// pointer, the generation's baseline and its words, then each part after it with its words, played on the world's
// replica WASM as the page's worker plays them (apps/web/src/v2-engine/source/worker.ts), then the snapshot's bodies.
// It answers `{names: [[grant, name], ...]}` or `{error}` and ends.
import { parentPort, workerData } from 'node:worker_threads';
import { addWords, cbor, namesOf } from './soul-names.mjs';

const { stream, replica: replicaAt, mostParts, readMs } = workerData;
const hex = (u) => Array.from(u, (x) => x.toString(16).padStart(2, '0')).join('');
const get = async (rel) => {
  const r = await fetch(new URL(rel, stream), { cache: 'no-store', signal: AbortSignal.timeout(readMs) });
  return r.ok ? new Uint8Array(await r.arrayBuffer()) : null;
};

try {
  // the replica its page loads, from the world's own address
  const file = async (name) => { const r = await fetch(new URL(name, replicaAt), { signal: AbortSignal.timeout(readMs) }); if (!r.ok) throw new Error(`no-${name}`); return new Uint8Array(await r.arrayBuffer()); };
  const [js, wasm] = await Promise.all([file('replica.js'), file('replica_bg.wasm')]);
  const replica = await import(`data:text/javascript;base64,${Buffer.from(js).toString('base64')}`);
  await replica.default({ module_or_path: wasm });
  const bytes = await get('pointer');
  if (!bytes) throw new Error('no-pointer');
  const p = cbor(bytes), header = p.get(3), generation = p.get(8) instanceof Uint8Array ? hex(p.get(8)) : null, newest = p.get(1);
  if (!(header instanceof Uint8Array)) throw new Error('pointer-unread');
  const head = await get(`../../../headers/${hex(header)}`);
  if (!head) throw new Error('no-header');
  const dir = generation ? `g/${generation}/` : '', words = new Map();
  let player;
  if (generation) {
    const [baseline, said] = await Promise.all([get(`${dir}baseline`), get(`${dir}baseline.text`)]);
    if (!baseline) throw new Error('no-baseline');
    player = replica.StreamPlayer.fromBaseline(head, baseline);
    addWords(words, said);
  } else player = new replica.StreamPlayer(head);
  const from = Number(player.next()), last = typeof newest === 'number' ? newest : from - 1;
  if (last - from + 1 > mostParts) throw new Error('too-many-parts');
  // the parts and their words, asked for up to 64 ahead, played in number order
  const ask = (n) => Promise.all([get(`${dir}${n}`), get(`${dir}${n}.text`).catch(() => null)]);
  const asked = new Map();
  for (let n = from; n <= last; n++) {
    for (let k = n; k <= Math.min(last, n + 64); k++) if (!asked.has(k)) asked.set(k, ask(k));
    const [part, said] = await asked.get(n); asked.delete(n);
    if (!part) throw new Error('part-missing');
    player.playDeferred(part);
    addWords(words, said);
  }
  if (last >= from) player.verify();
  parentPort.postMessage({ names: [...namesOf(cbor(player.snapshot()), words)] });
} catch (e) {
  parentPort.postMessage({ error: e?.message ?? String(e) });
}
