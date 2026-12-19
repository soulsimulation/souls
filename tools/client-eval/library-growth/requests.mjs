// The same requests in the same rooms, with and without a small addition to the library (#8645). One scripted Soul,
// no mind: for each request it walks to the request's room, looks, asks `find` in the request's words, and goes down
// the answer in its order: it asks each thing named for the act the request wants (the act walks there itself; one
// refused as out of reach is asked again after a walk to the thing), until one is accepted. Each start has its own Soul.
// It never reads which kind is the right one; `kind` in requests.json is only compared with the answer afterwards.
// So it measures what the world and the client offer and accept, not how a mind would choose.
//
//   node tools/client-eval/every-act.mjs run --requests tools/client-eval/library-growth/requests.json --dir .local/<fresh>
//     [--add tools/client-eval/library-growth/addition.json] [--out <rows.json>]
//   node tools/client-eval/library-growth/requests.mjs compare --before a.json,b.json --after c.json,d.json
//
// `sweep` is every-act.mjs's own `finish`, `judge`, `heldIds` and `catalog`, given by it: it is the program that runs, and
// an import of it from here would wait for itself.
//
// A row: `shown` (the things find listed), `more` (those it left out), `rank` (the place in the list of the first thing
// of the request's kind, null: not listed), `accepted` (the first act taken: its kind and place in the list),
// `completed`, `asks` (acts sent), `errors` (refusals before it, by code), `bytes` (every answer read, with `lookBytes`
// and `findBytes` of them), `ms` (request to the act's end), `findMs`, `actMs`.
import { readFileSync } from 'node:fs';
import { isMain } from '../../lib/is-main.mjs';

/** How many of the listed things are tried: the rows `find` gives by default. */
export const TRIED_MOST = 8;
const plain = (k) => String(k ?? '').split('@')[0];
const size = (a) => Buffer.byteLength(JSON.stringify(a ?? null));

async function putBack(seat, undo, id, { finish, heldIds }) {
  if (undo && id) await finish(seat, await seat.cli('act', `${undo}:${id}`, '--wait'));
  await seat.cli('stop');
  const look = await seat.cli('look');
  if (!/^standing/.test(String(look.doing ?? 'standing'))) await seat.cli('act', 'rise', '--wait');
  for (const held of heldIds(look.holding)) await seat.cli('set-down', held, 'here');
}

/** One request made by `seat`. → its row */
export async function ask(seat, q, sweep) {
  const { finish, judge } = sweep;
  const arrive = judge(await finish(seat, await seat.cli('act', `walk:${q.start.join(',')}`, '--wait')));
  const row = { id: q.id, group: q.group, words: q.find, act: q.act, kind: q.kind, ...(arrive.result === 'done' ? {} : { notAtStart: arrive.code ?? arrive.why }) };
  let bytes = 0, accepted = null, completed = false, asks = 0, actMs = null, id = null;
  const errors = {}, t0 = Date.now();
  const cli = async (...words) => { const a = await seat.cli(...words); bytes += size(a); return a; };
  const look = await cli('look'), lookBytes = bytes, tf = Date.now();
  const answer = await cli('find', ...q.find.split(' ')), findMs = Date.now() - tf, findBytes = bytes - lookBytes;
  const found = (answer.found ?? []).filter((f) => f.id);
  for (const [i, f] of found.slice(0, TRIED_MOST).entries()) {
    const t = Date.now(), tryIt = async () => { asks++; return judge(await finish(seat, await cli('act', `${q.act}:${f.id}`, '--wait'))); };
    let v = await tryIt();
    if (/^out.of.reach$/.test(v.code ?? '')) {
      errors[v.code] = (errors[v.code] ?? 0) + 1;
      await finish(seat, await cli('act', `walk:${f.id}`, '--wait'));
      v = await tryIt();
    }
    if (v.result === 'done') { accepted = { place: i + 1, kind: plain(f.kind), name: f.name }; completed = true; actMs = Date.now() - t; id = f.id; break; }
    const code = v.code ?? v.why; errors[code] = (errors[code] ?? 0) + 1;
  }
  const ms = Date.now() - t0;
  await putBack(seat, q.undo, id, sweep);
  const rank = found.findIndex((f) => plain(f.kind) === q.kind);
  return { ...row, shown: found.length, more: answer.more ?? 0, tied: answer.tied ?? 0, kinds: found.map((f) => plain(f.kind)), names: found.map((f) => f.name), rank: rank < 0 ? null : rank + 1,
    accepted, completed, asks, errors, bytes, lookBytes, findBytes, ms, findMs, actMs };
}

/** The places requests start from: one Soul each, the same in both arms. */
export const startsOf = (set) => [...new Set(set.requests.map((q) => String(q.start)))];

/** The run: the old requests, then (with the addition) the new ones; and the size of the whole catalog as it is read. */
export const requesting = (set, { added, sweep }) => async ({ seats, log }) => {
  const wanted = set.requests.filter((q) => added || q.group !== 'new'), rows = new Map();
  await Promise.all(startsOf(set).map(async (start, i) => {
    for (const q of wanted.filter((q) => String(q.start) === start)) {
      const r = await ask(seats[i], q, sweep);
      rows.set(r.id, r);
      log(`${r.id}: ${r.completed ? `${r.accepted.kind} at ${r.accepted.place} of ${r.shown}` : 'NOT DONE'} ${JSON.stringify(r.errors)} ${r.bytes} B ${r.ms} ms`);
    }
  }));
  const all = await sweep.catalog(seats[0]);
  return { rows: wanted.map((q) => rows.get(q.id)), catalog: { kinds: all.length, acts: all.reduce((n, k) => n + (k.offers ?? []).length, 0), bytes: size(all) } };
};

const median = (v) => { const s = v.filter((x) => x != null).sort((a, b) => a - b); return s.length ? (s[(s.length - 1) >> 1] + s[s.length >> 1]) / 2 : null; };
const sum = (v) => v.reduce((a, b) => a + b, 0);
/** What must be the same for a case to count as unchanged: what it was shown, what was taken, and the refusals. */
const outcome = (r) => JSON.stringify([r.kinds, r.rank, r.accepted?.kind ?? null, r.accepted?.place ?? null, r.completed, r.errors]);
const cell = (r) => ({ shown: r.shown + r.more, rank: r.rank, accepted: r.accepted, completed: r.completed, asks: r.asks, errors: r.errors, findBytes: r.findBytes, bytes: r.bytes });

/** The repeats of both arms, case by case. A case whose repeats differ within an arm is `unsteady`: it is listed, and a
 *  difference between the arms is then not laid to the addition. → [{id, group, before, after, ms, changed, unsteady}] */
export function compare(before, after) {
  const of = (runs, id) => runs.map((r) => r.rows.find((x) => x.id === id)).filter(Boolean);
  const ids = [...new Set([...before, ...after].flatMap((r) => r.rows.map((x) => x.id)))];
  return ids.map((id) => {
    const b = of(before, id), a = of(after, id), steady = (rs) => new Set(rs.map(outcome)).size <= 1;
    return { id, group: (b[0] ?? a[0]).group, words: (b[0] ?? a[0]).words, before: b[0] ? cell(b[0]) : null, after: a[0] ? cell(a[0]) : null,
      ms: { before: median(b.map((r) => r.ms)), after: median(a.map((r) => r.ms)), findBefore: median(b.map((r) => r.findMs)), findAfter: median(a.map((r) => r.findMs)) },
      changed: !!b.length && !!a.length && outcome(b[0]) !== outcome(a[0]), unsteady: !steady(b) || !steady(a) };
  });
}

/** One arm's line for one group, over all its repeats. */
export function totals(runs, group) {
  const rows = runs.flatMap((r) => r.rows).filter((r) => r.group === group);
  return { tries: rows.length, completed: rows.filter((r) => r.completed).length, first: rows.filter((r) => r.completed && r.asks === 1).length, own: rows.filter((r) => r.accepted?.kind === r.kind).length,
    shown: median(rows.map((r) => r.shown)), all: median(rows.map((r) => r.shown + r.more)), findBytes: median(rows.map((r) => r.findBytes)), bytes: median(rows.map((r) => r.bytes)), refused: sum(rows.flatMap((r) => Object.values(r.errors))),
    findMs: median(rows.map((r) => r.findMs)), actMs: median(rows.map((r) => r.actMs)), ms: median(rows.map((r) => r.ms)) };
}

/** The comparison as tables for the issue. */
export function markdown(before, after) {
  const took = (c) => (!c ? '' : c.completed ? `${c.accepted.kind} (${c.accepted.place})` : 'none'), errs = (c) => (c ? Object.entries(c.errors).map(([k, n]) => `${k} ×${n}`).join(', ') : '');
  const line = (name, t) => `| ${name} | ${t.completed}/${t.tries} | ${t.first} | ${t.own} | ${t.shown} of ${t.all} | ${t.findBytes} | ${t.bytes} | ${t.refused} | ${t.findMs} | ${t.actMs} | ${t.ms} |`;
  const groups = ['old', 'control', 'new'].flatMap((g) => [['before', before], ['after', after]].map(([arm, runs]) => [`${g}, ${arm}`, totals(runs, g)])).filter(([, t]) => t.tries);
  return ['| cases | completed | at the first act | on the kind meant | shown of all found (median) | bytes of find | bytes of all answers | refusals | find ms | act ms | whole ms |', '|---|---|---|---|---|---|---|---|---|---|---|', ...groups.map(([n, t]) => line(n, t)), '',
    '| case | words | found before → after | place of the kind meant | first accepted before | first accepted after | refusals before → after | |', '|---|---|---|---|---|---|---|---|',
    ...compare(before, after).map((c) => `| ${c.id} | ${c.words} | ${c.before?.shown ?? ''} → ${c.after?.shown ?? ''} | ${c.before?.rank ?? ''} → ${c.after?.rank ?? ''} | ${took(c.before)} | ${took(c.after)} | ${errs(c.before)} → ${errs(c.after)} | ${[c.changed && 'changed', c.unsteady && 'unsteady'].filter(Boolean).join(', ')} |`)].join('\n');
}

if (isMain(import.meta.url)) {
  const opt = (n) => { const i = process.argv.indexOf(`--${n}`); return i < 0 ? [] : process.argv[i + 1].split(',').map((f) => JSON.parse(readFileSync(f, 'utf8'))); };
  const before = opt('before'), after = opt('after');
  if (process.argv[2] !== 'compare' || !before.length || !after.length) { console.error('usage: requests.mjs compare --before a.json,b.json --after c.json,d.json'); process.exit(2); }
  console.log(markdown(before, after));
}
