// #8167: a shared Soul link's card names the Soul ("Avery in Eden"). The launcher has no Soul's name by id; the world
// publishes it to every viewer, in its public stream (replica::stream, V1): a body's name is field 30 of its node, a
// reference whose words travel beside the part in its text file, and the body names its Soul by its public
// `souls:body-of` link. The launcher reads that stream as a page does (the pointer, the generation's baseline and the
// parts after it, played on the world's own replica WASM), in a worker thread of its own with a hard time limit, and
// keeps each world's names a short while. Nothing is read that a viewer is not given, and nothing new is published.
//
// A card never waits on the world beyond `waitMs`: a read that has not answered by then leaves the card as it was
// ("A Soul in <world>"), and its answer, when it comes, is kept for the next ask.
import { Worker } from 'node:worker_threads';

/** The Soul's grant (`soul-<32 hex>-<n>`) for the page's public Soul id (`s_<32 hex>-<n>`, bridge.ts soulIdOf), or null. */
export function grantOf(soulId) {
  const m = /^s_([0-9a-f]{32})-(\d{1,20})$/.exec(soulId ?? '');
  return m ? `soul-${m[1]}-${m[2]}` : null;
}

/**
 * A small CBOR reader for the stream's files: integers (as numbers, or bigints past 2^53), byte and text strings,
 * arrays, maps (as Maps), tags (their value) and the simple values and floats.
 */
export function cbor(bytes) {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const view = new DataView(b.buffer, b.byteOffset, b.byteLength);
  let i = 0;
  const arg = (info) => {
    if (info < 24) return info;
    if (info === 24) return b[i++];
    if (info === 25) { const v = view.getUint16(i); i += 2; return v; }
    if (info === 26) { const v = view.getUint32(i); i += 4; return v; }
    if (info === 27) { const v = view.getBigUint64(i); i += 8; return v <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(v) : v; }
    throw new Error(`cbor: length ${info} is not read here`);
  };
  const item = () => {
    const first = b[i++], major = first >> 5, info = first & 31;
    if (major === 7) {
      if (info === 20) return false;
      if (info === 21) return true;
      if (info === 22) return null;
      if (info === 23) return undefined;
      if (info === 25) { const v = view.getFloat16 ? view.getFloat16(i) : NaN; i += 2; return v; }
      if (info === 26) { const v = view.getFloat32(i); i += 4; return v; }
      if (info === 27) { const v = view.getFloat64(i); i += 8; return v; }
      throw new Error(`cbor: simple ${info} is not read here`);
    }
    const a = arg(info);
    switch (major) {
      case 0: return a;
      case 1: return typeof a === 'bigint' ? -1n - a : -1 - a;
      case 2: return b.subarray(i, (i += Number(a)));
      case 3: return new TextDecoder().decode(b.subarray(i, (i += Number(a))));
      case 4: return Array.from({ length: Number(a) }, item);
      case 5: { const m = new Map(); for (let k = 0; k < a; k++) m.set(item(), item()); return m; }
      default: return item();   // 6: a tag, read as its value
    }
  };
  return item();
}

const hex = (u) => Array.from(u, (x) => x.toString(16).padStart(2, '0')).join('');
/** A replica id (`[16-byte scope, counter]`) as text, or null. */
const idKey = (id) => (Array.isArray(id) && id.length === 2 && id[0] instanceof Uint8Array ? `${hex(id[0])}.${String(id[1])}` : null);

/** A words file's rows (`[[reference id, words], ...]`, V1b) into `into`, by reference. */
export function addWords(into, bytes) {
  if (!bytes) return;
  let rows; try { rows = cbor(bytes); } catch { return; }
  if (!Array.isArray(rows)) return;
  for (const r of rows) {
    const k = Array.isArray(r) ? idKey(r[0]) : null;
    if (k && r[1] instanceof Uint8Array) into.set(k, new TextDecoder().decode(r[1]));
  }
}

/** The one Soul a body's public links name (`souls:body-of`, as source.ts publicSoul reads them), as its grant, or null. */
function soulOf(links) {
  if (!Array.isArray(links)) return null;
  const souls = new Set();
  for (const l of links) {
    if (!Array.isArray(l) || typeof l[1] !== 'string' || l[1].split('@')[0] !== 'souls:body-of') continue;
    const id = l[2], audience = l[3];
    if (!(audience instanceof Map) || audience.size !== 1 || audience.get(1) !== 1 || !Array.isArray(id) || !(id[0] instanceof Uint8Array) || id[0].length !== 16) return null;
    souls.add(`soul-${hex(id[0])}-${String(id[1])}`);
  }
  return souls.size === 1 ? [...souls][0] : null;
}

/** Each named Soul's name, from a player's snapshot records (the page's node records) and the words read: grant → name. */
export function namesOf(records, words) {
  const out = new Map();
  for (const r of Array.isArray(records) ? records : []) {
    if (!(r instanceof Map)) continue;
    const soul = soulOf(r.get(9)), f = r.get(6), ref = f instanceof Map ? f.get(30) : null;
    const name = soul && ref instanceof Map ? words.get(idKey(ref.get(21))) : null;
    if (typeof name === 'string' && name.trim()) out.set(soul, name.trim().slice(0, 80));
  }
  return out;
}

/**
 * The names reader. `nameOf({stream, replica}, soulId)` answers within `waitMs` with the Soul's name or null: `stream`
 * is the world's public stream as its page reads it (an absolute URL), `replica` the folder URL its page loads the
 * replica's `replica.js` and `replica_bg.wasm` from. A world's names are kept `keepMs`; a read is stopped at `readMs`,
 * and reads at most `mostParts` parts after its baseline.
 */
export function soulNames({ waitMs = 1500, readMs = 8000, keepMs = 60_000, mostParts = 1000, log = () => {} } = {}) {
  const kept = new Map();   // stream → { at, names, reading }
  const read = (stream, replica) => {
    return new Promise((done) => {
      const worker = new Worker(new URL('./soul-names-worker.mjs', import.meta.url), { workerData: { stream, replica, mostParts, readMs }, resourceLimits: { maxOldGenerationSizeMb: 256 } });
      const end = (names, why) => { clearTimeout(timer); if (why) log(`soul names of ${stream}: ${why}`); void worker.terminate(); done(names); };
      const timer = setTimeout(() => end(null, 'read-timeout'), readMs);
      worker.once('message', (m) => end(m?.names ? new Map(m.names) : null, m?.error ?? null));
      worker.once('error', (e) => end(null, e?.message ?? 'worker-error'));
      worker.once('exit', () => end(null, null));
    });
  };
  return {
    async nameOf({ stream, replica }, soulId) {
      const grant = grantOf(soulId);
      if (!grant || !stream || !replica) return null;
      let k = kept.get(stream);
      if (!k || (!k.reading && Date.now() - k.at > keepMs)) {
        const reading = read(stream, replica).then((names) => { kept.set(stream, { at: Date.now(), names: names ?? k?.names ?? null, reading: null }); });
        kept.set(stream, k = { at: k?.at ?? 0, names: k?.names ?? null, reading });
      }
      if (k.reading) await Promise.race([k.reading, new Promise((ok) => setTimeout(ok, waitMs))]);
      return kept.get(stream)?.names?.get(grant) ?? null;
    },
  };
}
