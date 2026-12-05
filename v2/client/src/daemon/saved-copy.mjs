// K07 (#6057): the copy saved on disk, so a daemon starts with what it knew (`docs/design/soul-catalog.md` section 7).
//
// Two files in the Soul's runtime folder (`home.mjs` `runtimeOf`):
// - **records** (`copy.records`): every record the copy held, appended as `hash (34 B), length (4 B, big-endian),
//   bytes`. A hash names its record for ever, so saving is appending the new ones. A record the world withheld is kept
//   with length 0. Bytes past the head's `length` are not the copy's (a write a stop cut off) and are written over.
// - **head** (`copy.json`), written beside and renamed in: the format, the world and the seat it is for, the hashes
//   answer of the last finished sync as it came, its version, the stream cursor, the public names and words held
//   (keys 26 and 27) with the record each was given beside, the wall-clock time the copy was last confirmed, and how
//   many bytes of records are valid.
//
// Loading gives the saved hashes answer to a new copy (`onHashes`), answers each records request it then makes
// (`next`) from the file with a records answer built here (`onRecords`), and ends it (`finish`): the library checks
// every record against its hash, so a damaged file fails there and is set aside. The world's hashes answer is then
// compared as always and only what changed is fetched. Rows, the index and outline parents are rebuilt from the
// records, never saved.
//
// Saving is off the command path: what a sync's answers brought is noted by hash as they come (`took`), and written
// after a sync that changed the roots, at most once every SAVE_EVERY ms: read out a slice a turn of the loop, and
// written off the loop a CHUNK at a time (a slow disk never holds a command); on a clean stop, synchronously at once,
// finishing a write under way (`stop`). When the file holds more than twice what the copy holds, it is rewritten
// whole beside and renamed, after a walk of the copy from its roots in slices.

import { closeSync, existsSync, openSync, readFileSync, renameSync, writeFileSync, writeSync } from 'node:fs';
import { open, rename, writeFile } from 'node:fs/promises';
import { decode, idText, publicNameRecords, publicNames, publicWordsOf, rememberPublicNames, rememberPublicWords, takeRecords } from '../brief/copy.mjs';

export const COPY_FORMAT = 'souls-copy/1';
export const SAVE_EVERY = 30_000;
/** Records a compaction walk reads in one turn of the loop. */
const WALK_SLICE = 400;
/** Bytes a save writes at a time (a stop finishes what a save began, from where it got to). */
const CHUNK = 1 << 20;
/** A records file smaller than this (bytes) is never rewritten whole. */
const COMPACT_LEAST = 256 * 1024;
const HASH = 34;

const hex = (b) => Buffer.from(b).toString('hex');

/** A CBOR head in T0's profile: the shortest form of `n` (canonical). */
function cbor(major, n) {
  n = BigInt(n);
  if (n < 24n) return Buffer.from([(major << 5) | Number(n)]);
  const size = n <= 0xffn ? 1 : n <= 0xffffn ? 2 : n <= 0xffffffffn ? 4 : 8;
  const out = Buffer.alloc(size + 1);
  out[0] = (major << 5) | (24 + Math.log2(size));
  for (let k = size; k > 0; k--) { out[k] = Number(n & 255n); n >>= 8n; }
  return out;
}
const bytesOf = (b) => [cbor(2, b.length), Buffer.from(b)];

/** A records answer `{20: n, 22: [record, ...]}`, canonical, as the world's gateway sends one. */
export function recordsAnswer(n, records) {
  return Buffer.concat([cbor(5, 2), cbor(0, 20), cbor(0, n), cbor(0, 22), cbor(4, records.length), ...records.flatMap(bytesOf)]);
}

/** A words reference `<scope hex>-<counter>` as the CBOR `[scope, counter]` a record holds it by. */
function refBytes(ref) {
  const [s, c] = ref.split('-');
  return Buffer.concat([cbor(4, 2), ...bytesOf(Buffer.from(s, 'hex')), cbor(0, c)]);
}

/** One entry of the records file. */
const entryOf = (hash, bytes) => {
  const h = Buffer.alloc(HASH + 4);
  Buffer.from(hash, 'hex').copy(h, 0);
  h.writeUInt32BE(bytes.length, HASH);
  return [h, Buffer.from(bytes)];
};

/** Who a saved copy is for: it is ignored for any other world, gateway or seat. */
export const identityOf = (seat) => ({ world: seat.world, gateway: seat.gateway, scope: seat.grant.scope, actor: seat.grant.actor });

/**
 * The saved copy at `paths` (`{copy, copyHead}`) for `identity`: `{head, index}`, `index` each record's bytes by hash
 * (hex), or `{why}` when there is none to load (`none`) or it is not this seat's or not whole (`format`, `world`,
 * `head`, `records`). Reads only.
 */
export function readSaved(paths, identity) {
  if (!existsSync(paths.copyHead)) return { why: 'none' };
  let head;
  try { head = JSON.parse(readFileSync(paths.copyHead, 'utf8')); } catch { return { why: 'head' }; }
  if (head?.format !== COPY_FORMAT) return { why: 'format' };
  for (const k of Object.keys(identity)) if (head[k] !== identity[k]) return { why: 'world' };
  if (typeof head.hashes !== 'string' || !Number.isSafeInteger(head.length) || head.length < 0) return { why: 'head' };
  let file;
  try { file = readFileSync(paths.copy); } catch { return { why: 'records' }; }
  if (file.length < head.length) return { why: 'records' };
  const index = new Map();
  let at = 0;
  while (at < head.length) {
    if (at + HASH + 4 > head.length) return { why: 'records' };
    const hash = file.toString('hex', at, at + HASH), n = file.readUInt32BE(at + HASH);
    at += HASH + 4;
    if (at + n > head.length) return { why: 'records' };
    index.set(hash, file.subarray(at, at + n));
    at += n;
  }
  return { head, index };
}

/**
 * Gives a saved copy (`readSaved`) to `copy`, a new `wire.Copy`, as a sync through the world would: its hashes answer,
 * then each records request answered from the file. Throws when a record is missing or fails its hash (the copy is
 * then left empty, as new: what it took is let go at the next sync). Gives `{version, held, ms}`.
 */
export function loadInto(copy, { head, index }) {
  const t0 = performance.now();
  const version = copy.onHashes(Buffer.from(head.hashes, 'hex'));
  for (let n = 1; ; n++) {
    const ask = copy.next(BigInt(n));
    if (ask.length === 0) break;
    const records = decode(ask).get(22).map((h) => {
      const r = index.get(hex(h));
      if (r === undefined) throw new Error('copy-missing');
      return r;
    });
    const answer = recordsAnswer(n, records);
    copy.onRecords(answer);
    takeRecords(copy, answer, ask); // decoded now, for the first rows
  }
  const done = JSON.parse(copy.finish());
  // The public names and words, each beside the record it was given with (the copy's own checks apply).
  const beside = (list) => {
    const out = new Map();
    for (const [holder, ref, text] of Array.isArray(list) ? list : []) {
      const r = copy.record(holder);
      if (!r) continue;
      if (!out.has(holder)) out.set(holder, { r, pairs: [] });
      out.get(holder).pairs.push([ref, Buffer.from(String(text), 'utf8')]);
    }
    return [...out.values()];
  };
  const names = beside(head.names), words = beside(head.words);
  const frame = (key, groups, refOf) => Buffer.concat([cbor(5, 2), cbor(0, 22), cbor(4, groups.length), ...groups.flatMap((g) => bytesOf(g.r)),
    cbor(0, key), cbor(4, groups.reduce((s, g) => s + g.pairs.length, 0)),
    ...groups.flatMap((g) => g.pairs.flatMap(([ref, text]) => [cbor(4, 2), refOf(ref), ...bytesOf(text)]))]);
  try { if (names.length) rememberPublicNames(copy, frame(26, names, (ref) => Buffer.concat(bytesOf(Buffer.from(ref, 'hex'))))); } catch { /* names are fetched again */ }
  try { if (words.length) rememberPublicWords(copy, frame(27, words, refBytes)); } catch { /* words come again with their records */ }
  return { version, held: done.held, ms: Math.round(performance.now() - t0) };
}

/** Sets a saved copy that could not be loaded aside (`.set-aside`, the last one only), so a new one is begun. */
export function setAside(paths) {
  for (const p of [paths.copyHead, paths.copy]) if (existsSync(p)) renameSync(p, `${p}.set-aside`);
}

/**
 * Keeps the copy saved. `loaded`: what `readSaved` gave and `loadInto` took, or null to begin a new file. `log` is
 * told of each write that failed (the copy goes on in memory). `ended()` is true once the daemon writes nothing more.
 */
export class CopySaver {
  constructor({ paths, identity, copy, loaded = null, log = () => {}, every = SAVE_EVERY, ended = () => false, compactLeast = COMPACT_LEAST }) {
    Object.assign(this, { paths, identity, copy, log, every, ended, compactLeast });
    this.inFile = new Set(loaded ? loaded.index.keys() : []);
    this.length = loaded ? loaded.head.length : 0;
    this.fresh = !loaded; // the records file is begun anew at the first write
    this.pending = new Map(); // hash → the number of finished syncs when it came (withheld: -1, written as length 0)
    this.wordHolders = new Map((loaded?.head.words ?? []).map(([holder, ref]) => [ref, holder]));
    this.finished = 0;
    this.last = loaded ? { hashes: loaded.head.hashes, version: loaded.head.version, cursor: loaded.head.cursor, confirmedAt: loaded.head.confirmedAt } : null;
    this.held = loaded ? this.inFile.size : 0;
    this.heldBytes = loaded ? loaded.head.length : 0; // until the first sync says

    this.savedAt = -Infinity;
    this.timer = null;
    this.busy = false;
    this.job = null; // an append under way: `{buf, at, taken}`
    this.stopping = false;
    this.slowest = 0; // ms: the longest a save held the loop in one turn
  }

  /** A records answer the copy took: its records noted by hash for the next write, and where its words came. */
  took(ask, answer) {
    const asked = decode(ask).get(22), frame = decode(answer), got = frame.get(22);
    if (!Array.isArray(asked) || !Array.isArray(got) || asked.length !== got.length) return;
    asked.forEach((h, k) => {
      const key = hex(h);
      if (!this.inFile.has(key)) this.pending.set(key, got[k].length === 0 ? -1 : this.finished);
    });
    const pairs = frame.get(27);
    if (!Array.isArray(pairs)) return;
    for (const pair of pairs) {
      if (!Array.isArray(pair) || !Array.isArray(pair[0]) || !(pair[0][0] instanceof Uint8Array)) continue;
      const ref = idText(pair[0]), needle = refBytes(ref);
      const k = got.findIndex((r) => r instanceof Uint8Array && Buffer.from(r).includes(needle));
      if (k >= 0) this.wordHolders.set(ref, hex(asked[k]));
    }
  }

  /** A sync finished: `hashes` its hashes answer as it came, `version`, the stream's `cursor`, whether the roots
   *  `changed`, and R5's `held` and `heldBytes`. The copy is saved now, or once SAVE_EVERY has passed since the last. */
  synced({ hashes, version, cursor, changed, held, heldBytes }) {
    this.finished++;
    this.held = held;
    this.heldBytes = heldBytes;
    this.last = { hashes: hex(hashes), version, cursor, confirmedAt: Date.now() };
    if (!changed && !this.fresh) return;
    this.dirty = true;
    this.schedule();
  }

  /** The next save, SAVE_EVERY after the last (one at a time: a save under way schedules the next as it ends). */
  schedule() {
    if (this.timer || this.busy || this.stopping || this.ended()) return;
    const wait = Math.max(0, this.savedAt + this.every - performance.now());
    this.timer = setTimeout(() => { this.timer = null; this.save(); }, wait);
    this.timer.unref?.();
  }

  /** The entries not yet in the file whose records the copy still holds, and the hashes taken from `pending`; with
   *  `sliced`, a slice of them a turn of the loop. */
  async entries(sliced = false) {
    const out = [], taken = [];
    let t0 = performance.now(), k = 0;
    for (const [hash, at] of [...this.pending]) {
      const bytes = at < 0 ? new Uint8Array() : this.copy.record(hash);
      if (bytes === undefined) { if (at < this.finished) this.pending.delete(hash); continue; } // let go for good
      out.push(...entryOf(hash, bytes));
      taken.push(hash);
      if (sliced && ++k % WALK_SLICE === 0) {
        this.slowest = Math.max(this.slowest, performance.now() - t0);
        await new Promise((r) => setImmediate(r));
        t0 = performance.now();
      }
    }
    this.slowest = Math.max(this.slowest, performance.now() - t0);
    return { out, taken };
  }

  /** The entries, at once (a stop). */
  entriesNow() {
    const out = [], taken = [];
    for (const [hash, at] of this.pending) {
      const bytes = at < 0 ? new Uint8Array() : this.copy.record(hash);
      if (bytes === undefined) continue;
      out.push(...entryOf(hash, bytes));
      taken.push(hash);
    }
    return { out, taken };
  }

  /** The head for the file at `length` bytes, of the sync `last`. */
  headOf(length, last = this.last) {
    const names = publicNames(this.copy), held = new Set(), nameList = [];
    for (const r of publicNameRecords(this.copy, false)) {
      if (!names.has(r.reference) || held.has(r.reference)) continue;
      held.add(r.reference);
      nameList.push([r.hash, r.reference, names.get(r.reference)]);
    }
    const words = [];
    for (const [ref, text] of publicWordsOf(this.copy)) { const h = this.wordHolders.get(ref); if (h) words.push([h, ref, text]); }
    return JSON.stringify({ format: COPY_FORMAT, ...this.identity, ...last, length, names: nameList, words }) + '\n';
  }

  /** Writes what is new, then the head beside and renamed in; or the whole file, when it is over twice the copy. */
  async save() {
    if (this.busy || this.stopping || this.ended() || !this.last || !this.dirty) return;
    this.busy = true;
    this.dirty = false;
    try {
      // By bytes: a big record that changes (a ground a body moves on) is one entry, and many bytes.
      if (this.length >= this.compactLeast && this.length > 2 * (this.heldBytes + (HASH + 4) * this.held)) { await this.compact(); return; }
      const last = this.last, finished = this.finished;
      const { out, taken } = await this.entries(true);
      if (this.stopping) return;
      // Written a chunk at a time off the loop; a stop that comes meanwhile writes the rest itself (`stop`), the
      // same bytes at the same places.
      this.job = { buf: Buffer.concat(out), at: 0, taken };
      if (this.fresh) { closeSync(openSync(this.paths.copy, 'w', 0o600)); this.fresh = false; }
      while (this.job.at < this.job.buf.length) {
        await this.writeChunkOff(this.paths.copy, this.job, this.length);
        if (this.stopping) return; // the stop wrote the rest
      }
      this.finishJob();
      // A sync that ended meanwhile may have let go of a record `last` names before it was read: the next save.
      if (this.finished !== finished) { this.dirty = true; return; }
      await this.writeHeadOff(last);
    } catch (e) {
      this.log(`copy: not saved (${e.code ?? e.message})`);
    } finally {
      this.savedAt = performance.now();
      this.busy = false;
      if (this.dirty) this.schedule();
    }
  }

  /** The records the copy holds, walked from its roots a slice a turn; null when the roots changed meanwhile. */
  async walk() {
    const roots = this.copy.roots(), seen = new Set(), todo = Object.values(JSON.parse(roots)), out = [];
    while (todo.length) {
      const t0 = performance.now();
      for (let k = 0; k < WALK_SLICE && todo.length; k++) {
        const h = todo.pop();
        if (seen.has(h)) continue;
        seen.add(h);
        const bytes = this.copy.record(h);
        if (bytes === undefined) { out.push(...entryOf(h, new Uint8Array())); continue; } // withheld: held as nothing
        out.push(...entryOf(h, bytes));
        const m = decode(bytes);
        for (const [, b] of m.get(0) ?? []) todo.push(hex(b));
        for (const c of m.get(10) ?? []) todo.push(hex(c));
      }
      this.slowest = Math.max(this.slowest, performance.now() - t0);
      await new Promise((r) => setImmediate(r));
      if (this.copy.roots() !== roots || this.ended() || this.stopping) return null;
    }
    return { out, seen };
  }

  /** Up to `most` bytes more of `job` written into `file` at `base`, by one synchronous write (a stop). */
  writeChunk(file, job, base, most = CHUNK) {
    const t0 = performance.now(), fd = openSync(file, 'r+');
    try {
      const n = Math.min(most, job.buf.length - job.at);
      writeSync(fd, job.buf, job.at, n, base + job.at);
      job.at += n;
    } finally { closeSync(fd); }
    this.slowest = Math.max(this.slowest, performance.now() - t0);
  }

  /** Up to CHUNK bytes more of `job` written into `file` at `base`, off the loop. */
  async writeChunkOff(file, job, base) {
    const fh = await open(file, 'r+');
    try {
      const n = Math.min(CHUNK, job.buf.length - job.at);
      await fh.write(job.buf, job.at, n, base + job.at);
      job.at += n;
    } finally { await fh.close(); }
  }

  /** The head of the sync `last`, written beside and renamed in, off the loop. A stop meanwhile leaves it to land. */
  async writeHeadOff(last = this.last) {
    const t0 = performance.now(), text = this.headOf(this.length, last);
    this.slowest = Math.max(this.slowest, performance.now() - t0);
    this.headWriting = true;
    try {
      await writeFile(`${this.paths.copyHead}.tmp`, text, { mode: 0o600 });
      await rename(`${this.paths.copyHead}.tmp`, this.paths.copyHead);
    } finally { this.headWriting = false; }
  }

  /** The appended job's records are in the file: its valid length moves past them. */
  finishJob() {
    this.length += this.job.buf.length;
    for (const h of this.job.taken) { this.inFile.add(h); this.pending.delete(h); }
    this.job = null;
  }

  /** The head of the sync `last` for the file as it is, beside and renamed in. */
  writeHead(last = this.last) {
    const t0 = performance.now();
    writeFileSync(`${this.paths.copyHead}.tmp`, this.headOf(this.length, last), { mode: 0o600 });
    renameSync(`${this.paths.copyHead}.tmp`, this.paths.copyHead);
    this.slowest = Math.max(this.slowest, performance.now() - t0);
  }

  /** The whole file written anew beside, a chunk at a time, and renamed in, then its head. A stop meanwhile leaves it. */
  async compact() {
    const walked = await this.walk();
    if (!walked) { if (!this.stopping) this.dirty = true; return; }
    const tmp = `${this.paths.copy}.tmp`, job = { buf: Buffer.concat(walked.out), at: 0 };
    writeFileSync(tmp, '', { mode: 0o600 });
    while (job.at < job.buf.length) {
      await this.writeChunkOff(tmp, job, 0);
      if (this.stopping) return;
    }
    // In the same turn as the check above, so a stop cannot append to the file this one replaces.
    renameSync(tmp, this.paths.copy);
    this.fresh = false;
    this.length = job.buf.length;
    this.inFile = walked.seen;
    for (const h of walked.seen) this.pending.delete(h);
    await this.writeHeadOff();
  }

  /** A clean stop: an append under way finished, and what is not yet written written now, then the head. */
  stop() {
    clearTimeout(this.timer);
    this.timer = null;
    this.stopping = true;
    const appending = this.job !== null;
    if (!this.last || (!appending && !this.dirty && this.pending.size === 0)) return;
    try {
      if (appending) {
        while (this.job.at < this.job.buf.length) this.writeChunk(this.paths.copy, this.job, this.length, Infinity);
        this.finishJob();
      }
      const { out, taken } = this.entriesNow();
      this.job = { buf: Buffer.concat(out), at: 0, taken };
      if (this.fresh) { closeSync(openSync(this.paths.copy, 'w', 0o600)); this.fresh = false; }
      this.writeChunk(this.paths.copy, this.job, this.length, Infinity);
      this.finishJob();
      // A head being written for an earlier sync is left to land: either head is whole, and names only records the
      // file holds below its length, so a start loads it and compares for the rest.
      if (!this.headWriting) this.writeHead();
    } catch (e) {
      this.log(`copy: not saved at stop (${e.code ?? e.message})`);
    }
  }
}
