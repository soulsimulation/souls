// E401.3's two events in the strangers' two-bay case (#5442): one owner interruption and one disconnect. BOTH ARE THIS
// HARNESS'S OWN DESIGN (approved by the coordinator, 30 Nov), NOT T7'S, and every result says so. T7's own code
// has neither (PR #5390: they were left to T9, #5379, which isn't built and has no disconnect), only its uneven think
// times and its late seat, which this case uses as they are. Who and when is drawn from the seed before the run,
// whatever happens in it. Nothing here gives a Soul a step or a hint, and no process or world is stopped or restarted.
//
// - **The interruption:** the seat's owner sends the same message again, word for word, as at the start. The policy is
//   unchanged and reads its owner's message only once, so this can end one of its waits early and no more. It is no
//   proof that an agent can handle an interruption.
// - **The disconnect:** that seat's client reaches the gateway through `gate`, a relay of this run's own on loopback,
//   from its pairing on. The gate closes its connections and takes none for 30 to 80 s. Its client and its policy keep
//   running. Then the gate takes connections again, whatever the Soul is doing, and the client comes back by its own
//   retry (at most 5 s apart, `reconnect.mjs`). That is under the 120 s after which the world takes an away Soul out of
//   its crew (`GONE_AFTER`), so being away isn't meant to let anyone go; if it did, the run's end says so
//   (`souls:member-gone`). A cut or a return that takes 120 s or more is a "harness fault", never a pass. Nothing frees
//   or fixes a Soul: it comes back as it is.
import { createConnection, createServer } from 'node:net';
import { rng } from './strangers-policy.mjs';

/** When the events may start, s after the first seats, and how long the disconnect is, s. */
export const WINDOW = [300, 3000], AWAY = [30, 80];
/** A disconnect this long (s) is a harness fault: the world takes an away Soul out of its crew (`GONE_AFTER`). */
export const MOST = 120;

/** The events for a run of `n` seats (the last one late): two different seats that aren't the late one, each starting
 *  within `window`. */
export function planEvents(seed, n, window = WINDOW) {
  if (!Number.isInteger(seed) || !Number.isInteger(n) || n < 3) throw new Error('a whole seed, and at least two seats that aren\'t late');
  const random = rng(seed * 100 + 77), within = ([lo, hi]) => lo + Math.floor(random() * (hi - lo + 1));
  const first = Math.floor(random() * (n - 1)), second = (first + 1 + Math.floor(random() * (n - 2))) % (n - 1);
  return { interruption: { seat: first, at_s: within(window) }, disconnect: { seat: second, at_s: within(window), for_s: within(AWAY) } };
}

/**
 * A relay on loopback to `gateway` (a `ws://` address): → {url, cut(), open(), backAt: ms or null, refused, close()}.
 * `cut` closes what goes through it and takes nothing more until `open`. `backAt`: when a connection was next taken
 * after `open`, which says the client came back to the gate, not that it signed in (the world's log says that).
 */
export async function gate(gateway, now = Date.now) {
  const to = new URL(gateway), pairs = new Set();
  let shut = false, opened = false;
  const self = { url: null, backAt: null, refused: 0, cutCount: 0 };
  const server = createServer((from) => {
    from.on('error', () => from.destroy());
    if (shut) { self.refused++; from.destroy(); return; }
    const on = createConnection({ host: to.hostname, port: Number(to.port) }), pair = { from, on };
    const end = () => { pairs.delete(pair); from.destroy(); on.destroy(); };
    pairs.add(pair);
    on.on('error', end); on.on('close', end); from.on('close', end);
    on.on('connect', () => { if (opened) self.backAt ??= now(); });
    from.pipe(on); on.pipe(from);
  });
  const drop = () => { for (const p of [...pairs]) { self.cutCount++; p.from.destroy(); p.on.destroy(); } pairs.clear(); };
  await new Promise((ok, no) => { server.once('error', no); server.listen(0, '127.0.0.1', ok); });
  const url = new URL(gateway);
  url.hostname = '127.0.0.1'; url.port = String(server.address().port);
  return Object.assign(self, { url: url.href,
    cut() { shut = true; drop(); },
    open() { shut = false; opened = true; },
    close() { drop(); return new Promise((ok) => server.close(() => ok())); } });
}

/** What of the two events a run didn't reach, each as words; none when both happened whole. */
export function eventsMissing({ interruption: i, disconnect: d }) {
  return [...(i.sent_s === null ? ['the interruption wasn\'t reached'] : i.taken !== true ? ['the interruption\'s message wasn\'t taken'] : []),
    ...(d.cut_s === null ? ['the disconnect wasn\'t reached'] : !d.connectionsClosed ? ['the disconnect had no connection to close'] : d.opened_s === null ? ['the run ended while that seat was away'] : d.back_s === null ? ['that seat\'s client wasn\'t seen to come back'] : [])];
}

/**
 * Runs the plan as the run goes: `tick(s)` (s after the first seats) starts each event at its own time, once. The gate
 * opens by a timer of its own, so nothing the run waits for can make the cut longer. `send()`: the owner's message
 * sent again → whether it was taken. → {`record`, kept in the run's results; `away()`: whether that seat is cut off
 * and not back; `fault()`: why the disconnect makes this run a harness fault, or null}
 */
export function runEvents(plan, { gate: g, send, labels, later = setTimeout, now = Date.now }) {
  const at = { start: null, cut: null, open: null };
  const record = {
    whose: 'both events are this harness\'s own design (#5442), not T7\'s: T7 has only the uneven think times and the late seat',
    interruption: { seat: labels[plan.interruption.seat], planned_s: plan.interruption.at_s, sent_s: null, taken: null, how: 'its owner sent the same message again',
      effect: 'not read (seat logs stay unread); the policy reads its message only once, so this is no proof that an agent can handle an interruption' },
    disconnect: { seat: labels[plan.disconnect.seat], planned_s: plan.disconnect.at_s, planned_for_s: plan.disconnect.for_s, cut_s: null, connectionsClosed: null, opened_s: null, shut_for_s: null, refusedWhileShut: null, back_s: null, gap_s: null,
      how: 'its own client reconnects through the gate; no process or world is stopped or restarted, to come back or to free anyone' },
  };
  const after = (ms) => Math.round((ms - at.start) / 100) / 10, long = (ms) => Math.round((ms - at.cut) / 100) / 10;
  const tick = async (s) => {
    const t = now(), i = record.interruption, d = record.disconnect;
    at.start ??= t - s * 1000;
    if (at.cut === null && s >= d.planned_s) {
      at.cut = t;
      g.cut();
      later(() => { g.open(); at.open = now(); d.refusedWhileShut = g.refused; }, d.planned_for_s * 1000);
      d.cut_s = after(t); d.connectionsClosed = g.cutCount;
    }
    if (at.open !== null && d.opened_s === null) { d.opened_s = after(at.open); d.shut_for_s = long(at.open); }
    if (at.open !== null && g.backAt !== null && d.back_s === null) { d.back_s = after(g.backAt); d.gap_s = long(g.backAt); }
    if (i.sent_s === null && s >= i.planned_s) { i.sent_s = after(t); i.taken = await send().catch(() => false); }
  };
  const back = () => (at.open !== null ? g.backAt : null);
  const fault = () => (at.cut !== null && Math.max(at.open ?? now(), back() ?? now()) - at.cut >= MOST * 1000
    ? `harness fault: the cut, or the client's return, took ${MOST} s or more` : null);
  return { record, tick, fault, away: () => at.cut !== null && back() === null };
}

/** Each time a Soul's client went and came back, from the world's log (world-log.mjs `presence`): s, by the world. */
export function gapsOf(presence) {
  const gone = new Map(), out = [];
  for (const { soul, s, here } of presence) {
    if (!here) gone.set(soul, s);
    else if (gone.has(soul)) { out.push({ soul, away_s: gone.get(soul), here_s: s, gap_s: Math.round((s - gone.get(soul)) * 100) / 100 }); gone.delete(soul); }
  }
  return out;
}

/** Why the world's own record of the gaps makes a run a harness fault, or null. `soul`: whose client is cut off. */
export function gapFault(gaps, soul) {
  if (gaps.some((g) => g.gap_s >= MOST)) return `harness fault: the world had a client away for ${MOST} s or more`;
  return gaps.some((g) => g.soul !== soul) ? 'harness fault: another seat\'s client went away and came back' : null;
}
