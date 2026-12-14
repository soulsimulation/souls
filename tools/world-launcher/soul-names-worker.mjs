// #8167: one read of a world's public stream for its Souls' names (soul-names.mjs), on a thread of its own: the
// pointer, then the baseline of the generation it names and that baseline's words, answered as `{names: [[grant, name],
// ...]}`. Asked then for the `parts`, it reads those after the baseline with their words, plays them on the replica the
// world's page loads, as the page does, and answers `{names, whole: true}`. A failure is `{error}`.
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { parentPort, workerData } from 'node:worker_threads';
import { addWords, cbor, namesOf, namesOfRecords } from './soul-names.mjs';

const { stream, readMs, replica: files } = workerData, signal = AbortSignal.timeout(readMs);
const get = async (rel) => {
  const r = await fetch(new URL(rel, stream), { signal });
  if (!r.ok) throw new Error(`${rel.split('/').pop()}-${r.status}`);
  return Buffer.from(await r.arrayBuffer());
};

// The viewers' origin joins a generation's files into a few objects (#5239, v2/tools/origin/origin.mjs): blocks from a
// fixed start, the last to a multiple of STEP, each file as its length (4 bytes) and its bytes.
const STEP = 4, LEAST = 8, MOST = { parts: 128, words: 1024 };
/** Files 0 to `newest` of one sort (`parts`, or their `words`), in order: joined, and the few past the last object alone. */
async function filesTo(dir, newest, sort) {
  const end = newest + 1 < LEAST ? 0 : Math.floor((newest + 1) / STEP) * STEP, asks = [];
  for (let from = 0; from < end; from += MOST[sort]) {
    const to = Math.min(from + MOST[sort], end) - 1;
    asks.push(get(`${dir}${from}-${to}.${sort}`).then((b) => {
      const out = [];
      for (let at = 0; at < b.length;) { const size = b.readUInt32BE(at); out.push(b.subarray(at + 4, at += 4 + size)); }
      if (out.length !== to - from + 1) throw new Error('joined-short');
      return out;
    }));
  }
  for (let n = end; n <= newest; n++) asks.push(get(`${dir}${n}${sort === 'words' ? '.text' : ''}`).then((b) => [b]));
  return (await Promise.all(asks)).flat();
}

async function run() {
  const pointer = cbor(await get('pointer')), generation = pointer.get(8), newest = pointer.get(1);
  if (!(generation instanceof Uint8Array)) throw new Error('no-generation');   // an old stream with no baseline
  const id = Buffer.from(generation).toString('hex'), dir = `g/${id}/`, words = new Map();
  const [baseline, said] = await Promise.all([get(`${dir}baseline`), get(`${dir}baseline.text`)]);
  // a generation is named by its baseline's SHA-256
  if (createHash('sha256').update(baseline).digest('hex') !== id) throw new Error('baseline-digest');
  addWords(words, said);
  const more = new Promise((ok) => parentPort.once('message', ok)), names = [...namesOf(cbor(baseline), words)];
  // no part after it, or no replica to play one on: the baseline is all there is to read
  if (!Number.isSafeInteger(newest) || !files) return parentPort.postMessage({ names, whole: true });
  parentPort.postMessage({ names });
  await more;
  const [parts, texts, header, replica] = await Promise.all([filesTo(dir, newest, 'parts'), filesTo(dir, newest, 'words'),
    get(`../../../headers/${Buffer.from(pointer.get(3)).toString('hex')}`),
    Promise.all([readFile(files.js), readFile(files.wasm)]).then(async ([js, wasm]) => {
      const m = await import(`data:text/javascript;base64,${js.toString('base64')}`);
      await m.default({ module_or_path: wasm });
      return m;
    })]);
  const player = replica.StreamPlayer.fromBaseline(header, baseline);
  for (const part of parts) player.playDeferred(part);
  player.verify();
  parentPort.postMessage({ names: [...namesOfRecords(cbor(player.snapshot()), [said, ...texts])], whole: true });
}
run().catch((e) => parentPort.postMessage({ error: e?.message ?? String(e) }));
