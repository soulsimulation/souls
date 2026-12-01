#!/usr/bin/env node
// What one run of the strangers' two-bay case came to (#5442), and whether the job may go on to its next seed. It reads
// the harness's own results file and nothing else, takes a fixed list of its fields, and prints fixed words and counts.
//
//   node strangers-outcome.mjs <strangers.json>
//
// Exit 0: the run ended as a run should (a pass, or its time was up), and every reading is there. Any other exit ends
// the job, with nothing run again: each is a stop rule of its own (STOPS).
import { readFileSync } from 'node:fs';
import { isMain } from '../../../lib/is-main.mjs';

/** Each stop rule, by its exit. The first that holds, in this order, is the run's. */
export const STOPS = {
  20: 'the results could not be read, or say no end that is known',
  12: 'a signal ended the run',
  10: 'a fault ended the run: the world, its layout, a pairing, a message or this harness',
  11: 'the world stopped by itself',
  19: 'harness fault: the cut or the client\'s return took 120 s or more, or another seat\'s client went away and came back',
  13: 'a seat\'s process did not start, stopped early or failed',
  14: 'something that must be read was not: the end of the run, the world\'s moves or the world\'s log',
  15: 'the world moved a Soul that was holding a part',
  16: 'the world took a Soul out of its crew while its client should have been there',
  18: 'a counted holder of a standing part was more than 700 mm from its hands, or was never read',
  17: 'the time was up and the interruption or the disconnect did not happen whole',
};

/** The cases whose results this reads: the two-bay case, and its try case (#5658: the same world, message, goal and
 *  readings, with its own length). Before the try case was listed here, every run of it ended at rule 20 on its
 *  name alone, and none of the rules after it was looked at. */
export const CASES = ['rack-building-two-bays', 'TRY-two-bays'];

const list = (v) => (Array.isArray(v) ? v : null);

/** → {exit, say: [words]} for a run's results. */
export function outcome(out) {
  const stop = (exit, ...more) => ({ exit, say: [`stop rule ${exit}: ${STOPS[exit]}`, ...more] });
  if (!out || typeof out !== 'object' || !CASES.includes(out.case) || typeof out.ended !== 'string') return stop(20);
  if (/^a signal/.test(out.ended)) return stop(12);
  if (out.ended === 'a fault' || out.failed !== undefined) return stop(10);
  if (out.ended === 'the world stopped') return stop(11);
  if (/^harness fault/.test(out.ended)) return stop(19);
  const v = out.verdict, pass = v?.pass === true;
  if (!['a pass', 'the time was up'].includes(out.ended) || !v || pass !== (out.ended === 'a pass') || !Number.isInteger(v.filled)) return stop(20);
  const ends = Object.values(out.seatEnds ?? {});
  // on a pass the harness ends the seats still running; that is no fault of theirs
  if (ends.some((e) => e?.why !== 'its time ended' && !(pass && e?.why === 'ended by the harness')) || (!pass && ends.length !== out.seats)) return stop(13);
  const moves = out.end?.worldMoves, log = out.worldLog;
  // on a pass before the first seats' time there is no reading "before the seats' time": the end is that reading
  const before = out.endBeforeSeats ?? (pass ? out.end : null);
  if (moves?.read !== true || !list(moves.moves) || !list(moves.memberGone) || !list(out.end.souls) || !list(out.end.held) || !list(out.end.under300mm?.pairs) || out.end.souls.length !== out.seats
    || before?.worldMoves?.read !== true || !list(before.worldMoves.memberGone) || log?.read !== true || log.leftBytes !== 0 || !list(log.refusals) || !list(out.gaps) || !list(out.eventsMissing)) return stop(14);
  if (moves.moves.some((x) => x.holdingAPart !== false)) return stop(15);
  if (before.worldMoves.memberGone.length) return stop(16);
  const far = Object.values(out.holderFarthest ?? {});
  if (far.some((x) => typeof x?.mm !== 'number' || !(x.mm <= 700))) return stop(18);
  const counts = `${v.filled} of 26 places filled; ${out.end.souls.filter((s) => s.way === 'way out not tested').length} of ${out.seats} Souls "way out not tested"; ${out.end.held.length} holds; ${moves.moves.length} named moves; ${out.end.under300mm.pairs.length} pairs under 300 mm; ${log.refusals.length} refusals`;
  if (out.eventsMissing.length && !pass) return stop(17, counts);
  return { exit: 0, say: [pass ? `a pass of E401.2${out.eventsMissing.length ? ', but not of E401.3: the interruption and the disconnect (this harness\'s own, not T7\'s) did not both happen' : ''}` : 'no pass: the time was up', counts] };
}

if (isMain(import.meta.url)) {
  let out = null;
  try { out = JSON.parse(readFileSync(process.argv[2], 'utf8')); } catch { /* said as rule 20 */ }
  const { exit, say } = outcome(out);
  for (const line of say) console.log(line);
  process.exit(exit);
}
