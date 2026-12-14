// #8167: one read of a world's public stream for its Souls' names (soul-names.mjs), on a thread of its own: the
// pointer, then the baseline of the generation it names and that baseline's words, and no part after it. It answers
// `{names: [[grant, name], ...]}` or `{error}` and ends.
import { createHash } from 'node:crypto';
import { parentPort, workerData } from 'node:worker_threads';
import { addWords, cbor, namesOf } from './soul-names.mjs';

const { stream, readMs } = workerData, signal = AbortSignal.timeout(readMs);
const get = async (rel) => {
  const r = await fetch(new URL(rel, stream), { signal });
  if (!r.ok) throw new Error(`${rel.split('/').pop()}-${r.status}`);
  return new Uint8Array(await r.arrayBuffer());
};

try {
  const generation = cbor(await get('pointer')).get(8);
  if (!(generation instanceof Uint8Array)) throw new Error('no-generation');   // an old stream with no baseline
  const id = Buffer.from(generation).toString('hex'), words = new Map();
  const [baseline, said] = await Promise.all([get(`g/${id}/baseline`), get(`g/${id}/baseline.text`)]);
  // a generation is named by its baseline's SHA-256
  if (createHash('sha256').update(baseline).digest('hex') !== id) throw new Error('baseline-digest');
  addWords(words, said);
  parentPort.postMessage({ names: [...namesOf(cbor(baseline), words)] });
} catch (e) {
  parentPort.postMessage({ error: e?.message ?? String(e) });
}
