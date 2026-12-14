// #8167: a shared Soul link's card names the Soul ("Avery in Eden"). The launcher has no Soul's name by id; the world
// publishes it to every viewer, in its public stream (replica::stream): a body's name is field 30 of its node, a
// reference whose words travel beside the state in a text file, and a public `souls:body-of` link joins the body to its
// Soul. Nothing is read that a viewer is not given.
//
// A read is the newest generation's baseline and its words: the public state whole, as a new viewer gets it. A
// generation is 240 parts, 2 minutes of a busy world and far longer in a quiet one, so a Soul asked for that has no
// name there may have come since: the same read then goes on through the parts after it, played on the replica the
// world's page loads. A name changed since the baseline may read as it was until the next one.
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
 * The same of a replica's snapshot, its public state as node records (`6` a node's fields, `9` its links, each `[link,
 * type, the other end, audience]`). `files` are the words files read, oldest first: a part's file holds its own part's
 * words (or the whole world's again), so they are opened from the newest back, and no further than the names need.
 */
export function namesOfRecords(records, files) {
  const wants = [];   // [grant, the name's reference]
  for (const r of records) {
    const fields = r.get(6), ref = fields instanceof Map ? fields.get(30) : null, links = r.get(9);
    if (!(ref instanceof Map) || !Array.isArray(links)) continue;
    const of = new Set(links.filter((l) => Array.isArray(l) && typeof l[1] === 'string' && l[1].split('@')[0] === 'souls:body-of' && isPublic(l[3]) && idKey(l[2])).map((l) => `soul-${hex(l[2][0])}-${String(l[2][1])}`));
    if (of.size === 1) wants.push([[...of][0], idKey(ref.get(21))]);
  }
  const words = new Map();
  let last = null;
  for (let i = files.length - 1; i >= 0 && wants.some(([, ref]) => !words.has(ref)); i--) {
    if (last && Buffer.compare(last, files[i]) === 0) continue;
    const older = new Map(); addWords(older, last = files[i]);
    for (const [ref, w] of older) if (!words.has(ref)) words.set(ref, w);
  }
  return new Map(wants.flatMap(([grant, ref]) => { const name = words.get(ref)?.trim().slice(0, 80); return name ? [[grant, name]] : []; }));
}

/**
 * The names reader. `nameOf(stream, soulId, replica)` answers within `waitMs` with the Soul's name or null: `stream` is
 * the world's public stream as its page reads it (an absolute URL), `replica` the page's replica as two files here
 * (`{js, wasm}`; null: the parts after a baseline are not read). What a read found is kept `keepMs`, a failure too; a
 * read is stopped at `readMs`; at most `mostReads` run at once. `reads()` is how many run now.
 */
export function soulNames({ waitMs = 1500, readMs = 8000, keepMs = 60_000, mostReads = 2, log = () => {} } = {}) {
  // stream → its newest read: `names` (grant → name), `whole` (the parts were read too, or could not be), `wanted` (the
  // Souls asked for while it runs), `step` (settles when `names` next changes or the read ends)
  const kept = new Map();
  let running = 0;
  const read = (stream, replica, names) => {
    const k = { at: 0, names, whole: false, reading: true, wanted: new Set() };
    let next; const turn = () => { const was = next; k.step = new Promise((ok) => { next = ok; }); was?.(); };
    turn();
    let over = false, w, timer;
    const end = (why) => {
      if (over) return;
      over = true; clearTimeout(timer); void w?.terminate();
      if (why) { k.whole = true; log(`soul names of ${stream}: ${why}`); }   // a failure is kept, not tried again at each ask
      k.at = Date.now(); k.reading = false; k.wanted.clear(); turn();
    };
    try { w = new Worker(new URL('./soul-names-worker.mjs', import.meta.url), { workerData: { stream, readMs, replica }, resourceLimits: { maxOldGenerationSizeMb: 256 } }); }
    catch (e) { end(e?.message ?? 'no-worker'); return k; }
    running++;
    // the thread counts against the cap until it has gone, not only until it has answered
    w.once('exit', () => { running--; end('worker-exit'); });
    w.on('error', (e) => end(e?.message ?? 'worker-error'));
    w.on('message', (m) => {
      if (over) return;
      if (!m?.names) return end(m?.error ?? 'worker-answer');
      k.names = new Map(m.names); k.whole = m.whole || !replica;
      if (k.whole || [...k.wanted].every((g) => k.names.has(g))) return end();
      w.postMessage('parts');
      turn();
    });
    timer = setTimeout(() => end('read-timeout'), readMs);
    return k;
  };
  return {
    reads: () => running,
    async nameOf(stream, soulId, replica = null) {
      const grant = grantOf(soulId);
      if (!grant || !stream) return null;
      let k = kept.get(stream);
      if (!k?.reading && (!k || Date.now() - k.at > keepMs || (!k.whole && !k.names.has(grant)))) {
        if (running >= mostReads) return k?.names.get(grant) ?? null;
        for (const [other, o] of kept) if (!o.reading && Date.now() - o.at > keepMs) kept.delete(other);   // the map holds only what was read lately
        kept.set(stream, k = read(stream, replica, k?.names ?? new Map()));
      }
      if (k.reading) {
        k.wanted.add(grant);
        let timer, late = false;
        const bound = new Promise((ok) => { timer = setTimeout(() => { late = true; ok(); }, waitMs); });
        while (k.reading && !late && !k.names.has(grant)) await Promise.race([k.step, bound]);
        clearTimeout(timer);
      }
      return k.names.get(grant) ?? null;
    },
  };
}
