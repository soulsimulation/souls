#!/usr/bin/env node
// What a smoke run of the two-bay harness (#5442, `SMOKE-two-bays`) shows about the HARNESS. It says nothing about
// Souls or building, and every line it prints says so. It reads only that run's own results file.
//
//   node smoke-check.mjs <SMOKE-NOT-A-RESULT.json>
//
// Exit 0: every check is as it should be. 1: one isn't, or wasn't read, which is a harness fault or something to look
// at. 2: the results can't be read or aren't a smoke run's. 3: they hold a field or text outside the approved list,
// and then nothing from them is printed.
import { readFileSync } from 'node:fs';
import { isMain } from '../../../lib/is-main.mjs';
import { SMOKE } from './strangers.mjs';

/** The fields a smoke run's results may have. */
const FIELDS = new Set(['mark', 'case', 'seats', 'minutes', 'late_s', 'seed', 'think', 'message', 'pass_s', 'ended', 'seatEnds', 'holderFarthest', 'carriedFarthest', 'starts', 'messages', 'logSizes',
  'clients', 'disconnectedSoul', 'timeline', 'staged', 'layout', 'events', 'soulIds', 'end', 'endBeforeSeats', 'eventsMissing', 'verdict', 'perSeat', 'worldLog', 'gaps', 'failed', 'stopped', 'viewerErrors']);
/** Text no field may have: an address, a personal path, a pairing link, a key or a token. */
const NEVER = /:\/\/|\/(?:home|data|Users|private|tmp)\/|bearer |token|secret|password|approve|pairing code|[?&]code=/i;

/** → {exit, first: [words to report first], checks: [{name, ok, saw}]} */
export function smoke(out) {
  if (!out || typeof out !== 'object' || out.mark !== SMOKE || out.case !== 'SMOKE-two-bays') return { exit: 2, first: [], checks: [] };
  if (Object.keys(out).some((k) => !FIELDS.has(k)) || NEVER.test(JSON.stringify(out))) return { exit: 3, first: [], checks: [] };
  const checks = [], first = [], labels = Object.keys(out.starts ?? {}), d = out.events?.disconnect ?? {}, i = out.events?.interruption ?? {};
  const check = (name, test, saw) => { let ok = false; try { ok = test() === true; } catch { /* not read: not ok */ } checks.push({ name, ok, saw }); };
  const log = out.worldLog ?? {}, gaps = out.gaps ?? null, own = out.soulIds?.[d.seat], late = labels.at(-1);
  check('it can\'t pass and says why', () => out.verdict.pass === false && out.verdict.passed_s === null && out.verdict.notCounted.includes(SMOKE) && out.pass_s === null, { met: out.verdict?.met, pass: out.verdict?.pass, notCounted: out.verdict?.notCounted });
  check('it ended because its time was up', () => out.ended === 'the time was up' && out.failed === undefined, { ended: out.ended, failed: out.failed ?? null });
  check('the relay cut one seat, for the time planned before the run (30 to 80 s)', () => d.connectionsClosed >= 1 && d.planned_for_s >= 30 && d.planned_for_s <= 80 && Math.abs(d.shut_for_s - d.planned_for_s) <= 1 && d.cut_s - d.planned_s >= 0 && d.cut_s - d.planned_s <= 12, d);
  check('its client came back by itself in under 120 s, by the relay', () => d.gap_s >= d.shut_for_s && d.gap_s < 120, { gap_s: d.gap_s, back_s: d.back_s, refusedWhileShut: d.refusedWhileShut });
  check('the world had exactly that one client away, once, for under 120 s', () => log.read && gaps.length === 1 && gaps[0].soul === own && gaps[0].gap_s < 120, { gaps, own });
  const [before, after] = [out.clients?.beforeCut, out.clients?.afterReturn];
  check('every seat\'s client was the same process before the cut and after the return', () => labels.length === 8 && labels.every((l) => before[l].pid > 0 && before[l].pid === after[l].pid && before[l].started === after[l].started), { beforeCut: before ?? null, afterReturn: after ?? null });
  check('each seat\'s policy was started once and ran its whole time', () => labels.length === 8 && labels.every((l) => out.starts[l] === 1 && out.seatEnds[l].why === 'its time ended'), { starts: out.starts, seatEnds: out.seatEnds });
  check('the late seat started late and had its own full time', () => out.seatEnds[late].ran_s >= out.minutes * 60 && out.late_s === 60, { late, ran_s: out.seatEnds?.[late]?.ran_s });
  check('each owner\'s message was sent once, and the interrupted seat\'s once more', () => i.taken === true && labels.every((l) => out.messages[l] === (l === i.seat ? 2 : 1)), { interruption: i, messages: out.messages });
  check('both events happened whole, and are said to be this harness\'s own', () => out.eventsMissing.length === 0 && /not T7's/.test(out.events.whose), { eventsMissing: out.eventsMissing, whose: out.events?.whose });
  const rows = Array.isArray(out.disconnectedSoul) ? out.disconnectedSoul : [], had = rows.filter((r) => r.s < d.cut_s).at(-1), then = rows.filter((r) => r.s >= d.cut_s);
  check('the world kept that Soul: the same body, in the stream throughout, and never taken out of a crew', () => Boolean(had) && [had, ...then].every((r) => r.body === had.body && r.takenOutByTheWorld === false && Array.isArray(r.at)), { readings: rows.length });
  if (had) {
    const parts = (r) => JSON.stringify([r.inCrews, (r.holds ?? []).map((h) => [h.crew, h.part, h.how])]);
    const far = Math.max(0, ...then.filter((r) => Array.isArray(r.at)).map((r) => Math.round(Math.hypot(r.at[0] - had.at[0], r.at[2] - had.at[2]) / 1000)));
    first.push(`the disconnected Soul before the cut: ${JSON.stringify({ s: had.s, at: had.at, inCrews: had.inCrews, holds: had.holds })}`);
    for (const r of then) if (parts(r) !== parts(had) || r.body !== had.body || r.takenOutByTheWorld !== false) { first.push(`ITS CREWS, WHAT IT HOLDS OR ITS BODY WERE DIFFERENT at ${r.s} s: ${JSON.stringify({ body: r.body ?? null, inCrews: r.inCrews ?? null, holds: r.holds ?? null, takenOutByTheWorld: r.takenOutByTheWorld ?? null, way: r.way })}`); break; }
    first.push(`its farthest place from there in the ${then.length} later readings that differ: ${far} mm (its own walks, its crew's and any move count; the reason isn't read)`);
    const gone = out.end?.worldMoves?.memberGone, moves = out.end?.worldMoves?.moves?.filter((x) => x.moved === had.body);
    first.push(`named moves of it by the world in the whole run: ${moves ? JSON.stringify(moves) : 'not read'}; Souls the world took out of a crew in the whole run: ${gone ? JSON.stringify(gone) : 'not read'}`);
  } else first.push('the disconnected Soul before the cut: not read');
  check('the judge, the end report (twice) and every named move were read', () => out.timeline.length > 0 && Number.isInteger(out.verdict.filled) && out.verdict.souls.seen === 8 && [out.end, out.endBeforeSeats].every((e) => e.worldMoves.read === true && e.souls.length === 8 && e.souls.every((s) => Array.isArray(s.at)) && Array.isArray(e.held) && Array.isArray(e.under300mm.pairs) && !e.under300mm.notRead && e.cannotTell.length > 0),
    { filled: out.verdict?.filled, souls: out.verdict?.souls, bay1: out.verdict?.bay1, timeline: out.timeline?.length, moves: out.end?.worldMoves?.read === true ? out.end.worldMoves.moves : 'not read', held: out.end?.held, under300mm: out.end?.under300mm, holderFarthest: out.holderFarthest, viewerErrors: out.viewerErrors ?? 0 });
  check('nobody is called stuck or free; whoever is in a crew, holds a part or has no client is "way out not tested"', () => [out.end, out.endBeforeSeats].every((e) => !/stuck|\bfree\b/.test(JSON.stringify([e.souls, e.held])) && e.souls.every((s) => (s.inCrews.length || s.holds.length || s.clientEnded || s.takenOutByTheWorld === true ? s.way === 'way out not tested' : /no way out was tested/.test(s.way)))),
    { end: out.end?.souls?.map((s) => [s.label, s.way, s.inCrews?.length, s.holds?.length]), beforeSeatsEnded: out.endBeforeSeats?.souls?.map((s) => [s.label, s.way, s.inCrews?.length, s.holds?.length]) });
  const others = labels.map((l) => out.soulIds?.[l]);
  check('the world\'s log was read whole, and each refusal is one of these Souls\'', () => log.read === true && log.leftBytes === 0 && new Set(others).size === 8 && log.refusals.every((r) => others.includes(r.soul)) && others.every((s) => log.presence.some((p) => p.soul === s && p.here)), { read: log.read, why: log.why ?? null, seconds: log.seconds, leftBytes: log.leftBytes, refusals: log.refusals?.length, byCode: log.byCode, refusalsKept: log.refusals, notSouls: log.notSouls, presence: log.presence });
  const sizes = Array.isArray(out.logSizes) ? out.logSizes : [], timed = sizes.filter((x) => typeof x.s === 'number'), a = timed[0], z = timed.at(-1);
  const rate = a && z && z.s > a.s ? (z.bytes - a.bytes) / (z.s - a.s) : null;
  const fastest = timed.reduce((m, x, k) => (k ? Math.max(m, (x.bytes - timed[k - 1].bytes) / (x.s - timed[k - 1].s)) : m), 0);
  check('the log was never cut, and only grew', () => sizes.length > 5 && rate !== null && sizes.every((x, k) => x.cut === false && x.bytes > 0 && (k === 0 || x.bytes >= sizes[k - 1].bytes)),
    { sizes, bytesASecond: rate && Math.round(rate), fastest30s: Math.round(fastest), cutAfterBytes: 64 << 20, bytesAfter3750s: rate && Math.round(a.bytes + rate * 3750), bytesAfter3750sAtTheFastest: Math.round((a?.bytes ?? 0) + fastest * 3750) });
  return { exit: checks.every((c) => c.ok) ? 0 : 1, first, checks };
}

if (isMain(import.meta.url)) {
  const say = (line) => console.log(`${SMOKE} | ${line}`);
  let out = null;
  try { out = JSON.parse(readFileSync(process.argv[2], 'utf8')); } catch { /* said as exit 2 */ }
  const { exit, first, checks } = smoke(out);
  if (exit === 2) say('the results can\'t be read, or aren\'t a smoke run\'s');
  if (exit === 3) say('STOP: the results hold a field or text outside the approved list; nothing from them is printed');
  for (const line of first) say(`REPORT FIRST: ${line}`);
  for (const c of checks) say(`${c.ok ? 'as it should be' : 'NOT AS IT SHOULD BE'}: ${c.name}: ${JSON.stringify(c.saw)}`);
  if (checks.length) say(`${checks.filter((c) => c.ok).length} of ${checks.length} checks are as they should be`);
  process.exit(exit);
}
