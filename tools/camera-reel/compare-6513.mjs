// #6513 (the owner's look; not for merge): the same two minutes of a busy Eden filmed at once by three Broadcast pages,
// A (today's director), B (`?director-cmp=B`) and C (`?director-cmp=C`), each scored with the #6505 yardstick.
// Eden with every showcase plan (activities/measure.mjs startEden), fake minds, 22 Souls: a dance in the dance hall,
// a shared meal, a crew carrying a rack frame, a balloon ride, a dance offered on the open ground, two talks and
// walkers. Events are begun on a clock; an event whose first command is refused is left out of the score.
//
//   node tools/camera-reel/compare-6513.mjs --out <folder> [--gpu <name>] [--length 120]
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { startEden } from '../playtest/activities/measure.mjs';
import { pairSeat } from '../playtest/arena/new-engine/seat.mjs';
import { openTake } from './take.mjs';
import { scoreRundown, printRundown } from './score.mjs';
import { variantUrl } from './reel.mjs';

const arg = (k, d = null) => { const i = process.argv.indexOf(`--${k}`); return i > 0 ? process.argv[i + 1] : d; };
const out = arg('out'), gpu = arg('gpu'), L = Number(arg('length', '120'));
if (!out) throw Error('usage: compare-6513.mjs --out <folder>');
mkdirSync(out, { recursive: true });
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const log = (s) => console.error(`cmp: ${new Date().toISOString().slice(11, 19)} ${s}`);
const VARIANTS = [{ name: 'A', query: '' }, { name: 'B', query: 'director-cmp=B' }, { name: 'C', query: 'director-cmp=C' }];
const LABELS = ['dj', 'hb', 'hc', 'hd', 'he', 'cook', 'mb', 'mc', 'md', 'cf', 'cb', 'rider', 'oa', 'ob', 'oc', 'ta', 'tb', 'ua', 'ub', 'wa', 'wb', 'wc'];
const OPEN = [6, 3];

const eden = await startEden({ dir: join(out, 'eden'), n: 0, dress: false, log });
const seats = {}, bodies = {};
const ok = (a) => a && a.ok !== false && !(a.receipt?.answers ?? []).some((x) => x.answer === 'refused');
const record = { commands: [] };
const cli = async (who, ...w) => { const a = await seats[who].cli(...w.map(String)); record.commands.push({ at: Date.now(), who, words: w, ok: ok(a), code: a?.code ?? a?.reason ?? null }); return a; };
try {
  for (const label of LABELS) {
    seats[label] = await pairSeat({ world: eden.world.world, dir: join(out, 'seats'), label });
    bodies[label] = (await seats[label].join()).body;
    log(`seat ${label}: ${bodies[label]}`);
  }
  const find = async (words, kind, name = null) => ((await cli('dj', 'find', ...words.split(' '), '--limit', '50')).found ?? []).find((f) => (!kind || f.kind === kind) && (!name || f.name === name))?.id ?? null;
  const hall = await find('dance floor', 'eden:dance_hall'), meal = await find('shared meal table', 'eden:shared_meal');
  const balloon = await find('balloon', null, 'eden-balloon');
  const frame = ((await cli('cf', 'find', 'rack', 'frame', '1')).found ?? []).find((f) => f.kind === 'mars:rack_upright')?.id;
  const bay = ((await cli('cf', 'find', 'rack', 'bay')).found ?? []).find((f) => f.kind === 'mars:rack_bay')?.id;
  log(`things: hall ${hall} meal ${meal} balloon ${balloon} frame ${frame} bay ${bay}`);
  // setup: everyone to a mark (the open ground, the walkers' starts), in parallel
  await Promise.all([
    ...['oa', 'ob', 'oc', 'cf', 'cb'].map((s, k) => cli(s, 'act', `walk:${OPEN[0] - 4 + 2 * k},${OPEN[1]}`, '--wait')),
    ...['ta', 'tb'].map((s, k) => cli(s, 'act', `walk:${12 + k},${-6}`, '--wait')),
    ...['ua', 'ub'].map((s, k) => cli(s, 'act', `walk:${-10 + k},${8}`, '--wait')),
    ...['wa', 'wb', 'wc'].map((s, k) => cli(s, 'act', `walk:${-20 + 4 * k},${-14}`, '--wait')),
  ]);
  await cli('ta', 'converse', 'start', bodies.tb, 'Hello.');
  // the pages
  const takes = VARIANTS.map((v) => {
    const url = variantUrl(eden.world.page, { query: [v.query, 'hour=12:00', 'camera-log=1'].filter(Boolean).join('&') });
    return { v, ...openTake({ url, name: v.name, dir: out, viewport: 'desktop', gpu }) };
  });
  await Promise.all(takes.map((t) => t.ready));
  log('recording');
  const startMs = Date.now(), at = (s) => sleep(Math.max(0, startMs + s * 1000 - Date.now()));
  const staged = {};
  const begin = async (name, fn) => { try { staged[name] = await fn(); } catch (e) { staged[name] = false; log(`${name}: ${e.message}`); } log(`${name}: ${staged[name] ? 'staged' : 'NOT staged'}`); };
  const wait = (who) => cli(who, 'wait', '5').catch(() => null);
  const conv = async (who) => { for (let i = 0; i < 4; i++) { const id = ((await wait(who))?.events ?? []).find((e) => /conversation/.test(JSON.stringify(e)))?.conversation; if (id) return id; } return null; };
  const plan = [
    [0, 'meal', async () => { const a = await cli('cook', 'join', meal, 'cook'); await Promise.all(['mb', 'mc', 'md'].map((s) => cli(s, 'join', meal))); return ok(a); }],
    [6, 'ride', async () => ok(await cli('rider', 'act', `ride:${balloon}`))],
    [15, 'dance', async () => { const a = await cli('dj', 'join', hall, 'dj'); await Promise.all(['hb', 'hc', 'hd', 'he'].map(async (s) => { await cli(s, 'join', hall); await cli(s, 'act', 'dance'); })); return ok(a); }],
    [30, 'talk', async () => { const id = await conv('tb'); if (!id) return false; await cli('tb', 'converse', 'accept', id); await cli('ta', 'converse', 'say', id, 'The hall is full today.'); return true; }],
    [40, 'carry', async () => {
      const o = await cli('cf', 'carry', 'open', frame, '--to', bay, 'upright_a');
      let line = null;
      for (let t = Date.now() + 20_000; !line && Date.now() < t; await sleep(1000)) line = ((await cli('cb', 'look')).to_join ?? []).find((l) => /carry crew/.test(l)) ?? null;
      const cmd = /`(join [^`]+)`/.exec(line ?? '')?.[1];
      if (cmd) await cli('cb', ...cmd.split(' '));
      return ok(o) && !!cmd;
    }],
    [60, 'offer', async () => { const a = await cli('oa', 'together', 'offer', 'dance-together', bodies.ob, bodies.oc); await sleep(3000); await Promise.all(['ob', 'oc'].map((s) => cli(s, 'together', 'accept', 'dance-together'))); return ok(a); }],
    [75, 'walk', async () => { await Promise.all(['wa', 'wb', 'wc'].map((s, k) => cli(s, 'act', `walk:${-20 + 4 * k},${20}`))); return true; }],
    [85, 'talk2', async () => { const a = await cli('ua', 'converse', 'start', bodies.ub, 'Did you see the balloon?'); const id = await conv('ub'); if (id) await cli('ub', 'converse', 'accept', id); return ok(a) && !!id; }],
  ];
  const EVENTS = { meal: [1, ['cook', 'mb', 'mc', 'md']], ride: [2, ['rider']], dance: [1, ['dj', 'hb', 'hc', 'hd', 'he']], talk: [1, ['ta', 'tb']],
    carry: [1, ['cf', 'cb']], offer: [1, ['oa', 'ob', 'oc']], walk: [2, ['wa', 'wb', 'wc']], talk2: [1, ['ua', 'ub']] };
  const from = {};
  await Promise.all(plan.map(async ([s, name, fn]) => { await at(s); from[name] = (Date.now() - startMs) / 1000; await begin(name, fn); }));
  // the carry crew lifts and walks the frame toward its bay while there is time
  await at(L);
  for (const t of takes) t.meta = await t.stop({ startMs }).catch((e) => ({ error: String(e?.message ?? e) }));
  const scene = { id: 'compare-6513', length_s: L, souls: LABELS,
    events: Object.entries(EVENTS).filter(([n]) => staged[n]).map(([name, [tier, souls]]) => ({ name, tier, souls, from: Math.round(from[name] ?? 0), to: L })) };
  const rec = { startMs, bodies_by_seat: bodies, staged };
  writeFileSync(join(out, 'scene.json'), JSON.stringify({ ...scene, record: rec, commands: record.commands }, null, 1));
  const cards = {};
  for (const t of takes) {
    try { cards[t.v.name] = scoreRundown(JSON.parse((await import('node:fs')).readFileSync(join(out, `${t.v.name}.rundown.json`), 'utf8')), scene, rec); } catch (e) { log(`score ${t.v.name}: ${e.message}`); }
  }
  writeFileSync(join(out, 'cards.json'), JSON.stringify(cards, null, 1));
  const table = printRundown(cards);
  writeFileSync(join(out, 'table.md'), String(table ?? ''));
  log(`done; staged ${JSON.stringify(staged)}`);
} finally {
  await Promise.allSettled(Object.values(seats).map((s) => s.stop()));
  await eden.stop();
}
