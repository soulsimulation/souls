// A creator's edits (G7, #2796; part of the resident daemon, daemon.mjs, moved here by #6098): one edit and its
// answer, a bulk edit's upload, and the world batches (furnish, move, select, clone, shapes) as plans of edits.

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { posesOf, publicNames as toldNames, rowsOf, sequenceOf, shapesOf } from '../brief/copy.mjs';
import { kindsIn } from '../check/state.mjs';
import { clockOf, worldNow } from '../clock/clock.mjs';
import { worldOf, worldOps } from '../creator/world.mjs';
import { shapeOps } from '../creator/shapes.mjs';
import { PLACE_VERBS, placeOps, withRiders } from '../creator/places.mjs';
import { PART_VERBS, partOps } from '../creator/parts.mjs';
import { exportOf, importOf } from '../creator/genesis.mjs';
import { checkedFurnish, furnishOps } from '../creator/furnish.mjs';
import { cloneFile, moveByOps, removeOps, selectOf } from '../creator/things.mjs';
import { TRACE_MOST } from '../creator/trace.mjs';

// The daemon's own names this file uses (daemon.mjs gives them once, before its first command): its constants and
// functions as they are, and through `daemon` the values it changes (copyVersion, signedIn).
let ageAfter, answer, closing, copy, creatorTrace, editsWaiting, home, INTENT_MOST, queued, save, scope, seat, send,
  sendBulk, state, unhex, wire, daemon;
export function bind(d) {
  ({ ageAfter, answer, closing, copy, creatorTrace, editsWaiting, home, INTENT_MOST, queued, save, scope, seat,
    send, sendBulk, state, unhex, wire, daemon } = d);
}

// --- G7 (#2796): a creator's edits -------------------------------------------------------------------------------
export const EDIT_WITHIN = 10_000; // an edit's answer is awaited this long; past it, it stays unanswered in `status`
const EDIT_BULK_WITHIN = 120_000; // a bulk edit's (#3695)
/** The world's kinds text, which the creator's pairing or setup keeps in the home; empty when there is none. */
const kindsText = () => { try { return readFileSync(join(home, 'kinds', `${seat.world}.kinds`), 'utf8'); } catch { return ''; } };
/** The pinned kinds by full name, with what each admits; {} without a kinds text. */
const pinned = () => {
  const t = kindsText();
  const boot = t.trim() ? JSON.parse(wire.editKinds(t)) : {};
  // #3697: and the creator's own kinds, each a `souls:kind` node of the copy.
  let own = {};
  try { if (copy) own = JSON.parse(wire.definedKinds(copy)); } catch { /* no copy yet */ }
  return { ...boot, ...own };
};
/** #3697: a `define` operation as the world reads it: a `souls:kind` node at the root holding the record's bytes. */
function definition(o) {
  const text = typeof o.entry === 'string' ? o.entry : JSON.stringify(o.entry ?? null);
  const root = [...rowsOf(copy).values()].find((r) => r.parent === null)?.id;
  if (!root) throw Object.assign(new Error('no copy of the world yet'), { code: 'edit.no-copy' });
  return { op: 'place', name: o.name ?? 1, kind: wire.definitionKind(), in: root, at: [0, 0, 0], fields: { 2: { hex: Buffer.from(text, 'utf8').toString('hex') } } };
}
/** A kind's full name from what a creator writes: the full name, `namespace:name`, or the bare name. */
function fullKind(kinds, k) {
  const s = String(k ?? '');
  if (s.includes('@')) return s; // a full name is the world's to judge
  const hit = Object.keys(kinds).filter((n) => n === s || n.split('@')[0] === s || n.split('@')[0].split(':')[1] === s);
  if (hit.length === 1) return hit[0];
  throw Object.assign(new Error(`${s}: ${hit.length ? 'ambiguous; copy a full pinned name from describe' : `not pinned; describe lists ${Object.keys(kinds).join(', ')}`}`), { code: 'edit.kind-unknown' });
}
/** #3700: a node's owner and access marks (replica `who_may::F_OWNER` 143, `F_ACCESS` 144), when it carries either. */
function marksOf(row) {
  const pairs = JSON.parse(row.own).find(([k]) => Number(k) === 6)?.[1] ?? [];
  const get = (n) => pairs.find(([k]) => Number(k) === n)?.[1];
  const owner = get(143), access = get(144);
  if (owner === undefined && access === undefined) return {};
  const who = Array.isArray(owner) ? `${owner[0]}-${owner[1]}` : owner === 0 ? 'none' : owner;
  return { marks: { ...(owner !== undefined ? { owner: who } : {}), ...(access !== undefined ? { access: Number(access) } : {}) } };
}

/** K3 (0.133): the uploaded models the batch's definitions name (`looks.model: "upload:<hash>"`), or a refusal when
 *  one is written wrong. A model is the hash `upload` answered: `1220` and the SHA-256 in hex. */
const UPLOAD_MODEL = /^upload:(1220[0-9a-f]{64})$/;
function modelsOf(ops) {
  const hashes = [];
  for (const o of ops ?? []) {
    if (o?.op !== 'define') continue;
    let r;
    try { r = typeof o.entry === 'string' ? JSON.parse(o.entry) : o.entry; } catch { continue; } // the copy's check names it
    const m = r?.looks?.model;
    if (typeof m !== 'string' || !m.startsWith('upload:')) continue;
    const hit = UPLOAD_MODEL.exec(m);
    if (!hit) return { code: 'kind.model', detail: `looks.model ${JSON.stringify(m).slice(0, 80)}: upload:1220 and 64 hex` };
    hashes.push(hit[1]);
  }
  return { hashes };
}
/** Whether the gateway serves the upload (an allowed one; a held or unknown one is not served), or the refusal. */
async function modelAllowed(hash) {
  const u = new URL(seat.gateway);
  u.protocol = u.protocol === 'wss:' ? 'https:' : u.protocol === 'ws:' ? 'http:' : u.protocol;
  u.pathname = `${u.pathname.replace(/\/v2\/ws$/, '')}/v2/uploads/${hash}`;
  u.search = ''; u.hash = '';
  try {
    const r = await fetch(u, { method: 'HEAD', signal: AbortSignal.timeout(10_000) });
    return r.status === 200 ? null : { code: 'kind.model-unknown', detail: `${hash} is not an allowed upload of this world` };
  } catch {
    return { code: 'upload.unreachable', detail: 'the gateway did not answer' };
  }
}

/** The batch as replica's `ops_of` reads it: kinds by full name, positions in µm (a creator writes mm). */
async function editOnce(req) {
  if (seat.grant.actor !== 'creator') return { ok: false, code: 'edit.not-the-creator', detail: 'this home holds a Soul\'s token, not a creator\'s' };
  // An undo or a redo (G4, #3694) carries no batch; a build's step carries its build's and step's names.
  const undo = req.op !== 'edit';
  const step = !undo && req.build !== undefined ? { build: String(req.build), step: String(req.step ?? '') } : null;
  const age = await ageAfter();
  // #3695: weather, sky and strike are sets on the world node, made from the copy as it is now, after the sync.
  const w = undo ? { ops: [] } : await worldBatch(req);
  if (w.ok === false) return closing({ ...w, sent: false, local: true }, null, { age });
  if (w.list) return closing({ ok: true, sent: false, selected: w.list.length, things: w.list }, null, { age });
  // K3: a definition whose look is an uploaded model names an allowed upload of this world, else nothing is sent
  if (!undo) {
    const m = modelsOf(w.ops);
    if (m.code) return closing({ ok: false, ...m, sent: false, local: true }, null, { age });
    for (const h of m.hashes) { const no = await modelAllowed(h); if (no) return closing({ ok: false, ...no, sent: false, local: true }, null, { age }); }
  }
  const batch = undo ? null : batchOf(w.ops, req.claim);
  let defines;
  if (!undo) {
    const v = JSON.parse(wire.editCheck(copy, batch, kindsText()));
    if (!v.ok) return closing({ ...v, sent: false, local: true }, null, { age });
    defines = v.defines;
  }
  if (!daemon.copyVersion) return closing({ ok: false, code: 'edit.no-copy', sent: false, detail: 'no copy of the world yet' }, null, { age });
  // The world keeps one sequence per creator, and the creator's page (its Build, Undo and weather) numbers its edits by
  // the clock in µs (apps/web creator-socket.ts): counted from 1 here, every edit after one from the page would be
  // `intent.stale-seq` for good. So a creator's edit is numbered by the clock too, and never below the last.
  const before = state.sequence;
  state.sequence = Math.max(state.sequence + 1, Date.now() * 1000);
  // Planned at the copy's version: its sequence is the version the world checks the batch's nodes against.
  let bytes;
  try {
    bytes = undo || step
      ? wire.wireEditAsked(scope, seat.grant.counter, BigInt(state.sequence), unhex(daemon.copyVersion), undo ? req.op : 'step', batch ?? '', step?.build ?? '', step?.step ?? '')
      : wire.wireEdit(scope, seat.grant.counter, true, BigInt(state.sequence), unhex(daemon.copyVersion), batch);
  } catch (e) {
    state.sequence = before;
    return closing({ ok: false, code: 'edit.batch', sent: false, detail: String(e.message ?? e).slice(0, 200) }, null, { age });
  }
  save();
  const sequence = state.sequence;
  // A bulk edit (#3695, a landform: the open ground rebuilt off the clock for its walkers) is answered in under a
  // minute on full Eden; its answer is awaited that long.
  const within = bytes.length > INTENT_MOST ? EDIT_BULK_WITHIN : EDIT_WITHIN;
  const got = new Promise((ok) => {
    const t = setTimeout(() => { editsWaiting.delete(sequence); ok(null); }, within);
    editsWaiting.set(sequence, (a) => { clearTimeout(t); editsWaiting.delete(sequence); ok(a); });
  });
  if (bytes.length > INTENT_MOST) {
    // #3695: an edit over the agents' frame limit (a landform's tiles) goes by the gateway's creator route; its
    // answer comes on this socket as any edit's does.
    const r = await sendBulk(bytes, sequence);
    if (r) { editsWaiting.get(sequence)?.(null); return closing({ ok: false, code: r, sequence, sent: false }, null, { now: true }); }
  } else if (daemon.signedIn) send(bytes, sequence, 1); else queued.push({ bytes, sequence, ranked: 1 });
  const a = await got;
  if (!a) return closing({ ok: false, code: 'edit.unanswered', sequence, sent: true }, null, { now: true });
  if (a.answer === 1) {
    // This daemon's edits, newest last, for undoing a whole build (G4's history is the world's; this is a mirror).
    const e = (state.edits ??= { done: [], undone: [] });
    if (req.op === 'edit') { e.done.push(step ? { build: step.build, step: step.step } : {}); e.undone = []; }
    else if (req.op === 'undo') { const x = e.done.pop(); if (x) e.undone.push(x); }
    else { const x = e.undone.pop(); if (x) e.done.push(x); }
    e.done = e.done.slice(-256); e.undone = e.undone.slice(-256);
    save();
  }
  const out = a.answer === 1
    ? { ok: true, sequence, ...(undo ? { [req.op === 'undo' ? 'undone' : 'redone']: true } : { names: a.names ?? {} }), ...(defines?.length ? { defines } : {}), ...(step ?? {}), ...(w.says ? { did: w.says } : {}), ...(w.place ? { place: { id: w.place.id ?? a.names?.[1], ...w.place } } : {}), ...(w.part ? { part: { id: a.names?.[1], ...w.part } } : {}) }
    : { ok: false, sequence, code: a.reason ?? 'edit.refused', ...(a.op !== undefined ? { op: a.op } : {}) };
  // The world node is written by the world's own sky timers too: a world verb planned just before one is stale, and
  // is made again from the copy brought current, once.
  if (out.code === 'edit.stale' && req.world && !req.again) return editOnce({ ...req, again: true });
  return closing(out);
}

function batchOf(ops, claim) {
  if (!Array.isArray(ops) || ops.length === 0) throw Object.assign(new Error('ops: a list of operations'), { code: 'edit.batch' });
  const kinds = pinned();
  const um = (at) => (Array.isArray(at) ? at.map((n) => Math.round(Number(n) * 1000)) : undefined);
  // #3695: a move that must land to the micrometre (a thing lifted with the ground) gives its position as `atUm`.
  const list = ops.map(({ atUm, ...o }) => (o?.op === 'define' ? definition(o) : { ...o, ...(o.kind !== undefined ? { kind: Object.keys(kinds).length ? fullKind(kinds, o.kind) : o.kind } : {}), ...(o.at ? { at: um(o.at) } : {}), ...(atUm ? { at: atUm.map(Number) } : {}) }));
  return JSON.stringify(claim === undefined ? list : { claim: String(claim), ops: list });
}

/** How far an import got: its edits, what it placed and set, and what it did not bring over. */
const summary = (plan, edits, started) => ({
  edits, placed: plan.counts.placed, set: plan.counts.set, matched: plan.counts.matched, seconds: Math.round((performance.now() - started) / 100) / 10,
  linked: plan.counts.linked,
  ...(plan.counts.links ? { links_not_brought: plan.counts.links } : {}),
  ...(plan.counts.dropped ? { fields_not_brought: Object.fromEntries(plan.counts.droppedFields) } : {}),
});

/** World time now: the copy's clock mapping (E7b), else the machine's clock, as a world without a mapping runs on it
 *  (`worldd::answers::now`). For the creator's weather end and strike time (#3695). */
export const worldNowOrReal = () => worldNow(clockOf(copy)) ?? Date.now() * 1000;

/** #3728: today's furnish recipes on the copy (`creator/furnish.mjs`), as one edit, checked on the copy under the
 *  edit's claim (#3701). */
function furnishBatch(w, claim) {
  const out = furnishOps(exportOf(copy).nodes, w.ref, { style: w.style, kinds: pinned(), entries: kindsIn(join(home, 'kinds')) });
  if (out.ok === false) return out;
  return checkedFurnish(out, (ops) => JSON.parse(wire.editCheck(copy, batchOf(ops, claim), kindsText())));
}

/** #3728: an import plan's edits, one at a time, each answered before the next is planned. The first refusal stops
 *  it, and says how far it got. Each edit goes under the build claim named, if any, as any edit does (#3701). */
async function runPlan(plan, claim) {
  const started = performance.now();
  let edits = 0;
  for (let ops; (ops = plan.next());) {
    const a = await answer({ op: 'edit', ops, ...(claim !== undefined ? { claim } : {}) });
    if (!a.ok) return { ok: false, code: a.code, op: a.op, detail: `edit ${edits + 1} was refused (${ops.length} operations, the first ${ops[0].op} ${ops[0].kind ?? ops[0].node}); ${edits} edits were made`, ...summary(plan, edits, started) };
    plan.took(a.names);
    edits++;
  }
  return { ok: plan.left() === 0, ...(plan.left() ? { code: 'import.unplaced', detail: `${plan.left()} nodes or links name a parent, support, end or door that was not placed` } : {}), ...summary(plan, edits, started) };
}

/** #3728: the open ground's id and its height under a point (µm), for a thing moved or copied on it; a refusal when
 *  the land verbs' model cannot load. */
async function liftOf() {
  try {
    const [{ groundOf }, { heightAt }] = await Promise.all([import('../creator/terrain/land.mjs'), import('../creator/terrain/terrain.mjs')]);
    const g = groundOf(copy);
    if (!g) return {};
    return { ground: g.id, lift: (x, z) => { const h = heightAt(g.tiles, g.tileMm, BigInt(Math.round(x)), BigInt(Math.round(z))); return h === null ? null : Number(h); } };
  } catch (e) {
    return { ok: false, code: 'land.unavailable', detail: `moving on the ground needs the land verbs' model: ${String(e.message ?? e).slice(0, 160)}` };
  }
}

const metresPair = (v) => (v === undefined ? undefined : String(v).split(',').map(Number));

/** #3728: `move <id>... --by dx,dz [--yaw r]` on the copy (`creator/things.mjs`). */
async function moveBatch(w) {
  const by = metresPair(w.by);
  if (!by || by.length !== 2 || by.some((n) => !Number.isFinite(n))) return { ok: false, code: 'move.by', detail: `--by dx,dz in metres, not ${w.by}` };
  const yaw = w.yaw === undefined ? undefined : Number(w.yaw);
  if (yaw !== undefined && !Number.isFinite(yaw)) return { ok: false, code: 'move.by', detail: `--yaw r in radians, not ${w.yaw}` };
  const lifted = await liftOf();
  if (lifted.ok === false) return lifted;
  return moveByOps(exportOf(copy).nodes, w.refs ?? [], by, { yaw, ...lifted });
}

/** #3728: `select` (today's `eden-god select`): what matches on the copy, as a list; with `--remove` or `--by` the
 *  batch that removes or moves all of it in one edit. */
async function selectBatch(w) {
  const pair = (v, n, f) => { if (v === undefined) return undefined; const p = String(v).split(',').map(Number); return p.length === n && p.every(Number.isFinite) ? p : { bad: f }; };
  const area = pair(w.area, 4, 'area'), near = pair(w.near, 2, 'near'), radius = w.radius === undefined ? undefined : Number(w.radius);
  const bad = [area, near].find((x) => x?.bad);
  if (bad) return { ok: false, code: 'select.flag', detail: `--${bad.bad} in metres` };
  if (radius !== undefined && !(radius > 0)) return { ok: false, code: 'select.flag', detail: '--radius is more than 0 m' };
  if (w.remove && w.by !== undefined) return { ok: false, code: 'select.flag', detail: '--remove or --by, not both' };
  const nodes = exportOf(copy).nodes;
  const rows = selectOf(nodes, { kind: w.kind, name: w.name, in: w.in, area, near, radius });
  if (!w.remove && w.by === undefined) return { list: rows };
  if (!rows.length) return { ok: false, code: 'select.nothing', detail: 'nothing matches; nothing changed' };
  const out = w.remove ? { ops: removeOps(nodes, rows.map((r) => r.id)), says: `removed ${rows.length} (and what was in them)` } : await moveBatch({ by: w.by, yaw: w.yaw, refs: rows.map((r) => r.id) });
  if (out.ok === false) return out;
  if (out.ops.length > 256) return { ok: false, code: 'select.too-many', detail: `${rows.length} selected, ${out.ops.length} operations` };
  return { ...out, says: `${out.says}: ${rows.length} selected` };
}

/** #3728: `clone <id> [--at x,z] [--count n] [--step dx,dz] [--yaw r]` as an import plan of the copies. */
async function clonePlan(w) {
  const at = metresPair(w.at), step = metresPair(w.step), count = w.count === undefined ? 1 : Number(w.count);
  const yaw = w.yaw === undefined ? undefined : Number(w.yaw);
  for (const [v, f] of [[at, 'at'], [step, 'step']]) if (v && (v.length !== 2 || v.some((n) => !Number.isFinite(n)))) return { ok: false, code: 'clone.flag', detail: `--${f} x,z in metres` };
  if (yaw !== undefined && !Number.isFinite(yaw)) return { ok: false, code: 'clone.flag', detail: `--yaw r in radians, not ${w.yaw}` };
  if (!daemon.copyVersion) return { ok: false, code: 'edit.no-copy', detail: 'no copy of the world yet' };
  const target = exportOf(copy), src = target.nodes.find((n) => n.id === String(w.ref ?? ''));
  const width = src ? kindsIn(join(home, 'kinds'))[String(src.kind).split('@')[0]]?.geometry?.bounds_mm?.[0] : undefined;
  const lifted = await liftOf();
  if (lifted.ok === false) return lifted;
  const made = cloneFile(target.nodes, w.ref, { at, step, count, yaw, width, ...lifted });
  if (made.ok === false) return made;
  let plan;
  // #5006 row 33: a copy keeps its titles and calendar words, as an import of an export does
  try { plan = importOf({ ...made.file, words: target.words }, target); } catch (e) { return { ok: false, code: e.code ?? 'import.format', detail: String(e.message ?? e).slice(0, 200) }; }
  return { plan, says: made.says, copies: made.file.nodes.filter((n) => n.parent === src.parent && n.id.startsWith('clone-')).map((n) => n.id) };
}

/** The batch an edit or a check carries: its own ops, or a world verb's (#3695) made from the copy now. The land
 *  verbs load today's ground model (`packages/ground`, zod) only when used. */
async function worldBatch(req) {
  // K14: a named place inside a building is not under it, so it moves and goes with the building in the same batch.
  // The places count toward the world's 256 operations an edit, so a batch they push past it is refused here, by name.
  const ridden = (w) => {
    if (!Array.isArray(w?.ops) || !w.ops.some((o) => o?.op === 'move' || o?.op === 'remove')) return w;
    const ops = withRiders(exportOf(copy).nodes, w.ops);
    return ops.length > 256 && ops.length > w.ops.length ? { ok: false, code: 'edit.too-many-operations', detail: `${w.ops.length} operations and ${ops.length - w.ops.length} named places that go with them: at most 256` } : { ...w, ops };
  };
  if (!req.world) return ridden({ ops: req.ops });
  if (req.world.verb === 'land' || req.world.verb === 'expand') {
    let land;
    try { land = await import('../creator/terrain/land.mjs'); } catch (e) {
      return { ok: false, code: 'land.unavailable', detail: `the land verbs need Node 22.18 or later, and packages/ground and zod beside this client: ${String(e.message ?? e).slice(0, 160)}` };
    }
    return land.landOps(copy, req.world);
  }
  // #3728: a road or an area, laid on the open ground (`creator/shapes.mjs`).
  if (req.world.verb === 'place' || PLACE_VERBS.includes(req.world.verb) || PART_VERBS.includes(req.world.verb)) {
    // A plain kind is the world's pinned one, else the one its nodes already use (a served home holds no kinds text).
    const found = worldOf(copy), want = req.world.verb === 'place' ? String(req.world.kind ?? '') : req.world.verb === 'label' ? 'eden:part' : 'eden:place';
    let kind = want;
    if (!want.includes('@') && !Object.keys(pinned()).length) for (const m of found.nodes.values()) if (String(m.get(2)).split('@')[0] === want) { kind = String(m.get(2)); break; }
    // K15: a labelled part, where a Soul stands to use it (`creator/parts.mjs`)
    if (req.world.verb === 'label') return partOps(kind, req.world, { nodes: exportOf(copy).nodes, rows: [...rowsOf(copy).values()], entries: kindsIn(join(home, 'kinds')) });
    // K14: a named place, from things, a Soul or a shape (`creator/places.mjs`)
    if (req.world.verb !== 'place') return placeOps(kind, req.world, { nodes: exportOf(copy).nodes, rows: [...rowsOf(copy).values()], ground: found.ground?.id });
    return shapeOps(kind, req.world, found.ground?.id);
  }
  if (req.world.verb === 'furnish') return furnishBatch(req.world, req.claim);
  if (req.world.verb === 'move') return ridden(await moveBatch(req.world));
  if (req.world.verb === 'select') return ridden(await selectBatch(req.world));
  return worldOps(copy, req.world, worldNowOrReal());
}

/** A creator's commands, as `answer` gives them (#6098 moved them out of its switch as they were). */
export async function creatorOp(req) {
  switch (req.op) {
    case 'trace': {
      if (!creatorTrace) return { ok: false, code: 'trace.not-a-creator', detail: 'trace lists a creator\'s commands' };
      const n = Math.max(1, Math.min(TRACE_MOST, Number(req.n ?? 20) || 20));
      const rows = creatorTrace.last(n);
      return { ok: true, kept: creatorTrace.size, most: TRACE_MOST, refused: rows.filter((r) => !r.ok).length, rows };
    }
    case 'describe': return closing({ ok: true }, (rows) => {
      // Where each stands in its parent, mm, for placing by relation (#3694).
      const poses = posesOf(copy);
      return {
      // #5006 row 17: `name` only for a thing's own name (a title, a body's name), never its kind and counter
      nodes: [...rows.values()].map((r) => ({ id: r.id, kind: r.kind, parent: r.parent, ...(r.titled ? { name: r.name } : {}), ...poses.get(r.id), ...(r.text ? { text: r.text } : {}), ...(r.hours ? { hours: r.hours } : {}), ...marksOf(r) })),
      kinds: Object.fromEntries(Object.entries(pinned()).map(([n, k]) => [n, { admits: k.admits, ...(Object.keys(k.slots).length ? { slots: k.slots } : {}) }])),
      };
    });
    case 'space': return closing({ ok: true }, (rows) => {
      // #5006 finding 5: the plan facts a creator's where, clear, free and words-look read, with no browser.
      const shapes = shapesOf(copy);
      return { nodes: [...rows.values()].map((r) => ({ id: r.id, name: r.name, kind: r.kind, parent: r.parent, ...(r.pos ? { pos: r.pos } : {}), ...(r.rot ? { rot: r.rot } : {}), ...(r.soul ? { soul: r.soul } : {}), ...(r.aliases ? { aliases: r.aliases } : {}), ...shapes.get(r.id) })) };
    });
    case 'export': {
      // #3728: every node of the copy, brought current first, to the file the creator named (absolute).
      if (seat.grant.actor !== 'creator') return { ok: false, code: 'edit.not-the-creator', detail: 'this home holds a Soul\'s token, not a creator\'s' };
      const file = String(req.file ?? '');
      if (!file.startsWith('/')) return { ok: false, code: 'export.file', detail: 'export <file>: the command passes its absolute path' };
      const age = await ageAfter();
      if (!daemon.copyVersion) return { ok: false, code: 'edit.no-copy', detail: 'no copy of the world yet' };
      const out = exportOf(copy, { names: toldNames(copy), world: seat.world, at: sequenceOf(daemon.copyVersion) });
      writeFileSync(file, JSON.stringify(out));
      return { ok: true, file, nodes: out.nodes.length, bodies: out.bodies, at: out.at, ...age };
    }
    case 'import': {
      // #3728: a file's nodes into this world, one edit at a time (each answered before the next is planned, so a
      // level's places name the nodes the level above became). The first refusal stops it, and says how far it got.
      if (seat.grant.actor !== 'creator') return { ok: false, code: 'edit.not-the-creator', detail: 'this home holds a Soul\'s token, not a creator\'s' };
      let file, plan;
      try { file = JSON.parse(readFileSync(String(req.file ?? ''), 'utf8')); } catch (e) { return { ok: false, code: 'import.file', detail: String(e.message ?? e).slice(0, 200) }; }
      await ageAfter();
      if (!daemon.copyVersion) return { ok: false, code: 'edit.no-copy', detail: 'no copy of the world yet' };
      try { plan = importOf(file, exportOf(copy)); } catch (e) { return { ok: false, code: e.code ?? 'import.format', detail: String(e.message ?? e).slice(0, 200) }; }
      return runPlan(plan);
    }
    case 'check': {
      // On the copy as it is: no sync, no frame to the world (A4). A world verb (#3695) is made into its sets first.
      // A clone (#3728) is checked by its first edit, the copies' tops.
      if (req.world?.verb === 'clone') {
        const c = await clonePlan(req.world);
        if (c.ok === false) return closing({ ...c, local: true }, null, { now: true });
        const ops = c.plan.next();
        const v = JSON.parse(wire.editCheck(copy, batchOf(ops, req.claim), kindsText()));
        return closing({ ...v, local: true, would: c.says, ops }, null, { now: true });
      }
      const w = await worldBatch(req);
      if (w.ok === false) return closing({ ...w, local: true }, null, { now: true });
      if (w.list) return closing({ ok: true, local: true, selected: w.list.length, things: w.list }, null, { now: true });
      const v = JSON.parse(wire.editCheck(copy, batchOf(w.ops, req.claim), kindsText()));
      return closing({ ...v, local: true, ...(w.says ? { would: w.says, ops: w.ops } : {}) }, null, { now: true });
    }
    case 'fields': {
      // #3701: a node's fields from its record in the copy (`own` holds the record but its children).
      return closing({ ok: true }, (rows) => {
        const all = [...rows.values()], roots = all.filter((r) => r.parent === null);
        const row = req.node !== undefined ? rows.get(String(req.node)) : roots.length === 1 ? roots[0] : undefined;
        if (!row) return { ok: false, code: req.node !== undefined ? 'edit.node-missing' : 'which-root', detail: req.node !== undefined ? `${req.node} is not in the copy` : `${roots.length} roots: name one with node` };
        const pairs = JSON.parse(row.own).find(([k]) => Number(k) === 6)?.[1] ?? [];
        return { id: row.id, fields: Object.fromEntries(pairs.map(([k, v]) => [String(k), v])) };
      }, { now: true });
    }
    case 'edit': {
      if (req.world?.verb === 'clone') {
        // #3728: copies are placed as an import is, parents first, an edit a level.
        if (seat.grant.actor !== 'creator') return { ok: false, code: 'edit.not-the-creator', detail: 'this home holds a Soul\'s token, not a creator\'s' };
        const age = await ageAfter();
        const c = await clonePlan(req.world);
        if (c.ok === false) return closing({ ...c, sent: false, local: true }, null, { age });
        const out = await runPlan(c.plan, req.claim);
        return out.ok ? { ...out, did: c.says, copies: c.copies.map((id) => c.plan.ids.get(id) ?? null) } : out;
      }
      return editOnce(req);
    }
    case 'redo': return editOnce(req);
    case 'undo': {
      if (req.build === undefined) return editOnce(req);
      // A whole build, undone step by step (#3694): while the newest of this daemon's edits is that build's. With
      // `to`, a rewind (#3727, today's build rewind): only its edits after the last of that step.
      const newest = () => (state.edits ??= { done: [], undone: [] }).done.at(-1);
      const build = String(req.build), to = req.to === undefined ? null : String(req.to);
      const done = state.edits?.done ?? [];
      if (to !== null) {
        const last = done.findLastIndex((e) => e.build === build && e.step === to);
        if (last < 0) return closing({ ok: false, code: 'rewind.no-step', sent: false, detail: `build ${build} has no step ${to} among this daemon's edits` }, null, { now: true });
        const after = done.slice(last + 1);
        const foreign = after.findIndex((e) => e.build !== build);
        if (foreign >= 0) return closing({ ok: false, code: 'undo.not-the-build', sent: false, detail: `an edit that is not build ${build}'s came after step ${to}: undo it first` }, null, { now: true });
        if (req.dry) return closing({ ok: true, dry: true, build, to, steps: after.length, would: after.map((e) => e.step) }, null, { now: true });
      }
      if (newest()?.build !== build) {
        return closing({ ok: false, code: 'undo.not-the-build', sent: false, detail: `the newest edit is ${newest()?.build ? `build ${newest().build}'s` : 'not a build\'s'}` }, null, { now: true });
      }
      let steps = 0, last = null;
      while (newest()?.build === build && !(to !== null && newest().step === to)) {
        last = await editOnce({ op: 'undo' });
        if (!last.ok) break;
        steps++;
      }
      if (!last) return closing({ ok: true, build, to, steps: 0 }, null, { now: true });
      return { ...last, ok: last.ok, build, steps, ...(to !== null ? { to } : {}) };
    }
  }
}
