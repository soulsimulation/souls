// #5921: `stream`, the one event stream an agent's harness watches. One JSON line per event, written whole: first
// every open message and unhandled wake (`replay`), then each new one. It holds the owner's presence while it runs
// (D1; `--no-hold` does not), so no away turn runs beside a live chat. A failure is a line, never a silent retry.

import { randomUUID } from 'node:crypto';
import { STREAM_FATAL, STREAM_KINDS } from '../daemon/stream-lines.mjs';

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
