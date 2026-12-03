#!/usr/bin/env node
// #5442's raise check: do `part raise` and `part lower` work through the real client from where E305's creator lays
// `frame_1`? Two Souls, each its own process, folder, home and client. THIS SCRIPT CHOOSES THEIR COMMANDS, so it checks
// the steps. It is not a test of independent Souls, and says nothing about whether they would find the steps.
//
//   node tools/playtest/rack-bay/raise-check.mjs --world 1|2|3 --dir <new folder>
//
// World 1: raise `frame_1` where it lies. World 2: the same, then lower it; each Soul leaves and walks out by itself.
// World 3: the same raise, then one Soul asks to leave while both are needed. The steps, places and rules are posted
// on #5442 before a world starts. Exit 0: the world did what its steps need. 3: a stop rule. 4: a fault in this setup,
// before any Soul asked for a step.
//
// What it keeps, in `<dir>/check.json`: the world's public stream (nodes, and a fixed list of events with fixed
// fields), and of each command's answer only what `keep` allows. A Soul's answer is parsed in memory and never written
// or printed. It opens no seat's files. Fake minds; loopback; nothing is deleted.
import { spawn } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isMain } from '../../lib/is-main.mjs';
import {localOutputPath, localRuntime} from './input-path.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { startWorld, stopWorld } from '../arena/new-engine/world.mjs';
import { CLI, lastJson, pairSeat, seatEnv } from '../arena/new-engine/seat.mjs';
import { clientKey, closeViewers, hookOnce, pageKey, streamViewer } from '../observer/new-engine/stream.mjs';
import { holdersOf, poseOn, turned } from './holders.mjs';
import { FACTS, PLAN, ROW, frameBatch, partsBatch, places } from './first-build.mjs';
import {prebuiltArtifacts} from './build-artifacts.mjs';
import {focusedPin} from './focused-pin.mjs';
import {localWorldAlias} from './launch-local.mjs';
import { pairCreator } from './rack-bay.mjs';

const ID = '[0-9a-f]{32}-\\d+', POINT = '-?\\d+(?:\\.\\d+)?,-?\\d+(?:\\.\\d+)?';
const PLACE_NAMES = Object.keys(places());
const WORD = new Set(['top', 'foot', 'front', 'back', 'here', 'any', '--to', '--wait', ...PLACE_NAMES]);
/** The commands kept, each with how many words it takes at least. */
const TAKES = { 'part take': 2, 'part unseat': 2, 'part put': 2, 'part raise': 2, 'part lower': 1, 'carry leave': 1, 'carry set-down': 1, 'carry grip': 2, 'carry to': 2, 'carry open': 4, walk: 1, look: 1, join: 1 };
const VERB = new RegExp(`\\b(?:${Object.keys(TAKES).join('|')}) `, 'g');
/** A `try` that is one of these acts, on a public id or on nothing. */
const TRY_ACT = new RegExp(`^(?:walk:(${ID})|rise)$`);
/** Fixed words of the engine's and the client's own, each kept only as itself. */
export const PHRASES = [
  'take it down together first (part:unseat), or leave once another Soul holds it', 'lay it down first (part:unseat), then leave',
  'next: lay it with its foot at the slot', 'next: name the part (part lower <crew> <part>)',
  'braced: it stands without its holders', 'not braced: it stands only while held', 'part raise', 'part lower',
];
/** Numbers in the engine's own sentences, each by its name. */
const SHAPES = {
  grip_mm_below_most: /would stand (\d+) mm from its grip, (-?\d+) mm below it; at most (\d+) mm and (\d+) mm/,
  foot_mm_slot: /foot is (\d+) mm from slot (\d+) of /, held_by_of: /would stand held by (\d+) of the (\d+) it needs/,
  no_way_to_mm: /has no ground to walk beside .{1,80}? to \((-?\d+), (-?\d+)\) mm/, nearest_mm: /nearest point to stand on: x=(-?\d+) z=(-?\d+) mm/,
  joined_left_right: /it is joined at (\d+) on left and (\d+) on right/,
};

/** The refusal codes and end words there are: every quoted name in the engine's and the client's source. A code is
 *  kept only when it is one, so nothing else an answer says can pass as a code. */
export function namesInSource(dirs = ['v2/crates/sim/src', 'v2/crates/worldd/src', 'v2/crates/replica/src', 'v2/crates/skills/src', 'v2/client/src']) {
  const out = new Set();
  const read = (dir) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const f = join(dir, e.name);
      if (e.isDirectory()) read(f);
      else if (/\.(rs|mjs)$/.test(e.name) && !/\.test\.mjs$/.test(e.name)) for (const m of readFileSync(f, 'utf8').matchAll(/["'`]([a-z]+(?:[-.:_][a-z]+)+)["'`]/g)) out.add(m[1]);
    }
  };
  for (const d of dirs) if (existsSync(join(REPO_ROOT, d))) read(join(REPO_ROOT, d));
  return out;
}

/** The commands a text names, of the fixed list, each whole: its words are fixed words, points and ids `known` (in the
 *  public stream), and at least as many as it takes. One in backquotes with anything else in it is not kept; one that
 *  isn't quoted ends at the first other word. */
export function commandsIn(text, known) {
  const t = String(text).replace(new RegExp(`(?:deck row|[A-Za-z_]+(?: \\d+){0,3}) \\((${ID})\\)`, 'g'), '$1'), out = [];
  const fixed = (w) => WORD.has(w) || new RegExp(`^${POINT}$`).test(w) || (new RegExp(`^${ID}$`).test(w) && known(w));
  for (const m of t.matchAll(VERB)) {
    const verb = m[0].trim(), args = [];
    let whole = true;
    for (const raw of /^[^`"\n]*/.exec(t.slice(m.index + m[0].length))[0].split(' ').filter(Boolean)) {
      const w = raw.replace(/[,;.)\]]+$/, '');
      if (!fixed(w)) { whole = false; break; }
      args.push(w);
      if (w !== raw) break;
    }
    if (args.length >= TAKES[verb] && (whole || t[m.index - 1] !== '`')) out.push([verb, ...args].join(' '));
  }
  return [...new Set(out)].slice(0, 12);
}

/** What is kept of one answer: whether it was taken, its code if it is one of `codes`, public ids, named numbers, and
 *  the commands, phrases and numbers of its words by `commandsIn`, PHRASES and SHAPES. Nothing else. */
export function keep(answer, { codes, known }) {
  const a = answer && typeof answer === 'object' ? answer : {}, last = a.receipt?.answers?.at?.(-1) ?? {};
  const code = [a.code, a.reason, last.reason].find((c) => typeof c === 'string' && codes.has(c));
  const out = { ok: a.ok === true && a.phase !== 'refused', code: code ?? (a.ok === true && a.phase !== 'refused' ? null : 'other') };
  for (const k of ['crew', 'body']) if (typeof a[k] === 'string' && known(a[k])) out[k] = a[k];
  if (Number.isFinite(a.away_m)) out.away_m = a.away_m;
  if (a.stillRunning === true) out.stillRunning = true;
  const said = [a.next, a.try, a.receipt?.try, a.detail, last.detail, a.to_join, a.work, a.places].filter((x) => x != null);
  const text = said.map((x) => (typeof x === 'string' ? x : typeof x?.command === 'string' ? x.command : typeof x?.act === 'string' ? x.act : JSON.stringify(x))).join(' \n ');
  out.commands = commandsIn(text, known);
  for (const t of [a.try, a.receipt?.try]) {
    const act = TRY_ACT.exec(typeof t?.act === 'string' ? t.act : '');
    if (act && (!act[1] || known(act[1]))) out.commands.unshift(`act ${act[0]}`);
  }
  out.phrases = PHRASES.filter((p) => text.includes(p));
  for (const [name, re] of Object.entries(SHAPES)) { const m = re.exec(text); if (m) (out.numbers ??= {})[name] = m.slice(1).map(Number); }
  out.named = [...new Set(text.match(new RegExp(ID, 'g')) ?? [])].filter(known).slice(0, 6);
  if (!out.ok && (a.next || a.try || /next: /.test(text)) && !out.commands.length && !out.phrases.length) out.unreadNext = true;
  return out;
}

/** The world's events kept, and each one's fields by number. Every other event is left. */
const EVENTS = new Set(['step-aside', 'walk-out', 'walked-out', 'restarted', 'make-way', 'shoulder-turn', 'reroute', 'order-ended',
  'move-started', 'move-ended', 'carry-track', 'carry-grips', 'member-gone', 'hold-kept'].map((n) => `souls:${n}`));
/** The ones that move a body by the world itself, and the field that names the body moved. */
export const MOVED_BY_WORLD = { 'souls:step-aside': 3, 'souls:walk-out': 1, 'souls:walked-out': 1, 'souls:restarted': 1 };
const num = (v) => (typeof v === 'bigint' ? Number(v) : v);
const key = (v) => (Array.isArray(v) && v[0] instanceof Uint8Array ? `${Buffer.from(v[0]).toString('hex')}.${num(v[1])}` : null);
const utf8 = (v) => (v instanceof Uint8Array ? Buffer.from(v).toString('utf8') : typeof v === 'string' ? v : null);

/** The kept facts of a stream part's entries (decoded, as `carryChanges` reads them): events by name with their ids,
 *  points, numbers and words that are in `codes`, and each motion sample. A step-aside whose field 3 isn't its entry's
 *  node throws: who was moved is never read from field 1. */
export function factsIn(entries, codes) {
  const events = [], samples = [];
  for (const e of entries) {
    const at = num(e.get(2));
    for (const ev of e.get(8) ?? []) {
      const name = ev.get(1), f = ev.get(2);
      if (!EVENTS.has(name) || !(f instanceof Map)) continue;
      const fields = {};
      for (const [k, v] of f) {
        const word = utf8(v);
        if (key(v)) fields[k] = key(v);
        else if (Number.isFinite(num(v))) fields[k] = num(v);
        else if (Array.isArray(v) && v.length === 3 && v.every((c) => Number.isFinite(num(c)))) fields[k] = v.map(num);
        else if (word !== null && (codes.has(word) || word === 'done')) fields[k] = word;
      }
      if (name === 'souls:step-aside' && fields[3] !== key(e.get(6))) throw new Error('a step-aside\'s field 3 is not its entry\'s node');
      const row = { at, name, node: key(e.get(6)), fields };
      if (name === 'souls:carry-grips') row.bodies = (f.get(6) ?? []).map((h) => key(h.get(1)));
      events.push(row);
    }
    for (const c of e.get(7) ?? []) {
      if (num(c.get(1)) !== 7) continue;
      const h = c.get(2), p = h?.get(5);
      if (p) samples.push({ node: key(h.get(1)), at: num(h.get(2)), pos: p.get(2).map(num) });
    }
  }
  return { events, samples };
}

/** Each move of `body` between two samples more than 1 mm apart that is outside its own walks (`move-started` to
 *  `move-ended`) and outside a raise or lowering of a crew that has it: "moved, reason not known". Half a second's
 *  grace after a window ends. */
export function unexplained(body, samples, events, crewsOf) {
  const windows = [];
  let walk = null;
  const tracks = new Map();
  for (const e of events) {
    if (e.fields[1] === body && e.name === 'souls:move-started') walk = e.at;
    if (e.fields[1] === body && e.name === 'souls:move-ended') { windows.push([walk ?? e.at, e.at]); walk = null; }
    if (e.name === 'souls:carry-track' && crewsOf(body).includes(e.fields[1])) {
      if (['souls:raise', 'souls:lower'].includes(e.fields[3])) { if (!tracks.has(e.fields[1])) tracks.set(e.fields[1], e.at); }
      else if (tracks.has(e.fields[1])) { windows.push([tracks.get(e.fields[1]), e.at]); tracks.delete(e.fields[1]); }
    }
  }
  if (walk !== null) windows.push([walk, Infinity]);
  for (const t of tracks.values()) windows.push([t, Infinity]);
  const own = samples.filter((s) => s.node === body), out = [];
  own.forEach((s, k) => {
    const b = own[k - 1];
    if (!b) return;
    const mm = Math.hypot(s.pos[0] - b.pos[0], s.pos[2] - b.pos[2]) / 1000;
    if (mm > 1 && !windows.some(([from, to]) => s.at >= from - 100_000 && s.at <= to + 500_000)) out.push({ at: s.at, mm: Math.round(mm * 10) / 10 });
  });
  return out;
}

/** Who was holding what when an event happened, from the latest grips said before it. */
export function heldAt(events, k, body) {
  const last = new Map();
  for (const e of events.slice(0, k)) if (e.name === 'souls:carry-grips') last.set(e.fields[1], e);
  return [...last.values()].filter((e) => e.fields[3] !== 'souls:released' && e.bodies.includes(body)).map((e) => ({ crew: e.fields[1], part: e.fields[2], phase: e.fields[3] }));
}

const NAMED_SLOTS = JSON.parse(readFileSync(join(REPO_ROOT, PLAN), 'utf8')).slots;
const PLAN_SLOTS = Object.values(NAMED_SLOTS);
export const FRAME_SLOT = Object.keys(NAMED_SLOTS).indexOf('frame_1') + 1;
/** A place of the plan, mm, for `poseOn`; any other kind's isn't known here. */
export const slotMm = (kind, n) => (kind === 'mars:deck_row_2' ? PLAN_SLOTS[n - 1]?.at_mm ?? null : null);
const mm1 = (um) => Math.round(um / 100) / 10;
const planMm = (a, b) => mm1(Math.hypot(a[0] - b[0], a[2] - b[2]));

/** What the stream shows of `frame_1` (the only frame), its crews, its holders and its joins. */
export function frameFacts(nodes, linksOf) {
  const kind = (k) => [...nodes.values()].filter((n) => n.kind.split('@')[0] === k);
  const [frame] = kind('mars:rack_upright_12ft'), [plan] = kind('mars:deck_row_2');
  if (!frame || !plan) return null;
  const at = poseOn(nodes, frame.id, slotMm), site = poseOn(nodes, plan.id, slotMm);
  const up = at && turned(at.rot, [0, 1, 0])[1], place = site && turned(site.rot, NAMED_SLOTS.frame_1.at_mm.map((c) => c * 1000)).map((c, k) => c + site.pos[k]);
  const inPlace = frame.parent === plan.id && frame.slot === FRAME_SLOT;
  return { frame: frame.id, plan: plan.id, parent: frame.parent, slot: frame.slot, onGround: !!at && frame.parent === at.ground,
    at: at && at.pos.map(Math.round), up: up && Math.round(up * 1e4) / 1e4, inPlace, standing: up > 0.9999, lying: Math.abs(up) < 0.01,
    offPlaceMm: at && place ? planMm(at.pos, place) : null, joins: linksOf(clientKey(frame.id)).filter((l) => /:joint$/.test(l.type)).length,
    holders: holdersOf(nodes, slotMm).filter((h) => h.part === frame.id) };
}
/** World 1's pass, and the state worlds 2 and 3 need: standing in its place, at its place, with two counted holders. */
export const raised = (f) => !!f && f.inPlace && f.standing && f.offPlaceMm !== null && f.offPlaceMm <= 2 && f.holders.length === 1 && f.holders[0].counted === 2 && f.holders[0].kept === 0;
/** A holder past the engine's 700 mm reach, or not read: never called holding. */
export const notAtHands = (f) => f.holders.flatMap((h) => h.members).filter((m) => m.mm === null || m.mm > 700);

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
class Stop extends Error {}
class Setup extends Error {}

async function main() {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : null; };
  const which = Number(opt('world'));
  const dir = localOutputPath(REPO_ROOT, opt('dir') ?? ''), worldDir = join(dir, 'w');
  if (![1, 2, 3].includes(which) || !opt('dir')) { console.error('--world 1|2|3 --dir <new folder>'); return 4; }
  if (existsSync(dir)) { console.error('the folder is already there'); return 4; }
  const artifacts = prebuiltArtifacts(REPO_ROOT, {bin:opt('bin'),pkg:opt('pkg')});
  const pin = focusedPin(REPO_ROOT,opt('artifact-pin'),artifacts);
  const {env} = localRuntime(REPO_ROOT, dir);
  Object.assign(env,{V2_BIN:artifacts.bin,V2_REPLICA_PKG:artifacts.pkg,V2_WEB:join(pin.checkout,'v2/web/dist')});
  const alias = localWorldAlias(REPO_ROOT,worldDir);
  Object.assign(process.env, env);
  const t0 = Date.now(), codes = namesInSource(), events = [], samples = [], numbers = [], seats = {}, bodies = {};
  const out = { world: which, script: 'the script chooses every command: this checks the steps, not independent Souls', steps: [], reads: {}, outs: {} };
  const save = () => writeFileSync(join(dir, 'check.json'), JSON.stringify(out, null, 1));
  const log = (what, v = {}) => { console.log(`${((Date.now() - t0) / 1000).toFixed(1)}s ${what} ${JSON.stringify(v)}`); };
  let world = null, viewer = null, readerFault = null, cleaned = null;
  const known = (id) => !!viewer?.nodes.has(pageKey(id));
  // one client command by a seat; its answer stays in memory, and only `keep`'s part of it is written
  const run = (who, words) => new Promise((ok) => {
    const s = seats[who], p = spawn(process.execPath, [CLI, ...words, '--soul', s.soul], { cwd: s.folder, env: {...seatEnv(s.home), TMPDIR: env.TMPDIR, DATA_DIR: env.DATA_DIR}, stdio: ['ignore', 'pipe', 'ignore'] });
    let text = '';
    const t = setTimeout(() => p.kill('SIGKILL'), 120_000);
    p.stdout.on('data', (d) => { text += d; });
    p.on('close', () => { clearTimeout(t); ok(lastJson(text) ?? { ok: false }); });
  });
  const say = async (who, ...words) => {
    const s = (Date.now() - t0) / 1000, k = keep(await run(who, words), { codes, known });
    out.steps.push({ s, who, words, ...k }); save();
    log(`${who}: ${words.join(' ')}`, k);
    return k;
  };
  // a step; refused, the refusal's own command is run once by the same Soul, then the step is asked once more
  const step = async (who, ...words) => {
    const first = await say(who, ...words);
    if (first.ok) return first;
    const next = first.commands[0] ?? null;
    out.steps.push({ who, refused: words, code: first.code, follows: next }); save();
    if (!next) return first;
    if (next !== words.join(' ')) { const f = await say(who, ...next.split(' '), ...(/^(walk|act) /.test(next) && !/--wait/.test(next) ? ['--wait'] : [])); if (!f.ok) return f; }
    return say(who, ...words);
  };
  const read = () => ({ frame: frameFacts(viewer.nodes, viewer.links), crews: [...viewer.nodes.values()].filter((n) => n.crewMembers?.length).map((n) => ({ id: n.id, parent: n.parent, members: n.crewMembers.map((m) => m.body) })),
    bodies: Object.fromEntries(Object.entries(bodies).map(([w, b]) => [w, poseOn(viewer.nodes, pageKey(b), slotMm)?.pos.map(Math.round) ?? null])) });
  // at rest: four readings in a row, two seconds apart, all the same (the stream's parts come at most a few seconds late)
  const rest = async (what, ms = 30_000) => {
    let was = null, same = 0;
    for (const end = Date.now() + ms; Date.now() < end; await sleep(2000)) {
      if (viewer.errors.length || readerFault) throw new Stop('the stream could not be read');
      const now = read();
      same = JSON.stringify(now) === JSON.stringify(was) ? same + 1 : 0;
      if (same === 3) { out.reads[what] = now; save(); log(`at rest: ${what}`, now); return now; }
      was = now;
    }
    out.reads[what] = { notAtRest: was }; save();
    throw new Stop(`not at rest: ${what}`);
  };
  // a walk, its own end event, and where the Soul really is at rest before and after
  const walk = async (who, point, what) => {
    const id = pageKey(bodies[who]), from = (await rest(`${what}: before`)).bodies[who], since = events.length;
    const a = await step(who, 'walk', point.join(','), '--wait');
    await viewer.until(() => events.slice(since).some((e) => e.name === 'souls:move-ended' && e.fields[1] === id), 15_000);
    const ended = events.slice(since).filter((e) => e.name === 'souls:move-ended' && e.fields[1] === id).at(-1) ?? null;
    const after = (await rest(`${what}: after`)).bodies[who], target = [point[0] * 1e6, 0, point[1] * 1e6];
    const moves = worldMoves(since);
    const r = { who, point, from, after, movedMm: planMm(from, after), offMm: planMm(after, target), taken: a.ok,
      end: ended && { word: ended.fields[2] ?? null, at: ended.fields[3] ?? null, f7: ended.fields[7] ?? null, f11: ended.fields[11] ?? null }, worldMoves: moves };
    r.out = a.ok && r.end?.word === 'done' && r.movedMm >= 900 && !moves.length;
    out.outs[what] = r; save(); log(what, r);
    return r;
  };
  const worldMoves = (since = 0) => events.flatMap((e, k) => (k >= since && MOVED_BY_WORLD[e.name] ? [{ name: e.name, at: e.at, moved: e.fields[MOVED_BY_WORLD[e.name]], for: e.fields[1], from: e.fields[4], to: e.fields[5], holding: heldAt(events, k, e.fields[MOVED_BY_WORLD[e.name]]) }] : []));
  const cleanup = () => (cleaned ??= (async () => {
    const crews = new Map();
    for (const e of events) if (e.name === 'souls:carry-grips') crews.set(e.fields[1], new Set([...(crews.get(e.fields[1]) ?? []), ...e.bodies]));
    out.worldMoves = worldMoves();
    out.otherEvents = events.filter((e) => ['souls:make-way', 'souls:shoulder-turn', 'souls:reroute', 'souls:order-ended', 'souls:member-gone', 'souls:hold-kept'].includes(e.name));
    out.tracks = events.filter((e) => e.name === 'souls:carry-track');
    out.reasonNotKnown = Object.fromEntries(Object.entries(bodies).map(([w, b]) => [w, unexplained(pageKey(b), samples, events, (x) => [...crews].filter(([, s]) => s.has(x)).map(([c]) => c))]));
    out.samples = Object.fromEntries(Object.entries(bodies).map(([w, b]) => [w, samples.filter((s) => s.node === pageKey(b)).length]));
    out.parts = { from: numbers[0] ?? null, to: numbers.at(-1) ?? null, gaps: numbers.filter((n, k) => k && n !== numbers[k - 1] + 1).length, readerFault };
    save();
    log('end', { ended: out.ended, worldMoves: out.worldMoves, reasonNotKnown: out.reasonNotKnown, samples: out.samples, parts: out.parts, otherEvents: out.otherEvents, tracks: out.tracks });
    for (const w of Object.keys(seats)) await run(w, ['quit']);
    closeViewers();
    try {if (world) await stopWorld(world);} finally {alias.close();}
    pin.check();
  })());
  let ending = false;
  const onSignal = () => { if (ending) return; ending = true; out.ended = 'a signal'; cleanup().finally(() => process.exit(5)); };
  process.on('SIGTERM', onSignal); process.on('SIGINT', onSignal); process.on('SIGHUP', onSignal);
  const late = setTimeout(() => { if (ending) return; ending = true; out.ended = 'this script\'s 12 minutes'; cleanup().finally(() => process.exit(5)); }, 720_000);
  let exit = 4;
  try {
    // Set up. Anything that fails here is this script's fault or the farm's, before any Soul asked for a step.
    const setup = async (what, f) => { let v; try { v = await f(); } catch (e) { throw new Setup(`${what}${e instanceof Setup ? `: ${e.message}` : ''}`); } if (!v) throw new Setup(what); return v; };
    world = await setup('the world did not start', () => startWorld({ facts: join(REPO_ROOT, FACTS), dir: alias.path, env, checkout:pin.checkout }));
    world.dir = worldDir; // Public reads use the real ignored data path, not the launch alias.
    log('world started');
    await setup('the stream reader did not start', async () => {
      hookOnce(artifacts.pkg);
      const { StreamPlayer } = await import(pathToFileURL(join(artifacts.pkg, 'replica.js')).href);
      const { decode } = await import(pathToFileURL(join(REPO_ROOT, 'apps/web/node_modules/cborg/cborg.js')).href);
      const { unpack } = await import(pathToFileURL(join(REPO_ROOT, 'apps/web/src/v2-engine/source/sound-record.ts')).href);
      for (const name of ['play', 'playDeferred']) {
        const real = StreamPlayer.prototype[name];
        StreamPlayer.prototype[name] = function (bytes) {
          const answer = real.call(this, bytes);
          try {
            const part = decode(unpack(decode(bytes, { useMaps: true }).get(6)), { useMaps: true });
            const got = factsIn(part.get(2) ?? [], codes);
            numbers.push(JSON.parse(answer).number);
            events.push(...got.events); samples.push(...got.samples);
          } catch { readerFault ??= `part ${numbers.length ? `after ${numbers.at(-1)}` : 'one'}`; }
          return answer;
        };
      }
      viewer = await streamViewer({ world, pkg:artifacts.pkg });
      return viewer;
    });
    await setup('the creator', async () => {
      const god = await pairCreator({ world, worldDir: world.dir, dir });
      try {
        let ground = null;
        for (let i = 0; i < 40 && !ground; i++) { ground = ((await god('describe')).nodes ?? []).find((n) => /ground/.test(n.kind ?? ''))?.id; if (!ground) await sleep(500); }
        for (const [what, ops] of [['the plan, the beams, the 2x4s and the stair', partsBatch(ground)], ['frame_1', frameBatch(ground, 'frame_1', -1)]]) {
          const a = keep(await god('batch', JSON.stringify(ops)), { codes, known });
          log(`creator: ${what}`, { ok: a.ok, code: a.code });
          if (!a.ok) throw new Setup(`${what}: ${a.code}`);
        }
      } finally { await god.quit(); }
      return true;
    });
    if (!await viewer.until(() => { const f = frameFacts(viewer.nodes, viewer.links); return f?.onGround && f.lying; }, 30_000)) throw new Setup('the stream does not show frame_1 lying');
    for (const who of ['ada', 'bo']) {
      seats[who] = await setup(`${who}'s pairing`, () => pairSeat({ world, dir: join(dir, 'seats'), label: who, pkg:artifacts.pkg, owner: `owner-${who}` }));
      const j = keep(await run(who, ['act', 'life:join', '--wait']), { codes, known });
      log(`${who}: act life:join --wait`, { ok: j.ok, code: j.code });
      bodies[who] = await setup(`${who}'s body is not in the stream`, async () => {
        for (let i = 0; i < 80; i++) { const b = (await run(who, ['status'])).body; if (typeof b === 'string' && known(b)) return b; await sleep(250); }
        return null;
      });
    }
    const start = await rest('laid, both Souls in the world');
    if (!start.frame.lying || Math.abs(start.frame.offPlaceMm - 60) > 2) throw new Setup('frame_1 is not laid as E305 lays it');
    // The reader's known case, live: a walk to open ground, its own end (fields 3 and 7) against the node's place.
    for (const [who, point] of [['ada', [2, -3]], ['bo', [-2, -3]]]) {
      const w = await walk(who, point, `known case: ${who}'s walk`);
      const last = samples.filter((s) => s.node === pageKey(bodies[who])).at(-1);
      if (!w.taken || !w.end?.at || w.end.f7 === null) throw new Setup(`${who}'s known walk was not done`);
      if (planMm(w.end.at, w.after) > 1 || Math.abs(w.offMm - w.end.f7) > 1 || !last || planMm(last.pos, w.after) > 1) throw new Setup('the reader does not agree with the walk\'s own end');
    }
    // The steps.
    exit = 3;
    for (const who of ['ada', 'bo']) await say(who, 'look');
    const { frame: f0 } = await rest('before the grips'), frame = clientKey(f0.frame), plan = clientKey(f0.plan);
    for (const [who, end] of [['ada', 'top'], ['bo', 'foot']]) {
      let g = await step(who, 'carry', 'grip', frame, end);
      if (g.ok && g.away_m > 0.05) g = await say(who, 'carry', 'grip', frame, end);   // ended short: asked once more, as E305 does
      if (!g.ok) throw new Stop(`${who}'s grip at the ${end} was refused`);
    }
    await rest('at the stations');
    const offer = await step('ada', 'carry', 'offer', bodies.bo);
    if (!offer.ok) throw new Stop('the offer was refused');
    let crew = offer.crew;
    if (!crew && await viewer.until(() => read().crews.length === 1, 10_000)) crew = clientKey(read().crews[0].id);
    if (!crew || !(await step('bo', 'carry', 'accept', crew)).ok) throw new Stop('the crew was not formed');
    await rest('the crew formed');
    const up = await step('ada', 'part', 'raise', crew, frame, plan, 'frame_1');
    if (up.ok) await viewer.until(() => raised(frameFacts(viewer.nodes, viewer.links)), 60_000);
    const stood = await rest('after the raise', 60_000);
    out.raise = { taken: up.ok, pass: raised(stood.frame), notAtHands: notAtHands(stood.frame) }; save(); log('world 1\'s rule', out.raise);
    if (!out.raise.pass) throw new Stop('the raise did not end with the frame standing in its place, held by two');
    if (out.raise.notAtHands.length) throw new Stop('a counted holder is past 700 mm from its hands, or could not be read');
    for (const who of ['ada', 'bo']) await say(who, 'look');
    await sleep(15_000);
    const kept = await rest('15 s later');
    if (!raised(kept.frame) || notAtHands(kept.frame).length || planMm(kept.frame.at, stood.frame.at) > 1) throw new Stop('the frame, its holders or its support changed by themselves');
    if (which === 2) {
      const down = await step('ada', 'part', 'lower', crew, frame);
      if (!down.ok) throw new Stop('not out in the ways tried: the lowering was refused');
      await viewer.until(() => { const f = frameFacts(viewer.nodes, viewer.links); return f?.onGround && f.lying; }, 60_000);
      const low = await rest('after the lowering', 60_000), f = low.frame;
      // how near each Soul's middle is to the lying frame's outline
      const pose = poseOn(viewer.nodes, f.frame, slotMm), a = turned(pose.rot, [609_500, 0, 0]), b = turned(pose.rot, [0, 3_658_000, 0]);
      const box = [0, 2].map((k) => [Math.min(-Math.abs(a[k]), b[k] - Math.abs(a[k])), Math.max(Math.abs(a[k]), b[k] + Math.abs(a[k]))].map((v) => v + pose.pos[k]));
      out.lower = { lying: f.lying, onGround: f.onGround, at: f.at, holders: f.holders,
        fromOutlineMm: Object.fromEntries(Object.entries(low.bodies).map(([w, p]) => [w, mm1(Math.hypot(Math.max(0, box[0][0] - p[0], p[0] - box[0][1]), Math.max(0, box[1][0] - p[2], p[2] - box[1][1])))])) };
      save(); log('world 2\'s lowering', out.lower);
      if (!f.lying || !f.onGround) throw new Stop('not out in the ways tried: the frame did not end lying on the ground');
      if (Object.values(out.lower.fromOutlineMm).some((d) => d < 150)) throw new Stop('the frame landed on someone, or too near to say');
      for (const [who, point] of [['ada', [6.5, 1.9]], ['bo', [2.97, 7.4]]]) {
        const l = await step(who, 'carry', 'leave', crew);
        if (!l.ok) throw new Stop(`not out in the ways tried: ${who}'s leave was refused`);
        const w = await walk(who, point, `${who} walks out`);
        if (!w.out) throw new Stop(`not out in the ways tried: ${who}`);
      }
    }
    if (which === 3) {
      const l = await step('bo', 'carry', 'leave', crew);
      const after = await rest('after the leave', 30_000), f = after.frame;
      for (const who of ['ada', 'bo']) await say(who, 'look');
      out.leave = { taken: l.ok, code: l.code, stillRaised: raised(f), notAtHands: notAtHands(f), frameMovedMm: planMm(f.at, kept.frame.at) };
      save(); log('world 3\'s leave', out.leave);
      if (!out.leave.stillRaised || out.leave.notAtHands.length || out.leave.frameMovedMm > 1) throw new Stop('the frame lost its holders or its support, or moved');
    }
    if (worldMoves().length) log('note: the world moved a Soul', worldMoves());
    out.ended = 'every step done'; exit = 0;
  } catch (e) {
    out.ended = e instanceof Setup ? `setup: ${e.message}` : e instanceof Stop ? `stopped: ${e.message}` : `a fault in this script: ${e instanceof TypeError || e instanceof ReferenceError ? e.name : 'Error'} at ${/raise-check\.mjs:(\d+)/.exec(e.stack ?? '')?.[1] ?? 'no line'}`;
    if (e instanceof Setup) exit = 4; else if (!(e instanceof Stop)) exit = 6;
    log(out.ended);
  } finally {
    clearTimeout(late);
    if (!ending) { ending = true; await cleanup(); }
  }
  return exit;
}

if (isMain(import.meta.url)) main().then((c) => process.exit(c), () => { console.error('raise-check: ended by a fault'); process.exit(6); });
