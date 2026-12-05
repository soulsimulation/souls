// #6086 (K35): recordings in retrospect, the part that touches no browser. A recording is a picture of a moment the
// Soul remembers, made after the fact, on request, from the world's own public history (`recall.mjs`). At the moment
// itself nothing is kept beyond what memory keeps: when (the record's time) and where (its place).
//
// A Soul's recordings live in its folder, `souls/<id>/recordings/`: `index.json` (`souls-recordings/1`: whether the
// owner said yes, the size limit, one row per picture) and one JPEG per moment. Off until the owner says yes; over the
// limit, the oldest made go first. The pictures are the client's, made again on request; the index's `on` and `limitBytes`
// are the owner's.
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, renameSync, statSync, unlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const RECORDINGS = 'recordings', INDEX = 'index.json', VERSION = 'souls-recordings/1';
/** The limit on one Soul's recordings, bytes: by default, and the least and most an owner may set. */
export const LIMIT_BYTES = 20 * 1024 * 1024, LIMIT_LEAST = 1024 * 1024, LIMIT_MOST = 500 * 1024 * 1024;
/** At most this many moments are filmed for one request of the digest's notable moments. */
export const NOTABLE_MOST = 3;
const FILE = /^[0-9a-f]{16}\.jpg$/;

const fail = (code, detail) => Object.assign(new Error(detail), { code });
export const recordingsDir = (soulDir) => join(soulDir, RECORDINGS);
const empty = () => ({ version: VERSION, on: false, limitBytes: LIMIT_BYTES, items: [] });

/** The Soul's recordings index. None is off with no pictures; one that is not an index reads as `unreadable` and is never written over. */
export function readRecordings(soulDir) {
  const file = join(recordingsDir(soulDir), INDEX);
  if (!existsSync(file)) return empty();
  try {
    const i = JSON.parse(readFileSync(file, 'utf8'));
    if (i?.version !== VERSION || typeof i.on !== 'boolean' || !Array.isArray(i.items)) throw new Error('not an index');
    const limitBytes = Number.isSafeInteger(i.limitBytes) && i.limitBytes >= LIMIT_LEAST && i.limitBytes <= LIMIT_MOST ? i.limitBytes : LIMIT_BYTES;
    return { ...i, limitBytes, items: i.items.filter((r) => typeof r?.record === 'string' && FILE.test(r.file ?? '') && Number.isSafeInteger(r.bytes)) };
  } catch { return { ...empty(), unreadable: true }; }
}

/** Written whole, then renamed over the index. */
export function writeRecordings(soulDir, index) {
  if (index.unreadable) throw fail('recordings-unreadable', `${RECORDINGS}/${INDEX} could not be read, so it is left as it is`);
  const dir = recordingsDir(soulDir), file = join(dir, INDEX);
  mkdirSync(dir, { recursive: true });
  writeFileSync(`${file}.tmp`, `${JSON.stringify({ version: VERSION, on: index.on, limitBytes: index.limitBytes, items: index.items, ...(index.lastRefusal ? { lastRefusal: index.lastRefusal } : {}) }, null, 2)}\n`);
  renameSync(`${file}.tmp`, file);
}

/** The owner's yes or no, and the limit in MB. Turning off keeps the pictures made; nothing more is made. */
export function setRecordings(soulDir, { on, limitMb } = {}) {
  const index = readRecordings(soulDir);
  if (typeof on === 'boolean') index.on = on;
  if (limitMb !== undefined) {
    const bytes = Math.round(Number(limitMb) * 1024 * 1024);
    if (!Number.isSafeInteger(bytes) || bytes < LIMIT_LEAST || bytes > LIMIT_MOST) throw fail('recordings-limit', `the limit is ${LIMIT_LEAST / 1024 / 1024} to ${LIMIT_MOST / 1024 / 1024} MB`);
    index.limitBytes = bytes;
  }
  const removed = prune(soulDir, index);
  writeRecordings(soulDir, index);
  return { ...summaryOf(index), removed };
}

/** The place a memory record happened at: its own place, a recipient's, or where it met someone. */
export const placeOfRecord = (v) => [v?.placeId, v?.recipientPlace, ...(Array.isArray(v?.met) ? v.met.map((m) => m?.where) : [])].find((p) => typeof p === 'string' && p) ?? null;

/**
 * The moment record `id` in the memory log `records` names: when (its time, real; world time is taken as the same
 * line until the Soul's client gives the world's own, `recall.mjs` `worldTimeOf`) and where.
 */
export function momentOf(records, id) {
  const r = records.find((x) => x.value?.id === id)?.value;
  if (!r) throw fail('no-such-record', `no record ${String(id).slice(0, 80)} in this Soul's memory`);
  const place = placeOfRecord(r), ms = Date.parse(r.at);
  if (!place) throw fail('no-place', `record ${id} names no place, so there is nowhere to film`);
  if (!Number.isFinite(ms)) throw fail('no-time', `record ${id} has no time`);
  const world = typeof r.world === 'string' ? r.world : null;
  // Memory keys a place by its world ("<world>:<id>"); the page knows it by its id.
  const bare = world && place.startsWith(`${world}:`) ? place.slice(world.length + 1) : place;
  return { record: id, at: r.at, worldUs: ms * 1000, place: bare, world, name: r.seen?.[place] ?? null };
}

/** A moment's picture file: from the record id, so one moment has one file. */
export const fileOf = (record) => `${createHash('sha256').update(String(record)).digest('hex').slice(0, 16)}.jpg`;

/**
 * Removes the oldest made pictures until the rest fit the limit; `keep` (the one just made) is never removed. Deletes
 * only this index's own files in the Soul's `recordings/` folder. Answers how many went.
 */
export function prune(soulDir, index, keep = null) {
  let used = index.items.reduce((n, r) => n + r.bytes, 0), removed = 0;
  for (const r of [...index.items].sort((a, b) => String(a.made).localeCompare(String(b.made)))) {
    if (used <= index.limitBytes) break;
    if (r.record === keep) continue;
    try { unlinkSync(join(recordingsDir(soulDir), r.file)); } catch (e) { if (e.code !== 'ENOENT') throw e; }
    index.items = index.items.filter((x) => x !== r);
    used -= r.bytes; removed++;
  }
  return removed;
}

/** What the page and `recordings` show: on or off, the limit, what is kept. A picture whose file is gone is not listed. */
export function summaryOf(index, soulDir = null) {
  const items = soulDir ? index.items.filter((r) => existsSync(join(recordingsDir(soulDir), r.file))) : index.items;
  return {
    on: index.on, limitBytes: index.limitBytes, usedBytes: items.reduce((n, r) => n + r.bytes, 0),
    items: items.map(({ record, at, place, name, made, bytes, drawnUs }) => ({ record, at, place, name: name ?? null, made, bytes, drawnUs: drawnUs ?? null })),
    ...(index.lastRefusal ? { lastRefusal: index.lastRefusal } : {}), ...(index.unreadable ? { unreadable: true } : {}),
  };
}

/** A kept picture's bytes, or null. */
export function pictureOf(soulDir, record) {
  const r = readRecordings(soulDir).items.find((x) => x.record === record);
  if (!r) return null;
  try { return statSync(join(recordingsDir(soulDir), r.file)).isFile() ? readFileSync(join(recordingsDir(soulDir), r.file)) : null; } catch { return null; }
}
