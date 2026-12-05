#!/usr/bin/env node
// Actual wall-clock scheduled-headless baseline. The stand-in has no model and
// only says its assigned marker. This does not prove a director or dispatcher.
import { execFileSync } from 'node:child_process';
import { appendFileSync, existsSync, writeFileSync } from 'node:fs';
import { loadavg } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL, fileURLToPath } from 'node:url';
import { outputFolder, ROOT } from './run.mjs';

export function quietMachine() {
  const commands = execFileSync('ps', ['-axo', 'comm='], { encoding: 'utf8' }).split('\n');
  const build = commands.some(s => /(?:^|\/)(?:cargo|rustc|rust-lld|cc1|clang|ld|vite)$/.test(s.trim()));
  const load = loadavg()[0];
  return { quiet: !build && load < 10, build, load };
}

export function artifacts({ checkout, bin, pkg, web }) {
  if (!checkout || !bin || !pkg || !web) throw Error('Prebuilt --checkout, --bin, --pkg and --web are required; this runner never builds.');
  for (const file of [join(bin, 'worldd'), join(bin, 'gatewayd'), join(bin, 'directoryd'), join(bin, 'testworld'), join(bin, 'assets-check'), join(pkg, 'replica.js'), join(web, 'index.html')]) if (!existsSync(file)) throw Error('A required pinned artifact is missing.');
}

export async function plumbing({ checkout = ROOT, bin, pkg, web, out, due = [60, 300], count = 8, quietWindow = false, pollSeconds = 2, signal = null } = {}) {
  if (!quietWindow) throw Error('A coordinator-confirmed quiet window is required for a measured run.');
  if (count < 8 || count > 32) throw Error('Use 8 to 32 isolated Souls.');
  if (!due.length || due.some(n => !Number.isFinite(n) || n < 1) || new Set(due).size !== due.length) throw Error('Due times must be unique positive seconds.');
  artifacts({ checkout, bin, pkg, web });
  const gate = quietMachine(); if (!gate.quiet) throw Error('Machine is busy; no measured run started.');
  out = outputFolder(out);
  const shared = relative => import(pathToFileURL(join(checkout, relative)).href);
  const [{ startWorld, stopWorld }, { pairSeat, seatEnv, CLI }, { streamViewer, closeViewers }, { run }] = await Promise.all([
    shared('tools/playtest/arena/new-engine/world.mjs'), shared('tools/playtest/arena/new-engine/seat.mjs'), shared('tools/playtest/observer/new-engine/stream.mjs'), shared('tools/playtest/lib/proc.mjs'),
  ]);
  const journal = row => appendFileSync(join(out, 'plumbing.jsonl'), JSON.stringify(row) + '\n');
  const seats = [], turns = [], events = [], checks = [];
  let world, viewer, measured = true, began;
  const check = (name, status, detail) => checks.push({ name, status, detail });
  const pause = ms => new Promise(ok => setTimeout(ok, ms));
  try {
    world = await startWorld({ checkout, template: 'worlds/templates/hello-hamlet.json', dir: join(out, 'world'), env: { V2_BIN: bin, V2_REPLICA_PKG: pkg, V2_WEB: web, BRAIN_MODE: 'fake' }, signal });
    viewer = await streamViewer({ world, pkg });
    for (let i = 0; i < count; i++) {
      signal?.throwIfAborted();
      const seat = await pairSeat({ world, dir: join(out, 'seats'), label: `seat-${i}`, pkg });
      seats.push(seat); await seat.join();
    }
    check('public bodies', await viewer.until(v => seats.every(s => v.node(s.info().body))) ? 'PASS' : 'FAIL', 'All isolated bodies must appear in the public stream.');
    // Drain onboarding events before the measured interval, without an agent turn.
    for (const seat of seats) await seat.cli('pending');
    began = Date.now();
    for (let i = 0; i < due.length; i++) {
      const seat = seats[i % seats.length], at = new Date(began + due[i] * 1000).toISOString();
      const answer = await seat.cli('schedule', 'add', at, 'wake', `away marker ${i}`);
      journal({ type: 'schedule', marker: i, due: due[i], seat: seat.label, ok: answer.ok === true });
      if (answer.ok !== true) throw Error('A baseline wake schedule was refused.');
    }
    const end = began + (Math.max(...due) + 30) * 1000;
    while (Date.now() < end) {
      signal?.throwIfAborted();
      const currentGate = quietMachine(); if (!currentGate.quiet) measured = false;
      for (const seat of seats) {
        const checked = await run(process.execPath, [CLI, 'pending', '--check', '--soul', seat.soul], { cwd: seat.folder, env: seatEnv(seat.home, pkg), envExact: true, maxWallMs: 20_000 });
        journal({ type: 'poll', at: (Date.now() - began) / 1000, seat: seat.label, exit: checked.code, gate: currentGate.quiet });
        if (checked.code === 1) continue;
        if (checked.code !== 0) { measured = false; continue; }
        const pending = await seat.cli('pending');
        if (!pending.wakes?.length) continue; // an unrelated event is not permission for a turn
        const at = (Date.now() - began) / 1000;
        turns.push({ at, seat: seat.label, reasons: pending.wakes.map(w => w.why), tokensIn: 0, tokensOut: 0, standIn: true });
        for (const wake of pending.wakes) {
          const match = /^away marker (\d+)$/.exec(wake.why ?? '');
          if (!match) { measured = false; continue; }
          const marker = Number(match[1]), text = `away marker ${marker} from ${seat.label}`;
          // The test owner's explicit stand-in instruction, not autonomous behavior.
          await seat.cli('say', text);
          const publicSeen = await viewer.until(v => v.said().some(s => s.speaker === seat.info().body && s.words === text), 10_000);
          events.push({ marker, at, seat: seat.label, publicSeen });
          journal({ type: 'stand-in', marker, at, seat: seat.label, publicSeen });
        }
        await seat.cli('look'); // confirm the held wake through the public command
      }
      await pause(Math.max(0, pollSeconds * 1000));
    }
    for (let i = 0; i < due.length; i++) {
      const event = events.find(e => e.marker === i), right = seats[i % seats.length].label;
      check(`wake ${due[i]} seconds`, event?.publicSeen && event.seat === right && event.at >= due[i] && event.at <= due[i] + 10 ? 'PASS' : 'FAIL', event ? `Latency ${(event.at - due[i]).toFixed(3)} seconds; public marker ${event.publicSeen ? 'seen' : 'missing'}.` : 'No observed stand-in marker.');
    }
    check('idle turns', turns.every(t => t.reasons.some(r => /^away marker \d+$/.test(r))) ? 'PASS' : 'FAIL', 'Only the baseline scheduled-headless stand-in is counted. Not a dispatcher idle-hour proof.');
    for (const name of ['director decisions', 'appointment arrival', 'dispatcher and uninstall', 'page film']) check(name, 'UNKNOWN', 'Outside this baseline plumbing run.');
  } catch (error) {
    check('runtime', 'UNKNOWN', 'Runtime failed; local diagnostics retained.'); journal({ type: 'error', message: String(error?.stack ?? error) });
  } finally {
    closeViewers();
    for (const seat of seats) await seat.stop();
    if (world) await stopWorld(world);
  }
  const report = { schema: 'away-plumbing/1', layer: 'real-wall-baseline-stand-in', measured, worldSouls: seats.length, elapsedSeconds: began ? (Date.now() - began) / 1000 : null, checks, turns };
  writeFileSync(join(out, 'plumbing.json'), JSON.stringify(report, null, 2) + '\n');
  return report;
}

if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2), opt = (name, fallback) => { const i = args.indexOf(`--${name}`); return i < 0 ? fallback : args[i + 1]; };
  const controller = new AbortController();
  for (const s of ['SIGINT', 'SIGTERM']) process.once(s, () => controller.abort(Error('Run cancelled.')));
  plumbing({ checkout: opt('checkout', ROOT), bin: opt('bin'), pkg: opt('pkg'), web: opt('web'), out: opt('out', join(ROOT, '.local/away', `wall-${Date.now()}`)), due: String(opt('due', '60,300')).split(',').map(Number), count: Number(opt('souls', '8')), quietWindow: args.includes('--quiet-window'), signal: controller.signal }).then(r => { console.log(JSON.stringify(r)); process.exitCode = !r.measured || r.checks.some(c => c.status === 'FAIL' || c.name === 'runtime') ? 1 : 0; }).catch(() => { console.error('Baseline not started: check pinned artifacts, quiet window, and ignored output folder.'); process.exitCode = 1; });
}
