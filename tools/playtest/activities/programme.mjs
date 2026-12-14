#!/usr/bin/env node
// A programme followed by `whatson` alone (#6483): the world's creator posts the party (content/programmes/party.json:
// a meal, music, dancing) in one edit, `event --programme`; three policy seats each run `whatson` and do its first
// command (`next`, the join of the part on now), leaving the thing they are in first (the join's `to_go`), until the
// programme is over. Nobody is moved between parts by the world. They should end at the meal, then at the dance, each a
// member of one thing at a time.
//
//   node tools/playtest/activities/programme.mjs [--minutes <per part, default 1>] [--hold]
//
// The local Eden of measure.mjs (`startEden`: every showcase plan, seats paired through the client the worlds serve,
// so it needs a pinned client release that has `event --programme` and the programme block in `whatson`). The parts
// keep the file's order and places; each lasts `--minutes` real minutes so a run takes a few minutes. Every command and
// its answer goes to `<run>/commands.jsonl`; each seat's joins and leaves, in order, to `<run>/run.json`. Fake minds,
// loopback only; the run folder is `.local/activities/programme-<time>/` (private: local addresses).
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';

/** The programme file with each part `minutes` long, back to back, in its own order and at its own places. */
export function shortened(programme, minutes = 1) {
  return { title: programme.title, parts: programme.parts.map((p, i) => ({ ...p, in_min: i * minutes, for_min: minutes })) };
}

/**
 * What a seat does with one `whatson` answer: nothing while it is already where `next` sends it (or `next` is no
 * join), else leave where it is (its join's `to_go`) and then the join. → [words, ...]
 */
export function stepFor(seat, answer) {
  const go = /^join (\S+)$/.exec(String(answer?.next ?? '').trim());
  if (!go || seat.in === go[1]) return [];
  return [...(seat.in ? [String(seat.toGo ?? `leave ${seat.in}`).split(' ')] : []), ['join', go[1]]];
}

/**
 * Whether each seat followed the parts in order: its joins, read from the run, visit `meal` before `dance`, and it was
 * a member of one thing at a time (each join after the leave of the thing before). → {ok, seats: [{name, visits, overlap}]}
 */
export function verdict(seats, { meal, dance }) {
  const out = seats.map((s) => {
    const visits = s.log.filter((e) => e.did === 'join' && e.ok).map((e) => e.id);
    let inside = null, overlap = false;
    for (const e of s.log) {
      if (e.did === 'join' && e.ok) { if (inside) overlap = true; inside = e.id; }
      if (e.did === 'leave' && e.ok) inside = null;
    }
    return { name: s.name, visits, overlap, ok: !overlap && visits.indexOf(meal) >= 0 && visits.lastIndexOf(dance) > visits.indexOf(meal) };
  });
  return { ok: out.every((s) => s.ok), seats: out };
}

async function main() {
  const argv = process.argv.slice(2), opt = (n) => { const k = argv.indexOf(n); return k >= 0 ? argv[k + 1] : undefined; };
  const minutes = Number(opt('--minutes') ?? 1);
  const dir = join(REPO_ROOT, '.local/activities', `programme-${new Date().toISOString().replace(/[:.]/g, '-')}`);
  mkdirSync(dir, { recursive: true });
  const t0 = Date.now(), log = (s) => console.error(`programme: [${Math.round((Date.now() - t0) / 1000)} s] ${s}`);
  const { startEden } = await import('./measure.mjs');
  const eden = await startEden({ dir, n: 3, dress: false, log });
  const run = { startedAt: new Date(t0).toISOString(), client: eden.release.version ?? null, minutes, seats: [] };
  const save = () => writeFileSync(join(dir, 'run.json'), JSON.stringify(run, null, 1));
  try {
    const file = join(dir, 'party.json');
    const programme = shortened(JSON.parse(readFileSync(join(REPO_ROOT, 'content/programmes/party.json'), 'utf8')), minutes);
    writeFileSync(file, JSON.stringify(programme));
    const posted = await eden.god('event', '--programme', file);
    run.posted = posted;
    log(`creator: event --programme -> ${posted.ok ? 'posted' : `REFUSED ${posted.code ?? ''} ${posted.detail ?? ''}`}`);
    if (!posted.ok) throw Error(`the programme was not posted: ${JSON.stringify(posted).slice(0, 300)}`);
    const nodes = (await eden.god('describe')).nodes ?? [];
    const placeOf = (name) => nodes.find((n) => n.name?.toLowerCase() === name.toLowerCase())?.id ?? null;
    run.places = { meal: placeOf(programme.parts[0].place), dance: placeOf(programme.parts.at(-1).place) };
    const until = Date.now() + (programme.parts.length * minutes + 1) * 60_000;
    run.seats = eden.seats.map((s) => ({ name: s.name, in: null, toGo: null, log: [] }));
    await Promise.all(eden.seats.map(async (seat, k) => {
      const me = run.seats[k];
      seat.scenario = 'programme'; seat.phase = 'follow';
      while (Date.now() < until) {
        const on = await seat.cli('whatson');
        for (const words of stepFor(me, on)) {
          const a = await seat.cli(...words);
          const did = words[0] === 'join' ? 'join' : 'leave', id = did === 'join' ? words[1] : me.in;
          me.log.push({ at: Date.now() - t0, did, id, ok: a.ok !== false && !a.code, code: a.code ?? null });
          if (did === 'join' && a.ok !== false) Object.assign(me, { in: words[1], toGo: a.to_go ?? null });
          if (did === 'leave' && a.ok !== false) Object.assign(me, { in: null, toGo: null });
        }
        save();
        await sleep(5000);
      }
    }));
    run.verdict = verdict(run.seats, run.places);
    log(`verdict: ${JSON.stringify(run.verdict)}`);
  } finally {
    save();
    if (argv.includes('--hold')) { log('holding: Ctrl-C to stop'); await new Promise(() => setInterval(() => {}, 1 << 30)); }
    await eden.stop();
  }
  return run.verdict?.ok ? 0 : 1;
}

if (isMain(import.meta.url)) main().then((c) => process.exit(c), (e) => { console.error(`programme: ${e.stack ?? e.message}`); process.exit(1); });
