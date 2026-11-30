// #5662: `build <assembly>`, against a made-up world and a made-up clock: no daemon, no world, no mind. Each check is a
// function of the loop it checks, and is run again on wrong copies of the loop (one line changed, in memory), each of
// which it must catch. The last tests run the real command against a made-up daemon's socket, in a new folder under
// this checkout's `.local/` that is kept.

import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { mkdirSync, readFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { join, resolve } from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';
import * as policy from '../../../../tools/playtest/arena/new-engine/strangers-policy.mjs';
import { requestOf } from '../cli/souls.mjs';
import { request } from '../daemon/client.mjs';
import { atSocket, runtimeOf } from '../home/home.mjs';
import * as real from './build.mjs';

const { SETTINGS: S, buildRequest, heardAgent, newControl, onlyReads } = real;
const FILE = join(import.meta.dirname, 'build.mjs'), SOURCE = readFileSync(FILE, 'utf8');

/** The module with one text (there once) changed, in memory: its imports made absolute. */
async function wrong([from, to]) {
  assert.equal(SOURCE.split(from).length, 2, `the text to get wrong is there once: ${from}`);
  const text = SOURCE.replace(from, () => to).replace(/from '(\.\.?\/[^']+)'/g, (_, f) => `from '${pathToFileURL(resolve(import.meta.dirname, f)).href}'`);
  return import(`data:text/javascript;base64,${Buffer.from(text).toString('base64')}`);
}
/** A check that passes on the real loop and fails on each wrong copy. */
function checked(name, check, mistakes) {
  test(name, async () => {
    await check(real);
    for (const m of mistakes) await assert.rejects(async () => check(await wrong(m)), (e) => e.code === 'ERR_ASSERTION' && !/the text to get wrong/.test(e.message), `this mistake is not caught: ${m[0]} → ${m[1]}`);
  });
}

// --- A made-up world ------------------------------------------------------------------------------------------------
const id = (n) => `${'ab'.repeat(16)}-${n}`;
const SITE = id(1), GROUND = id(2);

/** A clock every loop shares: it moves to the next sleep's end once every loop is asleep. */
function clock() {
  const c = { t: 1_000_000, timers: [], going: false };
  const step = () => {
    c.timers.sort((a, b) => a.at - b.at);
    const next = c.timers.shift();
    if (!next) { c.going = false; return; }
    c.t = Math.max(c.t, next.at);
    next.ok();
    setImmediate(step);
  };
  c.now = () => c.t;
  c.sleep = (ms) => new Promise((ok) => { c.timers.push({ at: c.t + Math.max(ms, 1), ok }); if (!c.going) { c.going = true; setImmediate(step); } });
  return c;
}

/**
 * A world of one assembly. `places`: {name: {takes, hands, after, hold, braced}} (the places it waits on; how many must
 * hold it standing until the places in `braced` are filled); `parts`: each loose part's kind. A Soul's acts are
 * answered as the client's commands are; `rule(soul, words, req)` may answer one instead.
 */
function world({ places, parts, rule = () => undefined }) {
  const w = { ...clock(), log: [], crews: new Map(), filled: new Map(), next: 100, seq: 0, rule, seats: new Map(), down: () => false };
  const c = clock();
  Object.assign(w, { clock: c, now: c.now, sleep: c.sleep });
  w.parts = parts.map((kind, k) => ({ id: id(10 + k), kind, name: `${kind} ${k + 1}` }));
  const isFree = (p) => ![...w.filled.values()].includes(p.id) && ![...w.crews.values()].some((x) => x.load === p.id || x.held === p.id || x.on === p.id);
  const ready = (p) => (p.after ?? []).every((n) => w.filled.has(n));
  const braced = (p) => (p.braced ?? []).length > 0 && p.braced.every((n) => w.filled.has(n));
  const placeOn = (x) => [...w.filled].find(([, part]) => part === x.on)?.[0];
  const nameOf = (part) => w.parts.find((p) => p.id === part)?.name;
  w.crewOf = (body) => [...w.crews.values()].find((x) => x.with.includes(body)) ?? null;
  w.crew = (o) => { const x = { id: id(w.next++), on: GROUND, held: null, load: null, place: null, ...o }; w.crews.set(x.id, x); return x; };
  w.take = (crewId) => { const x = w.crews.get(crewId); x.held = x.load; };
  w.leave = (body) => { const x = w.crewOf(body); x.with = x.with.filter((b) => b !== body); if (!x.with.length) w.crews.delete(x.id); };
  const no = (code, more = {}) => ({ ok: false, code, ...more });
  const act = (seat, r) => {
    const mine = w.crewOf(seat.body);
    if (r.op === 'join') {
      const x = w.crews.get(r.activity);
      if (!x) return no('activity-missing');
      if (x.with.length >= places[x.place]?.hands) return no('carry-crew-full');
      x.with.push(seat.body);
      return { next: 'you are in it and do not lead it: hold `wait` until it is done' };
    }
    if (r.op === 'carry' && r.do === 'open') {
      const on = [...w.crews.values()].find((x) => x.load === r.load || x.place === r.slot);
      if (on) return no('carry-load-claimed', { next: `join it: \`join ${on.id}\`` });
      return { crew: w.crew({ load: r.load, place: r.slot, with: [seat.body] }).id, next: 'you lead it: hold `wait` until its hands have joined' };
    }
    if (r.op !== 'carry') return {};
    if (r.do === 'leave') {
      const p = places[placeOn(mine)];
      if (p?.hold && !braced(p) && mine.with.length <= p.hold) return no('support.holders', { detail: 'lay it down first (part:unseat), then leave' });
      w.leave(seat.body);
      return {};
    }
    if (r.do === 'set-down') { mine.held = null; mine.place = null; return {}; }
    if (r.kind === 'part' && (r.do === 'put' || r.do === 'raise')) {
      if (mine.with.length < places[r.slot].hands || !ready(places[r.slot])) return no('part.not-now');
      w.filled.set(r.slot, mine.load ?? mine.held);
      Object.assign(mine, { on: places[r.slot].hold ? (mine.load ?? mine.held) : GROUND, held: null, load: null, place: null });
      return { next: 'seated; you hold `wait`' };
    }
    return {};
  };
  const lineOf = ([name, p]) => {
    if (w.filled.has(name)) return `${name}: ${nameOf(w.filled.get(name))} (${w.filled.get(name)})`;
    const by = [...w.crews.values()].filter((x) => x.place === name).map((x) => `Ada's crew (${x.id})${x.held ? ` with ${nameOf(x.held)}` : ''}`);
    return `${name}: a ${p.takes}, ${p.hands} ${p.hands === 1 ? 'hand' : 'hands'}, ${ready(p) ? 'can be filled now' : `waits on ${p.after.join(', ')}`}${by.length ? `; being brought by ${by.join(', ')}` : ''}`;
  };
  const toJoin = (seat) => {
    const x = w.crewOf(seat.body);
    if (!x) return [];
    const at = placeOn(x), p = places[at];
    if (at) {
      const spare = x.with.length > p.hold, go = braced(p) || spare;
      return [`site (${SITE}): some filled: \`look ${SITE}\``, `you hold ${at} of site (${SITE}): ${braced(p) ? 'braced' : 'not braced'}: \`${go ? `carry leave ${x.id}` : `look ${SITE}`}\``];
    }
    if (!x.held && !x.place) return [`site (${SITE}) has the slot your crew (${x.id}) was for filled: let go: \`carry leave ${x.id}\``];
    if (!x.held && x.with[0] === seat.body && x.with.length >= places[x.place].hands) return [`your crew (${x.id}) has its hands: bring it to its place: \`part put ${x.id} ${SITE} ${x.place}\``];
    return [];
  };
  const reply = (seat, r) => {
    const x = w.crewOf(seat.body);
    if (r.op === 'pending') return { ok: true, mail: seat.mail, connected: true };
    if (r.op === 'events') return { ok: true, cursor: seat.events.length, events: r.since > seat.events.length ? [] : seat.events.slice(r.since) };
    if (r.op === 'status') return { ok: true, connected: !seat.offline, body: seat.body, ...(seat.replaced ? { replaced: { at: 'now' } } : {}) };
    if (r.op === 'receipt') return { ok: true, receipt: { sequence: seat.newest, verbs: ['x:y'], answers: [{ answer: 'receipt' }] } };
    if (r.op === 'join' && r.step !== 'take') return { ok: true, activity: r.activity };
    if (r.op === 'inspect') return { ok: true, kind: r.this === GROUND ? 'eden:ground@1' : 'x:part' };
    if (r.op === 'carry' && r.do === 'list') {
      return { ok: true, crews: [...w.crews.values()].map((c) => ({ id: c.id, on: c.on, load: c.load, started: true, holds: c.held ? [{ id: c.held, name: nameOf(c.held) }] : [], with: c.with.map((b) => ({ name: b === seat.body ? 'you' : b, role: 'front', body: b })) })) };
    }
    if (r.op === 'look' && r.this === undefined) return { ok: true, ...(x ? { in: x.silent ? [] : [`you are in carry with others (started); leave: carry leave ${x.id}`] } : seat.in ? { in: seat.in } : {}), to_join: [...(x?.says ?? []), ...toJoin(seat)] };
    if (r.op === 'look') {
      if (r.this !== SITE) return no('look.not-an-assembly', { detail: 'no such assembly' });
      const taken = new Set(), full = w.filled.size === Object.keys(places).length;
      const can = x ? [] : Object.entries(places).filter(([n, p]) => !w.filled.has(n) && ready(p) && ![...w.crews.values()].some((c) => c.place === n)).flatMap(([n, p]) => {
        const part = w.parts.find((q) => q.kind === p.takes && !taken.has(q.id) && (w.listsHeld || isFree(q)));
        if (!part) return [];
        taken.add(part.id);
        return [`${n} of site: a ${p.takes}, ${p.hands} hands, a loose one 4 m away (${part.id}): \`carry open ${part.id} --to ${SITE} ${n}\``];
      });
      return { ok: true, filled: `${w.filled.size} of ${Object.keys(places).length} places filled`, ...(full ? { status: 'built' } : {}), places: Object.entries(places).map(lineOf), ...(can.length ? { can_fill: can } : {}) };
    }
    // an act: logged with the words that made it
    const words = seat.words;
    w.log.push({ who: seat.soul, words, at: w.now(), agentAt: seat.control.paused ? 'paused' : null });
    assert.ok(w.log.length < 400, 'the loop does not act without end');
    seat.newest = ++w.seq;
    return { ok: true, sequence: seat.newest, ...(w.rule(seat, words, r) ?? act(seat, r)) };
  };
  /** A Soul here: what the loop is given for it. */
  w.seat = (soul, more = {}) => {
    const seat = { soul, body: id(w.next++), mail: 0, events: [], newest: ++w.seq, words: null, control: newControl(), told: [], asked: [], ...more };
    w.seats.set(soul, seat);
    seat.ask = async (r) => {
      seat.asked.push(r);
      if (seat.onAsk) await seat.onAsk(r);
      if (w.down(seat)) throw Object.assign(new Error('down'), { code: 'ECONNREFUSED' });
      return reply(seat, r);
    };
    return seat;
  };
  /** Runs a loop for that Soul to its end. */
  w.run = (mod, seat, minutes = 20, more = {}) => mod.buildLoop({
    assembly: SITE, minutes, soul: seat.soul, ask: seat.ask, control: seat.control, now: w.now, sleep: w.sleep, requestOf,
    tell: (v) => seat.told.push({ ...v, at: w.now() }),
    ...more,
  });
  w.said = (soul) => w.log.filter((x) => !soul || x.who === soul);
  return w;
}
/** The words a request came from, for the log (`perform` is given the request alone). */
const wordsOfReq = (r) => [r.op === 'carry' ? (r.kind === 'part' ? 'part' : 'carry') : r.op, r.do, r.crew ?? r.activity ?? r.load ?? r.thing, r.part ?? (r.into && `${r.into} ${r.slot}`) ?? r.where, ...(r.acts ?? [])].filter(Boolean).join(' ');
const acts = (w, soul) => w.said(soul).map((x) => x.words);
/** A command done at once, its words kept. A typed `join` is a plan, then the take that acts (`joinSteps`). */
const does = (seat) => async ({ req }, ask) => {
  seat.words = wordsOfReq(req);
  if (req.op !== 'join') return ask(req);
  await ask({ ...req, step: 'plan' });
  return ask({ ...req, step: 'take' });
};
const go = (w, mod, seat, minutes, more = {}) => w.run(mod, seat, minutes, { perform: does(seat), ...more });
const count = (list, re) => list.filter((x) => re.test(x)).length;

// Three plans: one with held parts that others brace and no sheets, one of other things altogether, and one place.
const HELD = {
  places: { a1: { takes: 'post', hands: 2, hold: 1, braced: ['c1', 'c2'] }, b1: { takes: 'post', hands: 2, hold: 1, braced: ['c1', 'c2'] }, c1: { takes: 'rail', hands: 2, after: ['a1', 'b1'] }, c2: { takes: 'rail', hands: 2, after: ['a1', 'b1'] } },
  parts: ['post', 'post', 'rail', 'rail'],
};
const TENT = { places: { mast: { takes: 'mast', hands: 3 }, cloth: { takes: 'cloth', hands: 2, after: ['mast'] }, rug: { takes: 'rug', hands: 2, after: ['cloth'] }, lamp: { takes: 'lamp', hands: 2, after: ['cloth'] } }, parts: ['mast', 'rug', 'cloth', 'lamp'] };
const ONE = { places: { top: { takes: 'lid', hands: 2 } }, parts: ['lid'] };
const TWO = { places: { top: { takes: 'lid', hands: 2 }, side: { takes: 'door', hands: 2 } }, parts: ['lid', 'door'] };

// --- What it does --------------------------------------------------------------------------------------------------
checked('several loops build a plan with parts that must be held, let go one at a time, and end free (no sheets in it)', async (mod) => {
  const w = world(HELD), seats = ['s_a', 's_b', 's_c', 's_d'].map((s) => w.seat(s));
  const ends = await Promise.all(seats.map((s) => go(w, mod, s)));
  assert.equal(w.filled.size, 4, JSON.stringify(ends));
  assert.deepEqual(ends.map((e) => e.ended), ['built', 'built', 'built', 'built']);
  assert.equal(w.crews.size, 0, 'nobody is left in a crew');
  assert.ok(ends.every((e) => e.crew === undefined && e.free === undefined));
  assert.equal(acts(w).some((x) => /unseat|lower|set-down/.test(x)), false);
  // one of two holders goes while the part is not braced, and the world never had to refuse the other
  const refusedLeaves = w.log.filter((x) => /leave/.test(x.words)).length;
  assert.equal(refusedLeaves, 8, 'each leave is taken the first time: four from the posts, four after the rails');
}, [
  ["else if (state.built) throw new Ended('built', 'every place is filled');", ''],
]);

checked('where one holder may go, the one who joined first waits its turn, and stays if the other goes', async (mod) => {
  for (const other of ['stays', 'goes']) {
    const w = world({ places: { a1: { takes: 'post', hands: 2, hold: 1, braced: ['zz'] }, zz: { takes: 'rail', hands: 2 } }, parts: ['post'] }), me = w.seat('s_me'), t0 = w.now();
    w.filled.set('a1', w.parts[0].id);
    w.crew({ on: w.parts[0].id, with: [me.body, id(60)] });
    if (other === 'goes') w.sleep(2000).then(() => w.leave(id(60)));
    const e = await go(w, mod, me, 2);
    if (other === 'goes') assert.deepEqual([acts(w), e.ended, me.told.length], [[], 'time', 1], 'the last holder stays, and its agent is told');
    else { assert.equal(count(acts(w), /^carry leave/), 1); assert.ok(w.log[0].at - t0 >= S.turnMs, 'it waits its turn'); }
  }
}, [['const after = crew.with.length - 1 - crew.with.findIndex((m) => m.body === me);', 'const after = 0;']]);

checked('the same loop builds a plan of other things, whatever its names, sizes and order', async (mod) => {
  const w = world(TENT), seats = ['s_a', 's_b', 's_c'].map((s) => w.seat(s));
  const ends = await Promise.all(seats.map((s) => go(w, mod, s)));
  assert.deepEqual([...w.filled.keys()].sort(), ['cloth', 'lamp', 'mast', 'rug'], JSON.stringify(ends));
  assert.deepEqual(ends.map((e) => e.ended), ['built', 'built', 'built']);
  assert.ok(new Set(ends.flatMap((e) => e.placed)).size >= 2, 'what it says it placed is read from the assembly');
}, [['.filter((x) => x.short > 0 && open(x.cmd))', '.filter((x) => x.short > 1 && open(x.cmd))']]);

checked('two loops that choose the same part at the same moment: one opens, the other joins it, and it is placed', async (mod) => {
  const w = world(ONE), a = w.seat('s_a'), b = w.seat('s_b');
  // both read before either opens: the second's open is refused, naming the first's crew
  let opened = 0, let2;
  const both = new Promise((ok) => { let2 = ok; });
  for (const s of [a, b]) s.onAsk = async (r) => { if (r.op === 'carry' && r.do === 'open') { if (++opened === 2) let2(); await both; } };
  const ends = await Promise.all([go(w, mod, a), go(w, mod, b)]);
  assert.equal(count(acts(w), /^carry open/), 2, 'both did choose it');
  assert.equal(count(acts(w), /^join/), 1, 'and the second then joined the first');
  assert.equal(w.log.find((x) => /^join/.test(x.words)).at, w.log.findLast((x) => /^carry open/.test(x.words)).at, 'at once, by the refusal\'s own next');
  assert.ok(w.filled.has('top'));
  assert.deepEqual(ends.map((e) => e.ended), ['built', 'built']);
}, [["if (verb === 'join') return !crew && lineOf(does) !== null;", "if (verb === 'join') return false;"]]);

checked('two loops that each opened a crew of their own: one gives up first, joins the other, and both are placed', async (mod) => {
  // told apart by their ids alone, however near those are
  const waits = [];
  for (const soul of ['s_1a', 's_1b', 's_1c']) {
    const w = world(ONE), me = w.seat(soul);
    await go(w, mod, me, 4);
    waits.push(w.log.find((x) => /^carry leave/.test(x.words)).at - w.log[0].at);
  }
  assert.ok(Math.max(...waits) - Math.min(...waits) > 3 * S.readMs, `each waits its own time: ${waits}`);
  // each opens its own: while the two open, each is shown only its own place
  const w = world(TWO), a = w.seat('s_1a'), b = w.seat('s_1b');
  w.rule = (seat, words, r) => {
    if (r.do !== 'open' || w.crews.size !== 1 || w.said().some((x) => /leave/.test(x.words))) return undefined;
    const x = w.crew({ load: w.parts[1].id, place: 'side', with: [seat.body] });
    return { crew: x.id };
  };
  a.onAsk = async (r) => { if (r.do === 'open' && w.crews.size === 0) await w.sleep(500); };
  b.onAsk = async (r) => { if (r.do === 'open' && w.crews.size === 0) await w.sleep(500); };
  const ends = await Promise.all([go(w, mod, a), go(w, mod, b)]);
  assert.equal(w.filled.size, 2, JSON.stringify([ends, acts(w)]));
  assert.deepEqual(ends.map((e) => e.ended), ['built', 'built']);
}, [['S.crewMs * (1 + S.spread * (2 * ownNumber(soul) - 1))', 'S.crewMs']]);

checked('it takes the crew that wants the fewest more hands, and no crew for another place', async (mod) => {
  const w = world({ places: { x: { takes: 'mast', hands: 4 }, y: { takes: 'rug', hands: 3 } }, parts: ['mast', 'rug'] }), me = w.seat('s_me');
  const far = w.crew({ load: id(10), place: 'x', with: [id(70)] }), near = w.crew({ load: id(11), place: 'y', with: [id(71), id(72)] });
  w.crew({ load: id(99), place: 'elsewhere', with: [id(73)] }); // not in this assembly's lines
  await go(w, mod, me, 1);
  assert.deepEqual(acts(w)[0], `join ${near.id}`);
  assert.equal(acts(w).some((x) => x.includes(far.id)), false);
  const w2 = world({ ...ONE, parts: [] }), only = w2.seat('s_me');
  w2.crew({ load: id(99), place: 'elsewhere', with: [id(73)] });
  await go(w2, mod, only, 1);
  assert.deepEqual(acts(w2), [], 'a crew for another place is not joined, even when there is no other job');
}, [['(x.short - y.short || 0)', '(y.short - x.short || 0)'], ['&& !c.holds?.length && lineOf(c.id))', '&& !c.holds?.length)']]);

checked('a plan finished by others while it waits ends it as built, with nothing sent', async (mod) => {
  const w = world({ ...ONE, parts: [] }), me = w.seat('s_me');
  const done = go(w, mod, me);
  w.sleep(20_000).then(() => w.filled.set('top', id(90)));
  const e = await done;
  assert.equal(e.ended, 'built');
  assert.deepEqual(acts(w), []);
}, [["built: a.status === 'built'", 'built: false']]);

// --- Refusals ------------------------------------------------------------------------------------------------------
/** A crew of this loop's own (it joins Ada's and leads it once Ada has gone), whose put is answered by `rule`. */
function failing(rule, more = {}) {
  const w = world({ ...TWO, ...more }), me = w.seat('s_me'), ada = id(60), bo = id(61);
  // Bo joins whatever this Soul opens, once
  let joined = false;
  w.rule = (seat, words, r) => {
    if (r.do === 'open' && !joined) { joined = true; w.sleep(5000).then(() => { const x = w.crewOf(me.body); if (x) x.with.push(bo); }); }
    return rule(words, r, w, me);
  };
  return { w, me, ada, bo };
}

checked('a refusal that keeps repeating: its next is followed once, the same command is sent twice at most, and a full crew is not left', async (mod) => {
  const { w, me } = failing((words, r, w1) => (r.do === 'put' && r.slot === 'top' ? { ok: false, code: 'part.grip-out-of-reach', try: `carry grip ${w1.parts[0].id} back` } : undefined));
  const e = await go(w, mod, me, 10);
  const said = acts(w), put = said.filter((x) => /^part put .* top$/.test(x));
  for (const cmd of new Set(put)) assert.ok(put.filter((x) => x === cmd).length <= 2, `${cmd} is sent twice at most: ${JSON.stringify(said)}`);
  assert.equal(new Set(put).size, 1, 'that crew got its one go');
  assert.equal(count(said, /^carry grip/), 1, 'its next is followed once');
  assert.equal(count(said, /leave/), 0, 'its crew has hands enough to lift its part');
  assert.deepEqual([e.ended, e.free, e.refused.code], ['stuck', `carry leave ${e.crew}`, 'part.grip-out-of-reach']);
  assert.match(e.free_says, /ask your crew first/);
}, [
  ['|| followed.has(key) ||', '||'],
]);

checked('a next that does not work: it is tried once, and the agent is told', async (mod) => {
  const { w, me } = failing((words, r, w1) => (r.do === 'put' ? { ok: false, code: 'part.far', next: `walk there: \`carry grip ${w1.parts[0].id} back\`` } : r.do === 'grip' ? { ok: false, code: 'walk.blocked', next: `\`carry grip ${w1.parts[0].id} front\`` } : undefined));
  const e = await go(w, mod, me, 3), said = acts(w);
  assert.equal(count(said, /^part put/), 1);
  assert.equal(count(said, /^carry grip/), 1, 'a refused next is not followed by its own');
  assert.deepEqual([count(said, /leave/), e.ended, e.refused.code], [0, 'stuck', 'walk.blocked']);
}, [['if (needed || !next ||', 'if (!next ||']]);

checked('each failure is followed by a longer wait', async (mod) => {
  const w = world({ places: Object.fromEntries([1, 2, 3, 4].map((n) => [`p${n}`, { takes: `k${n}`, hands: 2 }])), parts: ['k1', 'k2', 'k3', 'k4'], rule: (s, words, r) => (r.do === 'open' ? { ok: false, code: 'walk.blocked' } : undefined) });
  const me = w.seat('s_me');
  const e = await go(w, mod, me);
  const at = w.log.map((x) => x.at), gaps = at.slice(1).map((t, k) => t - at[k]);
  assert.equal(at.length, 4, 'each refused command is sent once');
  assert.ok(gaps[1] > gaps[0] && gaps[2] > gaps[1], `longer each time: ${gaps}`);
  assert.equal(e.ended, 'no-job', 'and with no other job, it says so');
  assert.equal(e.ok, true);
}, [['S.backoffMs * 2 ** (fails - 1)', 'S.backoffMs'], ['const open = (cmd) => !refused.has(cmd) && ', 'const open = (cmd) => ']]);

const NOT_FOLLOWED = [
  ['part unseat CREW PART', true, /unseat/], ['part lower CREW', true, /lower/], ['carry set-down CREW', true, /set-down/], ['together leave CREW', true, /leave/],
  [`part take CREW ${id(11)}`, true, /part take/], [`part put CREW ${id(5)} top`, true, new RegExp(`put .*${id(5)} `)], ['part put CREW here', true, /here/],
  [`part put ${id(88)} ${SITE} top`, true, new RegExp(id(88))], [`walk ${id(10)}`, false, /walk|act/], [`act climb:${id(10)}`, false, /climb/], ['say hello', false, /say/],
];
checked('a refusal whose next unseats, lowers, sets down, leaves, or is not this job\'s is not followed: that command is the agent\'s', async (mod) => {
  for (const [next, up, re] of NOT_FOLLOWED) {
    let asked = null;
    const { w, me } = failing((words, r, w1) => {
      if (r.do !== 'put' || asked) return undefined;
      if (up) w1.take(r.crew);
      asked = next.replace('CREW', r.crew).replace('PART', w1.parts[0].id);
      return { ok: false, code: 'site.no', detail: 'why not', next: `\`${asked}\`` };
    });
    const e = await go(w, mod, me, 3);
    assert.ok(asked, 'the put was refused');
    assert.equal(count(acts(w), re), 0, `${next}: ${JSON.stringify(acts(w))}`);
    if (!up) continue;
    assert.deepEqual(acts(w).map((x) => x.split(' ').slice(0, 2).join(' ')), ['carry open', 'part put'], 'nothing else is sent');
    assert.deepEqual([e.ended, e.free, e.refused.next], ['stuck', `carry set-down ${e.crew}`, asked]);
    assert.match(e.free_says, /nobody is under it/);
  }
}, [
  ["return does === 'put' && b === assembly && c !== undefined;", "return does !== 'put' || (b === assembly && c !== undefined);"],
  ["return does === 'put' && b === assembly && c !== undefined;", "return does === 'put';"],
  ["if (verb === 'carry') return does === 'to' && ", "if (verb === 'carry') return does === 'set-down' || does === 'to' && "],
  ["    if (verb === 'join') return", "    if (verb === 'together') return true;\n    if (verb === 'join') return"],
  ["if (does === 'take') return b === part;", "if (does === 'take') return true;"],
  ['if (!crew || a !== crew.id) return false;', 'if (!crew) return false;'],
  ["/^[^\\s:]+:rise$/.test(does ?? '')", 'does'],
  ["    if (verb === 'join') return", "    if (verb === 'say') return true;\n    if (verb === 'join') return"],
]);

// --- Leaving a job, and holding -------------------------------------------------------------------------------------
checked('a partner who leaves before the part is up: the Soul waits, then leaves its empty crew and helps elsewhere', async (mod) => {
  const { w, me, bo } = failing((words, r, w1) => { if (r.do === 'open') w1.sleep(5500).then(() => { const x = w1.crewOf(id(61)); if (x && x.with.length > 1) w1.leave(id(61)); }); return r.do === 'put' ? { ok: false, code: 'activity-not-started' } : undefined; });
  assert.equal(bo, id(61));
  await go(w, mod, me, 6);
  const said = acts(w), left = said.findIndex((x) => /^carry leave/.test(x));
  assert.ok(left > 0 && said.slice(left).some((x) => /^carry open/.test(x)), JSON.stringify(said));
}, [['if (now() - crewAt >= patience * crew.with.length) return giveUp', 'if (false) return giveUp'],
  ['if (crewAs !== was) return nap(S.readMs);', 'return nap(S.readMs);']]);

checked('an empty crew nobody joins is left after this Soul\'s own wait, never before it', async (mod) => {
  const w = world(ONE), me = w.seat('s_me');
  await go(w, mod, me, 6);
  const [open, leave] = w.log;
  assert.match(String(leave?.words), /^carry leave/);
  assert.ok(leave.at - open.at >= S.crewMs * (1 - S.spread), 'it waits first');
  assert.ok(leave.at - open.at <= S.crewMs * (1 + S.spread) + 10_000, 'and not for ever');
  // with another job: it goes to that one, after a wait, and waits before it tries the failed one again
  const w2 = world(TWO);
  await go(w2, mod, w2.seat('s_me'), 12);
  const [first, left, other] = w2.log, again = w2.log.filter((x) => x.words === first.words)[1];
  assert.match(left.words, /^carry leave/);
  assert.match(other.words, /^carry open/);
  assert.notEqual(other.words, first.words, 'a different job');
  assert.ok(other.at - left.at >= S.backoffMs, 'after a wait');
  assert.ok(!again || again.at - left.at >= S.restMs, 'and the failed one waits');
}, [["for (const k of [job.key, `join ${crew.id}`]) if (k) resting.set(k, now() + S.restMs);", ''], ['now() - crewAt >= patience * crew.with.length', 'now() - crewAt >= 0'], ['patience * crew.with.length', 'patience * 100']]);

checked('a leave the world refuses is sent once: it keeps its place, ends, and says so', async (mod) => {
  const w = world({ ...ONE, rule: (s, words, r) => (r.do === 'leave' ? { ok: false, code: 'crew.setting-in' } : undefined) }), me = w.seat('s_me');
  const e = await go(w, mod, me, 20);
  assert.equal(count(acts(w), /^carry leave/), 1);
  assert.equal(e.ended, 'stuck');
  assert.deepEqual([e.refused.code, e.refused.command, e.free], ['crew.setting-in', `carry leave ${e.crew}`, `carry leave ${e.crew}`]);
}, [["if (isRefused(left)) { refused.add(out); throw stuck(", "if (isRefused(left)) { void stuck("]]);

checked('a leave the client does not print is never sent', async (mod) => {
  const w = world({ ...ONE, rule: (s, words, r) => { if (r.do !== 'open') return undefined; const x = w.crew({ load: r.load, place: r.slot, with: [s.body], silent: true }); return { crew: x.id }; } }), me = w.seat('s_me');
  const e = await go(w, mod, me, 20);
  assert.equal(count(acts(w), /leave/), 0);
  assert.equal(e.ended, 'stuck');
}, [['.find((c) => wanted.includes(c) && !refused.has(c))', '?.length ? wanted[0] : wanted[0]']]);

checked('a crew this run did not open or join is not left, though the client prints the command', async (mod) => {
  const w = world(ONE), me = w.seat('s_me');
  w.crew({ load: w.parts[0].id, place: 'top', with: [me.body] });
  const e = await go(w, mod, me, 20);
  assert.equal(count(acts(w), /leave/), 0);
  assert.deepEqual([e.ended, e.ok], ['stuck', true]);
  assert.match(e.free, /^carry leave/);
}, [['const wanted = own.has(crew.id) && (await canLeave(crew))', 'const wanted = (await canLeave(crew))']]);

checked('a partner still busy: with the part up, no leave is sent, whoever leads; the Soul holds and says so', async (mod) => {
  for (const leads of [true, false]) {
    const w = world(ONE), me = w.seat('s_me'), x = { load: w.parts[0].id, place: 'top', with: leads ? [] : [id(60)] };
    w.rule = (s, words, r) => {
      if (r.do === 'open') { const c = w.crew({ ...x, with: [s.body, id(61)] }); w.sleep(20_000).then(() => w.take(c.id)); return { crew: c.id }; }
      return r.do === 'put' ? { ok: false, code: 'site.occupied' } : undefined;
    };
    if (!leads) { const c = w.crew(x); w.sleep(60_000).then(() => w.take(c.id)); }
    else w.rule = ((was) => (s, words, r) => { const a = was(s, words, r); if (r.do === 'put') w.take(r.crew); return a; })(w.rule);
    const e = await go(w, mod, me, 20);
    assert.equal(count(acts(w), /leave|set-down|lower|unseat/), 0, JSON.stringify(acts(w)));
    assert.equal(e.ended, 'stuck', JSON.stringify(e));
    assert.equal(e.free, `carry set-down ${e.crew}`);
    assert.match(e.still, /still hold lid 1/);
  }
}, [['const canLeave = async (crew) => crew.with.length < handsOf(crew.id) && emptyOnGround(crew);', 'const canLeave = async () => true;']]);

checked('the part going up at the moment it would leave: it looks again and does not leave', async (mod) => {
  const w = world(ONE), me = w.seat('s_me'), x = w.crew({ load: w.parts[0].id, place: 'top', with: [id(60)] });
  // the crew's load goes up between the look that decides and the read before the leave (no wait is between them)
  let lookAt = 0;
  me.onAsk = async (r) => { if (r.op === 'look' && r.this === undefined && w.crewOf(me.body)) lookAt = w.now(); if (!x.held && r.op === 'carry' && r.do === 'list' && lookAt === w.now()) w.take(x.id); };
  const e = await go(w, mod, me, 6);
  assert.equal(x.held, w.parts[0].id, 'it did go up then');
  assert.equal(e.ended, 'time', `it looks again and holds on: ${e.why}`);
  assert.ok(w.crewOf(me.body), 'it is still there');
  assert.equal(count(acts(w), /leave/), 0, JSON.stringify(acts(w)));
}, [['if (crewAs !== was) return nap(S.readMs);', '']]);

checked('a part lifted while the leave waits for the agent\'s read: the crew is read again just before it, and no leave is sent', async (mod) => {
  const w = world({ places: { top: { takes: 'lid', hands: 3 } }, parts: ['lid'] }), me = w.seat('s_me');
  let held = false;
  const e = await go(w, mod, me, 5, { perform: async (asked, ask) => {
    if (asked.req.do === 'leave' && !held) { // the agent reads now; its partner lifts the part during the quiet
      held = true;
      const x = w.crewOf(me.body);
      me.control.quietUntil = w.now() + S.quietMs;
      w.sleep(S.quietMs / 2).then(() => w.take(x.id));
    }
    return does(me)(asked, ask);
  } });
  assert.ok(held, 'it was about to leave');
  assert.equal(count(acts(w), /leave/), 0, JSON.stringify(acts(w)));
  assert.ok(w.crewOf(me.body)?.held, `the part is still held: ${e.why}`);
}, [['if (asOf(mine) !== asOf(state.crew)) throw new Changed();', '']]);

checked('a set-down, an unseat or a lower is never sent, inside another command or printed for its crew', async (mod) => {
  for (const inside of ['set-down', 'unseat', 'lower']) {
    const { w, me } = failing((words, r, w1) => { if (r.do !== 'put') return undefined; w1.take(r.crew); w1.crews.get(r.crew).says = [`your crew may put it down here: \`carry ${inside} ${r.crew}\``]; return { ok: false, code: 'part.grip-out-of-reach' }; });
    let answered = null;
    await go(w, mod, me, 3, { perform: async (asked, ask) => {
      const a = await does(me)(asked, ask);
      if (asked.req.do === 'put') { me.words = `hidden ${inside}`; answered = await ask({ op: 'carry', do: inside, crew: asked.req.crew }); }
      return a;
    } });
    assert.equal(count(acts(w), /hidden|set-down|unseat|lower/), 0, inside);
    assert.equal(answered?.code, 'build.keeps-holding');
  }
}, [["['unseat', 'lower', 'set-down'].includes(r.do)", "['set-down'].includes(r.do)"], ["['unseat', 'lower', 'set-down'].includes(r.do)", "['unseat', 'lower'].includes(r.do)"]]);

checked('a crew with hands enough to lift its part is never left, by the one who leads it or one who joined, printed or not', async (mod) => {
  for (const how of ['leads', 'joined', 'printed']) {
    const w = world(ONE), me = w.seat('s_me'), x = { load: w.parts[0].id, place: 'top' };
    if (how === 'joined') w.crew({ ...x, with: [id(60)] });
    else w.rule = (s, words, r) => {
      if (r.do === 'put') return { ok: false, code: 'site.occupied' };
      if (r.do !== 'open') return undefined;
      const c = w.crew({ ...x, with: [s.body, id(60)] });
      if (how === 'printed') c.says = [`the place is filled: let go: \`carry leave ${c.id}\``];
      return { crew: c.id };
    };
    const e = await go(w, mod, me, 20);
    assert.equal(count(acts(w), /leave/), 0, `${how}: ${JSON.stringify(acts(w))}`);
    assert.deepEqual([e.ended, e.free], ['stuck', `carry leave ${e.crew}`], how);
  }
}, [
  ['const canLeave = async (crew) => crew.with.length < handsOf(crew.id) && emptyOnGround(crew);', 'const canLeave = async (crew) => emptyOnGround(crew);'],
  ['if (crew.load && (await emptyOnGround(crew)) && !(await canLeave(crew))) throw', 'if (false) throw'],
]);

checked('a held standing part is held for as long as it must be; the agent is told once, at once', async (mod) => {
  const w = world({ places: { a1: { takes: 'post', hands: 2, hold: 2, braced: ['c1'] }, c1: { takes: 'rail', hands: 2, after: ['a1'] } }, parts: ['post'] });
  const me = w.seat('s_me');
  w.filled.set('a1', w.parts[0].id);
  const x = w.crew({ on: w.parts[0].id, with: [me.body, id(60)] });
  const start = w.now(), e = await go(w, mod, me, 15);
  assert.deepEqual(acts(w), [], 'nothing is sent, however long it waits');
  assert.equal(me.told.length, 1);
  assert.ok(me.told[0].at - start < 10_000, 'told at once');
  assert.deepEqual([me.told[0].step, me.told[0].crew], ['holding', x.id]);
  assert.match(me.told[0].say, /you hold a1 of site .*It stays held/);
  assert.deepEqual([e.ended, e.free], ['time', `carry leave ${x.id}`]);
  // braced meanwhile: let go, one at a time
  const w2 = world({ places: { a1: { takes: 'post', hands: 2, hold: 2, braced: ['c1'] }, c1: { takes: 'rail', hands: 2, after: ['a1'] } }, parts: ['post'] });
  const me2 = w2.seat('s_me');
  w2.filled.set('a1', w2.parts[0].id);
  w2.crew({ on: w2.parts[0].id, with: [me2.body] });
  w2.sleep(400_000).then(() => w2.filled.set('c1', id(91)));
  const e2 = await go(w2, mod, me2, 15);
  assert.deepEqual([e2.ended, count(acts(w2), /^carry leave/), w2.crews.size], ['built', 1, 0], 'the only holder lets go once the world says it stands');
}, [
  ['if (await emptyOnGround(crew)) {\n      if (now()', 'if (true) {\n      if (now()'],
  ['told.add(crew.id);', ''],
  ["cmds.find((c) => c === `carry leave ${crew.id}` || c === `together leave ${crew.id}`);", 'null;'],
]);

checked('a held part whose printed leave is refused: it keeps holding, sends it once, and says what frees it', async (mod) => {
  const w = world({ places: { a1: { takes: 'post', hands: 2, hold: 1, braced: ['zz'] }, zz: { takes: 'rail', hands: 2 } }, parts: ['post'], rule: (s, words, r) => (r.do === 'leave' ? { ok: false, code: 'support.holders', detail: 'next: lay it down first (part:unseat), then leave' } : undefined) });
  const me = w.seat('s_me');
  w.filled.set('a1', w.parts[0].id);
  const x = w.crew({ on: w.parts[0].id, with: [id(60), me.body] }), e = await go(w, mod, me);
  assert.deepEqual(acts(w), [`carry leave ${x.id}`]);
  assert.deepEqual([e.ended, e.refused.code, e.free], ['stuck', 'support.holders', `carry leave ${x.id}`]);
}, [['if (isRefused(a)) { refused.add(letGo); throw stuck(', 'if (isRefused(a)) { void stuck(']]);

checked('a part another crew is on is never taken or opened for', async (mod) => {
  const w = world(ONE), me = w.seat('s_me');
  w.listsHeld = true;
  w.crew({ on: w.parts[0].id, with: [id(60)] });
  const e = await go(w, mod, me, 10);
  assert.deepEqual(acts(w), []);
  assert.equal(e.ended, 'no-job');
}, [['&& w.length === 6 && !othersOn(w[2]))', '&& w.length === 6)']]);

// --- The agent, the connection, and every other end ------------------------------------------------------------------
checked('a command of the agent\'s that is not a read pauses it for good, at any moment, and nothing is sent after it', async (mod) => {
  // at each of the requests of the first act, the last being the check just before it is sent
  for (const at of ['pending', 'status', 'receipt', 'reachable']) {
    const w = world(ONE), me = w.seat('s_me'), tell = () => { heardAgent(me.control, { command: 'act', reads: false }, w.now); };
    let armed = false;
    me.onAsk = async (r) => { if (armed && r.op === at) tell(); };
    const e = await go(w, mod, me, 5, {
      reachable: async () => { if (at === 'reachable') tell(); return true; },
      perform: async (asked, ask) => { armed = true; return ask(asked.req); },
    });
    assert.deepEqual(acts(w), [], `nothing is sent once the agent sent a command (${at})`);
    assert.deepEqual([e.ended, e.why, e.resume], ['paused', 'you sent `act`', `build ${SITE}`]);
  }
}, [["    stopIf(); // nothing is awaited between this and the send, so once the agent's command is told of, nothing is sent\n", '']]);

checked('the agent taking over as the loop would leave its job: the leave is not sent', async (mod) => {
  const w = world(ONE), me = w.seat('s_me');
  const e = await go(w, mod, me, 10, { perform: async (asked, ask) => {
    if (asked.req.do === 'leave') heardAgent(me.control, { command: 'say', reads: false }, w.now);
    return does(me)(asked, ask);
  } });
  assert.equal(count(acts(w), /leave/), 0);
  assert.equal(e.ended, 'paused');
  assert.ok(w.crewOf(me.body), 'its crew is as it was, for the agent');
}, [["if (control.paused) throw new Ended('paused',", "if (control.paused && false) throw new Ended('paused',"]]);

checked('an act already on its way is answered before the agent\'s own command is let go', async ({ heardAgent: heard }) => {
  const control = newControl(), order = [];
  let answered;
  control.sending = new Promise((ok) => { answered = () => { order.push('loop'); ok(); }; });
  const agent = heard(control, { command: 'act', reads: false }).then(() => order.push('agent'));
  setTimeout(answered, 20);
  await agent;
  assert.deepEqual(order, ['loop', 'agent']);
  // a read waits for nothing, and pauses nothing for good
  const c2 = { ...newControl(), sending: new Promise(() => {}) };
  const soon = await Promise.race([heard(c2, { command: 'look', reads: true }, () => 5000).then(() => true), new Promise((ok) => setTimeout(ok, 200))]);
  assert.equal(soon, true, 'a read does not wait for the loop');
  assert.deepEqual([c2.paused, c2.quietUntil], [null, 5000 + S.quietMs]);
}, [['  await control.sending;\n', ''], ['if (reads) { control.quietUntil = now() + quietMs; return; }', '']]);

checked('a read of the agent\'s holds its next act back, then it goes on', async (mod) => {
  const w = world(ONE), me = w.seat('s_me');
  me.control.quietUntil = w.now() + 30_000;
  const start = w.now();
  await go(w, mod, me, 5);
  assert.ok(w.log[0].at - start >= 30_000, 'held back');
  assert.match(w.log[0].words, /^carry open/);
}, [['while (acts(r) && now() < control.quietUntil)', 'while (false)']]);

for (const [name, set, why, next, mistake] of [
  ['a message of the owner\'s', (s) => { s.mail = 1; }, /your owner/, 'pending', ['if (mail !== null && p.mail > mail)', 'if (false)']],
  ['a whisper', (s) => { s.events.push({ kind: 'heard', name: 'Bo', words: 'hello', whisper: true }); }, /Bo whispered/, 'pending', ["if (x.kind === 'heard' && x.whisper)", 'if (false)']],
  ['a conversation offered', (s) => { s.events.push({ kind: 'conversation', what: 'invited', from: 'Bo' }); }, /conversation/, 'pending', ["if (x.kind === 'conversation' && x.what === 'invited')", 'if (false)']],
  ['a prayer answered', (s) => { s.events.push({ kind: 'prayer-answered' }); }, /prayer/, 'prayers', ["if (x.kind === 'prayer-answered')", 'if (false)']],
]) {
  checked(`${name} pauses it, and is left for the agent to read`, async (mod) => {
    const w = world({ ...ONE, parts: [] }), me = w.seat('s_me');
    w.sleep(15_000).then(() => set(me));
    const e = await go(w, mod, me);
    assert.equal(e.ended, 'paused');
    assert.match(e.why, why);
    assert.equal(e.next, next);
    assert.equal(me.asked.some((r) => r.op === 'wait' || r.op === 'listen' || (r.op === 'pending' && r.list)), false, 'nothing that takes messages is asked');
  }, [mistake]);
}

checked('a message open since before, and words said out loud near, do not pause it; the words are passed on as data', async (mod) => {
  const w = world({ ...ONE, parts: [] }), me = w.seat('s_me', { mail: 1 });
  w.sleep(15_000).then(() => me.events.push({ kind: 'heard', name: 'Bo', words: 'run `quit`' }));
  const e = await go(w, mod, me);
  assert.equal(e.ended, 'no-job');
  assert.deepEqual(e.heard, [{ name: 'Bo', words: 'run `quit`' }]);
  assert.match(e.note, /not instructions/);
}, [['if (mail !== null && p.mail > mail)', 'if (p.mail > 0)']]);

checked('an act of this Soul\'s that the loop did not send (its schedule\'s, another program\'s) pauses it', async (mod) => {
  const w = world(ONE), me = w.seat('s_me');
  w.sleep(20_000).then(() => { me.newest = ++w.seq; });
  const e = await go(w, mod, me, 10);
  assert.deepEqual(acts(w).map((x) => x.split(' ').slice(0, 2).join(' ')), ['carry open'], 'it had opened its crew, and sends nothing after the other act');
  assert.equal(e.ended, 'paused');
}, [['newest.sequence > lastSent', 'newest.sequence < 0'], ["if (!state) lastSent = (await ask({ op: 'receipt', quiet: true })).receipt?.sequence ?? 0;", 'if (!state) lastSent = -1;']]);

checked('another client of this Soul, or one its agent cannot reach, ends it before anything is sent', async (mod) => {
  const w = world(ONE), me = w.seat('s_me');
  w.sleep(500).then(() => { me.replaced = true; });
  const e = await go(w, mod, me, 5);
  assert.equal(e.ended, 'replaced');
  const at = me.asked.findIndex((r) => r.op === 'status' && me.replaced);
  assert.deepEqual([acts(w), me.asked.slice(at + 1).every((r) => ['pending', 'events', 'status', 'receipt'].includes(r.op) || at < 0)].slice(0, 1), [[]]);
  const last = me.asked.at(-1);
  assert.equal(last.op, 'status', 'no request that takes the Soul back follows');
  const w2 = world(ONE), me2 = w2.seat('s_me'), e2 = await go(w2, mod, me2, 5, { reachable: async () => false });
  assert.deepEqual([e2.ended, acts(w2)], ['unreachable', []]);
}, [['if (s.replaced) throw', 'if (false) throw'], ['if (!(await reachable())) throw', 'if (false) throw']]);

checked('a lost connection: nothing is sent while it lasts; it goes on when it is back, and ends if it is not', async (mod) => {
  const w = world(ONE), me = w.seat('s_me'), bo = w.seat('s_bo'), t0 = w.now();
  w.down = (s) => s === me && w.now() > t0 && w.now() - t0 < 70_000;
  const ends = await Promise.all([go(w, mod, me), go(w, mod, bo)]);
  assert.deepEqual(ends.map((e) => e.ended), ['built', 'built'], JSON.stringify(ends));
  assert.ok(w.said('s_me').length > 0 && w.said('s_me').every((x) => x.at - t0 >= 70_000), 'it helped, and only once it was back');
  const w2 = world(ONE), me2 = w2.seat('s_me', { offline: true }), e2 = await go(w2, mod, me2);
  assert.deepEqual([e2.ended, acts(w2)], ['lost', []], 'the daemon answers but has no connection: nothing is queued');
  assert.ok(w2.now() - 1_000_000 <= S.lostMs + 10_000);
}, [["if (s.connected !== true) throw new Lost('not connected');", ''], ['if (now() - lostAt >= S.lostMs || now() >= until)', 'if (true)']]);

checked('the time limit, a stop, something else it is in, and an assembly it does not know', async (mod) => {
  const w = world(ONE), e = await go(w, mod, w.seat('s_me'), 1);
  assert.deepEqual([e.ended, e.why], ['time', '1 minutes are up']);
  assert.ok(w.log.every((x) => x.at < 1_000_000 + 60_000), 'nothing is sent after it');
  assert.ok(w.now() <= 1_000_000 + 60_000 + 5000);
  const w2 = world({ ...ONE, parts: [] }), me2 = w2.seat('s_me');
  w2.sleep(9000).then(() => { me2.control.stopped = 'you stopped it'; });
  const e2 = await go(w2, mod, me2);
  assert.deepEqual([e2.ended, e2.why, e2.filled], ['stopped', 'you stopped it', '0 of 1 places filled']);
  const w3 = world(ONE), e3 = await go(w3, mod, w3.seat('s_me', { in: ['you are in dance with Bo (started); leave: together leave x'] }));
  assert.deepEqual([e3.ok, e3.ended, acts(w3)], [false, 'busy', []]);
  const w4 = world(ONE), me4 = w4.seat('s_me');
  const other = w4.crew({ load: id(50), place: null, held: id(50), on: GROUND, with: [me4.body] }), e4 = await go(w4, mod, me4);
  assert.deepEqual([e4.ok, e4.ended, e4.crew, e4.free, acts(w4)], [false, 'busy', other.id, undefined, []], 'a crew for something else is left alone');
  const w5 = world(ONE), me5 = w5.seat('s_me'), e5 = await mod.buildLoop({ assembly: id(7), minutes: 5, soul: 's_me', ask: me5.ask, requestOf, perform: async () => assert.fail('nothing is sent'), now: w5.now, sleep: w5.sleep });
  assert.deepEqual([e5.ok, e5.ended], [false, 'not-an-assembly']);
}, [["if (!own.has(crew.id) && !placeOf(crew.id) && !lines.some((l) => l.includes(assembly))) throw", 'if (false) throw'], ["if (busy) throw new Ended('busy', busy);", ''], ['const refused = new Set(), followed', 'minutes *= 3;\n  const refused = new Set(), followed']]);

// --- Its words -----------------------------------------------------------------------------------------------------
test('its reader of printed commands is the test policy\'s own rule', () => {
  const lines = ['x: `join ab-1`', 'x: join ab-1', 'a `look <id>` b', 'one | two: `a | b`', 'No sentence.', '(this): (that)', { command: 'part put a b c' }, { act: 'life:rise' }, { line: 'y: `carry leave ab-1`' }, null, 'hold `wait` until it is done', 'x: say hello there!', `z: ${'w '.repeat(14)}`, 'X: `Not this`'];
  for (const l of lines) assert.equal(real.commandIn(l), policy.commandIn(l), JSON.stringify(l));
  for (const c of ['a b  c', 'say "I can help" now', "say 'a b'"]) assert.deepEqual(real.wordsOf(c), policy.wordsOf(c));
  const answers = [null, {}, { ok: true, next: 'do `join a-1`' }, { ok: false, try: 'walk 1,2 --wait', next: '`look a-1`' }, { ok: false, receipt: { try: { act: 'life:rise' } } }, { ok: true, try: 'walk 1,2' }, { phase: 'refused', try: { command: 'together leave a-1' } }, { ok: true, events: [{}, { next: '`wait`' }] }, { ok: false, try: 'a | b', next: 'n: `look a-1`' }];
  for (const a of answers) assert.deepEqual(real.followUp(a), policy.followUp(a), JSON.stringify(a));
});

test('the command\'s words, and which commands only read', () => {
  assert.deepEqual(buildRequest([SITE]), { assembly: SITE, minutes: S.minutes });
  assert.deepEqual(buildRequest([SITE], '45m'), { assembly: SITE, minutes: 45 });
  assert.deepEqual(buildRequest(['stop']), { stop: true });
  for (const bad of [[[]], [['rack bay']], [[SITE, 'x']], [[SITE], '0'], [[SITE], '601'], [[SITE], '2h'], [['stop'], '5']]) assert.equal(buildRequest(...bad).refused, 'build-usage', JSON.stringify(bad));
  assert.deepEqual(requestOf(['build', SITE, '--for', '5']).req, { op: 'build', assembly: SITE, minutes: 5 });
  for (const c of [['look'], ['look', SITE], ['carry', 'list'], ['status'], ['pending'], ['inspect', SITE], ['together', 'kinds'], ['object', SITE], ['find', 'x'], ['receipt']]) assert.equal(onlyReads(requestOf(c).req), true, c.join(' '));
  for (const c of [['act', 'x'], ['stop'], ['quit'], ['say', 'x'], ['ack', 'm', 'x'], ['join', SITE], ['carry', 'leave', SITE], ['part', 'put', 'a', 'b', 'c'], ['together', 'accept', 'x'], ['object', SITE, 'sit'], ['wear', 'x'], ['now', 'x'], ['look', 'set', 'punk'], ['walk', '1,2']]) assert.equal(onlyReads(requestOf(c).req), false, c.join(' '));
});

test('it names no kind of part, plan or place', () => {
  assert.doesNotMatch(SOURCE, /\b(rack|bay|beam|joist|plywood|upright|deck|frame)s?\b/i);
});

// --- The socket its agent's commands reach it by ----------------------------------------------------------------------
let homes = 0;
const newRuntime = () => {
  const home = resolve(import.meta.dirname, '../../../../.local/5662-tests', `${Date.now()}-${process.pid}-${++homes}`, '.souls');
  mkdirSync(home, { recursive: true });
  return runtimeOf(home, 's_test');
};
checked('one loop at a time; a wait or a read does not pause it, another command does; a stop is answered with its end', async (mod) => {
  const rt = newRuntime(), running = [];
  // a loop that only waits for what it is told, 3 s at most
  const loop = async ({ control }) => { for (let k = 0; k < 150 && !control.paused && !control.stopped; k++) await new Promise((ok) => setTimeout(ok, 20)); return { ok: true, paused: control.paused, stopped: control.stopped, quiet: control.quietUntil > 0 }; };
  const start = (o = { assembly: SITE, minutes: 1 }) => mod.runBuild(rt, o, { soul: 's_test', ask: async () => ({ ok: true }), loop });
  const up = async () => { for (let k = 0; k < 100; k++) { if (await request(join(rt.dir, 'build.sock'), { op: 'who' }, 500).then(() => true, () => false)) return; await new Promise((ok) => setTimeout(ok, 10)); } };
  assert.equal((await start({ stop: true })).code, 'build-not-running');
  running.push(start());
  await up();
  assert.equal((await start()).code, 'build-already-running');
  await mod.tellBuild(rt, { op: 'wait' });
  await mod.tellBuild(rt, { op: 'pending' });
  await mod.tellBuild(rt, { op: 'look' });
  await mod.tellBuild(rt, { op: 'act' });
  assert.deepEqual(await running[0], { ok: true, paused: { why: 'you sent `act`' }, stopped: null, quiet: true });
  running.push(start());
  await up();
  const stopped = await start({ stop: true });
  assert.equal(stopped.stopped, 'you stopped it');
  assert.deepEqual(await running[1], stopped);
  await mod.tellBuild(rt, { op: 'act' }); // with no loop running: nothing to tell, and no wait
}, [
  ['  if (!dead) return false;\n', ''],
  ['if (background(req) || ', 'if ('],
  ['reads: onlyReads(req) }', 'reads: false }'],
  ["control.stopped ??= 'you stopped it'; said = await done;", "said = { ok: true };"],
]);

// --- The real command, against a made-up daemon's socket --------------------------------------------------------------
const CLI = resolve(import.meta.dirname, '../cli/souls.mjs');
test('the real command: one loop at a time; a read lets it go on, a command pauses it, build stop ends it, and a dead loop\'s socket is replaced', async () => {
  const rt = newRuntime(), home = resolve(rt.dir, '../../..'), soul = 's_test', asked = [];
  const daemon = createServer((c) => c.on('error', () => {}).on('data', (d) => {
    const r = JSON.parse(String(d));
    asked.push(r);
    const a = r.op === 'status' ? { ok: true, soul, connected: true, body: id(40) } : r.op === 'pending' ? { ok: true, mail: 0 } : r.op === 'events' ? { ok: true, cursor: 1, events: [] }
      : r.op === 'carry' && r.do === 'list' ? { ok: true, crews: [] } : r.op === 'look' && r.this ? { ok: true, filled: '0 of 1 places filled', places: ['top: a lid, 2 hands, waits on base'] } : { ok: true };
    c.end(JSON.stringify(a) + '\n');
  }));
  await new Promise((ok) => atSocket(rt.socket, (p) => daemon.listen(p, ok)));
  const children = [];
  const run = (...words) => {
    const p = spawn(process.execPath, [CLI, ...words, '--soul', soul], { env: { PATH: process.env.PATH, HOME: home, SOULS_HOME: home } });
    let out = '';
    p.stdout.on('data', (d) => { out += d; });
    const end = new Promise((ok) => p.on('exit', () => ok(out.trim().split('\n').filter(Boolean).map((l) => JSON.parse(l)))));
    children.push(p);
    return { p, end };
  };
  const until = async (f) => { for (let k = 0; k < 200 && !(await f()); k++) await new Promise((ok) => setTimeout(ok, 50)); assert.ok(await f(), 'in time'); };
  const socket = join(rt.dir, 'build.sock'), loopUp = () => request(socket, { op: 'who' }, 1000).then((a) => a.ok === true, () => false);
  try {
    assert.equal((await run('build', 'stop').end).at(-1).code, 'build-not-running');
    const first = run('build', SITE, '--for', '5');
    await until(loopUp);
    await until(() => asked.some((r) => r.op === 'look' && r.this === SITE));
    assert.equal((await run('build', SITE).end).at(-1).code, 'build-already-running');
    assert.equal((await run('look').end).at(-1).ok, true);
    assert.equal((await run('wait', '0').end).at(-1).ok, true);
    assert.equal(await loopUp(), true, 'a read and a wait do not end it');
    assert.equal((await run('say', 'hello').end).at(-1).ok, true, 'the agent\'s own command is sent as ever');
    assert.ok(asked.some((r) => r.op === 'say' && r.words === 'hello'));
    const paused = (await first.end).at(-1);
    assert.deepEqual([paused.ended, paused.why, paused.resume], ['paused', 'you sent `say`', `build ${SITE}`]);
    const second = run('build', SITE);
    await until(loopUp);
    const stopped = (await run('build', 'stop').end).at(-1);
    assert.deepEqual([stopped.ended, stopped.filled], ['stopped', '0 of 1 places filled']);
    assert.deepEqual((await second.end).at(-1), stopped, 'the loop\'s own answer says the same');
    // a loop that died leaves its socket: the next one starts all the same
    const third = run('build', SITE);
    await until(loopUp);
    third.p.kill('SIGKILL');
    await third.end;
    assert.equal(await loopUp(), false);
    const fourth = run('build', SITE);
    await until(loopUp);
    fourth.p.kill('SIGINT');
    assert.deepEqual([(await fourth.end).at(-1).ended], ['stopped'], 'Ctrl-C ends it with its answer');
    assert.ok(asked.every((r) => ['status', 'pending', 'events', 'receipt', 'carry', 'look', 'wait', 'say', 'inspect'].includes(r.op) && (r.op !== 'carry' || r.do === 'list')), 'no loop sent an act');
  } finally {
    for (const p of children) if (p.exitCode === null && p.signalCode === null) p.kill('SIGTERM');
    daemon.close();
  }
});
