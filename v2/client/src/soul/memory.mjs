// memory.mjs: one memory per Soul across worlds. It keeps the record format of memory-folder.mjs and
// feeds it what the client already received: no HTTP, no model. Design: docs/design/soul-context.md section 2.
//
// Everything here comes from a world, and a world may lie: this is where its answers are bounded to what a record takes.
//
// The v2 client's copy (0.134 D3). Today's client keeps its own in tools/world-launcher/soul/, inlined into eden.mjs;
// nothing outside v2/ imports from v2/ (K14), so a fix that both clients need goes into both copies.

import { closeSync, existsSync, lstatSync, mkdirSync, openSync, readdirSync, readFileSync, renameSync, statSync, unlinkSync, writeFileSync, writeSync } from "node:fs";
import { createHash, randomBytes } from "node:crypto";
import { join, relative } from "node:path";
import { PROJECTION_BUDGETS, openMemoryFolder } from "./memory-folder.mjs";
import { buildBrief } from "./brief.mjs";
import { SUMMARY } from "./consolidate.mjs";
import { INVITING, addressed, createPeople } from "./people.mjs";

const TERMINAL = new Set(["completed", "failed", "replaced"]);
/** Acts that take a body away from whoever was near: a place's id doesn't always change on the way. */
const MOVES = /^(?:walk|go|run|jog|stroll|hang-out|approach|follow|fly|ride)\b/;
/** How close a Soul has to be for a first meeting: the distance `here` counts as local. */
export const NEAR_METRES = 8;
/** How long the live picture has to keep a body in a new place before it counts as there: a walk passes through places. */
export const SETTLE_MS = 15_000;
const SEARCH_MAX = 20, OPEN_FOR_MAX = 32, RECORD_BYTES = 56 * 1024, LOCK_TRIES = 150, LOCK_WAIT_MS = 20, LOCK_OLD_MS = 10_000, PLACE_ID_MAX = 200;
/** `memory` fails closed: a line is the Soul's own only where nothing else writes. */
const OWN_FILES = new Set(["self.md", "goals.md", "schedule.md"]), OWN_SECTION = /^(?:What I believe|What I have told them|Commitments|Judgments|Noted more than once)\b/, OWN_JOURNAL = /^- \S+ (?:completed|failed): /;
const SAFE_ID = /^[A-Za-z0-9][A-Za-z0-9:._-]{0,159}$/, TRAVELLER = /^[a-z0-9][a-z0-9-]{0,63}\/[A-Za-z0-9][A-Za-z0-9._-]{0,159}$/;
const sha = (v) => createHash("sha256").update(typeof v === "string" ? v : JSON.stringify(v)).digest("hex");
const clip = (v, max) => { const t = String(v ?? "").replace(/[\u0000-\u001f\u007f]+/g, " ").trim(); return t.length > max ? `${t.slice(0, max - 1).trimEnd()}…` : t; };
const safeId = (v) => typeof v === "string" && SAFE_ID.test(v);
const count = (v) => (Number.isSafeInteger(v) && v >= 0 ? v : null);
const rows = (v, max) => (Array.isArray(v) ? v.filter((x) => x && typeof x === "object").slice(0, max) : []);
const unique = (list) => [...new Map(list.map((x) => [x.id, x])).values()];
const bytes = (v) => Buffer.byteLength(JSON.stringify(v));
const realTime = (ms, fallback) => { try { return new Date(ms).toISOString(); } catch { return fallback(); } };

/** Place ids repeat across worlds, so a memory holds them as `<world>:<place>`. */
export function worldKey(world, id) {
  const key = `${world}:${id}`;
  return SAFE_ID.test(key) ? key : `${world}:h-${sha(String(id)).slice(0, 40)}`;
}

/** A world's presence files, for `status`. Reads only. */
export function presences(soulDir) {
  const dir = join(soulDir, "worlds");
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter((f) => f.endsWith(".json")).sort().flatMap((f) => {
    try { const { openFor, near, ...p } = JSON.parse(readFileSync(join(dir, f), "utf8")); return [p]; } catch { return []; }
  });
}

function dayFrom(text) { const m = /\bworld day (\d{1,12})\b/i.exec(String(text ?? "")); return m ? count(Number(m[1])) : null; }
/** The lines under a heading, up to the next one. */
function readLines(file, heading) {
  let text; try { text = readFileSync(file, "utf8"); } catch { return []; }
  const lines = text.split("\n"), start = lines.findIndex((l) => heading.test(l));
  if (start < 0) return [];
  const end = lines.findIndex((l, i) => i > start && /^#{1,2} /.test(l));
  return lines.slice(start + 1, end < 0 ? undefined : end).map((l) => l.trim()).filter(Boolean).slice(0, 12);
}
/** The newest summary consolidation wrote. Its lines are a model's reading of what worlds said, so the brief quotes them. */
function lastSummary(file) {
  let lines; try { lines = readFileSync(file, "utf8").split("\n"); } catch { return []; }
  const start = lines.findLastIndex((l) => l.startsWith("## ") && l.endsWith(SUMMARY));
  if (start < 0) return [];
  const end = lines.findIndex((l, i) => i > start && l.startsWith("## "));
  return lines.slice(start + 1, end < 0 ? undefined : end).filter((l) => l.startsWith("- ")).map((l) => l.slice(2)).slice(0, 3);
}
function pidAlive(pid) { try { process.kill(pid, 0); return true; } catch (e) { return e.code === "EPERM"; } }

/** `world` is this home's key for the world the Soul is in, `role` home or visiting. */
export function openSoulMemory(soulDir, { world, url = null, soul = null, name: soulName = null, role = "home", now = () => new Date().toISOString(), sleepMs = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms) }) {
  const presenceFile = join(soulDir, "worlds", `${world}.json`), lock = join(soulDir, "runtime", ".memory.lock");
  const readPresence = () => { try { return JSON.parse(readFileSync(presenceFile, "utf8")); } catch { return null; } };
  let presence = readPresence() ?? { world, url, role, soul, place: null, placeName: null, posture: null, lastSeen: null, worldDay: null, time: null };
  function writePresence(patch) {
    presence = { ...presence, ...patch, world, url: url ?? presence.url, role, soul: soul ?? presence.soul };
    mkdirSync(join(soulDir, "worlds"), { recursive: true, mode: 0o700 });
    const tmp = `${presenceFile}.${process.pid}.tmp`;
    writeFileSync(tmp, JSON.stringify(presence, null, 1) + "\n", { mode: 0o600 });
    renameSync(tmp, presenceFile);
  }

  // A Soul's serve and a chat in the same home can both write: the log takes one writer at a time, and a writer that finds
  // the log moved under it opens it again. A holder that died, or a lock older than any write takes, is passed over, one
  // writer at a time; a live one is waited for, then reported. Everything else stays what memory-folder.mjs says: a torn log
  // fails closed.
  let records = null, travellers = {}, settling = null;
  let people = createPeople({ world, me: soulName });
  // A day consolidation has summarized stays in the log, and its journal page doesn't come back.
  const journalAfter = () => { try { return JSON.parse(readFileSync(join(soulDir, "memory", "consolidation.json"), "utf8")).through ?? null; } catch { return null; } };
  const openRecords = () => { people = createPeople({ world, me: soulName }); const opened = openMemoryFolder(soulDir, { logs: join("memory", "log"), observe: (record) => people.apply(record), personFiles: false, journalAfter: journalAfter(), budgets: PROJECTION_BUDGETS }); flushPeople(); return opened; };
  // No people/ folder until there is someone in it; a record folded into another leaves no file behind.
  function flushPeople() {
    const { write, remove } = people.changes(), dir = join(soulDir, "memory", "people");
    if (write.length) mkdirSync(dir, { recursive: true, mode: 0o700 });
    const plain = (path) => { try { if (lstatSync(path).isSymbolicLink()) throw new Error("memory: a link in the people folder; nothing was written"); } catch (e) { if (e.code !== "ENOENT") throw e; } return path; };
    if (write.length) plain(dir);
    for (const [file, text] of write) { const tmp = plain(join(dir, `${file}.tmp`)); writeFileSync(tmp, text, { mode: 0o600 }); renameSync(tmp, plain(join(dir, file))); }
    for (const file of remove) { try { unlinkSync(join(dir, file)); } catch { /* gone already */ } }
  }
  const lockGone = (file) => { try { return Date.now() - statSync(file).mtimeMs > LOCK_OLD_MS; } catch { return false; } };
  function lockStale() {
    const holder = Number(readFileSync(lock, "utf8").split(":")[0]);
    return (Number.isSafeInteger(holder) && holder > 0 && !pidAlive(holder)) || lockGone(lock);
  }
  /** Reading a lock and removing it are two steps, so a takeover is itself one writer at a time, and looks again first. */
  function passOver() {
    const steal = `${lock}.steal`;
    try { closeSync(openSync(steal, "wx", 0o600)); }
    catch (e) { if (e.code !== "EEXIST") throw e; if (lockGone(steal)) { try { unlinkSync(steal); } catch { /* someone did */ } } else sleepMs(LOCK_WAIT_MS); return; }
    try { if (lockStale()) unlinkSync(lock); }
    catch (e) { if (e.code !== "ENOENT") throw e; }
    finally { try { unlinkSync(steal); } catch { /* someone did */ } }
  }
  function takeLock() {
    const mine = `${process.pid}:${randomBytes(6).toString("hex")}`;
    mkdirSync(join(soulDir, "runtime"), { recursive: true, mode: 0o700 });
    for (let i = 0; i < LOCK_TRIES; i++) {
      let fd = null;
      try { fd = openSync(lock, "wx", 0o600); writeSync(fd, mine); closeSync(fd); return mine; }
      catch (e) {
        if (fd !== null) { try { closeSync(fd); } catch { /* closed */ } try { unlinkSync(lock); } catch { /* gone */ } throw e; }
        if (e.code !== "EEXIST") throw e;
      }
      let stale;
      try { stale = lockStale(); }
      catch (e) { if (e.code === "ENOENT") continue; throw new Error(`memory: ${e.message}`); }
      if (stale) passOver(); else sleepMs(LOCK_WAIT_MS);
    }
    throw new Error("memory: another writer holds the lock; nothing was written");
  }
  const dropLock = (mine) => { try { if (readFileSync(lock, "utf8") === mine) unlinkSync(lock); } catch { /* gone already */ } };
  const stale = (e) => /another writer changed|changed outside remember/.test(e.message);
  function withRecords(fn) {
    const mine = takeLock();
    try {
      records ??= openRecords();
      try { return fn(records); }
      catch (e) {
        if (!stale(e)) throw e;
        records = null;
        records = openRecords();
        return fn(records);
      }
    } finally { try { if (records) flushPeople(); } finally { dropLock(mine); } }
  }

  // One wire event or frame: both clocks. The world day is only in `here`; a clock going backwards as ticks go forwards means a
  // day went by. Backlog, with older ticks, moves nothing.
  function clockAt({ real, tick, time, worldDay }) {
    const at = count(tick), known = count(presence.worldDay), last = presence.lastSeen?.tick ?? null, hhmm = /^\d\d:\d\d$/.test(time ?? "") ? time : null;
    let day = count(worldDay) ?? known;
    if (count(worldDay) === null && day !== null && hhmm && presence.time && hhmm < presence.time && at !== null && last !== null && at > last) day += 1;
    return { real, tick: at, worldDay: day, time: hhmm };
  }
  const moved = (when) => { const last = presence.lastSeen?.tick ?? null; return when.tick !== null && (last === null || when.tick >= last); };
  const seenOf = (pairs) => Object.fromEntries(pairs.filter(([id, name]) => typeof id === "string" && clip(name, 200)).map(([id, name]) => [id, clip(name, 200)]));
  /** The record, once. Replays of a stream and a serve's second look at the same receipt add nothing. */
  function fold(r, id, event) {
    const key = safeId(id) ? id : `ev:${sha(id)}`;
    if (r.eventValue(key)) return false;
    const known = Object.fromEntries(Object.keys(event.seen ?? {}).filter((id) => Object.hasOwn(travellers, id)).map((id) => [id, travellers[id]]));
    return r.fold({ id: key, at: event.when.real, world, ...event, ...(Object.keys(known).length ? { travellers: known } : {}) }).applied;
  }
  /** What this place goes by: what the world just said, else what this memory knows, else its id until a name turns up. */
  const nameOf = (r, key, said) => clip(said, 200) || r.placeName(key) || (key === worldKey(world, presence.place) ? presence.placeName : null) || key.slice(world.length + 1);
  // A change of place is an arrival. With `again` (the world's own arrive event, at the end of a walk) so is coming back to
  // where this memory already has the Soul, unless an arrival there is on record from that tick or later.
  const arrived = (r, when, rawPlace, said, again = false) => {
    const placeId = typeof rawPlace === "string" ? clip(rawPlace, PLACE_ID_MAX) : "";
    if (!placeId) return false;
    if (placeId === presence.place && !(again && when.tick !== null && count(presence.arrivedTick) !== null && when.tick > presence.arrivedTick)) return false;
    const place = worldKey(world, placeId), name = nameOf(r, place, typeof said === "function" ? said() : said);
    const wrote = fold(r, `arrival:${world}:${when.tick ?? when.real}:${placeId}`, { type: "arrival", placeId: place, when, seen: seenOf([[place, name]]) });
    writePresence({ place: placeId, placeName: name, near: [], lastSeen: when, worldDay: when.worldDay, time: when.time ?? presence.time, arrivedTick: when.tick });
    return wrote;
  };
  const here = (r) => { const key = typeof presence.place === "string" && presence.place ? worldKey(world, presence.place) : null; return key ? [key, nameOf(r, key)] : [null, null]; };
  /** Where a world says an event happened (its `where`: the other Soul's place), else where this memory has this Soul. */
  const placeOf = (r, where) => {
    const raw = typeof where?.placeId === "string" ? clip(where.placeId, PLACE_ID_MAX) : "";
    if (!raw) return here(r);
    const key = worldKey(world, raw);
    return [key, nameOf(r, key, where.place)];
  };
  const met = (r, when, person, where = null) => {
    const name = clip(person?.name, 100);
    if (!safeId(person?.id) || person.id === soul || !name) return false;
    if (people.view(person.id)?.met > 0) return false;
    const [place, placeName] = placeOf(r, where);
    return fold(r, `meet:${world}:${person.id}`, { type: "meet", person: { id: person.id, name }, placeId: place, when, seen: seenOf([[person.id, name], ...(place ? [[place, placeName]] : [])]) });
  };

  function outcome(r, receipt, when) {
    const out = receipt.outcome && typeof receipt.outcome === "object" ? receipt.outcome : {}, where = (id) => { const place = typeof id === "string" ? clip(id, PLACE_ID_MAX) : ""; return place ? worldKey(world, place) : null; };
    let metRows = unique(rows(out.met, 32).flatMap((p) => { const id = p.soulId ?? p.id, name = clip(p.name, 200); return safeId(id) && id !== soul && name ? [{ id, name, where: where(p.placeId) }] : []; }));
    let produced = unique(rows(out.produced, 32).flatMap((o) => (safeId(o.id) ? [{ id: o.id, title: clip(o.title, 200) || o.id, kind: clip(o.kind, 200) || "thing", where: where(o.where) }] : [])));
    // A changing source is a new reading, not a conflict: each fact keeps its own version of the source.
    let learned = unique(rows(out.learned, 5).flatMap((f) => {
      const fact = clip(f.fact, 2000), said = clip(f.provenance, 100), provenance = (said === "authored-content" ? "authored-fiction" : said) || "world-fact", untrusted = true;   // a world doesn't get to say its own words are safe
      if (!fact || typeof f.about !== "string" || !f.about) return [];
      const about = worldKey(world, f.about), source = `${world}:${clip(f.source ?? f.about, 900)}#${sha([fact, about, provenance, untrusted]).slice(0, 12)}`;
      return [{ id: source, fact, about, source, provenance, untrusted }];
    })).map(({ id, ...f }) => f);
    const end = where(receipt.endedAt?.place), messageId = safeId(presence.openFor?.[receipt.id]) ? presence.openFor[receipt.id] : null;
    const build = () => ({
      type: "outcome", receiptId: worldKey(world, receipt.id), act: clip(receipt.capability, 160) || "act", phase: receipt.phase, summary: clip(out.summary, 160) || `${clip(receipt.capability, 140) || "act"} ${receipt.phase}.`,
      untrusted: true, learned, produced, met: metRows, ...(end ? { placeId: end } : {}), ...(messageId ? { messageId } : {}), when,
      seen: seenOf([...(end ? [[end, nameOf(r, end, receipt.endedAt?.placePath?.[0])]] : []), ...metRows.flatMap((p) => [[p.id, p.name], ...(p.where ? [[p.where, nameOf(r, p.where)]] : [])]), ...produced.flatMap((o) => [[o.id, o.title], ...(o.where ? [[o.where, nameOf(r, o.where)]] : [])]), ...learned.map((f) => [f.about, r.placeName(f.about) ?? f.about.slice(world.length + 1)])]),
    });
    let event = build();
    while (bytes(event) > RECORD_BYTES && (produced.length || metRows.length || learned.length)) {   // what fits, rather than nothing
      if (produced.length) produced = produced.slice(0, -1); else if (metRows.length) metRows = metRows.slice(0, -1); else learned = learned.slice(0, -1);
      event = build();
    }
    const wrote = fold(r, `terminal:${world}:${receipt.id}`, event);
    if (wrote && receipt.phase === "completed" && MOVES.test(event.act) && presence.near?.length) writePresence({ near: [] });
    if (messageId) { const { [receipt.id]: _, ...rest } = presence.openFor; writePresence({ openFor: rest }); }
    return wrote;
  }

  function heard(r, e, when) {
    const from = e.from ?? e.turn?.from, text = clip(e.text ?? e.turn?.text, 1000), person = from?.soulId ?? from?.id, name = clip(from?.name, 100);
    if (!safeId(person) || person === soul || !text || !name) return false;
    const turn = e.kind === "conversation.turn", [place, placeName] = placeOf(r, e.where), key = e.id ?? sha([e.kind, e.conversation, e.turn?.seq, e.tick, person, text]);
    const seen = seenOf([[person, name], ...(place ? [[place, placeName]] : [])]);
    const wrote = fold(r, `speech:${world}:${soul}:${key}`, { type: "speech", personId: person, text, untrusted: true, channel: turn ? "private-conversation" : "public-speech", ...(turn && safeId(e.conversation) ? { conversationId: e.conversation } : {}), placeId: place, when, seen });
    // An invitation said to this Soul is kept as one, with who and where; its when is in their words.
    if ((turn || addressed(text, soulName)) && INVITING.test(text)) fold(r, `invited:${world}:${soul}:${key}`, { type: "engagement", kind: "invited", personIds: [person], what: clip(text, 300), startsAt: null, placeId: place, source: clip(`${world}:${e.saidId ?? e.id ?? key}`, 1000), when, seen });
    return wrote;
  }
  const noted = (me, when) => { const posture = typeof me.posture === "string" ? clip(me.posture, 40) : null; if (posture !== presence.posture || when.worldDay !== presence.worldDay) writePresence({ posture, lastSeen: when, worldDay: when.worldDay, time: when.time }); };

  return {
    /** The `here` frame the client just read. */
    sawHere(frame) {
      const me = frame?.me; if (!me) return;
      const when = clockAt({ real: now(), tick: frame.tick, time: frame.clock, worldDay: dayFrom(frame.now) });
      const near = rows(frame.near, 64).filter((p) => typeof p.dist === "number" && p.dist <= NEAR_METRES);
      for (const p of rows(frame.near, 64)) if (safeId(p.id) && TRAVELLER.test(p.traveller ?? "")) travellers[p.id] = p.traveller;
      const placeId = typeof me.place === "string" ? clip(me.place, PLACE_ID_MAX) || null : null;
      if ((placeId && placeId !== presence.place) || near.length) withRecords((r) => {
        arrived(r, when, placeId, me.placePath?.[0]);
        for (const p of near) met(r, when, p);
      });
      noted(me, when);
      // Kept with the presence: who is near outlasts this process, and goes when an arrival or a finished move says the Soul left.
      const ids = near.filter((p) => safeId(p.id) && p.id !== soul && clip(p.name, 100)).map((p) => p.id).slice(0, 8);
      if (ids.join() !== (presence.near ?? []).join()) writePresence({ near: ids });
    },
    /** Where the live picture has this Soul's body (`name` a name or a function giving one). A place it keeps for SETTLE_MS is
     *  an arrival, however the body got there; one it only passes through on a walk is not. */
    sawPlace({ place, name = null, tick = null } = {}) {
      const placeId = typeof place === "string" ? clip(place, PLACE_ID_MAX) : "";
      if (!placeId) return false;
      presence = readPresence() ?? presence;   // the serve and a seat both watch the picture
      if (placeId === presence.place) { settling = null; return false; }
      const t = Date.parse(now());
      if (settling?.place !== placeId) { settling = { place: placeId, since: t }; return false; }
      if (t - settling.since < SETTLE_MS) return false;
      settling = null;
      const when = clockAt({ real: now(), tick, time: null });
      return withRecords((r) => { presence = readPresence() ?? presence; return arrived(r, when, placeId, name); });
    },
    /** Events off the stream or a `wait`. One the record won't take costs only itself. */
    sawEvents(events) {
      const wanted = rows(events, 1000).filter((e) => (e.kind === "receipt" && TERMINAL.has(e.receipt?.phase) && typeof e.receipt?.id === "string") || ["arrive", "approach", "speech", "conversation.turn"].includes(e.kind));
      if (!wanted.length) return;
      let last = null, problem = null;
      withRecords((r) => {
        for (const e of wanted) {
          const when = clockAt({ real: Number.isFinite(e.at) ? realTime(Math.min(e.at, Date.parse(now())), now) : now(), tick: e.tick, time: e.clock });
          try {
            if (e.kind === "receipt") outcome(r, e.receipt, when);
            else if (e.kind === "arrive") arrived(r, when, e.where?.placeId ?? e.placeId, e.where?.place ?? e.placePath?.[0], true);
            else if (e.kind === "approach") met(r, when, { id: e.from?.soulId, name: e.from?.name }, e.where);
            else heard(r, e, when);
          } catch (err) { if (stale(err)) throw err; problem ??= err; }
          if (moved(when)) { last = when; presence = { ...presence, lastSeen: when, worldDay: when.worldDay, time: when.time ?? presence.time }; }
        }
      });
      if (last) writePresence({});
      if (problem) throw problem;
    },
    /** A receipt read by id. */
    sawReceipt(receipt) {
      if (typeof receipt?.id !== "string" || !TERMINAL.has(receipt.phase)) return;
      const when = clockAt({ real: now(), tick: receipt.endedTick, time: null });
      withRecords((r) => outcome(r, receipt, when));
    },
    /** An act the world took for an owner's message: the message closes when the act ends. */
    sawAct(receiptId, messageId) {
      if (typeof receiptId !== "string" || !safeId(messageId)) return;
      writePresence({ openFor: Object.fromEntries([...Object.entries(presence.openFor ?? {}), [receiptId, messageId]].slice(-OPEN_FOR_MAX)) });
    },
    /** A report on an owner's message: the mind's own words, or with `own: false` a plan's close, which can carry a world's reason. */
    sawResult(messageId, done, text, { own = true } = {}) {
      if (!safeId(messageId) || !clip(text, 160)) return;
      const when = clockAt({ real: now(), tick: null, time: null }), from = own ? "owner" : "plan";
      withRecords((r) => fold(r, `${from}:${world}:${messageId}`, { type: "outcome", receiptId: worldKey(world, own ? messageId : `plan-${messageId}`), messageId, act: "owner-message", phase: done ? "completed" : "failed", summary: clip(text, 160), untrusted: !own, learned: [], produced: [], met: [], when, seen: {} }));
    },
    /** What this Soul just said: to the people near, or to a conversation, and then only to those in it. */
    sawSaid(text, { to, conversationId, id = null } = {}) {
      const said = clip(text, 500); if (!said) return;
      const when = clockAt({ real: now(), tick: null, time: null }), private_ = safeId(conversationId);
      withRecords((r) => {
        // Those it was for: the conversation, or those near and those it names. Said to no one known, it is still journalled.
        const personIds = [...new Set([...(to ?? (private_ ? [] : [...(presence.near ?? []), ...people.named(said)])), ...(private_ ? people.conversation(conversationId) : [])])].filter((id) => safeId(id) && people.view(id)).slice(0, 16);
        const key = `${world}:${typeof id === "string" && id ? clip(id, 200) : sha([said, personIds, when.real]).slice(0, 32)}`, seen = seenOf(personIds.map((p) => [p, people.view(p)?.name]));
        fold(r, `told:${key}`, { type: "told", personIds, text: said, channel: private_ ? "private-conversation" : "public-speech", ...(private_ ? { conversationId } : {}), when, seen });
        if (INVITING.test(said)) {
          const [place, placeName] = here(r);
          fold(r, `inviting:${key}`, { type: "engagement", kind: "invited-by-me", personIds, what: clip(said, 300), startsAt: null, placeId: place, source: key, when, seen: { ...seen, ...(place ? seenOf([[place, placeName]]) : {}) } });
        }
      });
    },
    /** A calendar item this Soul said it would come to. Its title and place are a world's words. */
    sawCalendar({ id, title = null, placeId = null, place = null, startsInMinutes = null, byId = null } = {}) {
      if (typeof id !== "string" || !clip(id, 200)) return;
      const at = now(), when = clockAt({ real: at, tick: null, time: null }), start = Number.isFinite(startsInMinutes) ? realTime(Date.parse(at) + startsInMinutes * 60_000, () => null) : null;
      withRecords((r) => {
        const where = typeof placeId === "string" && clip(placeId, PLACE_ID_MAX) ? worldKey(world, clip(placeId, PLACE_ID_MAX)) : null, by = safeId(byId) && people.view(byId) ? [byId] : [];
        fold(r, `calendar:${world}:${clip(id, 200)}`, { type: "engagement", kind: "calendar", personIds: by, what: clip(title, 300) || clip(id, 300), startsAt: start, placeId: where, source: `${world}:${clip(id, 200)}`, when, seen: seenOf([...(where ? [[where, nameOf(r, where, place)]] : []), ...by.map((p) => [p, people.view(p)?.name])]) });
      });
    },
    /** A promise, to or from someone this Soul knows. `by` is me or them. */
    promise(target, what, by = "me") {
      const at = now(), when = clockAt({ real: at, tick: null, time: null });
      return withRecords((r) => {
        const row = people.find(target);
        if (!row) throw new Error(`I have no record of ${target}.`);
        const id = `promise:${sha([row.key, what, at]).slice(0, 16)}`;
        r.fold({ id, at, world, when, type: "commitment", personId: row.id, of: row.key, by, what: clip(what, 300), seen: seenOf([[row.id, row.name]]) });
        return { promised: id, with: row.name, key: row.key, by };
      });
    },
    /** A promise kept, by what happened since with that person: their own turn in a conversation, or for a promise of mine a
     *  completed act that names them. An owner's message, or an act of mine alone, keeps no one's promise. */
    kept(commitmentId, evidence) {
      const at = now(), when = clockAt({ real: at, tick: null, time: null });
      return withRecords((r) => {
        const c = people.commitment(commitmentId);
        if (!c) throw new Error(`No promise ${commitmentId}.`);
        const proof = people.proof(c, evidence, worldKey(world, evidence));
        if (!proof) throw new Error(`${evidence} is not ${c.by === "me" ? "a completed act shared with them, or a conversation turn of theirs," : "a conversation turn of theirs"} since the promise. A promise is kept by what happened, not by saying so.`);
        r.fold({ id: `kept:${commitmentId}`, at, world, when, type: "commitment.kept", personId: c.row.id, of: c.row.key, commitmentId, evidence: proof, seen: {} });
        return { kept: commitmentId, evidence: proof };
      });
    },
    /** Standing in this world, written when a Soul arrives by travel. */
    entered(extra = {}) { writePresence({ lastSeen: clockAt({ real: now(), tick: null, time: null }), ...extra }); },
    left() { writePresence({ left: now() }); },

    /** `remember`: the mind's own judgment, through the record's validators. `target` is a name as seen or an id. */
    remember(selector, target, note, goal = {}) {
      const at = now(), when = clockAt({ real: at, tick: null, time: null });
      return withRecords((r) => {
        const known = r.known(), value = { id: `judgment:${sha([selector, target, note, at])}`, at, world, when };
        if (selector === "self") {
          const lines = [...known.self, ...[note].flat().map((l) => clip(l, 200))];
          value.self = lines.slice(-20);
          r.remember(value);
          return { remembered: "self", lines: value.self.length, ...(lines.length > 20 ? { dropped: lines.length - 20 } : {}) };
        }
        if (selector === "goal") {
          // #2122: one goal, one id. The same note under a new id updates the open goal it repeats; fields not given keep its values.
          const asked = safeId(target) ? target : `goal:${sha(String(target)).slice(0, 32)}`, same = (n) => String(n).trim().toLowerCase().replace(/\s+/g, " ").replace(/[\s.!]+$/, "");
          const had = known.goals.find((g) => g.id === asked) ?? known.goals.find((g) => same(g.note) === same(note));
          Object.assign(value, { goal: had?.id ?? asked, note: clip(note, 300), horizon: goal.horizon ?? had?.horizon ?? "today", metric: clip(goal.metric ?? had?.metric ?? "Owner-defined progress", 160), next: clip(goal.next ?? had?.next ?? "Choose a next step", 160) });
          r.remember(value);
          return { remembered: "goal", id: value.goal, ...(value.goal !== asked ? { merged: `"${asked}" repeats the open goal "${value.goal}", so it updated that one. Use "${value.goal}".` } : {}) };
        }
        const lower = String(target).toLowerCase();
        if (selector === "person") {
          const p = people.find(target);
          if (!p) throw new Error(`I have no record of meeting ${target}. Use their id from around or here, once they have been near.`);
          r.remember({ ...value, person: p.id, of: p.key, seen: seenOf([[p.id, p.name]]), note: clip(note, 300) });
          return { remembered: "person", id: p.id, key: p.key, name: p.name };
        }
        // Worlds from one template share names, so this world's place comes first.
        const key = worldKey(world, target), called = (x) => x.name.toLowerCase() === lower || x.formerly.some((n) => n.toLowerCase() === lower), mine = (x) => x.id.startsWith(`${world}:`);
        const p = known.places.find((x) => x.id === key || x.id === target) ?? known.places.find((x) => mine(x) && called(x)) ?? known.places.find(called);
        if (!p) throw new Error(`I have no record of being at ${target}. Use a place I have been, by its id or the name I knew it by.`);
        r.remember({ ...value, place: p.id, seen: seenOf([[p.id, p.name]]), note: clip(note, 300) });
        return { remembered: "place", id: p.id, name: p.name };
      });
    },
    /** The pre-turn brief, within `bytes`. A Soul with no memory has none, and nothing is opened or made for it. */
    brief({ bytes } = {}) {
      if (!existsSync(join(soulDir, "memory", "log", "memory-events.jsonl"))) return "";
      presence = readPresence() ?? presence;   // another process may be the one watching the world
      const facts = withRecords((r) => ({ ...r.digest({ place: typeof presence.place === "string" && presence.place ? worldKey(world, presence.place) : null, now: now() }), people: (presence.near ?? []).map((id) => people.view(id)).filter(Boolean), promises: people.promises() }));
      const pinned = readLines(join(soulDir, "SOUL.md"), /^## Pinned\b/).map((l) => l.replace(/^- /, "")), schedule = readLines(join(soulDir, "memory", "schedule.md"), /^# Schedule\b/).filter((l) => l.startsWith("- ")).map((l) => l.slice(2));
      return buildBrief({ ...facts, schedule, earlier: lastSummary(join(soulDir, "MEMORY.md")), self: pinned.length ? pinned : facts.self }, Number.isSafeInteger(bytes) && bytes >= 0 ? { bytes } : {});
    },
    /** Consolidate under the log's lock is not needed: a pass reads projections and writes only its own files. Reopen after it. */
    reopen() { records = null; },
    /** `memory <query>`: every projection line holding every word, each with where it came from. */
    search(query) {
      withRecords(() => {});   // opening regenerates the projections, and a torn log says so here
      const root = join(soulDir, "memory"), terms = String(query).toLowerCase().split(/\s+/).filter(Boolean), matches = [];
      const consolidated = join(soulDir, "MEMORY.md"), walk = (dir) => readdirSync(dir, { withFileTypes: true }).sort((a, b) => (a.name < b.name ? 1 : -1)).flatMap((d) => (d.isDirectory() ? (d.name === "log" ? [] : walk(join(dir, d.name))) : d.name.endsWith(".md") ? [join(dir, d.name)] : []));
      const plain = (l) => l.replace(/\\(.)/g, "$1").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&");
      let more = 0;
      const hits = [];   // every projection line that matched, shown or only counted
      for (const file of [...walk(root), ...(existsSync(consolidated) ? [consolidated] : [])]) {
        let title = null, section = null;
        for (const raw of readFileSync(file, "utf8").split("\n")) {
          const line = plain(raw);
          if (raw.startsWith("# ")) { title = line.slice(2); section = null; }
          else if (raw.startsWith("## ")) section = line.slice(3);
          if (!raw.trim() || !terms.every((t) => line.toLowerCase().includes(t))) continue;
          hits.push(line);
          if (matches.length >= SEARCH_MAX) { more++; continue; }
          // A person's file is titled with a name a world gave them, so its title vouches for nothing.
          const where = file === consolidated ? "MEMORY.md" : relative(root, file), from = where.startsWith("people") ? section ?? "name" : [title, section].filter(Boolean).join(" / ");
          // A place's own line is the world's; the Soul's note under it (`  Judgment: …`, from `remember --place`) is its own.
          const mine = OWN_FILES.has(where) || OWN_SECTION.test(section ?? "") || (where === "places.md" && /^ {2}Judgment: /.test(raw)) || (where === "MEMORY.md" && !/untrusted/i.test(section ?? "")) || (where.startsWith("journal") && OWN_JOURNAL.test(raw) && !/untrusted/i.test(raw));
          // #6062: a line from a person's file names that person's id (its title's `[<world>/<id>]`), for `find` or `inspect`.
          const person = where.startsWith("people") ? /\[(?:[^\]]*\/)?([^\]/]+)\]$/.exec(title ?? "")?.[1] : null;
          matches.push({ text: line.replace(/^[-> ]+/, ""), file: where, provenance: from, untrusted: !mine, ...(person ? { id: person } : {}) });
        }
      }
      // A projection keeps only its newest entries (PROJECTION_BUDGETS); what it dropped is still in the log, and found there.
      const has = (t) => hits.some((l) => l.includes(t)) || matches.some((m) => m.text.includes(t)), hit = (t) => terms.every((w) => t.toLowerCase().includes(w)), logged = new Set();
      const older = (text, provenance, { untrusted = true, shown = text } = {}) => {
        if (logged.has(text) || !hit(text) || has(shown)) return;
        logged.add(text);
        if (matches.length >= SEARCH_MAX) more++; else matches.push({ text, file: "log", provenance: `${provenance}, older, in the log only`, untrusted });
      };
      let log = ""; try { log = readFileSync(join(root, "log", "memory-events.jsonl"), "utf8"); } catch { /* no log yet */ }
      const judged = new Map();   // the Soul's own note on a place, the latest kept, as places.md would show it
      for (const raw of log.split("\n")) {
        if (!raw) continue;
        let r; try { r = JSON.parse(raw); } catch { continue; }
        const e = r?.value;
        if (r?.kind === "remember") { if (typeof e?.place === "string" && typeof e.note === "string") { judged.delete(e.place); judged.set(e.place, e.note); } continue; }
        if (e?.type === "outcome") {
          for (const f of e.learned ?? []) older(`${f.fact} — about ${f.about}; source ${f.source}; provenance ${f.provenance}`, "Knowledge — attributable reports");
          for (const o of e.produced ?? []) older(`${o.id}: ${o.title} (${o.kind}), at ${o.where}`, "Ledger / Produced");
        } else if (e?.type === "arrival" && e.placeId) older(`${e.placeId} | ${e.seen?.[e.placeId] ?? e.placeId}`, "Places");
      }
      for (const [place, note] of judged) older(`${place} — Judgment: ${note}`, "Places / my judgment", { untrusted: false, shown: `Judgment: ${note}` });
      return { query, matches, ...(more ? { more } : {}) };
    },
  };
}
