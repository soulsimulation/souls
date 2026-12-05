#!/usr/bin/env node
// How well acts go (K13, #6063): about 40 ordinary errands (walk, sit, take, read, eat, speak, join) sent by a scripted
// seat through the served client on a local new-engine world, scored from the client's own trace (`trace.jsonl`) and
// its `stats` answer. Nothing is added to the client: this reads what it already records.
//
// It measures the client and the world, not an agent. The errands are fixed commands written here, so a number below
// 100% is the client sending something the world refuses, or the world refusing something an ordinary Soul should be
// able to do. How well an agent chooses its commands is K39's (the client playtest).
//
//   node tools/client-eval/acts.mjs run --dir .local/<fresh> [--out <results.json>]
//
// `run` starts tools/playtest/arena/new-engine/world.mjs's world of `TEMPLATE` (run.sh: V2_BIN, V2_REPLICA_PKG and
// V2_WEB name prebuilt parts; SOULS_REPLICA_PKG the client's replica package), pairs two seats (Wren, measured; Otto,
// who only offers a handshake and to hold hands, and takes a seat first), runs `ERRANDS` in order and prints one line per errand and the
// summary. Fake minds, loopback only, everything under `--dir`. `--out` writes the summary (no addresses or ids).
//
// Per errand, its first intent's first answer is its cause (the client's closed list, `stats.mjs` CAUSES). Ordinary
// errands give first-try acceptance; probes are errands meant to reach one refusal cause and are counted apart.
// Commands and bytes per achieved act are given twice: as the client's `stats` counts them (every daemon request,
// the CLI's own waiting polls included) and as the seat saw them (the commands it ran, the bytes they printed).
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';

export const TEMPLATE = 'worlds/templates/eden-district.json';
/** The house the errands happen in and around (short walks keep the battery under ten minutes). */
const HOUSE = 'eden-house-3';
const ACCEPTED = new Set(['accepted-first', 'accepted-rank-unstated']);
/** The client's closed list of first-send causes (v2/client/src/stats/stats.mjs `CAUSES`; read as data, never
 *  imported: nothing outside v2/ imports from it). acts.test.mjs checks the two agree. */
export const CAUSES = ['accepted-first', 'accepted-rank-unstated', 'stopped-locally', 'refused-stale', 'refused-never', 'refused-load', 'expired'];

/** The client's own trace of a Soul in `home` (v2/client/src/stats/trace.mjs: `<home>/souls/<soul>/runtime/`,
 *  `trace.old.jsonl` then `trace.jsonl`), read as the files it writes. */
export function readTrace(home, soul) {
  const dir = join(home, 'souls', soul, 'runtime');
  return ['trace.old.jsonl', 'trace.jsonl'].map((f) => join(dir, f)).flatMap((f) => (existsSync(f) ? readFileSync(f, 'utf8').split('\n') : []))
    .filter(Boolean).flatMap((l) => { try { return [JSON.parse(l)]; } catch { return []; } });
}
/** Causes a CLI seat cannot reach: the client takes an expiry only on the daemon's socket, never from a command. */
export const UNREACHABLE = { expired: 'the CLI sends no expiry, so no act of a seat can expire' };

// An errand: `does` (its family), `run(s)` sends its one act (with whatever looking up it needs first), `probe` the
// cause a probe aims at. `s.id(words)` is the first id `find` gives in or near HOUSE.
export const ERRANDS = [
  // the house's own id: `s.id` prefers a thing in it, and `find eden-house-3` gives its roof planters too
  { id: 'walk-house', does: 'walk', run: async (s) => s.act(await s.id(HOUSE, { named: true })) },
  { id: 'walk-kitchen', does: 'walk', run: async (s) => s.act(await s.id('kitchen')) },
  { id: 'walk-living', does: 'walk', run: async (s) => s.act(await s.id('living room')) },
  { id: 'walk-shelf', does: 'walk', run: async (s) => s.act(await s.id('living shelf')) },
  { id: 'walk-rug', does: 'walk', run: async (s) => s.act(await s.id('rug')) },
  { id: 'walk-lamp', does: 'walk', run: async (s) => s.act(await s.id('lamp')) },
  { id: 'walk-kitchen-again', does: 'walk', run: async (s) => s.act(await s.id('kitchen')) },
  { id: 'sit-chair-1', does: 'sit', run: async (s) => s.act(`sit:${await s.id('kitchen chair 1')}`) },
  { id: 'sit-chair-2', does: 'sit', run: async (s) => s.act(`sit:${await s.id('kitchen chair 2')}`) },
  { id: 'rise', does: 'sit', run: (s) => s.act('rise') },
  { id: 'take-bowl', does: 'take', run: async (s) => s.act(`take:${await s.id('kitchen bowl')}`) },
  { id: 'eat-1', does: 'eat', run: async (s) => s.act(`eat:${await s.held()}`) },
  { id: 'eat-2', does: 'eat', run: async (s) => s.act(`eat:${await s.held()}`) },
  { id: 'set-down-bowl', does: 'take', run: async (s) => s.cli('set-down', await s.held(), 'here') },
  { id: 'say-hello', does: 'speak', run: (s) => s.cli('say', 'hello, anyone home?') },
  { id: 'walk-living-2', does: 'walk', run: async (s) => s.act(await s.id('living room')) },
  { id: 'take-book', does: 'take', run: async (s) => s.act(`take:${await s.id('living shelf')}`) },
  { id: 'read-book', does: 'read', run: async (s) => s.act(`read:${await s.held()}`) },
  { id: 'close-book', does: 'read', run: async (s) => s.act(`close:${await s.held()}`) },
  { id: 'set-down-book', does: 'take', run: async (s) => s.cli('set-down', await s.held(), 'here') },
  { id: 'straighten-shelf', does: 'use', run: async (s) => s.act(`straighten:${await s.id('living shelf')}`) },
  { id: 'say-book', does: 'speak', run: (s) => s.cli('say', 'that was a good chapter') },
  { id: 'sit-sofa', does: 'sit', run: async (s) => s.act(`sit:${await s.id('sofa')}`) },
  { id: 'sit-armchair', does: 'sit', run: async (s) => s.act(`sit:${await s.id('armchair')}`) },
  { id: 'lamp-off', does: 'use', run: async (s) => s.act(`switch_off:${await s.id('lamp')}`) },
  { id: 'lamp-on', does: 'use', run: async (s) => s.act(`switch_on:${await s.id('lamp')}`) },
  { id: 'sit-stool', does: 'sit', run: async (s) => s.act(`sit:${await s.id('stool')}`) },
  { id: 'shout', does: 'speak', run: (s) => s.cli('shout', 'is anyone out there?') },
  { id: 'take-living-bowl', does: 'take', run: async (s) => s.act(`take:${await s.id('living bowl')}`) },
  { id: 'eat-3', does: 'eat', run: async (s) => s.act(`eat:${await s.held()}`) },
  { id: 'set-down-living-bowl', does: 'take', run: async (s) => s.cli('set-down', await s.held(), 'here') },
  // Otto (walked into the living room at the start) offers a handshake, then to hold hands; Wren joins each and
  // leaves the second
  { id: 'join-handshake', does: 'join', run: async (s) => { await s.otto.cli('together', 'offer', 'handshake', 'Wren'); return s.accept('handshake'); } },
  { id: 'join-hold-hands', does: 'join', run: async (s) => { await s.otto.cli('together', 'offer', 'hold-hands', 'Wren'); return s.accept('hold-hands'); } },
  { id: 'leave-hold-hands', does: 'join', run: (s) => s.cli('together', 'leave', 'hold-hands') },
  { id: 'say-otto', does: 'speak', run: (s) => s.cli('say', 'good to see you, Otto') },
  { id: 'walk-kitchen-3', does: 'walk', run: async (s) => s.act(await s.id('kitchen')) },
  // K49 (#6191): likely but wrong forms, counted apart: each should be refused on the Soul's machine with a `try`
  // (nothing sent), and that `try`, sent next, accepted by the world
  { id: 'wrong-walk-name', does: 'walk', wrong: true, run: (s) => s.helped('walk:living room') },
  { id: 'wrong-sit-phrase', does: 'sit', wrong: true, run: (s) => s.helped('sit:the sofa in the living room') },
  { id: 'wrong-walk-no-colon', does: 'walk', wrong: true, run: (s) => s.helped('walk', 'lamp') },
  { id: 'wrong-sit-no-colon', does: 'sit', wrong: true, run: async (s) => s.helped('sit', await s.id('armchair')) },
  { id: 'wrong-not-offered', does: 'use', wrong: true, run: async (s) => s.helped(`straighten:${await s.id('sofa')}`) },
  { id: 'wrong-walk-kitchen', does: 'walk', wrong: true, run: (s) => s.helped('walk:kitchen') },
  // probes: each aims at one refusal cause
  { id: 'probe-ranked', does: 'sit', probe: 'accepted-rank-unstated', run: async (s) => s.act(`sit:${await s.id('kitchen chair 1')}`, `sit:${await s.id('kitchen chair 2')}`) },
  { id: 'probe-lamp-on-again', does: 'use', probe: 'stopped-locally', run: async (s) => s.act(`switch_on:${await s.id('lamp')}`) },
  // K49: `eat:<chair>` is refused on the Soul's machine now, so the world's own refusal is reached by the exact form,
  // which the client does not check; its answer carries the client's detail and try (the world gives none)
  { id: 'probe-wrong-verb', does: 'sit', probe: 'refused-never', run: async (s) => s.cli('act', '--request-json',
    JSON.stringify({ op: 'act', verb: `${await s.ns()}:eat`, target: await s.id('kitchen chair 2'), params: {} })) },
  { id: 'probe-taken-seat', does: 'sit', probe: 'refused-stale', run: async (s) => {
    const chair = await s.id('kitchen chair 1');
    await s.cli('look');
    await s.otto.cli('act', `sit:${chair}`, '--wait');
    return s.act(`sit:${chair}`);
  } },
  { id: 'probe-burst', does: 'speak', probe: 'refused-load', run: async (s) => {
    let last = null;
    for (let k = 0; k < 12; k++) last = await s.cli('say', `count ${k + 1}`);
    return last;
  } },
];

/**
 * The scorecard from the measured seat's trace `records`, the errands' trace windows (`[{id, does, probe, from, to,
 * answer}]`: record indices), its `stats` answer and the commands it ran (`commands`: [{errand, bytes}]).
 */
export function scorecard(records, windows, { stats = null, commands = [] } = {}) {
  const firstAnswer = new Map(), achieved = new Set();
  for (const r of records) {
    if (r.k === 'send' && r.cause && !firstAnswer.has(r.seq)) firstAnswer.set(r.seq, r.cause);
    if (r.k === 'answer' && !firstAnswer.has(r.seq)) firstAnswer.set(r.seq, r.cause);
    if (r.k === 'answer' && r.achieved) achieved.add(r.seq);
  }
  const errands = windows.map((w) => {
    const sends = records.slice(w.from, w.to).filter((r) => r.k === 'send');
    const first = sends[0];
    const cause = first ? (firstAnswer.get(first.seq) ?? 'unanswered') : 'not-sent';
    return { id: w.id, does: w.does, ...(w.probe ? { probe: w.probe } : {}), sends: sends.length, cause,
      achieved: sends.some((x) => achieved.has(x.seq)), ...(!ACCEPTED.has(cause) && w.answer?.code ? { code: w.answer.code } : {}),
      ...(w.answer?.rose ? { rose: true } : {}),
      // K49: a wrong form is helped when the client refused it with a `try` and sent nothing; its sends are the try's
      ...(w.wrong ? { wrong: true, helped: w.answer?.helped === true, ...(w.answer?.wrong ? { refusedAs: w.answer.wrong.code } : {}) } : {}) };
  });
  const ordinary = errands.filter((e) => !e.probe && !e.wrong), probes = errands.filter((e) => e.probe), wrong = errands.filter((e) => e.wrong);
  const tally = (list) => Object.fromEntries([...CAUSES, 'unanswered', 'not-sent'].map((c) => [c, list.filter((e) => e.cause === c).length]).filter(([c, n]) => n || CAUSES.includes(c)));
  const allSends = windows.flatMap((w) => records.slice(w.from, w.to).filter((r) => r.k === 'send'));
  const refusals = {};
  for (const x of allSends) { const c = firstAnswer.get(x.seq) ?? 'unanswered'; if (!ACCEPTED.has(c)) refusals[c] = (refusals[c] ?? 0) + 1; }
  const acceptedFirst = ordinary.filter((e) => ACCEPTED.has(e.cause)).length;
  const achievedActs = errands.filter((e) => e.achieved).length;
  const seatBytes = commands.reduce((n, c) => n + c.bytes, 0);
  const per = (n) => (achievedActs ? Math.round((n / achievedActs) * 10) / 10 : null);
  const probesReached = Object.fromEntries(probes.map((p) => [p.probe, p.cause === p.probe || (p.probe === 'refused-load' && refusals['refused-load'] > 0)]));
  return {
    measures: 'the client and the world, not an agent: fixed scripted errands, no model (an agent is K39\'s)',
    errands: errands.length,
    ordinary: { errands: ordinary.length, acceptedFirstTry: acceptedFirst, firstTry: ordinary.length ? Math.round((acceptedFirst / ordinary.length) * 1000) / 10 : null, byCause: tally(ordinary) },
    probes: { errands: probes.length, byCause: tally(probes), reached: probesReached, unreachable: UNREACHABLE },
    // K49 (#6191): wrong forms refused on the Soul's machine with a `try`, and that try accepted by the world next
    wrongForms: { errands: wrong.length, helped: wrong.filter((e) => e.helped).length, helpedThenAccepted: wrong.filter((e) => e.helped && ACCEPTED.has(e.cause)).length },
    refusalsByCause: refusals,
    achievedActs,
    perAchievedAct: {
      seat: { commands: per(commands.length), bytes: per(seatBytes) },
      stats: stats ? { commands: stats.perIntent?.commands ?? null, bytes: stats.perIntent?.bytes ?? null, achieved: stats.achieved, firstSend: stats.firstSend } : null,
    },
    list: errands,
  };
}

/** A line per errand and the summary, for a terminal. */
export function printable(card) {
  const lines = card.list.map((e) => `${ACCEPTED.has(e.cause) && (!e.wrong || e.helped) ? 'ok  ' : 'NO  '}${e.id.padEnd(22)} ${e.does.padEnd(6)} ${e.cause}${e.probe ? ` (probe for ${e.probe})` : ''}${e.wrong ? (e.helped ? ` (refused here as ${e.refusedAs}, its try sent)` : ' (not helped)') : ''}${e.achieved ? '' : ' [not achieved]'}${e.code ? ` ${e.code}` : ''}${e.rose ? ' (rose and sent again)' : ''}`);
  const o = card.ordinary, p = card.perAchievedAct, w = card.wrongForms;
  lines.push('', `first-try acceptance: ${o.acceptedFirstTry}/${o.errands} ordinary errands (${o.firstTry}%)`,
    `wrong forms helped, then accepted on the next try: ${w.helpedThenAccepted}/${w.errands} (helped ${w.helped})`,
    `refusals by cause (every intent sent): ${JSON.stringify(card.refusalsByCause)}`,
    `probes reached: ${JSON.stringify(card.probes.reached)}; unreachable: ${Object.keys(card.probes.unreachable).join(', ')}`,
    `per achieved act (${card.achievedActs}): seat ${p.seat.commands} commands, ${p.seat.bytes} bytes; client stats ${p.stats?.commands} commands, ${p.stats?.bytes} bytes`);
  return lines.join('\n');
}

/** Runs the battery on a fresh world in `dir`; → {card, ms}. */
export async function run({ dir, log = console.log }) {
  const { startWorld, stopWorld } = await import('../playtest/arena/new-engine/world.mjs');
  const { pairSeat } = await import('../playtest/arena/new-engine/seat.mjs');
  dir = resolve(dir);
  mkdirSync(dir, { recursive: true });
  const t0 = Date.now();
  const world = await startWorld({ template: TEMPLATE, dir: join(dir, 'world') });
  const seats = [];
  try {
    const wren = await pairSeat({ world, dir: join(dir, 'seats'), label: 'wren', name: 'Wren' });
    const otto = await pairSeat({ world, dir: join(dir, 'seats'), label: 'otto', name: 'Otto' });
    seats.push(wren, otto);
    await wren.join();
    await otto.join();
    // Otto walks to the house while Wren runs her errands, so the join errands need not wait for him
    const room = ((await otto.cli('find', 'living room')).found ?? []).find((r) => (r.in ?? '').includes(HOUSE));
    if (room) await otto.cli('act', room.id);
    const trace = { read: () => readTrace(wren.home, wren.soul) };
    const commands = [];
    let errand = null;
    const cli = async (...words) => {
      const answer = await wren.cli(...words);
      commands.push({ errand, bytes: Buffer.byteLength(JSON.stringify(answer)) + 1 });
      return answer;
    };
    const s = {
      cli, otto,
      act: (...acts) => cli('act', ...acts, '--wait'),
      /** K49: a wrong form, then, when the client refused it with a `try` and sent nothing, that `try`. */
      async helped(...acts) {
        const first = await cli('act', ...acts, '--wait');
        if (first.ok !== false || first.sent !== false || !first.try?.act) return { ...first, helped: false };
        const then = await cli('act', first.try.act, '--wait');
        return { ...then, helped: true, wrong: { code: first.wrong ?? first.code, detail: first.detail, try: first.try.act } };
      },
      /** The world's namespace, from the newest act's receipt (`<ns>:walk`). */
      async ns() { return String((await cli('receipt')).receipt?.verbs?.[0] ?? '').split(':')[0]; },
      /** The first id `find` gives for `words` in HOUSE, else anywhere; `named`: the thing named exactly `words`. */
      async id(words, { named = false } = {}) {
        const found = (await cli('find', words)).found ?? [];
        const row = named ? found.find((r) => r.id && r.name === words)
          : found.find((r) => r.id && (r.in ?? '').includes(HOUSE)) ?? found.find((r) => r.id && !r.kind?.startsWith('souls:body'));
        if (!row) throw new Error(`nothing found for "${words}"`);
        return row.id;
      },
      /** The id of what the Soul holds, from `look`. */
      async held() {
        const holding = (await cli('look')).holding ?? '';
        const m = /\(([0-9a-f]{32}-\d+)/.exec(String(holding)) ?? /([0-9a-f]{32}-\d+)/.exec(JSON.stringify(holding));
        if (!m) throw new Error(`holding nothing: ${JSON.stringify(holding).slice(0, 120)}`);
        return m[1];
      },
      async accept(word) {
        for (let k = 0; k < 20; k++) {
          const a = await cli('together', 'accept', word);
          if (a.ok !== false || a.code !== 'together-no-offer') return a;
          await new Promise((r) => setTimeout(r, 250));
        }
        return { ok: false, code: 'offer-never-arrived' };
      },
    };
    const windows = [];
    for (const e of ERRANDS) {
      errand = e.id;
      const from = trace.read().length;
      let answer;
      try { answer = await e.run(s); } catch (err) { answer = { ok: false, code: 'battery-error', why: String(err?.message ?? err).slice(0, 200) }; }
      windows.push({ id: e.id, does: e.does, probe: e.probe, wrong: e.wrong, from, to: trace.read().length, answer });
      log(`${e.id}: ${JSON.stringify(answer?.phase ?? answer?.code ?? answer?.ok)}${answer?.why ? ` ${answer.why}` : ''}${answer?.wrong ? ` after ${JSON.stringify(answer.wrong)}` : ''}${e.probe === 'refused-never' ? ` ${JSON.stringify({ code: answer?.code, detail: answer?.detail, try: answer?.try })}` : ''}`);
    }
    // late answers (a receipt after the CLI returned) are in the trace by now
    await new Promise((r) => setTimeout(r, 1000));
    const stats = await wren.cli('stats');
    const card = scorecard(trace.read(), windows, { stats, commands });
    return { card, ms: Date.now() - t0 };
  } finally {
    for (const seat of seats) await seat.stop();
    await stopWorld(world);
  }
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  if (argv[0] !== 'run' || !opt('dir')) { console.error('usage: node tools/client-eval/acts.mjs run --dir .local/<fresh> [--out <results.json>]'); process.exit(2); }
  const { card, ms } = await run({ dir: opt('dir') });
  console.log(printable(card));
  console.log(`ran in ${Math.round(ms / 1000)} s`);
  const commit = execFileSync('git', ['rev-parse', '--short=12', 'HEAD'], { encoding: 'utf8' }).trim();
  if (opt('out')) writeFileSync(opt('out'), JSON.stringify({ schema: 'souls-act-scorecard/1', commit, date: new Date().toISOString().slice(0, 10), template: TEMPLATE, ran_s: Math.round(ms / 1000), ...card }, null, 2) + '\n');
}
