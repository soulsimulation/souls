#!/usr/bin/env node
// The dollar cap and the loop stop for the live always-on checks (#6428, #6207, #6096, #6443). The app's binary for
// every chat turn and every Away turn: it runs METER_BIN (the real `claude`, or a stand-in for a dry run) with the
// same arguments, passes its output through, and adds what each call cost to a ledger. A call is refused, with no
// spend, once the ledger reaches METER_CAP_USD, or when METER_LOOP_MOST calls already started in the last minute (a
// loop sign). A refusal writes `stop.json` beside the ledger and answers as the app does when it fails.
//
//   METER_DIR       the ledger's folder (`calls.jsonl`, `stop.json`)
//   METER_CAP_USD   the check's cap, dollars
//   METER_LOOP_MOST calls a minute that count as a loop (default 6)
//   METER_BIN       the binary it stands for (default `claude`)
//
// Cost: the app's `total_cost_usd`. A resumed chat reports its running total, so a session's step is its total less
// the session's last one; a new session (an Away turn) is its own total. Tokens are kept too.
import { spawn } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';

export const LOOP_MOST = 6;

/** The ledger's calls: [{at, session, total, step, tokensIn}]. */
export function ledger(dir) {
  const f = join(dir, 'calls.jsonl');
  return existsSync(f) ? readFileSync(f, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)) : [];
}
export const spent = (calls) => Math.round(calls.reduce((s, c) => s + (c.step ?? 0), 0) * 1e6) / 1e6;
export const stopOf = (dir) => { try { return JSON.parse(readFileSync(join(dir, 'stop.json'), 'utf8')); } catch { return null; } };

/** Why the next call may not start, or null: the cap, a loop, or a stop already written. */
export function refusal(calls, { cap, loopMost = LOOP_MOST, now = Date.now(), stopped = null }) {
  if (stopped) return stopped.why;
  if (spent(calls) >= cap) return `cap: $${spent(calls).toFixed(3)} spent of $${cap}`;
  const lastMinute = calls.filter((c) => now - (c.started ?? c.at) < 60_000).length;
  if (lastMinute >= loopMost) return `loop: ${lastMinute} calls in the last minute (most ${loopMost})`;
  return null;
}

/** This call's step from the app's result: a resumed session's total less its last. */
export function stepOf(calls, session, total) {
  if (total == null) return 0;
  const last = calls.findLast((c) => c.session === session && c.total != null)?.total ?? 0;
  return Math.max(0, Math.round((total - last) * 1e6) / 1e6);
}

/** The app's result in its output: a stream-json `result` line, or a `--output-format json` object. */
export function resultIn(out) {
  for (const l of out.split('\n').reverse()) {
    const t = l.trim();
    if (!t.startsWith('{')) continue;
    try { const j = JSON.parse(t); if (j.type === 'result' || 'total_cost_usd' in j) return j; } catch { /* a partial line */ }
  }
  return null;
}

async function main() {
  const dir = process.env.METER_DIR, cap = Number(process.env.METER_CAP_USD);
  if (!dir || !(cap > 0)) { process.stderr.write('meter: METER_DIR and METER_CAP_USD are required\n'); process.exit(2); }
  mkdirSync(dir, { recursive: true });
  const loopMost = Number(process.env.METER_LOOP_MOST) || LOOP_MOST, bin = process.env.METER_BIN || 'claude';
  const args = process.argv.slice(2), started = Date.now();
  const why = refusal(ledger(dir), { cap, loopMost, now: started, stopped: stopOf(dir) });
  if (why) {
    if (!stopOf(dir)) writeFileSync(join(dir, 'stop.json'), JSON.stringify({ why, at: new Date(started).toISOString() }) + '\n');
    const r = { type: 'result', subtype: 'error_during_execution', is_error: true, result: `stopped by the check's meter: ${why}`, total_cost_usd: 0 };
    process.stdout.write(JSON.stringify(r) + '\n');
    process.exit(1);
  }
  const child = spawn(bin, args, { stdio: ['inherit', 'pipe', 'inherit'], env: process.env });
  let out = '';
  child.stdout.on('data', (d) => { out += d; process.stdout.write(d); });
  // a stopped turn stops its call too, and the call is still entered in the ledger
  for (const sig of ['SIGTERM', 'SIGINT', 'SIGHUP']) process.on(sig, () => child.kill(sig));
  const code = await new Promise((ok) => child.on('close', (c) => ok(c ?? 1)));
  const r = resultIn(out), calls = ledger(dir);
  const session = r?.session_id ?? null, total = r?.total_cost_usd ?? null, u = r?.usage ?? {};
  const row = { at: Date.now(), started, session, total, step: stepOf(calls, session, total), code, away: !args.includes('--resume') && args.includes('json'),
    tokensIn: (u.input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0), tokensOut: u.output_tokens ?? 0 };
  appendFileSync(join(dir, 'calls.jsonl'), JSON.stringify(row) + '\n');
  process.exit(code);
}

if (isMain(import.meta.url)) await main();
