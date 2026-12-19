// The same requests in the same rooms, with and without a small addition to the library (#8645). One scripted Soul,
// no mind: for each request it walks to the request's room, looks, asks `find` in the request's words, and goes down
// the answer in its order: it walks to each thing named and asks for the act the request wants, until one is accepted.
// It never reads which kind is the right one; `kind` in requests.json is only compared with the answer afterwards.
// So it measures what the world and the client offer and accept, not how a mind would choose.
//
//   node tools/client-eval/every-act.mjs run --requests tools/client-eval/library-growth/requests.json --dir .local/<fresh>
//     [--add tools/client-eval/library-growth/addition.json] [--out <rows.json>]
//
// A row: `shown` (the things find listed), `more` (those it left out), `rank` (the place in the list of the first thing
// of the request's kind, null: not listed), `accepted` (the first act taken: its kind and place in the list),
// `completed`, `asks` (acts sent), `errors` (refusals before it, by code), `bytes` (every answer read, with `lookBytes`
// and `findBytes` of them), `ms` (request to the act's end), `findMs`, `actMs`.
import { finish, heldIds, judge, catalog } from '../every-act.mjs';

/** How many of the listed things are tried: the rows `find` gives by default. */
export const TRIED_MOST = 8;
const plain = (k) => String(k ?? '').split('@')[0];
const size = (a) => Buffer.byteLength(JSON.stringify(a ?? null));

async function putBack(seat, undo, id) {
  if (undo && id) await finish(seat, await seat.cli('act', `${undo}:${id}`, '--wait'));
  await seat.cli('stop');
  const look = await seat.cli('look');
  if (!/^standing/.test(String(look.doing ?? 'standing'))) await seat.cli('act', 'rise', '--wait');
  for (const held of heldIds(look.holding)) await seat.cli('set-down', held, 'here');
}

/** One request made by `seat`. → its row */
export async function ask(seat, q) {
  const arrive = judge(await finish(seat, await seat.cli('act', `walk:${q.start.join(',')}`, '--wait')));
  const row = { id: q.id, group: q.group, words: q.find, act: q.act, kind: q.kind, ...(arrive.result === 'done' ? {} : { notAtStart: arrive.code ?? arrive.why }) };
  let bytes = 0, accepted = null, completed = false, asks = 0, actMs = null, id = null;
  const errors = {}, t0 = Date.now();
  const cli = async (...words) => { const a = await seat.cli(...words); bytes += size(a); return a; };
  const look = await cli('look'), lookBytes = bytes, tf = Date.now();
  const answer = await cli('find', ...q.find.split(' ')), findMs = Date.now() - tf, findBytes = bytes - lookBytes;
  const found = (answer.found ?? []).filter((f) => f.id);
  for (const [i, f] of found.slice(0, TRIED_MOST).entries()) {
    const walked = judge(await finish(seat, await cli('act', `walk:${f.id}`, '--wait')));
    if (walked.result !== 'done') { const c = `walk ${walked.code ?? walked.why}`; errors[c] = (errors[c] ?? 0) + 1; }
    const t = Date.now(), a = await finish(seat, await cli('act', `${q.act}:${f.id}`, '--wait')), v = judge(a);
    asks++;
    if (v.result === 'done') { accepted = { place: i + 1, kind: plain(f.kind), name: f.name }; completed = true; actMs = Date.now() - t; id = f.id; break; }
    const code = v.code ?? v.why; errors[code] = (errors[code] ?? 0) + 1;
  }
  const ms = Date.now() - t0;
  await putBack(seat, q.undo, id);
  const rank = found.findIndex((f) => plain(f.kind) === q.kind);
  return { ...row, shown: found.length, more: answer.more ?? 0, tied: answer.tied ?? 0, kinds: found.map((f) => plain(f.kind)), names: found.map((f) => f.name), rank: rank < 0 ? null : rank + 1,
    accepted, completed, asks, errors, bytes, lookBytes, findBytes, ms, findMs, actMs };
}

/** The run: the old requests, then (with the addition) the new ones; and the size of the whole catalog as it is read. */
export const requesting = (set, { added }) => async ({ seat, log }) => {
  const rows = [];
  for (const q of set.requests.filter((q) => added || q.group !== 'new')) {
    const r = await ask(seat, q);
    rows.push(r);
    log(`${r.id}: ${r.completed ? `${r.accepted.kind} at ${r.accepted.place} of ${r.shown}` : 'NOT DONE'} ${JSON.stringify(r.errors)} ${r.bytes} B ${r.ms} ms`);
  }
  const all = await catalog(seat);
  return { rows, catalog: { kinds: all.length, acts: all.reduce((n, k) => n + (k.offers ?? []).length, 0), bytes: size(all) } };
};
