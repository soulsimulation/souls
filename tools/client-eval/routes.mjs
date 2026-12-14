#!/usr/bin/env node
// What a Soul reads about another Soul, checked a second way (#8125, scorecard row S8 on #8122). On a local world of a
// template (fake minds), eight Souls paired through the pinned client move, sit, take and set down things, and join
// and leave activities, each by scripted commands (no model). Every `--every` seconds they stop starting acts; those
// standing still within another `--every` seconds are read: for each such Soul X, a third Soul O (the next one, also
// still) reads X the ways an agent can:
//
//   own     X's own `look`: its place, `seat`, `holding`, and the Souls near it
//   find    O's `find <X's name>`: X's `parent`, `doing` ("sitting on …", "holding …"), `in`, `metres`
//   inspect O's `inspect <the seat or thing>` for each seat and held thing any route names: who is in its parts, its `parent`
//   look    O's own `look`: `souls_near` "X (d m)"
//
// and each fact that two routes both state is compared:
//
//   seat      own vs find, own vs inspect   the seat X is in (or none)
//   holding   own vs find, own vs inspect   the things X holds (by name with find, by the holder's id with inspect)
//   name      own vs inspect                what a held thing is called
//   place     own vs find                   X's own room or named place is among those `find` puts it in
//   metres    find vs look                  O's distance to X, by O's find and by O's look (rounding allowed)
//   between   look vs own                   O's distance to X by O's look, and X's to O by X's look
//
// A fact the routes disagree on is read again after the oldest copy's stated `age` (and a second more). One that
// still disagrees is a defect (`lasting`); one that agrees then was a copy catching up (`settled`). The share that
// agrees is S8.
//
//   node tools/client-eval/routes.mjs run --dir .local/<fresh> [--template worlds/templates/eden-2026.json]
//     [--seats 8] [--minutes 10] [--every 10] [--out <table.json>] [--md <table.md>]
//
// The engine comes from the shared build (v2/tools/dev/engine-build.mjs, or V2_BIN and V2_REPLICA_PKG); everything is
// on loopback under --dir. `--out` keeps the world's own thing ids and Soul names only; run tools/proof/publication.mjs
// on it before it leaves the machine.
import { execFileSync } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { front, heldIds, pairSeat, TEMPLATE } from './every-act.mjs';

const NAMES = ['Ada', 'Bea', 'Cal', 'Dot', 'Eli', 'Fay', 'Gus', 'Hal', 'Ivy', 'Jo'];
const ID = /[0-9a-f]{32}-\d+/;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** `souls_near` lines ("Bea (0.7 m)") → Map name → metres. */
export function nearOf(look) {
  const m = new Map();
  for (const line of look?.souls_near ?? []) {
    const g = /^(.+?) \((\d+(?:\.\d+)?) m\b/.exec(String(line));
    if (g) m.set(g[1], Number(g[2]));
  }
  return m;
}

/** Two distances agree when they differ by at most the rounding the routes print with (0.6 m, or a tenth). */
export const sameMetres = (a, b) => Math.abs(a - b) <= Math.max(0.6, 0.1 * Math.max(a, b));

/** The Soul's own body among `find`'s rows: kind `souls:body`, its exact name. */
export const bodyRow = (found, name) => (found?.found ?? []).find((r) => r?.kind === 'souls:body' && r.name === name) ?? null;

/** What `find`'s row says X sits on and holds, from its `doing` and `parent`. → {seat: id|null, seatName, holding: [names]} */
export function findSays(row) {
  const doing = String(row?.doing ?? '');
  const sat = /\bsitting on ([^,;]+?)(?:,|;| and holding|$)/.exec(doing);
  const held = /\bholding (.+)$/.exec(doing);
  return {
    seat: sat ? row.parent ?? null : null,
    seatName: sat ? sat[1].trim() : null,
    holding: held ? held[1].split(/,\s*| and /).map((s) => s.trim()).filter(Boolean).sort() : [],
  };
}

/** Who `inspect`'s answer puts in the thing's parts: names. */
export function inspectOccupants(a) {
  const by = (a?.parts ?? []).map((p) => p?.by).filter(Boolean);
  const rows = (a?.related?.parts?.rows ?? []).filter((r) => r?.scale === 'soul').map((r) => r.name);
  return [...new Set([...by, ...rows])].sort();
}

const sorted = (xs) => [...xs].sort();
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/**
 * The facts two routes both state about Soul `name`, from one reading `r`:
 *   {own: X's look, found: O's find X, obs: O's look, observer: O's name, inspected: {id: inspect answer}}
 * → [{fact, routes, agree, said: [a, b], age}]
 */
export function compare(name, r) {
  const out = [];
  const row = bodyRow(r.found, name);
  const age = Math.max(Number(r.own?.age ?? 0), Number(r.found?.age ?? 0), Number(r.obs?.age ?? 0),
    ...Object.values(r.inspected ?? {}).map((a) => Number(a?.age ?? 0)));
  const push = (fact, routes, a, b, agree = same(a, b)) => out.push({ fact, routes, agree, said: [a, b], age });
  if (!row) { push('found', 'find', name, null, false); return out; }
  const says = findSays(row);
  const ownSeat = r.own?.seat?.id ?? null;
  push('seat', 'own~find', ownSeat, says.seat);
  for (const id of new Set([ownSeat, says.seat].filter(Boolean))) {
    const a = r.inspected?.[id];
    if (!a || a.ok === false) { push('seat', 'own~inspect', id === ownSeat ? name : null, a?.code ?? 'no answer', false); continue; }
    push('seat', 'own~inspect', id === ownSeat ? name : null, inspectOccupants(a).includes(name) ? name : null);
  }
  const ownHeld = Array.isArray(r.own?.holding) ? r.own.holding : [];
  push('holding', 'own~find', sorted(ownHeld.map((h) => h.name)), says.holding);
  const heldNames = new Map(ownHeld.map((h) => [h.id, h.name]));
  for (const id of heldIds(ownHeld)) {
    const a = r.inspected?.[id];
    if (!a || a.ok === false) { push('holding', 'own~inspect', row.id, a?.code ?? 'no answer', false); continue; }
    push('holding', 'own~inspect', row.id, a.parent ?? null);
    push('name', 'own~inspect', heldNames.get(id) ?? null, a.name ?? null);
  }
  // `look` gives the room and the named place by outline; `find` the first three that hold the body (a seat, a room, a
  // building). They agree when `find` names either.
  const where = [r.own?.room?.name, r.own?.place?.name].filter(Boolean);
  if (where.length) {
    const ins = String(row.in ?? '').split(/,\s*/), hit = where.find((w) => ins.includes(w));
    push('place', 'own~find', where.join(' / '), hit ? where.join(' / ') : row.in ?? null);
  }
  const looked = nearOf(r.obs).get(name);
  if (looked != null && row.metres != null) push('metres', 'find~look', Number(row.metres), looked, sameMetres(Number(row.metres), looked));
  const back = nearOf(r.own).get(r.observer);
  if (looked != null && back != null) push('between', 'look~own', looked, back, sameMetres(looked, back));
  return out;
}

/** One reading of Soul `x` by observer `o`: the commands, then the inspects any route's seat or held thing asks for. */
export async function read(x, o) {
  const [own, found, obs] = await Promise.all([x.cli('look'), o.cli('find', x.name), o.cli('look')]);
  const row = bodyRow(found, x.name);
  const ids = new Set([own?.seat?.id, findSays(row).seat, ...heldIds(own?.holding)].filter(Boolean));
  const inspected = {};
  for (const id of ids) inspected[id] = await o.cli('inspect', id);
  return { own, found, obs, observer: o.name, inspected };
}

/** Counts per fact and route pair, the share agreeing first time and after the age's second read, the lasting ones. */
export function summary(rows) {
  const by = {};
  for (const r of rows) {
    const k = `${r.fact} ${r.routes}`;
    const b = (by[k] ??= { facts: 0, agree: 0, settled: 0, lasting: 0 });
    b.facts++;
    if (r.agree) b.agree++; else if (r.lasting) b.lasting++; else b.settled++;
  }
  const facts = rows.length, agree = rows.filter((r) => r.agree).length, lasting = rows.filter((r) => !r.agree && r.lasting).length;
  const pct = (n) => (facts ? Math.round((1000 * n) / facts) / 10 : null);
  return { facts, agree, agreePct: pct(agree), settled: facts - agree - lasting, lasting, agreeAfterAgePct: pct(facts - lasting), by };
}

export function markdown(rows, s = summary(rows)) {
  const lines = [`| fact | routes | facts | agree | settled within the copy's age | lasting (defect) |`, '|---|---|---|---|---|---|'];
  for (const [k, b] of Object.entries(s.by).sort()) {
    const [fact, routes] = k.split(' ');
    lines.push(`| ${fact} | ${routes} | ${b.facts} | ${b.agree} | ${b.settled} | ${b.lasting} |`);
  }
  lines.push(`| **all** | | **${s.facts}** | **${s.agree} (${s.agreePct} %)** | ${s.settled} | **${s.lasting}** |`);
  const ex = new Map();
  for (const r of rows.filter((r) => !r.agree && r.lasting)) { const k = `${r.fact} ${r.routes}`; if (!ex.has(k)) ex.set(k, r); }
  if (ex.size) {
    lines.push('', 'A lasting disagreement of each sort, as first seen:', '');
    for (const [k, r] of ex) lines.push(`- ${k}, ${r.soul} read by ${r.observer}: ${JSON.stringify(r.said[0])} against ${JSON.stringify(r.said[1])} (the copies' age ${r.age} ms)`);
  }
  return lines.join('\n') + '\n';
}

/** What the Souls do between readings: a scripted cycle, each Soul starting at its own step. */
const STEPS = ['sit', 'take', 'rise', 'join', 'walk', 'leave', 'set-down', 'sit', 'rise'];

async function step(seat, what, places, k) {
  const pick = (xs) => xs[(k * 7 + seat.i * 3) % xs.length];
  const go = async (id) => seat.cli('act', `walk:${id}`, 'gait=run', '--wait');
  if (what === 'sit') { const b = pick(places.seats); await go(b); return seat.cli('act', `sit:${b}`, '--wait'); }
  if (what === 'take') { const t = pick(places.things); await go(t); return seat.cli('act', `take:${t}`, '--wait'); }
  if (what === 'walk') return go(pick([...places.seats, ...places.things]));
  const look = await seat.cli('look');
  if (what === 'rise') return /^standing/.test(String(look.doing ?? 'standing')) ? null : seat.cli('act', 'rise', '--wait');
  if (what === 'set-down') { for (const h of heldIds(look.holding)) await seat.cli('set-down', h, 'here'); return null; }
  if (what === 'leave') { for (const l of look.in ?? []) { const id = new RegExp(`leave (${ID.source})`).exec(String(l))?.[1]; if (id) await seat.cli('leave', id); } return null; }
  if (what === 'join') {
    const lines = (look.to_join ?? []).map(String).filter((l) => /You are not a member/.test(l));
    const cmd = [...String(lines[(k + seat.i) % Math.max(1, lines.length)] ?? '').matchAll(/`(join [^`]+)`/g)].map((m) => m[1]).at(-1);
    return cmd ? seat.cli(...cmd.split(/\s+/), '--wait') : null;
  }
  return null;
}

/** Things to sit on and to take, near the first Soul, as an agent would find them. */
async function placesFor(seat, log) {
  const ids = async (words, offer) => {
    const out = [];
    for (const r of ((await seat.cli('find', words)).found ?? []).slice(0, 8)) {
      const a = await seat.cli('inspect', r.id);
      if ((a.offers ?? []).some((o) => o.name === offer)) out.push(r.id);
    }
    return out;
  };
  const seats = [...await ids('bench', 'sit'), ...await ids('chair', 'sit')];
  const things = [...await ids('cup', 'take'), ...await ids('book', 'take'), ...await ids('apple', 'take')];
  log(`${seats.length} seats and ${things.length} things to take`);
  return { seats, things };
}

export async function run({ dir, template = TEMPLATE, seats: nSeats = 8, minutes = 10, every = 10, log = console.log, progress = null }) {
  const { startWorld, stopWorld } = await import('../playtest/arena/new-engine/world.mjs');
  const { served } = await import(pathToFileURL(join(REPO_ROOT, 'v2/client/pin.mjs')).href);
  dir = resolve(dir);
  mkdirSync(dir, { recursive: true });
  const t0 = Date.now();
  const clientDir = join(dir, 'client');
  await served({ out: clientDir });
  const env = {};
  if (!process.env.V2_BIN) {
    for (const line of execFileSync(process.execPath, [join(REPO_ROOT, 'v2/tools/dev/engine-build.mjs'), '--env'], { encoding: 'utf8' }).split('\n')) {
      const m = /^(V2_BIN|V2_REPLICA_PKG)=(.*)$/.exec(line.trim());
      if (m) env[m[1]] = m[2];
    }
  }
  const world = await startWorld({ template, dir: join(dir, 'world'), env });
  log(`world up in ${Math.round(world.bootMs / 1000)} s`);
  let door = null;
  const seats = [], rows = [];
  try {
    door = await front(clientDir, world.base);
    const site = `${door.url}/w/${world.world}/`;
    for (let i = 0; i < nSeats; i++) seats.push(Object.assign(await pairSeat({ client: join(clientDir, 'soul.mjs'), site, directory: world.directory, dir, name: NAMES[i] }), { i }));
    log(`${seats.length} Souls paired through the pinned client`);
    const places = await placesFor(seats[0], log);
    const until = Date.now() + minutes * 60_000;
    let hold = false, sample = 0;
    const idle = new Set();
    // Each Soul acts until the run ends, waiting (idle) while a reading is on.
    const loops = seats.map(async (s) => {
      for (let k = 0; Date.now() < until; k++) {
        while (hold && Date.now() < until) { idle.add(s.i); await sleep(200); }
        idle.delete(s.i);
        if (Date.now() >= until) break;
        try { await step(s, STEPS[(k + s.i) % STEPS.length], places, k); } catch (e) { log(`${s.name}: ${e?.message ?? e}`); }
        await sleep(1000);
      }
      idle.add(s.i);
    });
    const reader = (async () => {
      while (Date.now() < until) {
        await sleep(every * 1000);
        hold = true;
        // Souls still in an act after another `every` seconds (a long walk, a join walking to its place) sit this
        // reading out: a Soul is read only while it and its reader stand still.
        for (const t = Date.now() + every * 1000; idle.size < seats.length && Date.now() < t;) await sleep(200);
        const still = new Set(idle), n = ++sample, at = Math.round((Date.now() - t0) / 1000);
        const pairs = seats.map((x, i) => [x, seats[(i + 1) % seats.length]]).filter(([x, o]) => still.has(x.i) && still.has(o.i));
        await Promise.all(pairs.map(async ([x, o]) => {
          const facts = compare(x.name, await read(x, o));
          const off = facts.filter((f) => !f.agree);
          let again = [];
          if (off.length) {
            await sleep(Math.max(...off.map((f) => f.age)) + 1000);
            again = compare(x.name, await read(x, o));
          }
          for (const f of facts) {
            const r = { sample: n, at_s: at, soul: x.name, observer: o.name, ...f };
            if (!f.agree) {
              const later = again.find((g) => g.fact === f.fact && g.routes === f.routes);
              r.lasting = !later || !later.agree;
              r.later = later?.said ?? null;
            }
            rows.push(r);
            progress?.(r);
          }
        }));
        const s = summary(rows);
        log(`reading ${n} at ${at} s (${pairs.length} Souls still): ${s.facts} facts, ${s.agreePct} % agree, ${s.lasting} lasting`);
        hold = false;
      }
    })();
    await Promise.all([...loops, reader]);
    return { rows, summary: summary(rows), ms: Date.now() - t0, places };
  } finally {
    for (const s of seats) await s.cli('quit').catch(() => null);
    door?.close();
    await stopWorld(world);
  }
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  if (argv[0] === 'run' && opt('dir')) {
    const dir = resolve(opt('dir'));
    if (existsSync(join(dir, 'world'))) { console.error('--dir: use a fresh folder'); process.exit(2); }
    mkdirSync(dir, { recursive: true });
    const rowsFile = join(dir, 'rows.jsonl');
    const { rows, summary: s, ms } = await run({ dir, template: opt('template') ?? TEMPLATE, seats: Number(opt('seats') ?? 8),
      minutes: Number(opt('minutes') ?? 10), every: Number(opt('every') ?? 10), progress: (r) => appendFileSync(rowsFile, JSON.stringify(r) + '\n') });
    console.log(markdown(rows, s));
    console.log(`ran in ${Math.round(ms / 1000)} s`);
    const commit = execFileSync('git', ['rev-parse', '--short=12', 'HEAD'], { encoding: 'utf8' }).trim();
    const client = JSON.parse(readFileSync(join(REPO_ROOT, 'v2/client/release.json'), 'utf8')).version;
    if (opt('out')) writeFileSync(opt('out'), JSON.stringify({ schema: 'souls-routes/1', commit, date: new Date().toISOString().slice(0, 10), template: opt('template') ?? TEMPLATE, client, ran_s: Math.round(ms / 1000), summary: s, rows }, null, 2) + '\n');
    if (opt('md')) writeFileSync(opt('md'), markdown(rows, s));
    process.exit(s.lasting ? 1 : 0);
  } else {
    console.error('usage: routes.mjs run --dir .local/<fresh> [--template <t>] [--seats 8] [--minutes 10] [--every 10] [--out t.json] [--md t.md]');
    process.exit(2);
  }
}
