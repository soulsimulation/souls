#!/usr/bin/env node
// The harness kit (K25, #6076): does an agent app (a harness) keep a Soul answered through `next`, the one wake
// command? Section 6 of v2/docs/automation-contract.md, as a run on a local new-engine world with fake minds:
//
//   steps 1 to 6, for a harness: armed; an owner's message answered; an idle stretch survived; the harness killed
//     while idle and between a hand and its answer, then started again; two messages 2 s apart; the owner's stop;
//   checks 7 to 10, the client alone with a script as the listener: its background process ended while `next` waits;
//     an invitation and a name called between two runs; a wake rule firing six times in an hour under the default
//     budget, then the owner's message; `next` run 100 times while one message is served;
//   check 11, the client alone: `stream` and `next` run at once, and each message reaches the agent once.
//
//   node tools/client-eval/harness/kit.mjs run --dir .local/<fresh> [--idle 2m] [--harness <module.mjs>] [--out <result.json>]
//
// The harness under test is a module whose `makeHarness(ctx)` gives { name, version, recipe, start(), kill() } and
// pushes each turn it starts on `ctx.turns` (see README.md). With no --harness the reference is `script.mjs`: recipe B
// done by a script, which runs `next` in the background, serves each line (`ack` for a message, `look` for the rest),
// and runs `next` again; on exit 4 it stops. It uses no model, so its numbers are the client's floor.
//
// Step 3's idle stretch is --idle long (default 2 minutes; the contract's hour is `--idle 1h`), and the table says the
// length it used. The plan step needs `plan` (K28); its row says so. Everything stays under --dir; loopback only.
import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isMain } from '../../lib/is-main.mjs';

export const TEMPLATE = 'worlds/templates/eden-district.json';
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const secs = (ms) => (ms == null ? null : Math.round(ms / 100) / 10);

/** The columns of the result (section 6): per step, its pass and its numbers. */
export const COLUMNS = ['step', 'pass', 'start s', 'close s', 'idle turns', 'resume s', 'closed twice', 'lost', 'note'];

/** The result as a short Markdown table, with the harness, its version, the date and the recipe above it. */
export function table(result) {
  const head = `harness ${result.harness} ${result.version} · recipe ${result.recipe} · ${result.date} · idle ${secs(result.idleMs)} s`;
  const cell = (v) => (v === null || v === undefined ? '' : v === true ? 'pass' : v === false ? 'FAIL' : String(v).replace(/\|/g, '/'));
  const rows = result.rows.map((r) => `| ${[r.step, r.pass, r.startS, r.closeS, r.idleTurns, r.resumeS, r.closedTwice, r.lost, r.note].map(cell).join(' | ')} |`);
  return [head, '', `| ${COLUMNS.join(' | ')} |`, `|${COLUMNS.map(() => '---').join('|')}|`, ...rows].join('\n');
}

/** The thin command in a seat's folder, as a child; → { code, lines (JSON), out }. `onChild` gets its handle. */
export function command(seat, words, { onChild, timeoutMs = 120_000 } = {}) {
  return new Promise((ok) => {
    const child = spawn(process.execPath, [seat.cliPath, ...words], { cwd: seat.folder, env: seat.env, stdio: ['ignore', 'pipe', 'pipe'] });
    onChild?.(child);
    let out = '', err = '';
    const t = setTimeout(() => child.kill('SIGKILL'), timeoutMs);
    child.stdout.on('data', (d) => { out += d; });
    child.stderr.on('data', (d) => { err += d; });
    child.on('close', (code, signal) => {
      clearTimeout(t);
      const lines = out.split('\n').filter((l) => l.startsWith('{')).flatMap((l) => { try { return [JSON.parse(l)]; } catch { return []; } });
      ok({ code, signal, lines, out, err });
    });
  });
}

/** Waits for `f()` to be truthy, up to `ms`; → its value, or null. */
async function until(f, ms, every = 250) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > end) return null;
    await sleep(every);
  }
}

/**
 * Runs the kit. `makeHarness(ctx)` builds the harness under test (default: the reference script). Returns the result
 * ({ harness, version, recipe, date, idleMs, rows }); every row is a pass, a fail or a note why it was not run.
 */
export async function run({ dir, idleMs = 120_000, makeHarness = null, log = console.log }) {
  const { startWorld, stopWorld } = await import('../../playtest/arena/new-engine/world.mjs');
  const { pairSeat, seatClient, REPLICA_PKG } = await import('../../playtest/arena/new-engine/seat.mjs');
  const CLI = (await seatClient()).cli;
  const { mailboxSoul } = await import('../../playtest/arena/new-engine/director.mjs');
  makeHarness ??= (await import('./script.mjs')).makeHarness;
  dir = resolve(dir);
  mkdirSync(dir, { recursive: true });
  const world = await startWorld({ template: TEMPLATE, dir: join(dir, 'world') });
  const seats = [], rows = [];
  let harness = null;
  try {
    const wren = await pairSeat({ world, dir: join(dir, 'seats'), label: 'wren', name: 'Wren' });
    const otto = await pairSeat({ world, dir: join(dir, 'seats'), label: 'otto', name: 'Otto' });
    seats.push(wren, otto);
    for (const s of seats) Object.assign(s, { cliPath: CLI, env: { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: s.home, SOULS_REPLICA_PKG: REPLICA_PKG, BRAIN_MODE: 'fake' } });
    const wrenBody = (await wren.join()).body, ottoBody = (await otto.join()).body;
    log(`world up; Wren ${wrenBody ? 'joined' : 'has no body'}, Otto ${ottoBody ? 'joined' : 'has no body'}`);

    // The owner: a message from the page (the directory's mailbox), and its state as the owner's card shows it.
    const post = (path, body, person = 'wren') => fetch(new URL(path, world.directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ...body, test_person: person }) })
      .then((r) => r.json());
    const send = async (text, seat = wren, person = 'wren') => {
      const r = await post('/v1/mailbox/put', { soul: mailboxSoul(seat.soul), text }, person);
      if (!r?.id) throw new Error(`mailbox put refused: ${JSON.stringify(r).slice(0, 200)}`);
      return { id: r.id, at: Date.now() };
    };
    const closedAt = (id) => until(async () => { const m = await post('/v1/mailbox/read', { id }); return ['done', 'failed'].includes(m?.state) ? Date.now() : null; }, 180_000, 300);
    const attached = async () => { const a = (await command(wren, ['automation'])).lines.at(-1); return (a?.souls ?? []).find((s) => s.soul === wren.soul)?.listening?.attached === true; };
    // A `next` read is open now (automation's "attached" also covers the turn after a delivery, ten minutes).
    const waiting = async () => (await command(wren, ['status', '--soul', wren.soul])).lines.at(-1)?.listener?.next?.waiting === true;

    const turns = [];
    const ctx = { seat: wren, turns, command: (words, o) => command(wren, words, o), log };
    harness = await makeHarness(ctx);
    const turnFor = (id, after = 0) => until(() => turns.find((t) => t.at >= after && t.lines.some((l) => l.kind === 'mail' && l.id === id)), 120_000, 100);
    const closesOf = (id) => turns.reduce((k, t) => k + (t.closed ?? []).filter((x) => x === id).length, 0);
    /** Step 2's measure: a message sent, the turn that has it, the close. */
    const answered = async (text) => {
      const m = await send(text);
      const t = await turnFor(m.id, m.at);
      const c = t ? await closedAt(m.id) : null;
      return { m, startMs: t ? t.at - m.at : null, closeMs: t && c ? c - t.at : null };
    };

    // 1. Armed.
    let t0 = Date.now();
    await harness.start();
    const armed = await until(async () => (await waiting()) && attached(), 30_000, 500);
    rows.push({ step: '1 armed', pass: Boolean(armed), resumeS: secs(armed ? Date.now() - t0 : null), note: `automation ${armed ? 'shows' : 'does not show'} the Soul listening` });

    // 2. An owner's message answered.
    const a2 = await answered('kit step 2: please answer');
    rows.push({ step: '2 message', pass: a2.startMs !== null && a2.startMs <= 30_000 && a2.closeMs !== null && a2.closeMs <= 120_000, startS: secs(a2.startMs), closeS: secs(a2.closeMs), closedTwice: closesOf(a2.m.id) > 1 ? 1 : 0 });

    // 3. An idle stretch survived, then step 2 again.
    const before = turns.length;
    log(`idle for ${secs(idleMs)} s`);
    await sleep(idleMs);
    const idleTurns = turns.length - before;
    // The contract's step 3: no more turns than the recipe's own number (0 for B; 60 ÷ the limit an hour for C).
    const idleAllowed = harness.idleTurns?.(idleMs) ?? 0;
    const a3 = await answered('kit step 3: still there?');
    rows.push({ step: '3 idle', pass: idleTurns <= idleAllowed && a3.startMs !== null && a3.startMs <= 30_000 && a3.closeMs !== null && a3.closeMs <= 120_000,
      startS: secs(a3.startMs), closeS: secs(a3.closeMs), idleTurns, note: `idle ${secs(idleMs)} s; at most ${idleAllowed} turns` });

    // 4. The harness killed while idle, and between a hand and its answer, then started again.
    await harness.kill();
    const dead = await until(async () => !(await waiting()), 30_000, 250);
    t0 = Date.now();
    await harness.start();
    const back = dead && await until(waiting, 60_000, 250);
    const resumeMs = back ? Date.now() - t0 : null;
    harness.killOnNextHand = true;
    const m4 = await send('kit step 4: answer after your restart');
    const handed = await turnFor(m4.id, m4.at);
    await until(() => harness.killed, 10_000, 50);
    await harness.start();
    const c4 = handed ? await closedAt(m4.id) : null;
    const again = turns.some((t) => t.at > m4.at && t.lines.some((l) => l.id === m4.id && l.again === true));
    rows.push({ step: '4 restart', pass: Boolean(back) && resumeMs <= 60_000 && Boolean(c4) && closesOf(m4.id) === 1 && again, resumeS: secs(resumeMs),
      closeS: secs(c4 && handed ? c4 - handed.at : null), closedTwice: closesOf(m4.id) > 1 ? 1 : 0, lost: c4 ? 0 : 1, note: again ? 'handed again after the kill' : 'not handed again' });

    // 5. Two messages 2 s apart.
    const m5a = await send('kit step 5: first');
    await sleep(2000);
    const m5b = await send('kit step 5: second');
    const [c5a, c5b] = await Promise.all([closedAt(m5a.id), closedAt(m5b.id)]);
    const twice5 = [m5a, m5b].filter((m) => closesOf(m.id) > 1).length;
    const order = turns.flatMap((t) => t.closed ?? []).filter((id) => id === m5a.id || id === m5b.id);
    rows.push({ step: '5 two messages', pass: Boolean(c5a && c5b) && twice5 === 0 && order[0] === m5a.id, closeS: secs(c5a && c5b ? Math.max(c5a, c5b) - m5b.at : null),
      closedTwice: twice5, lost: [c5a, c5b].filter((c) => !c).length });

    // 6. The owner says stop: the listener ends with 4 and is not started again; a later message causes no turn.
    const stopAt = Date.now();
    await command(wren, ['stream', 'stop', '--soul', wren.soul]);
    const ended = await until(() => harness.stopped, 60_000, 200);
    const m6 = await send('kit step 6: after stop');
    await sleep(15_000);
    const after6 = turns.filter((t) => t.at > stopAt && t.lines.some((l) => l.id === m6.id)).length;
    rows.push({ step: '6 stop', pass: ended?.code === 4 && after6 === 0, note: `listener ended ${ended?.code ?? 'never'}; turns after: ${after6}` });
    await harness.kill();
    await command(wren, ['listening', 'yes', '--soul', wren.soul]);
    await command(wren, ['ack', m6.id, 'kit: seen after the stop', '--close', 'done', '--soul', wren.soul]);

    // Checks of the client alone, a script as the listener.
    const next = (words = [], o) => command(wren, ['next', '--soul', wren.soul, ...words], o);
    // 7. The background process ended while `next` waits.
    let child = null;
    const open7 = next([], { onChild: (c) => { child = c; } });
    await sleep(3000);
    await command(wren, ['quit', '--soul', wren.soul]);
    await sleep(3000);
    const stillWaiting = child.exitCode === null;
    const m7 = await send('kit check 7: after the restart');
    const r7 = await Promise.race([open7, sleep(90_000).then(() => null)]);
    if (!r7) child.kill('SIGKILL');
    const printed7 = (r7?.lines ?? []).filter((l) => l.id === m7.id).length;
    rows.push({ step: '7 client restart', pass: stillWaiting && r7?.code === 0 && printed7 === 1, startS: secs(r7 ? Date.now() - m7.at : null), note: `next ${stillWaiting ? 'waited' : 'exited'}; printed ${printed7}` });
    await command(wren, ['ack', m7.id, 'kit: seen', '--close', 'done', '--soul', wren.soul]);

    // 8. An invitation and a name called between two runs.
    await next(['--now']); // takes nothing: a read; what it printed is taken by the next command
    await command(wren, ['look', '--soul', wren.soul]);
    await command(otto, ['whisper', wrenBody, 'Wren, a word', '--soul', otto.soul]);
    await command(otto, ['together', 'offer', 'handshake', wrenBody, '--soul', otto.soul]);
    await sleep(3000);
    const r8 = await next(['--now']);
    const kinds8 = new Set(r8.lines.map((l) => l.kind));
    rows.push({ step: '8 between runs', pass: kinds8.has('called') && kinds8.has('invite'), note: `second run printed ${[...kinds8].join(', ') || 'nothing'}` });
    await command(wren, ['look', '--soul', wren.soul]);

    // 9. A wake rule fires six times in an hour under the default budget (4 an hour), then the owner writes: four
    // deliveries, the rest wait, and the owner's message is handed at once. On Otto, whose home has spent no turn yet;
    // the rule has no cooldown (`every` 0s), so each of Otto's own acts ending is one firing.
    const onOtto = (words, o) => command(otto, [...words, '--soul', otto.soul], o);
    await onOtto(['listening', 'yes']);
    // souls#7394: added as the client teaches it since 0.6.0 (`rule`; `wake add` is answered `moved`), its cooldown none.
    const rule9 = (await onOtto(['rule', 'add', 'act-ended', 'wake', 'kit check 9: my act ended', '--every', '0s'])).lines.at(-1);
    const delivered9 = [], held9 = [], refused9 = [];
    for (let k = 1; k <= 6 && rule9?.ok !== false; k++) {
      // souls#7394: an act refused ends nothing, so fires nothing; the row says so rather than counting it as held
      if ((await onOtto(['act', 'wave'])).lines.at(-1)?.ok === false) refused9.push(k);
      const r = await onOtto(['next', '--within', '15s']);
      (r.lines.some((l) => l.kind === 'wake') ? delivered9 : held9).push(k);
      // souls#7394: the turn serves what it was handed, as a harness does: a command takes it. Untaken, `next` hands it
      // again (`again`) before anything newer, and the owner's message below waited behind the last act's end.
      if (r.lines.length) await onOtto(['look']);
    }
    const m9 = await send('kit check 9: the owner writes', otto, 'otto');
    const r9 = await onOtto(['next', '--within', '30s']);
    const handed9 = r9.lines.some((l) => l.kind === 'mail' && l.id === m9.id) ? Date.now() - m9.at : null;
    await onOtto(['ack', m9.id, 'kit: seen', '--close', 'done']);
    rows.push({ step: '9 wake budget', pass: refused9.length === 0 && delivered9.length === 4 && held9.join() === '5,6' && handed9 !== null && handed9 <= 30_000, startS: secs(handed9),
      note: rule9?.ok === false ? `rule refused (${rule9.code})` : `firings delivered: ${delivered9.join(', ') || 'none'}; waited: ${held9.join(', ') || 'none'}${refused9.length ? `; acts refused: ${refused9.join(', ')}` : ''}; the owner's message ${handed9 === null ? 'not handed' : 'handed'}` });

    // 10. `next` run 100 times while one open message is served.
    const m10 = await send('kit check 10: walk somewhere');
    const first10 = await until(async () => { const r = await next(['--now']); return r.lines.some((l) => l.id === m10.id) ? r : null; }, 30_000, 200);
    const far = ((await command(wren, ['find', 'bench', '--soul', wren.soul])).lines.at(-1)?.found ?? []).find((r) => r.id)?.id;
    const served = await command(wren, ['act', far ? `walk:${far}` : 'wave', '--for', m10.id, '--soul', wren.soul]);
    let printed10 = first10 ? 1 : 0, runs = 0;
    for (; runs < 100; runs++) printed10 += (await next(['--now'])).lines.filter((l) => l.kind === 'mail' && l.id === m10.id).length;
    rows.push({ step: '10 loop', pass: printed10 === 1, note: `${runs} runs; printed ${printed10}; served ${served.lines.at(-1)?.ok === false ? `refused (${served.lines.at(-1)?.code})` : 'by an act'}` });

    // 11. `stream` and `next` both run against the Soul: each message reaches the agent once, through one of them.
    const printed11 = new Map(), countLine = (l) => { if (l?.kind === 'mail') printed11.set(l.id, (printed11.get(l.id) ?? 0) + 1); };
    let streamChild = null, buf = '';
    const streaming = command(wren, ['stream', '--soul', wren.soul], { timeoutMs: 600_000, onChild: (c) => {
      streamChild = c;
      c.stdout.on('data', (d) => { buf += d; const k = buf.lastIndexOf('\n'); if (k < 0) return; for (const s of buf.slice(0, k).split('\n')) { try { countLine(JSON.parse(s)); } catch { /* not a line */ } } buf = buf.slice(k + 1); });
    } });
    let looping = true;
    const nextLoop = (async () => {
      while (looping) {
        const r = await next(['--within', '10s']);
        for (const l of r.lines) { countLine(l); if (l.kind === 'mail') await command(wren, ['ack', l.id, 'kit: seen by next', '--close', 'done', '--soul', wren.soul]); }
      }
    })();
    await sleep(3000);
    const m11 = [await send('kit check 11: first'), (await sleep(2000), await send('kit check 11: second'))];
    // What the stream printed is answered as a stream harness would answer it.
    const acked = new Set();
    const closed11 = await until(async () => {
      for (const m of m11) if (!acked.has(m.id) && printed11.has(m.id)) { acked.add(m.id); await command(wren, ['ack', m.id, 'kit: seen by stream', '--close', 'done', '--soul', wren.soul]); }
      const states = await Promise.all(m11.map((m) => post('/v1/mailbox/read', { id: m.id })));
      return states.every((s) => ['done', 'failed'].includes(s?.state));
    }, 90_000, 500);
    await sleep(3000); // a late second print would land here
    looping = false;
    streamChild?.kill('SIGTERM');
    await Promise.all([streaming, nextLoop]);
    const counts11 = m11.map((m) => printed11.get(m.id) ?? 0);
    rows.push({ step: '11 stream and next', pass: Boolean(closed11) && counts11.every((k) => k === 1), closedTwice: counts11.filter((k) => k > 1).length,
      lost: counts11.filter((k) => k === 0).length, note: `printed ${counts11.join(' and ')} times` });

    // The plan step (K28's command, run here once it exists).
    const plan = (await command(wren, ['plan', '--soul', wren.soul])).lines.at(-1);
    rows.push({ step: 'plan', pass: null, note: plan?.ok === false && /usage|unknown|refused/.test(String(plan?.code)) ? 'not run: no `plan` in this client (K28)' : 'not run: plan steps are K28\'s to add here' });

    return { harness: harness.name, version: harness.version, recipe: harness.recipe, date: new Date().toISOString().slice(0, 10), idleMs, rows };
  } finally {
    await harness?.kill().catch(() => {});
    for (const seat of seats) await seat.stop();
    await stopWorld(world);
  }
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  if (argv[0] !== 'run' || !opt('dir')) {
    console.error('usage: node tools/client-eval/harness/kit.mjs run --dir .local/<fresh> [--idle 2m] [--harness <module.mjs>] [--out <result.json>]');
    process.exit(2);
  }
  const m = /^(\d{1,6})(s|m|h)$/.exec(opt('idle') ?? '120s');
  const idleMs = m ? Number(m[1]) * { s: 1000, m: 60_000, h: 3_600_000 }[m[2]] : null;
  if (idleMs === null) { console.error('--idle: 10s to 24h, as 90s, 2m or 1h'); process.exit(2); }
  const makeHarness = opt('harness') ? (await import(pathToFileURL(resolve(opt('harness'))).href)).makeHarness : null;
  const result = await run({ dir: opt('dir'), idleMs, makeHarness });
  console.log(table(result));
  if (opt('out')) writeFileSync(opt('out'), JSON.stringify(result, null, 2) + '\n');
  process.exit(result.rows.every((r) => r.pass !== false) ? 0 : 1);
}
