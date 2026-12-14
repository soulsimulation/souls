// #8167: a shared Soul link's card names the Soul ("Avery in Eden"). The launcher has no Soul's name by id; the world
// publishes it to every viewer, in its public stream (replica::stream): a body's name is field 30 of its node, a
// reference whose words travel beside the state in a text file, and a public `souls:body-of` link joins the body to its
// Soul. The launcher reads the newest generation's baseline and its words, the public state whole as a new viewer gets
// it, and none of the parts after it: a name almost never changes, and the baseline is one fetch on a world of any age.
// A Soul that came, or was renamed, since that baseline reads as it did then, until the next one (a generation is 240
// parts: 2 minutes of a busy world, longer in a quiet one). Nothing is read that a viewer is not given.
//
// The asks come from anyone on the internet, so the work they can cause is bounded: a card waits at most `waitMs`; a
// world has one read at a time, shared by every ask that comes meanwhile, and its answer (or failure) is kept; at most
// `mostReads` worlds are read at once, each on a worker thread with a time limit, and an ask past that gets no name at
// once. No name leaves the card as it was ("A Soul in <world>").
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

const isPublic = (audience) => audience instanceof Map && audience.size === 1 && audience.get(1) === 1;

/**
 * Each named Soul's name in a baseline (`{1: format, 2: header, 3: the public state, 4: cursor}`; the state's field 2
 * is its nodes and 3 its links, as `[id, value]` pairs), with the words read: grant → name. A body is the Soul's by one
 * public `souls:body-of` link, as the page reads it (source.ts publicSoul); a body of two Souls names neither.
 */
export function namesOf(baseline, words) {
  const state = baseline instanceof Map ? baseline.get(3) : null, out = new Map();
  const nodes = state instanceof Map ? state.get(2) : null, links = state instanceof Map ? state.get(3) : null;
  if (!Array.isArray(nodes) || !Array.isArray(links)) throw new Error('baseline-unread');
  const named = new Map();   // body → its name
  for (const [id, node] of nodes) {
    const fields = node instanceof Map ? node.get(5) : null, ref = fields instanceof Map ? fields.get(30) : null;
    const name = ref instanceof Map ? words.get(idKey(ref.get(21))) : null;
    if (typeof name === 'string' && name.trim()) named.set(idKey(id), name.trim().slice(0, 80));
  }
  const souls = new Map();   // body → the Souls its links name
  for (const [, link] of links) {
    if (!(link instanceof Map) || typeof link.get(1) !== 'string' || link.get(1).split('@')[0] !== 'souls:body-of' || !isPublic(link.get(4))) continue;
    const ends = link.get(2);
    if (!Array.isArray(ends) || ends.length !== 2) continue;
    for (const [body, soul] of [[ends[0], ends[1]], [ends[1], ends[0]]]) {
      const b = idKey(body);
      if (named.has(b) && idKey(soul)) souls.set(b, (souls.get(b) ?? new Set()).add(`soul-${hex(soul[0])}-${String(soul[1])}`));
    }
  }
  for (const [b, of] of souls) if (of.size === 1) out.set([...of][0], named.get(b));
  return out;
}

/**
 * The names reader. `nameOf(stream, soulId)` answers within `waitMs` with the Soul's name or null: `stream` is the
 * world's public stream as its page reads it (an absolute URL). A read's answer is kept `keepMs`, a failed read's lack
 * of one too; a read is stopped at `readMs`; at most `mostReads` run at once. `reads()` is how many run now.
 */
export function soulNames({ waitMs = 1500, readMs = 8000, keepMs = 60_000, mostReads = 2, log = () => {} } = {}) {
  const kept = new Map();   // stream → { at, names, reading }
  let running = 0;
  const read = (stream) => new Promise((done) => {
    let w; try { w = new Worker(new URL('./soul-names-worker.mjs', import.meta.url), { workerData: { stream, readMs }, resourceLimits: { maxOldGenerationSizeMb: 256 } }); } catch (e) { log(`soul names: ${e?.message ?? e}`); return done(null); }
    let over = false;
    running++;
    // the thread counts against the cap until it has gone, not only until it has answered
    w.once('exit', () => { running--; end(null, 'worker-exit'); });
    const end = (names, why) => { if (over) return; over = true; clearTimeout(timer); if (why) log(`soul names of ${stream}: ${why}`); void w.terminate(); done(names); };
    const timer = setTimeout(() => end(null, 'read-timeout'), readMs);
    w.once('message', (m) => end(m?.names ? new Map(m.names) : null, m?.error ?? null));
    w.on('error', (e) => end(null, e?.message ?? 'worker-error'));
  });
  return {
    reads: () => running,
    async nameOf(stream, soulId) {
      const grant = grantOf(soulId);
      if (!grant || !stream) return null;
      let k = kept.get(stream);
      if (!k?.reading && (!k || Date.now() - k.at > keepMs)) {
        if (running >= mostReads) return k?.names?.get(grant) ?? null;
        const before = k?.names ?? null;
        k = { at: 0, names: before, reading: null };
        for (const [other, o] of kept) if (!o.reading && Date.now() - o.at > keepMs) kept.delete(other);   // the map holds only what was read lately
        kept.set(stream, k);
        const mine = k;
        mine.reading = read(stream).then((names) => { mine.names = names ?? before; mine.at = Date.now(); mine.reading = null; });
      }
      if (k.reading) {
        let timer;
        await Promise.race([k.reading, new Promise((ok) => { timer = setTimeout(ok, waitMs); })]);
        clearTimeout(timer);
      }
      return k.names?.get(grant) ?? null;
    },
  };
}
