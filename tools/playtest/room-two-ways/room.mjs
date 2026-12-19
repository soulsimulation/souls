#!/usr/bin/env node
// One small room made two ways, and what each way may do, is refused and leaves behind (#8656).
//   node tools/playtest/room-two-ways/room.mjs residents [--dir <folder>]   two scripted residents, ordinary commands
//   node tools/playtest/room-two-ways/room.mjs creator   [--dir <folder>]   the creator's edits, one scripted resident there
//   node tools/playtest/room-two-ways/room.mjs carry [--film] [--dir <folder>]   two residents carry each two-Soul thing 5 m (#8802)
// `carry` fails when a thing is refused or ends less than 5 m from where it stood; `--film` draws the world on the page
// and records the first one (<dir>/bench.mp4; needs a built page, as old-page.mjs says).
// Each run starts its own local world from stock.mjs, writes <dir>/record.json and <dir>/record.md, and stops it.
// No mind plays here: every command is scripted. It judges nothing; it prints what the world answered.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { registerCreator } from '../arena/new-engine/old-page.mjs';
import { pairSeat } from '../arena/new-engine/seat.mjs';
import { startWorld, stopWorld } from '../arena/new-engine/world.mjs';
import { sharedRun } from '../lib/served-run.mjs';
import { closeViewers, pageKey, streamViewer } from '../observer/new-engine/stream.mjs';
import { pairCreator } from '../rack-bay/rack-bay.mjs';
import { CARRIED, LAYOUT, POCKET, stockFacts } from './stock.mjs';

const side = process.argv[2], flag = process.argv.indexOf('--dir'), filmed = process.argv.includes('--film');
if (!['residents', 'creator', 'carry'].includes(side) || (filmed && side !== 'carry')) { console.error('room.mjs residents|creator|carry [--film, with carry] [--dir <folder>]'); process.exit(2); }
const dir = resolve(flag > 0 ? process.argv[flag + 1] : join(REPO_ROOT, '.local/room-two-ways', side));
mkdirSync(dir, { recursive: true });
writeFileSync(join(dir, 'facts.json'), JSON.stringify(stockFacts(side === 'carry' ? CARRIED : undefined)));

const run = sharedRun(), facts = join(dir, 'facts.json');
const page = filmed ? await (await import('../arena/new-engine/old-page.mjs')).startOldPage({ facts, dir: join(dir, 'p'), log: console.error, signal: run.signal }) : null;
const world = page?.world ?? await startWorld({ facts, dir: join(dir, 'w'), history: true, env: { BRAIN_MODE: 'fake' } });
run.onStop(() => (page ? page.stop() : stopWorld(world)));
const rows = [], ids = {}, t0 = Date.now();
let part = '', viewer = null;

/** An answer in one line: done, or the refusal with its own words. */
function said(a) {
  const last = a.receipt?.answers?.at(-1), reason = a.reason ?? a.code ?? (last?.answer === 'refused' ? last.reason : null);
  if (a.ok !== false && last?.answer !== 'refused') return { outcome: a.held && a.sent === false ? 'held' : 'done' };
  return { outcome: `refused ${reason ?? 'unnamed'}`, words: a.detail ?? last?.detail ?? a.raw ?? '', ...(a.try ?? a.receipt?.try ? { tries: (a.try ?? a.receipt.try).act } : {}) };
}
const plain = (t) => Object.entries(ids).reduce((s, [k, v]) => s.split(v).join(`@${k}`), String(t ?? ''));
const real = (w) => String(w).replace(/@([a-z]+)/g, (m, k) => ids[k] ?? m);
async function step(who, act, words, read = (a) => a) {
  const at = Date.now(), sent = words.map(real), a = read(await act(...sent));
  const s = said(a), row = { part, who, command: words.join(' '), at_s: (at - t0) / 1000, ms: Date.now() - at, outcome: s.outcome, ...(s.words ? { words: plain(s.words) } : {}), ...(s.tries ? { tries: plain(s.tries) } : {}), answer: JSON.parse(plain(JSON.stringify(a))) };
  rows.push(row);
  console.error(`${row.at_s.toFixed(1).padStart(6)} ${who.padEnd(4)} ${row.command}  -> ${row.outcome}${row.words ? `: ${row.words.slice(0, 200)}` : ''}`);
  return a;
}
/** A resident's seat: `set-down` answers only that it was sent, so its own receipt is read until it has an outcome. */
const hand = (seat, who) => async (line) => {
  const words = line.split(' ');
  const send = async (...w) => {
    const a = await seat.cli(...w);
    if (w[0] !== 'set-down' || !a.sequence) return a;
    for (const until = Date.now() + 15_000; Date.now() < until; await sleep(50)) {
      const r = await seat.cli('receipt', String(a.sequence)), last = r.receipt?.answers?.at(-1)?.answer;
      if (last && last !== 'accepted') return { ...a, ...r, ok: last !== 'refused' };
    }
    return { ...a, ok: false, code: 'no-answer-in-15-s' };
  };
  const a = await step(who, send, words);
  // the world changed while it was checked (somebody moved, or set a thing down): the same command once more, both kept
  return ['edit.stale', 'edit.body-stale'].includes(a.reason ?? a.receipt?.answers?.at(-1)?.reason) ? step(who, send, words) : a;
};

const metres = (n) => Math.round(Number(n) / 1e4) / 100;
/** Where the things and the bodies are in the public stream, the copy a page draws. */
function where() {
  const name = (key) => Object.entries(ids).find(([, v]) => pageKey(v) === key)?.[0] ?? null, out = {};
  for (const k of Object.keys(ids)) {
    const n = viewer.nodes.get(pageKey(ids[k]));
    out[k] = n ? { at: n.pos.map(metres), ...(name(n.parent) ? { in: name(n.parent) } : {}) } : 'gone';
  }
  return out;
}
async function stand(label) { await sleep(700); const at = where(); rows.push({ part, who: 'page', command: label, at_s: (Date.now() - t0) / 1000, outcome: 'seen', where: at }); return at; }
/** Waits until the stream has thing `k` back in `home` (the ground it stood on), its crew's hands off it. → ms since `since` */
async function landed(k, home, since, limit = 15_000) {
  const node = () => viewer.nodes.get(pageKey(ids[k])), seen = await viewer.until(() => node()?.parent === home, limit), ms = Date.now() - since;
  if (!seen) throw new Error(`the stream did not show the ${k} on the ground in ${limit / 1000} s; it last had ${JSON.stringify(where()[k])} ${viewer.errors.join(' ')}`);
  return ms;
}
const both = (...p) => Promise.all(p);

async function meet(seats) {
  for (const s of seats) ids[s.label] = (await s.join()).body;
  for (const word of ['stock', 'pocket']) for (const f of (await seats[0].cli('find', word, '--limit', '40')).found ?? []) ids[f.name.split(' ').at(-1)] = f.id;
  viewer = await streamViewer({ world });
  if (!await viewer.until((v) => Object.values(ids).every((id) => v.nodes.has(pageKey(id))), 30_000)) throw new Error(`the stream lacks a thing: ${viewer.errors.join(' ')}`);
}

async function residents() {
  const [a, b] = await both(...['ada', 'bo'].map((l) => pairSeat({ world, dir: join(dir, 'seats'), label: l, owner: `p-${l}`, name: l[0].toUpperCase() + l.slice(1) })));
  await meet([a, b]);
  const ada = hand(a, 'ada'), bo = hand(b, 'bo');
  const crew = async (to) => {
    await both(ada('carry grip @crates front --wait'), bo('carry grip @crates back --wait'));
    ids.crew = (await ada('carry offer @bo --wait')).crew;
    await bo('carry accept Ada --wait');
    await ada('carry lift @crew @crates --wait');
    await ada(`carry to @crew ${to} --wait`);
    await ada('carry set-down @crew --wait');
    await both(ada('carry leave @crew --wait'), bo('carry leave @crew --wait'));
    delete ids.crew;
  };
  part = 'make the room';
  await both((async () => {
    await ada('act push:@table --wait'); await ada('act walk:10,-0.8 --wait'); await ada('set-down @table here');
  })(), (async () => {
    await bo('act pick_up:@bowl --wait'); await bo('act pick_up:@lamp --wait'); await bo('act walk:12,-2.2 --wait'); await bo('set-down @lamp here');
  })());
  await both((async () => { await ada('act pick_up:@chair --wait'); await ada('act walk:9,1.5 --wait'); await ada('set-down @chair in_front_of @table'); })(),
    (async () => { await bo('act walk:11,-0.6 --wait'); await bo('set-down @bowl on @table'); })());
  await crew('8,-2.5');
  await stand('the room as made');

  part = 'a thing too heavy for one';
  await ada('act pick_up:@crates --wait'); await ada('act push:@crates --wait'); await ada('act push:@bench --wait');
  await both(ada('carry grip @bench front --wait'), bo('carry grip @bench back --wait'));
  ids.crew = (await ada('carry offer @bo --wait')).crew;
  if (ids.crew) { await bo('carry accept Ada --wait'); await ada('carry lift @crew @bench --wait'); await both(ada('carry leave @crew --wait'), bo('carry leave @crew --wait')); }
  delete ids.crew;

  part = 'a thing in use';
  await bo('act sit:@chair --wait');
  await ada('act pick_up:@chair --wait'); await ada('act push:@chair --wait');

  part = 'from far away, in front of a sitter';
  await ada('act pick_up:@lamp --wait'); await ada('act walk:-5,-3 --wait');
  await stand('Ada holds the lamp far off'); await ada('set-down @lamp in_front_of @chair'); await stand('the lamp set down from there');
  await bo('act rise --wait');

  part = 'a thing in a hand, a lift with full hands';
  await bo('act pick_up:@bowl --wait'); await ada('act pick_up:@bowl --wait');
  await ada('act pick_up:@chair --wait');
  await both(ada('carry grip @crates front --wait'), bo('carry grip @crates back --wait'));
  ids.crew = (await ada('carry offer @bo --wait')).crew;
  await ada('carry lift @crew @crates --wait');
  await bo('carry accept Ada --wait'); await ada('carry lift @crew @crates --wait'); await stand('lifted, the chair in Ada\'s hands');
  await ada('carry set-down @crew --wait'); await both(ada('carry leave @crew --wait'), bo('carry leave @crew --wait'));
  delete ids.crew;

  part = 'where somebody stands';
  await both(bo('act walk:5,6 --wait'), ada('act walk:5,5.2 --wait'));
  await stand('before'); await ada('set-down @chair here'); await stand('a chair put where Bo stands');

  part = 'shutting somebody in';
  await both(bo(`act walk:${POCKET.inside} --wait`), ada('act pick_up:@chair --wait'));
  await ada('act walk:0,10.5 --wait'); await ada('set-down @chair here'); await bo('events'); await stand('the pocket');
  await bo('act walk:4,9 --wait');

  part = 'from nothing, and back';
  await ada('place eden:chair --at 5,5'); await ada('remove @chair'); await ada('undo');

  part = 'take the room away';
  await both((async () => {
    await ada('act walk:-10,-4.8 --wait'); await ada('set-down @chair here');
    await ada('act push:@table --wait'); await ada('act walk:-10,-0.8 --wait'); await ada('set-down @table here');
  })(), (async () => {
    await bo('act pick_up:@lamp --wait'); await bo('act walk:-8,-6.8 --wait'); await bo('set-down @lamp here');
    await bo('act walk:-8,-4.8 --wait'); await bo('set-down @bowl here');
  })());
  await crew('-10,5');
  await stand('the room taken away');

  part = 'who did it';
  for (const k of ['chair', 'lamp', 'bowl', 'table', 'crates']) await bo(`history --thing @${k}`);
  await ada('history --thing @chair');
}

/** Two residents lift each thing of CARRIED by its ends, carry it along its lane and set it down. */
async function carry() {
  const [a, b] = await both(...['ada', 'bo'].map((l) => pairSeat({ world, dir: join(dir, 'seats'), label: l, owner: `p-${l}`, name: l[0].toUpperCase() + l.slice(1) })));
  await meet([a, b]);
  const ada = hand(a, 'ada'), bo = hand(b, 'bo'), short = [];
  for (const { is, at } of CARRIED) {
    part = `the ${is}`;
    const from = (await stand('before'))[is].at, refused = () => rows.filter((r) => r.part === part && r.outcome.startsWith('refused'));
    const home = viewer.nodes.get(pageKey(ids[is])).parent;
    await both(ada(`carry grip @${is} front --wait`), bo(`carry grip @${is} back --wait`));
    const take = filmed && is === CARRIED[0].is ? await film(at) : null;
    ids.crew = (await ada('carry offer @bo --wait')).crew;
    // Bo's own copy must have the offer before Bo answers it: a seat decides from what it has been told
    for (let i = 0; i < 25 && !JSON.stringify(await b.cli('look')).includes(ids.crew); i++) await sleep(200);
    await bo('carry accept Ada --wait');
    await ada(`carry lift @crew @${is} --wait`);
    await stand('lifted');
    await ada(`carry to @crew ${at[0] + 8},${at[1]} --wait`);
    await ada('carry set-down @crew --wait');
    const ms = landed(is, home, Date.now()); ms.catch(() => {});
    await both(ada('carry leave @crew --wait'), bo('carry leave @crew --wait'));
    const late = await ms;
    rows.push({ part, who: 'page', command: 'on the ground in the stream, ms after the set-down was answered', outcome: `${late}` });
    delete ids.crew;
    const to = (await stand('after'))[is], moved = Math.hypot(to.at[0] - from[0], to.at[2] - from[2]);
    console.error(`${is}: ${moved.toFixed(2)} m, ${refused().length} refused, at rest ${to.at[1]} m up, on the ground in the stream ${late} ms after the set-down's answer`);
    if (take) console.error(JSON.stringify(await take.stop()));
    if (refused().length || moved < 5 || to.at[1] !== from[1]) short.push(`${is}: ${moved.toFixed(2)} m, ${refused().map((r) => r.outcome).join(', ') || 'no refusal'}`);
  }
  if (short.length) throw new Error(`not carried 5 m and set down: ${short.join('; ')}`);
}

/** The page's own picture of the lane, from the lift to the set-down, from one fixed place beside it. */
async function film([x, z]) {
  const { capture } = await import('../../launch-video/capture.mjs'), { cameraShot } = await import('../../launch-video/scene.mjs');
  const shot = cameraShot({ fixed: { position: [x + 4, 2.2, z + 7.5], target: [x + 4, 0.8, z], fov: 50 } }, 90, 16 / 9);
  let end = null, take = null; const until = new Promise((r) => { end = r; });
  await new Promise((play, no) => { take = capture({ url: page.page, out: join(dir, 'bench.mp4'), seconds: 90, size: '1920x1080', hour: '12:00', shot, fps: 30, mbps: 12, until, log: console.error, onPlay: play }); take.catch(no); });
  return { stop: async () => { await sleep(1500); end(); return take; } };
}

async function creator() {
  const [god, s] = await both(pairCreator({ world, worldDir: world.dir, dir }), pairSeat({ world, dir: join(dir, 'seats'), label: 'ada', owner: 'p-ada', name: 'Ada' }), registerCreator(world));
  await meet([s]);
  for (let i = 0; i < 240 && !((await god('describe')).nodes ?? []).length; i++) await sleep(250);
  const ada = hand(s, 'ada'), make = (...words) => step('god', god, words), at = Object.fromEntries(LAYOUT.map((l) => [l.what, l.at]));
  const ground = `${ids.table.replace(/-\d+$/, '')}-1`; ids.ground = ground;
  const to = (k) => `${at[k][0]},0,${at[k][1]}`;
  const seen = async () => { await ada('look'); await ada('events --since 0'); };
  // sent again when the world changed while it was checked; both are kept in the record
  const undo = async () => { const a = await make('undo'); return a.code === 'edit.stale' ? make('undo') : a; };
  // an edit tried only to see its answer is undone when it was taken
  const tried = async (...words) => { const a = await make(...words); if (a.ok) { await stand(words.slice(0, 2).join(' ')); await undo(); } return a; };
  const ops = (list) => ['batch', JSON.stringify(list)];

  part = 'make the room';
  // one edit, all or none: edits sent at the same time are refused `edit.stale` but for the first
  await make(...ops(['table', 'chair', 'lamp', 'crates'].map((k) => ({ op: 'move', node: ids[k], at: [at[k][0], 0, at[k][1]] }))));
  await make('move', '@bowl', '--in', '@table', '--at', '0,0.73,0').then((a) => { const now = a.moved?.now ?? a.moved?.[0]?.now; if (now) ids.bowl = now; });
  await stand('the room as made'); await seen();

  part = 'from nothing';
  const kinds = { table: 'eden:table', chair: 'eden:chair', lamp: 'eden:floor_lamp', crates: 'mars:pallet_crates' };
  await make(...ops(LAYOUT.filter((l) => l.at).map((l, i) => ({ op: 'place', name: i + 1, kind: kinds[l.what], in: ground, at: [l.at[0] - 4, 0, l.at[1] + 8], title: `new ${l.what}` }))));
  await make('undo'); await make('redo'); await make('undo');

  part = 'a thing too heavy for one';
  await tried('move', '@bench', '--at', '14,0,3');

  part = 'on top of another thing';
  await tried('move', '@lamp', '--at', to('crates'));

  part = 'where somebody stands';
  await ada('act walk:5,6 --wait'); await tried('move', '@lamp', '--at', '5,0,6');
  await make('move', '@lamp', '--at', '5,0,6', '--when-clear'); await ada('act walk:5,3 --wait'); 
  for (const until = Date.now() + 20_000; Date.now() < until && !(await god('held', '--done')).done?.length;) await sleep(250);
  await make('held', '--done'); await stand('the held edit'); await undo();

  part = 'a thing in use';
  await ada('act sit:@chair --wait'); await stand('Ada sits');
  await tried('move', '@chair', '--at', '10,0,2.4'); await tried('remove', '@chair'); await tried('move', '@table', '--at', '10,0,-0.4');
  await tried('move', '@lamp', '--at', '10,0,1.2');
  await ada('act rise --wait');

  part = 'a thing in a hand';
  await ada('act pick_up:@bowl --wait');
  await tried('move', '@bowl', '--at', '1,0,1'); await tried('move', '@bowl', '--in', '@ground', '--at', '9,0,3'); await tried('remove', '@bowl');
  await stand('the bowl afterwards'); await ada('look');

  part = 'shutting somebody in';
  await ada(`act walk:${POCKET.inside} --wait`);
  const mouth = `${POCKET.mouth[0]},0,${POCKET.mouth[1]}`;
  await tried('move', '@chair', '--at', mouth); await tried('move', '@table', '--at', mouth);
  await ada('act walk:4,9 --wait'); await ada('set-down @bowl here');

  part = 'undo after a resident moved it';
  await make('move', '@chair', '--at', '10,0,2'); await ada('act pick_up:@chair --wait'); await make('undo');
  await ada('act walk:6,3 --wait'); await ada('set-down @chair here'); await make('undo'); await stand('the chair the resident moved');

  part = 'take the room away';
  await both(ada('wait 6'), make(...ops(['table', 'chair', 'lamp', 'crates'].map((k) => ({ op: 'remove', node: ids[k] })))));
  await stand('taken away'); await seen();
  await both(ada('wait 6'), make('undo')); await stand('brought back'); await ada('look');

  part = 'who did it';
  for (const k of ['chair', 'lamp', 'table', 'crates', 'bowl']) { await ada(`history --thing @${k}`); await make('history', '--thing', `@${k}`); }
  await make('trace', '60');
}

/** The steps as a table: what was asked, by whom, how long it took and the world's own words. */
function table() {
  const cell = (t) => String(t).replace(/\|/g, '/').replace(/\s+/g, ' '), out = [];
  for (const p of [...new Set(rows.map((r) => r.part))]) {
    out.push(`\n### ${p}\n`, '| who | command | s | answer |', '|---|---|---|---|');
    for (const r of rows.filter((x) => x.part === p)) out.push(`| ${r.who} | ${cell(r.command)} | ${r.ms === undefined ? '' : (r.ms / 1000).toFixed(1)} | ${cell(r.where ? JSON.stringify(r.where) : `${r.outcome}${r.words ? `: ${r.words}` : ''}`)} |`);
  }
  return out.join('\n');
}

let failed = null;
try { await ({ residents, creator, carry })[side](); } catch (e) { failed = e; console.error(e); }
writeFileSync(join(dir, 'record.json'), JSON.stringify({ side, page: 'local', layout: LAYOUT, rows }, null, 1));
writeFileSync(join(dir, 'record.md'), `${table()}\n`);
closeViewers();
await run.stop();
console.error(`${rows.length} rows in ${join(dir, 'record.md')}`);
process.exit(failed ? 1 : 0);
