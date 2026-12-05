// #5921: `stream`, the one event stream an agent's harness watches. One JSON line per event, written whole: first
// every open message and unhandled wake (`replay`), then each new one. It holds the owner's presence while it runs
// (D1; `--no-hold` does not), so no away turn runs beside a live chat. A failure is a line, never a silent retry.

import { randomUUID } from 'node:crypto';
import { STREAM_FATAL, STREAM_KINDS } from '../daemon/stream-lines.mjs';
import { cutLine } from './fit.mjs';

/** The presence lease a stream holds (the most the daemon takes) and how often it renews it. */
export const HOLD_LEASE_MS = 60_000, HOLD_RENEW_MS = 10_000;
const BACKOFF_MOST_MS = 30_000;

/** `25m`, `90s`, `1h` or bare seconds, as ms: 10 s to 24 h; else null. */
export function durationMs(text) {
  const m = /^(\d{1,6})(s|m|h)?$/.exec(String(text ?? ''));
  if (!m) return null;
  const ms = Number(m[1]) * { s: 1000, m: 60_000, h: 3_600_000 }[m[2] ?? 's'];
  return ms >= 10_000 && ms <= 86_400_000 ? ms : null;
}

/**
 * Runs a stream until it is stopped (`stream stop`, a signal), `next` printed its first batch, or a fatal error.
 * `ask(req, ms)` asks the daemon; `print(line)` writes one line. Resolves the exit code: 0, or 1 after a fatal error.
 */
export async function stream(ask, print, { soul = null, kinds = STREAM_KINDS, replay = true, hold = true, next = false, heartbeatMs = null, update = null,
  seconds = 60, patienceMs = 10_000, id = randomUUID(), session = randomUUID(), now = () => new Date(), pause = (ms) => new Promise((ok) => setTimeout(ok, ms)), signal } = {}) {
  const line = ({ kind, n, ...rest }) => print({ v: 1, kind, soul, ...rest, n: n ?? null, clientNowUtc: now().toISOString() });
  const watched = new Set(kinds);
  let held = false, renewing = null, beating = null;
  const claim = async (step) => {
    try { const r = await ask({ op: 'presence', do: step, sessionId: session, leaseMs: HOLD_LEASE_MS }, patienceMs); held = r?.ok === true; return r; }
    catch (e) { held = false; return { ok: false, code: e.code ?? 'failed' }; }
  };
  const ended = new Promise((ok) => { if (signal?.aborted) ok(); else signal?.addEventListener('abort', () => ok(), { once: true }); });
  const finish = async (code) => {
    clearInterval(renewing); clearInterval(beating);
    if (hold) await ask({ op: 'presence', do: 'release', sessionId: session }, patienceMs).catch(() => {});
    return code;
  };
  if (hold) {
    const first = await claim('claim');
    if (first?.ok !== true) line({ kind: 'error', code: first?.code ?? 'presence', detail: 'presence was not held: away turns may run beside this chat', fatal: false });
    // A lease that lapsed (the computer slept) is claimed again; a stop releases it and ends the stream at its read.
    renewing = setInterval(async () => { const r = await claim('renew'); if (r?.ok !== true) await claim('claim'); }, HOLD_RENEW_MS);
    renewing.unref?.();
  }
  if (heartbeatMs) { beating = setInterval(() => line({ kind: 'heartbeat', presence: held ? 'held' : 'none' }), heartbeatMs); beating.unref?.(); }
  const told = update ? await Promise.resolve(update).catch(() => null) : null;
  if (told && watched.has('update')) line({ kind: 'update', from: told.from ?? null, to: told.to ?? null, say: 'a newer client is served: run `upgrade`, then tell your owner the new version' });
  const printed = new Set(), failed = new Set();
  let since, daemon, backoff = 1000;
  for (;;) {
    const asking = ask({ op: 'stream', stream: id, session: hold ? session : undefined, kinds: [...watched], seconds, ...(since !== undefined ? { since } : { replay }) }, seconds * 1000 + patienceMs)
      .catch((e) => ({ ok: false, code: e.code ?? 'failed', detail: String(e.message ?? e).slice(0, 200) }));
    const got = await Promise.race([asking, ended.then(() => null)]);
    if (got === null) return finish(0);
    if (got?.ok !== true) {
      const code = String(got?.code ?? 'failed'), fatal = STREAM_FATAL.has(code);
      // Once per code, so a crash is never silent and a long outage is one line.
      if (!failed.has(code)) { failed.add(code); if (watched.has('error') || fatal) line({ kind: 'error', code, detail: got?.detail ?? null, fatal }); }
      if (fatal) return finish(1);
      since = undefined;
      if (await Promise.race([pause(backoff).then(() => false), ended.then(() => true)])) return finish(0);
      backoff = Math.min(backoff * 2, BACKOFF_MOST_MS);
      continue;
    }
    if (failed.size && watched.has('daemon')) line({ kind: 'daemon', what: 'connected', after: [...failed] });
    failed.clear(); backoff = 1000;
    // Another daemon than the last (restarted): its cursor means nothing here; its open messages are read again.
    const same = daemon === undefined || got.daemon === daemon;
    if (!same && watched.has('daemon')) line({ kind: 'daemon', what: 'restarted' });
    [since, daemon] = [same ? got.cursor : undefined, got.daemon];
    let batch = 0;
    for (const l of got.lines ?? []) {
      // A message is printed once per stream; replayed again only to a new stream (a restarted watcher).
      if (l.kind === 'mail') { if (printed.has(l.id)) continue; printed.add(l.id); }
      line(l); batch++;
    }
    if (got.stopped) { line({ kind: 'stopped', say: 'stream stop: this listener ended; it starts again only when your owner asks' }); return finish(0); }
    if (next && batch > 0) return finish(0);
  }
}

/** K25: `next`'s exit codes (v2/docs/automation-contract.md section 2). */
export const NEXT_EXIT = { items: 0, nothing: 3, stopped: 4, cannot: 1, usage: 2 };
/** How long one read of `next` waits at the daemon before it asks again (a daemon that restarted is found by then). */
export const NEXT_READ_S = 45;

/**
 * K25 (#6076): `next`, the one wake command. Blocks until at least one item needs a model turn for one of `souls`
 * (`[{ soul, ask }]`), prints those items once and resolves 0; run again, it continues from the daemon's saved queue.
 * `within` (ms) gives up with 3; `now` never blocks (3 when nothing waits). 4: stopped (the owner said stop, or a newer
 * listener took over); 1: the Soul cannot go on (not paired, token refused). A daemon that restarts, a lost connection
 * or a sleeping computer are waited through. With several Souls the first to answer wins and the other reads are
 * dropped: a reader that closed takes nothing, and what was handed to it is handed again at once to the next run.
 * K47 (#6181): `chars`, a character budget: the daemon hands only what fits it and leaves the rest waiting for the next
 * run; a last `cut` line counts what it left.
 */
export async function next(souls, print, { within = null, now = false, chars = null, listener = randomUUID(), readS = NEXT_READ_S, patienceMs = 10_000,
  clock = () => new Date(), pause = (ms) => new Promise((ok) => setTimeout(ok, ms)), signal } = {}) {
  const until = within === null ? null : Date.now() + within;
  const done = new AbortController();
  signal?.addEventListener('abort', () => done.abort(), { once: true });
  const ended = new Promise((ok) => { if (done.signal.aborted) ok(); else done.signal.addEventListener('abort', () => ok(), { once: true }); });
  const line = (soul, { n: _n, ...rest }) => print({ v: 1, ...rest, soul, clientNowUtc: clock().toISOString() });
  const one = async ({ soul, ask }) => {
    let start = true, backoff = 1000;
    for (;;) {
      const left = until === null ? Infinity : until - Date.now();
      if (left <= 0) return { code: NEXT_EXIT.nothing, soul };
      const seconds = now ? 0 : Math.max(1, Math.min(readS, Math.ceil(left / 1000)));
      const got = await Promise.race([
        ask({ op: 'next', listener, start, now, seconds, ...(chars ? { chars } : {}) }, seconds * 1000 + patienceMs).catch((e) => ({ ok: false, code: e.code ?? 'failed', detail: String(e.message ?? e).slice(0, 200) })),
        ended.then(() => null)]);
      if (got === null) return null;
      if (got?.ok !== true) {
        if (STREAM_FATAL.has(String(got?.code))) return { code: NEXT_EXIT.cannot, soul, error: { kind: 'error', code: got.code, detail: got.detail ?? null, fatal: true } };
        // The daemon restarted or is not answering yet: wait through it, as a new listener of the next one.
        start = true;
        if (await Promise.race([pause(Math.min(backoff, left)).then(() => false), ended.then(() => true)])) return null;
        backoff = Math.min(backoff * 2, 30_000);
        continue;
      }
      start = false; backoff = 1000;
      if (got.superseded) return { code: NEXT_EXIT.stopped, soul, error: { kind: 'stopped', why: 'newer-listener', say: 'a newer listener took over: do not run next again from here' } };
      if (got.stopped) return { code: NEXT_EXIT.stopped, soul, error: { kind: 'stopped', why: 'listening-off', say: 'your owner said stop: run next again only when they ask' } };
      if (got.lines?.length) return { code: NEXT_EXIT.items, soul, lines: got.left ? [...got.lines, cutLine(chars, got.left)] : got.lines };
      if (now) return { code: NEXT_EXIT.nothing, soul };
    }
  };
  const runs = souls.map((s) => one(s).then((r) => { if (r && r.code !== NEXT_EXIT.nothing) done.abort(); return r; }));
  const results = (await Promise.all(runs)).filter(Boolean);
  const first = results.find((r) => r.code === NEXT_EXIT.items) ?? results.find((r) => r.code === NEXT_EXIT.cannot) ?? results.find((r) => r.code === NEXT_EXIT.stopped);
  if (!first) return results.length ? NEXT_EXIT.nothing : NEXT_EXIT.stopped;
  for (const l of first.lines ?? [first.error]) line(first.soul, l);
  return first.code;
}
