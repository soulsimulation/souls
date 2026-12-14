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
//   room      own vs find                   indoors: X's room is among the places `find` puts it in
//   place     own vs find                   outdoors: X's named place is among them
//   metres    find vs look                  O's distance to X, by O's find and by O's look (within their rounding)
//   between   look vs own                   O's distance to X by O's look, and X's to O by X's look
//
// Every route answers from a client's own copy of the world; none reads the world itself. What agrees is two clients'
// copies and the views each gives of them, read while the Souls stand still. A route that does not answer is a `read`
// row that disagrees. A fact the routes disagree on is read again after the oldest copy's stated `age` (and a second
// more); one that still disagrees is a defect (`lasting`), one that agrees then was a copy catching up (`settled`). A
// fact where both routes say nothing (no seat, empty hands) is listed but not counted. The share that agrees is S8.
// The run fails (exit 1) on a lasting disagreement not already filed; filed ones (`known`) are listed.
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

/** The step each route prints a distance to: `find`'s `metres` to the whole metre; `look`'s `souls_near` to the tenth
 *  under 10 m ("2 m" is 2.0, a tenth) and to the metre from 10 m. */
export const FIND_STEP = () => 1;
export const lookStep = (m) => (Number(m) < 10 ? 0.1 : 1);
/** Two printed distances agree when they differ by no more than their rounding: half of each one's step (and 5 cm
 *  for the motion of a body standing still). find `1` against look `0.7` passes (0.3 within 0.55); look `0.7`
 *  against look `1.3` does not (0.6 against 0.15); look `2` against look `2.3` does not (a tenth each: 0.15). */
export const sameMetres = (a, b, stepA = lookStep, stepB = lookStep) => Math.abs(a - b) <= (stepA(a) + stepB(b)) / 2 + 0.05;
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
const nothing = (v) => v == null || (Array.isArray(v) && !v.length);
/** An answer the client gave: `cli` never throws, it answers {ok: false, …} or {hang: true}. → null, or why not */
export const failed = (a) => (a?.hang ? 'hang' : !a || a.ok === false ? a?.code ?? 'no answer' : null);
/** An own `look` that is indoors: its room is a room, not the open ground. */
const indoors = (look) => !!look?.room?.name && !/ground$/.test(String(look.room.kind ?? ''));

/**
 * The facts two routes both state about Soul `name`, from one reading `r`:
 *   {own: X's look, found: O's find X, obs: O's look, observer: O's name, inspected: {id: inspect answer}}
 * → [{fact, routes, on, agree, empty, known, said: [a, b], age}]
 * `on` is the thing a fact is about (a seat's or a held thing's id), so a second read matches the same fact. `empty`:
 * both routes say nothing (no seat, empty hands); the share is counted without them. `known`: the disagreement is one
 * already filed (#8198: a held thing named by its title in its holder's `look`, by its row name in `find` and `inspect`;
 * #8203: a Soul standing in a room is `in` only its building by `find`).
 * A route that did not answer is a `read` row that disagrees, never a fact that agrees by saying nothing.
 */
export function compare(name, r) {
  const out = [];
  const age = Math.max(Number(r.own?.age ?? 0), Number(r.found?.age ?? 0), Number(r.obs?.age ?? 0),
    ...Object.values(r.inspected ?? {}).map((a) => Number(a?.age ?? 0)));
  const push = (fact, routes, a, b, { agree = same(a, b), on = null, known = null } = {}) =>
    out.push({ fact, routes, on, agree, ...(agree && nothing(a) && nothing(b) ? { empty: true } : {}), ...(!agree && known ? { known } : {}), said: [a, b], age });
  const down = [['own', r.own], ['find', r.found], ['look', r.obs]].filter(([, a]) => failed(a));
  for (const [route, a] of down) push('read', route, 'an answer', failed(a), { agree: false });
  if (down.length) return out;
  const row = bodyRow(r.found, name);
  if (!row) { push('found', 'find', name, null, { agree: false }); return out; }
  const says = findSays(row);
  const ownSeat = r.own.seat?.id ?? null;
  push('seat', 'own~find', ownSeat, says.seat);
  for (const id of new Set([ownSeat, says.seat].filter(Boolean))) {
    const a = r.inspected?.[id];
    if (failed(a)) { push('read', 'inspect', id, failed(a), { agree: false, on: id }); continue; }
    push('seat', 'own~inspect', id === ownSeat ? name : null, inspectOccupants(a).includes(name) ? name : null, { on: id });
  }
  const ownHeld = Array.isArray(r.own.holding) ? r.own.holding : [];
  const rowNames = [], retitled = [];
  for (const h of ownHeld) {
    const a = r.inspected?.[h.id];
    if (failed(a)) { push('read', 'inspect', h.id, failed(a), { agree: false, on: h.id }); continue; }
    rowNames.push(a.name);
    push('holding', 'own~inspect', row.id, a.parent ?? null, { on: h.id });
    // #8198: the holder's `look` names it by its title. Inspect gives no title; the world's words `look` quotes do
    // (`quoted.title`), so only a name that is that title is the filed difference
    const titled = h.name != null && h.name === h.quoted?.title && h.name !== a.name;
    push('name', 'own~inspect', h.name ?? null, a.name ?? null, { on: h.id, known: titled && a.parent === row.id ? '#8198' : null });
    if (titled) retitled.push(a.name); else retitled.push(h.name);
  }
  // find names held things by their row names: with each titled one put back to its row name, `look` agrees with find
  push('holding', 'own~find', sorted(ownHeld.map((h) => h.name)), says.holding,
    { known: rowNames.length === ownHeld.length && retitled.some((n, i) => n !== ownHeld[i].name) && same(sorted(retitled), says.holding) ? '#8198' : null });
  // `look` gives the room and the named place by outline; `find` the first three that hold the body (a seat, a room,
  // a building). Indoors the room is compared; outdoors the named place. (Indoors `look`'s place is the outdoor area
  // the building stands in, deeper than `find`'s three: no second route states it.)
  const ins = String(row.in ?? '').split(/,\s*/);
  // #8203: a body standing on a floor is `in` its building by `find`, never the room `look` puts it in. Filed only
  // when every name `find` gives is the seat or one of the room's own ancestors (what `look` says the room is in, and
  // its named place and what that is in): a different room is not it.
  const names = (v) => String(v ?? '').split(/,\s*/).filter(Boolean);
  const above = new Set([...names(r.own.room?.in), r.own.place?.name, ...names(r.own.place?.in), r.own.seat?.name].filter(Boolean));
  const building = ins.filter(Boolean).length > 0 && ins.filter(Boolean).every((n) => above.has(n));
  if (indoors(r.own)) push('room', 'own~find', r.own.room.name, ins.includes(r.own.room.name) ? r.own.room.name : row.in ?? null, { known: building ? '#8203' : null });
  else if (r.own.place?.name) push('place', 'own~find', r.own.place.name, ins.includes(r.own.place.name) ? r.own.place.name : row.in ?? null);
  const looked = nearOf(r.obs).get(name);
  if (looked != null && row.metres != null) push('metres', 'find~look', Number(row.metres), looked, { agree: sameMetres(Number(row.metres), looked, FIND_STEP, lookStep) });
  const back = nearOf(r.own).get(r.observer);
  if (looked != null && back != null) push('between', 'look~own', looked, back, { agree: sameMetres(looked, back) });
  return out;
}

/** One reading of Soul `x` by observer `o`: the commands, then the inspects any route's seat or held thing asks for. */
export async function read(x, o) {
  const [own, found, obs] = await Promise.all([x.cli('look'), o.cli('find', x.name), o.cli('look')]);
  const row = bodyRow(found, x.name);
  const ids = new Set([own?.seat?.id, findSays(row).seat, ...heldIds(own?.holding)].filter((id) => typeof id === 'string'));
  const inspected = {};
  for (const id of ids) inspected[id] = await o.cli('inspect', id);
  return { own, found, obs, observer: o.name, inspected };
}

/** Counts per fact and route pair, over the facts some route states (not `empty`): agreeing at once, settled after the
 *  copies' age, lasting; of the lasting, those already filed (`known`). */
export function summary(rows) {
  const by = {};
  const said = rows.filter((r) => !r.empty);
  for (const r of rows) {
    const b = (by[`${r.fact} ${r.routes}`] ??= { facts: 0, empty: 0, agree: 0, settled: 0, lasting: 0, known: 0 });
    if (r.empty) { b.empty++; continue; }
    b.facts++;
    if (r.agree) b.agree++; else if (!r.lasting) b.settled++; else { b.lasting++; if (r.known) b.known++; }
  }
  const facts = said.length, agree = said.filter((r) => r.agree).length;
  const lasting = said.filter((r) => !r.agree && r.lasting).length, known = said.filter((r) => !r.agree && r.lasting && r.known).length;
  const pct = (n) => (facts ? Math.round((1000 * n) / facts) / 10 : null);
  return { facts, empty: rows.length - facts, agree, agreePct: pct(agree), settled: facts - agree - lasting, agreeAfterAgePct: pct(facts - lasting),
    lasting, known, unknown: lasting - known, by };
}

export function markdown(rows, s = summary(rows)) {
  const lines = ['| fact | routes | stated | agree | settled within the copies\' age | lasting | of which filed | both said nothing (not counted) |', '|---|---|---|---|---|---|---|---|'];
  for (const [k, b] of Object.entries(s.by).sort()) {
    const [fact, routes] = k.split(' ');
    lines.push(`| ${fact} | ${routes} | ${b.facts} | ${b.agree} | ${b.settled} | ${b.lasting} | ${b.known} | ${b.empty} |`);
  }
  lines.push(`| **all** | | **${s.facts}** | **${s.agree} (${s.agreePct} %)** | ${s.settled} | **${s.lasting}** | ${s.known} | ${s.empty} |`);
  const ex = new Map();
  for (const r of rows.filter((r) => !r.agree && r.lasting)) { const k = `${r.fact} ${r.routes}${r.known ? ` (${r.known})` : ''}`; if (!ex.has(k)) ex.set(k, r); }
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
  if (!seats.length || !things.length) throw new Error(`the world offered ${seats.length} seats and ${things.length} things to take near the first Soul: nothing to read`);
  return { seats, things };
}

export async function run({ dir, template = TEMPLATE, seats: nSeats = 8, minutes = 10, every = 10, log = console.log, progress = null }) {
  const { startWorld, stopWorld } = await import('../playtest/arena/new-engine/world.mjs');
  const { served } = await import(pathToFileURL(join(REPO_ROOT, 'v2/client/pin.mjs')).href);
  dir = resolve(dir);
  mkdirSync(dir, { recursive: true });
  if (nSeats < 2 || nSeats > NAMES.length) throw new Error(`--seats: 2 to ${NAMES.length}`);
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
              const later = again.find((g) => g.fact === f.fact && g.routes === f.routes && g.on === f.on && (g.fact !== 'read' || g.said[0] === f.said[0]));
              r.lasting = !later || !later.agree;
              r.later = later?.said ?? null;
            }
            rows.push(r);
            progress?.(r);
          }
        }));
        const s = summary(rows);
        log(`reading ${n} at ${at} s (${pairs.length} Souls still): ${s.facts} facts stated, ${s.agreePct} % agree, ${s.lasting} lasting (${s.known} filed)`);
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
    const commit = execFileSync('git', ['rev-parse', '--short=12', 'HEAD'], { cwd: REPO_ROOT, encoding: 'utf8' }).trim();
    const client = JSON.parse(readFileSync(join(REPO_ROOT, 'v2/client/release.json'), 'utf8')).version;
    if (opt('out')) writeFileSync(opt('out'), JSON.stringify({ schema: 'souls-routes/1', commit, date: new Date().toISOString().slice(0, 10), template: opt('template') ?? TEMPLATE, client, ran_s: Math.round(ms / 1000), summary: s, rows }, null, 2) + '\n');
    if (opt('md')) writeFileSync(opt('md'), markdown(rows, s));
    // a disagreement already filed (#8198) is reported, not failed on: the run fails on a new one
    process.exit(s.unknown ? 1 : 0);
  } else {
    console.error('usage: routes.mjs run --dir .local/<fresh> [--template <t>] [--seats 8] [--minutes 10] [--every 10] [--out t.json] [--md t.md]');
    process.exit(2);
  }
}
