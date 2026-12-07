#!/usr/bin/env node
// The yardstick (#6545, contract C15): seconds from an owner's message to the first changed pixel, and from a world
// event to the agent's turn, on a local new-engine world with the production page and fake minds.
//
//   node tools/speed/intent.mjs run --dir <fresh folder> [--runs 10] [--step-ms 5000] [--out speed.json]
//
// The world is old-page.mjs's (apps/web on a new-engine world, the district template, fake minds) with one notice board
// placed about 20 m from where Souls arrive. Two Souls are paired with the served client: Wren, measured, and Otto,
// who calls her. The seat is a script, not a model: it runs `next` in the background, and on the owner's message runs
// today's loop (`pending`, `find notice board`, `act <id> --for <message> --wait`); on anything else, `look`. Model
// time is reported apart, as steps × --step-ms.
//
// Message to pixel, its marks (wall ms, one machine): t0 the mailbox put answers; line `next` prints the `mail` line;
// send the client's trace writes `send`; accepted its first `answer`; part the first public stream part whose entries
// move Wren's body is read (the stream's own files, read as the stream readers read them); pixel the first
// drawn frame in which `__soulsEntity.transportFrame()` shows the body 5 cm or more from where it stood. The split's
// hops: wake (t0 → line), commands (line → the act command starts: the loop's first commands), send (→ send), accepted,
// part, pixel. Event to turn: t0 Otto's `say` naming Wren is answered (Otto's trace), line `next` prints the `called`
// line, turn the script's turn starts. After each run Wren walks back where she stood. Everything stays under --dir;
// loopback only; the result names no path, host or user. It reports; it does not gate.
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { cpus, loadavg } from 'node:os';
import { join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';

export const SCHEMA = 'speed/1';
/** The six marks of a message's way to the screen, in the order they must come. */
export const MARKS = ['t0', 'line', 'send', 'accepted', 'part', 'pixel'];
/** The split's hops: each ends at a mark (`commands` at the act command's start, which is not a mark). */
export const HOPS = ['wake', 'commands', 'send', 'accepted', 'part', 'pixel'];
/** The three marks of a world event's way to the agent's turn. */
export const EVENT_MARKS = ['t0', 'line', 'turn'];
export const INTENT = 'Walk to the notice board.';
/** Today's loop for a named intent: three commands, three model steps (#6429 makes it one). */
export const LOOP = ['pending', 'find notice board', 'act <id> --for <message> --wait'];
/** The board, about 20 m west of where a Soul arrives on the district template (by the commons path). */
export const BOARD = { op: 'place', def: 'core/notice-board@1', name: 'notice-board', p: [-19, 2], r: 1.571 };
export const MOVED_M = 0.05;

const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const quantile = (xs, q) => { const s = [...xs].sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.ceil(q * s.length) - 1)] : null; };
const hex = (b) => Buffer.from(b).toString('hex');

/** A run's marks checked: every mark there and each no earlier than the one before. → {ok, missing, disorder} */
export function checkMarks(marks, names = MARKS) {
  const missing = names.filter((k) => !Number.isFinite(marks?.[k]));
  const disorder = [];
  for (let i = 1; i < names.length; i++) {
    const a = marks?.[names[i - 1]], b = marks?.[names[i]];
    if (Number.isFinite(a) && Number.isFinite(b) && b < a) disorder.push(`${names[i]} before ${names[i - 1]}`);
  }
  return { ok: !missing.length && !disorder.length, missing, disorder };
}

/** A message run's total (t0 → pixel) and split; the split's hops sum to the total. Marks must be checked first. */
export function splitOf(m) {
  const ends = [m.line, m.act, m.send, m.accepted, m.part, m.pixel];
  let from = m.t0;
  const split = {};
  HOPS.forEach((h, i) => { split[h] = ends[i] - from; from = ends[i]; });
  return { total: m.pixel - m.t0, split };
}

/**
 * The `speed/1` result from the runs. `message`: [{marks, bytes}] (marks with `act`); `event`: [{marks}] in the order
 * run; `lags`: live-lag samples (ms). A run with a mark missing or out of order is named in `failures`, not counted.
 */
export function summarise({ message, event, lags = [], stepMs, commit = null, date = null, machine = null }) {
  const failures = [];
  // whole milliseconds (a page's clock gives fractions): rounded marks keep the split's sum exact
  const whole = (m) => Object.fromEntries(Object.entries(m ?? {}).map(([k, v]) => [k, Number.isFinite(v) ? Math.round(v) : v]));
  message = message.map((r) => ({ ...r, marks: whole(r.marks) }));
  const good = message.flatMap((r, i) => {
    const c = checkMarks(r.marks);
    if (!c.ok) { failures.push({ run: i + 1, measure: 'messageToPixel', missing: c.missing, disorder: c.disorder }); return []; }
    if (!Number.isFinite(r.marks.act) || r.marks.act < r.marks.line || r.marks.act > r.marks.send) { failures.push({ run: i + 1, measure: 'messageToPixel', missing: Number.isFinite(r.marks.act) ? [] : ['act'], disorder: Number.isFinite(r.marks.act) ? ['act out of order'] : [] }); return []; }
    return [{ ...splitOf(r.marks), bytes: r.bytes }];
  });
  const turns = event.flatMap((r, i) => {
    const c = checkMarks(r.marks, EVENT_MARKS);
    if (!c.ok) { failures.push({ run: i + 1, measure: 'eventToTurn', missing: c.missing, disorder: c.disorder }); return []; }
    return [{ total: r.marks.turn - r.marks.t0, delivery: r.marks.line - r.marks.t0, start: r.marks.turn - r.marks.line }];
  });
  const totals = good.map((g) => g.total);
  const p50 = quantile(totals, 0.5);
  // the split is the median run's own, so its hops sum to the median
  const median = good.find((g) => g.total === p50) ?? null;
  // The budget's wait: how much longer a later call inside the hour waited to be printed than the first one did.
  const budgetWaitMs = turns.length > 1 ? Math.max(0, Math.max(...turns.slice(1).map((t) => t.delivery)) - turns[0].delivery) : null;
  return {
    schema: SCHEMA, commit, date, runs: message.length, stepMs,
    messageToPixelMs: { p50, max: totals.length ? Math.max(...totals) : null, split: median?.split ?? null, totals },
    commandsPerIntent: LOOP.length,
    modelMsPerIntent: LOOP.length * stepMs,
    bytesPerIntent: quantile(good.map((g) => g.bytes), 0.5),
    eventToTurnMs: { p50: quantile(turns.map((t) => t.total), 0.5), max: turns.length ? Math.max(...turns.map((t) => t.total)) : null, budgetWaitMs,
      split: { delivery: quantile(turns.map((t) => t.delivery), 0.5), start: quantile(turns.map((t) => t.start), 0.5) }, totals: turns.map((t) => t.total) },
    liveLagMs: { p50: quantile(lags, 0.5), max: lags.length ? Math.max(...lags) : null, samples: lags.length },
    machine, failures,
  };
}

/** The result as a short table. */
export function table(r) {
  const s = (ms) => (ms == null ? '-' : (ms / 1000).toFixed(2));
  const m = r.messageToPixelMs, e = r.eventToTurnMs;
  return [
    `${r.schema} · ${r.commit ?? '?'} · ${r.date ?? '?'} · ${r.runs} runs · ${r.machine?.cores ?? '?'} cores, load ${r.machine?.load ?? '?'}`,
    '',
    '| measure | p50 s | max s |', '|---|---|---|',
    `| message to pixel | ${s(m.p50)} | ${s(m.max)} |`,
    ...HOPS.map((h) => `| · ${h} (median run) | ${s(m.split?.[h])} | |`),
    `| event to turn | ${s(e.p50)} | ${s(e.max)} |`,
    `| · delivery (t0 → line) | ${s(e.split.delivery)} | |`,
    `| · start (line → turn) | ${s(e.split.start)} | |`,
    `| · budget's wait | ${s(e.budgetWaitMs)} | |`,
    `| live lag | ${s(r.liveLagMs.p50)} | ${s(r.liveLagMs.max)} |`,
    '',
    `commands per intent ${r.commandsPerIntent} (model time ${s(r.modelMsPerIntent)} s at ${s(r.stepMs)} s a step, not in the numbers) · bytes per intent ${r.bytesPerIntent ?? '-'}`,
    ...r.failures.map((f) => `FAILED run ${f.run} ${f.measure}: ${[...f.missing.map((k) => `no ${k}`), ...f.disorder].join(', ')}`),
  ].join('\n');
}

/**
 * A small CBOR reader for the stream's files: unsigned and negative integers, byte and text strings, arrays, maps and
 * the simple values. Local because nothing outside v2/ imports from it (K14), and v2/tools/readers/readers.mjs, which
 * has the same reader, has no command that gives a part's records.
 */
export function cbor(buf) {
  let i = 0;
  const arg = (info) => {
    if (info < 24) return info;
    if (info > 27) throw new Error(`cbor: length form ${info} is not read here`);
    let v = 0;
    for (let k = 0, n = 1 << (info - 24); k < n; k++) v = v * 256 + buf[i++];
    return v;
  };
  const item = () => {
    if (i >= buf.length) throw new Error('cbor: runs past the end');
    const b = buf[i++], major = b >> 5;
    if (major === 7) { const s = b & 31; if (s === 20) return false; if (s === 21) return true; if (s === 22 || s === 23) return null; throw new Error(`cbor: simple value ${s} is not read here`); }
    const a = arg(b & 31);
    switch (major) {
      case 0: return a;
      case 1: return -1 - a;
      case 2: return buf.subarray(i, (i += a));
      case 3: return buf.subarray(i, (i += a)).toString('utf8');
      case 4: return Array.from({ length: a }, item);
      case 5: { const m = new Map(); for (let k = 0; k < a; k++) m.set(item(), item()); return m; }
      default: throw new Error(`cbor: major type ${major} is not read here`);
    }
  };
  return item();
}

/** The stream pointer's fields this reads (replica::stream::Pointer): newest part, its end, the anchor, the generation. */
export function readPointer(buf) {
  const m = cbor(buf), g = m.get(8);
  return { newest: m.get(1), newestTo: m.get(4), anchorWorld: m.get(5), anchorWallMs: m.get(6), generation: g instanceof Uint8Array ? hex(g) : null };
}

/** The small LZ77 inside a stream part (v2/crates/replica/src/stream/lz.rs `unpack`). */
export function unpack(packed) {
  let at = 0;
  const varint = () => { let n = 0, shift = 0; for (;;) { const b = packed[at++]; if (b === undefined) throw new Error('lz: a length runs past the end'); n += (b & 0x7f) * 2 ** shift; if (b < 0x80) return n; shift += 7; } };
  const size = varint(), out = Buffer.alloc(size);
  let w = 0;
  for (;;) {
    const n = varint();
    if (at + n > packed.length || w + n > size) throw new Error('lz: literals run past the end');
    out.set(packed.subarray(at, at + n), w);
    w += n; at += n;
    const code = varint();
    if (code === 0) break;
    const len = code + 3, offset = varint();
    if (offset === 0 || offset > w || w + len > size) throw new Error('lz: a match points outside what is written');
    for (let j = 0; j < len; j++, w++) out[w] = out[w - offset];
  }
  if (at !== packed.length || w !== size) throw new Error('lz: the packed bytes do not end where they say');
  return out;
}

/** A node id as the client writes it (`<scope hex>-<counter>`), from a record's `[scope, counter]`. */
export const nodeKey = (id) => (Array.isArray(id) && id[0] instanceof Uint8Array ? `${hex(id[0])}-${Number(id[1])}` : null);

/** Whether a stream part's entries move node `body`: a motion sample or a reparent of its own (effects.md rule 3), or
 *  its leave or arrive (rule 14). `bytes`: the part file. */
export function partMoves(bytes, body) {
  const part = cbor(Buffer.from(bytes));
  const t6 = part.get(6);
  if (!t6) return false;
  const entries = cbor(unpack(Buffer.from(t6))).get(2) ?? [];
  return entries.some((e) => {
    if (!(e instanceof Map)) return false;
    const transfer = e.get(9);
    if (transfer instanceof Map && nodeKey(transfer.get(3)) === body) return true;
    return nodeKey(e.get(6)) === body && (e.get(7) ?? []).some((c) => c instanceof Map && (c.get(1) === 7 || c.get(1) === 3));
  });
}

/**
 * Reads the public stream at `base` + `stream` as a page's reader does (the pointer, then every part it names, in order),
 * every `everyMs`, and notes when each part was first read and whether it moves `body`. → {firstMove(after), pointer(),
 * stop()}
 */
export function streamReader({ base, stream, body, everyMs = 50 }) {
  const dir = `/${new URL(stream, base).pathname.replace(/^\/|\/$/g, '')}/`;
  const get = async (path) => { const r = await fetch(new URL(path, base), { cache: 'no-store', signal: AbortSignal.timeout(5000) }); return { status: r.status, body: r.ok ? Buffer.from(await r.arrayBuffer()) : null }; };
  const moves = [];
  let pointer = null, gen, next = null, running = true, errors = 0;
  const loop = (async () => {
    while (running) {
      const began = Date.now();
      try {
        const p = await get(`${dir}pointer`);
        if (p.status === 200) {
          pointer = readPointer(p.body);
          if (pointer.generation !== gen) { next = gen === undefined ? pointer.newest : Math.max(0, (pointer.newest ?? 0) - 20); gen = pointer.generation; }
          for (; pointer.newest != null && next <= pointer.newest && running; next++) {
            const r = await get(`${dir}${gen ? `g/${gen}/` : ''}${next}`);
            if (r.status !== 200) continue;
            const seenAt = Date.now();
            try { if (partMoves(r.body, body)) moves.push({ n: next, seenAt }); } catch { errors++; }
          }
        }
      } catch { errors++; }
      await sleep(Math.max(0, everyMs - (Date.now() - began)));
    }
  })();
  return {
    firstMove: (after) => moves.find((m) => m.seenAt >= after) ?? null,
    pointer: () => pointer,
    errors: () => errors,
    async stop() { running = false; await loop; },
  };
}

/** A command whose output lines are each stamped with the wall time they arrived. → {child, done: Promise<{code, lines: [{at, line}], bytes}>} */
export function stamped(seat, words, { timeoutMs = 24 * 3_600_000 } = {}) {
  const child = spawn(process.execPath, [seat.cliPath, ...words], { cwd: seat.folder, env: seat.env, stdio: ['ignore', 'pipe', 'pipe'] });
  const lines = [];
  let buf = '', bytes = 0;
  child.stdout.on('data', (d) => {
    const at = Date.now();
    bytes += d.length; buf += d;
    for (let k = buf.indexOf('\n'); k >= 0; k = buf.indexOf('\n')) {
      const s = buf.slice(0, k); buf = buf.slice(k + 1);
      if (s.startsWith('{')) { try { lines.push({ at, line: JSON.parse(s) }); } catch { /* not a line */ } }
    }
  });
  child.stderr.on('data', () => {});
  const t = setTimeout(() => child.kill('SIGKILL'), timeoutMs);
  const done = new Promise((ok) => child.on('close', (code) => { clearTimeout(t); ok({ code, lines, bytes }); }));
  return { child, done };
}

/** The client's trace for a seat (`<home>/souls/<soul>/runtime/trace.jsonl`): its records, oldest first. */
export function traceOf(seat) {
  const f = join(seat.home, 'souls', seat.soul, 'runtime', 'trace.jsonl');
  if (!existsSync(f)) return [];
  return readFileSync(f, 'utf8').split('\n').flatMap((l) => { try { return l ? [JSON.parse(l)] : []; } catch { return []; } });
}

/**
 * The scripted seat: `next` in the background; a turn is each time it exits 0. On the owner's message it runs today's
 * loop; on anything else one `look`. Each turn is pushed on `turns` as {lines: [{at, line}], start, act, bytes, end}.
 */
export function scriptSeat(seat, command) {
  const turns = [];
  let running = true, child = null;
  const ask = async (words) => { const r = await command(seat, [...words, '--soul', seat.soul]); return { answer: r.lines.at(-1) ?? null, bytes: r.out.length }; };
  const loop = (async () => {
    while (running) {
      const n = stamped(seat, ['next', '--soul', seat.soul]);
      child = n.child;
      const r = await n.done;
      child = null;
      if (!running) return;
      if (r.code === 4 || r.code === 1 || r.code === 2) { running = false; return; }
      if (r.code !== 0) continue;
      const turn = { lines: r.lines, start: Date.now(), act: null, bytes: r.bytes, end: null };
      turns.push(turn);
      const mail = r.lines.map((l) => l.line).find((l) => l.kind === 'mail' && l.text === INTENT);
      if (mail) {
        turn.bytes += (await ask(['pending'])).bytes;
        const found = await ask(['find', 'notice', 'board']);
        turn.bytes += found.bytes;
        const id = (found.answer?.found ?? [])[0]?.id;
        turn.act = Date.now();
        const acted = id ? await ask(['act', id, '--for', mail.id, '--wait']) : await ask(['ack', mail.id, 'no notice board found', '--close', 'failed']);
        turn.bytes += acted.bytes;
        turn.answer = acted.answer;
      } else {
        for (const l of r.lines.map((x) => x.line).filter((x) => x.kind === 'mail')) await ask(['ack', l.id, 'seen', '--close', 'done']);
        await ask(['look']);
      }
      turn.end = Date.now();
    }
  })();
  return {
    turns,
    async stop() { running = false; child?.kill('SIGKILL'); await loop.catch(() => {}); },
  };
}

/** Waits for `f()` to be truthy, up to `ms`; → its value, or null. */
async function until(f, ms, every = 50) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > end) return null;
    await sleep(every);
  }
}

// In the page: one requestAnimationFrame sampler of the body's drawn place (transportFrame), armed before each t0.
function installSampler({ entity, movedM }) {
  const s = window.__intentYardstick = { entity, base: null, moved: null, armed: false, frames: 0 };
  const tick = () => {
    const e = window.__soulsEntity?.transportFrame?.().entities?.[s.entity];
    if (e?.p) {
      s.frames++;
      s.last = [e.p[0], e.p[1], e.p[2]];
      if (s.armed && !s.moved) {
        if (!s.base) s.base = s.last;
        else if (Math.hypot(s.last[0] - s.base[0], s.last[1] - s.base[1], s.last[2] - s.base[2]) >= movedM) s.moved = performance.timeOrigin + performance.now();
      }
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

/** Runs the yardstick. → the `speed/1` result */
export async function run({ dir, runs = 10, stepMs = 5000, log = console.error }) {
  const { TEMPLATE, command } = await import('../client-eval/harness/kit.mjs');
  const { startOldPage } = await import('../playtest/arena/new-engine/old-page.mjs');
  const { pairSeat, seatEnv, CLI } = await import('../playtest/arena/new-engine/seat.mjs');
  const { mailboxSoul } = await import('../playtest/arena/new-engine/director.mjs');
  const { resolvePlaywright, browsersPath, launchArgs } = await import('../playtest/lib/platform.mjs');
  dir = resolve(dir);
  if (existsSync(dir) && readdirSync(dir).length) throw new Error('--dir must be a fresh folder');
  mkdirSync(dir, { recursive: true });
  browsersPath();
  const pw = resolvePlaywright();
  if (!pw) throw new Error('no Playwright (the viewer\'s, or a global one)');

  let stopping = null;
  const world = await startOldPage({ template: TEMPLATE, add: [BOARD], dir: join(dir, 'world'), log: (s) => log(`old-page: ${s}`) });
  const seats = [];
  let browser = null, reader = null, seat = null, lagTimer = null;
  // stopped from outside (Ctrl-C, SIGTERM): everything started is stopped first
  const quit = () => { stopping ??= cleanup().finally(() => process.exit(130)); };
  const cleanup = async () => {
    if (lagTimer) clearInterval(lagTimer);
    await seat?.stop();
    await reader?.stop();
    await browser?.close().catch(() => {});
    for (const s of seats) await s.stop();
    await world.stop();
  };
  process.once('SIGINT', quit); process.once('SIGTERM', quit);
  try {
    const wren = await pairSeat({ world: world.world, dir: join(dir, 'seats'), label: 'wren' });
    const otto = await pairSeat({ world: world.world, dir: join(dir, 'seats'), label: 'otto' });
    seats.push(wren, otto);
    // named through the client, as an owner's agent names its Soul: the home then knows the name a call is heard by
    for (const [s, name] of [[wren, 'Wren'], [otto, 'Otto']]) {
      Object.assign(s, { cliPath: CLI, env: seatEnv(s.home) });
      const named = (await command(s, ['profile', 'name', name, '--soul', s.soul])).lines.at(-1);
      if (named?.profile?.name !== name) throw new Error(`naming ${name} failed: ${JSON.stringify(named).slice(0, 200)}`);
    }
    const body = (await wren.join()).body;
    await otto.join();
    if (!body) throw new Error('Wren has no body');
    log(`world up; Wren's body ${body}`);

    // the stream the page reads, through the same front door
    const routes = JSON.parse(readFileSync(join(world.world.dir, 'routes.json'), 'utf8'));
    reader = streamReader({ base: world.base, stream: routes.worlds[world.slug].stream, body });

    // the page, open on Wren
    const { args } = launchArgs();
    browser = await pw.chromium.launch({ headless: true, args });
    const page = await (await browser.newContext({ viewport: { width: 1280, height: 720 } })).newPage();
    await page.goto(world.page, { waitUntil: 'domcontentloaded' });
    const soul = await until(() => page.evaluate(() => window.__soulsEntity?.gameFrame?.().souls.find((s) => s.name === 'Wren') ?? null).catch(() => null), 120_000, 500);
    if (!soul) throw new Error('the page does not show Wren');
    log(`page shows Wren (${soul.id})`);
    await page.goto(`${world.page}?follow=1#soul/${soul.id}`, { waitUntil: 'domcontentloaded' });
    const entity = await until(() => page.evaluate((name) => {
      const w = window.__soulsEntity, s = w?.gameFrame?.().souls.find((x) => x.name === name);
      return s && w.transportFrame().entities?.[s.entityId] ? s.entityId : null;
    }, 'Wren').catch(() => null), 120_000, 500);
    if (!entity) throw new Error('the page does not draw Wren\'s body');
    await page.evaluate(installSampler, { entity, movedM: MOVED_M });
    const start = await until(() => page.evaluate(() => window.__intentYardstick.last ?? null), 10_000, 100);
    log(`page open on Wren; she stands at ${start.map((v) => v.toFixed(2)).join(', ')}`);

    // the live lag, once a second: world time now (the pointer's anchor) less the time of the drawn frame
    const lags = [];
    lagTimer = setInterval(async () => {
      const p = reader.pointer();
      const shown = await page.evaluate(() => ({ wall: performance.timeOrigin + performance.now(), s: window.__soulsEntity?.worldSeconds ?? null })).catch(() => null);
      if (!p || typeof shown?.s !== 'number') return;
      lags.push(Math.round((p.anchorWorld / 1000 + (shown.wall - p.anchorWallMs)) - shown.s * 1000));
    }, 1000);

    seat = scriptSeat(wren, command);
    await until(async () => (await command(wren, ['status', '--soul', wren.soul])).lines.at(-1)?.listener?.next?.waiting === true, 30_000, 250);

    const post = (path, b) => fetch(new URL(path, world.world.directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ...b, test_person: 'wren' }) }).then((r) => r.json());
    const turnWith = (pred, after) => until(() => seat.turns.find((t) => t.start >= after && t.lines.some((l) => pred(l.line))), 120_000, 25);
    const message = [], event = [];
    for (let i = 0; i < runs; i++) {
      // Message to pixel
      await page.evaluate(() => Object.assign(window.__intentYardstick, { base: null, moved: null, armed: true }));
      await sleep(200);
      const put = await post('/v1/mailbox/put', { soul: mailboxSoul(wren.soul), text: INTENT });
      const t0 = Date.now();
      if (!put?.id) throw new Error(`mailbox put refused: ${JSON.stringify(put).slice(0, 200)}`);
      const turn = await turnWith((l) => l.kind === 'mail' && l.id === put.id, t0 - 1);
      await until(() => turn?.end, 120_000, 100);
      const trace = traceOf(wren);
      const send = turn?.act ? trace.find((r) => r.k === 'send' && r.t >= turn.act) : null;
      const accepted = send ? trace.find((r) => r.k === 'answer' && r.seq === send.seq && r.t >= send.t) : null;
      const pixel = await until(() => page.evaluate(() => window.__intentYardstick.moved), 10_000, 100);
      const marks = { t0, line: turn?.lines.find((l) => l.line.kind === 'mail' && l.line.id === put.id)?.at ?? null, act: turn?.act ?? null,
        send: send?.t ?? null, accepted: accepted?.t ?? null, part: reader.firstMove(t0)?.seenAt ?? null, pixel };
      await page.evaluate(() => { window.__intentYardstick.armed = false; });
      message.push({ marks, bytes: turn?.bytes ?? null });
      const c = checkMarks(marks);
      log(`run ${i + 1}: message to pixel ${c.ok && marks.act ? `${((marks.pixel - t0) / 1000).toFixed(2)} s` : `FAILED (${[...c.missing.map((k) => `no ${k}`), ...c.disorder].join(', ')})`}`);
      // back where she stood, out of the measure
      if (i === 0) await page.screenshot({ path: join(dir, 'walking.png') }); // for a person to look at: Wren on her way
      await command(wren, ['act', `walk:${start[0].toFixed(2)},${start[2].toFixed(2)}`, '--wait', '--soul', wren.soul]);
      const back = await until(() => page.evaluate((p) => { const l = window.__intentYardstick.last; return l && Math.hypot(l[0] - p[0], l[2] - p[2]) < 0.5; }, start), 15_000, 200);
      if (!back) log(`run ${i + 1}: Wren is not back where she stood; the next run starts from where she is`);
      await sleep(1500);

      // Event to turn: Otto calls Wren by name
      const said = await command(otto, ['say', `Wren, run ${i + 1}: are you there?`, '--soul', otto.soul]);
      const seq = said.lines.at(-1)?.sequence;
      const asked = Date.now();
      const receipt = await until(() => traceOf(otto).find((r) => r.k === 'answer' && r.seq === seq && r.t >= asked - 5000), 30_000, 25);
      const called = await turnWith((l) => l.kind === 'called' && String(l.words ?? '').includes(`run ${i + 1}:`), asked - 5000);
      const em = { t0: receipt?.t ?? null, line: called?.lines.find((l) => l.line.kind === 'called')?.at ?? null, turn: called?.start ?? null };
      event.push({ marks: em });
      const ce = checkMarks(em, EVENT_MARKS);
      log(`run ${i + 1}: event to turn ${ce.ok ? `${((em.turn - em.t0) / 1000).toFixed(2)} s` : `FAILED (${[...ce.missing.map((k) => `no ${k}`), ...ce.disorder].join(', ')})`}`);
      await until(() => called?.end, 30_000, 100);
    }
    clearInterval(lagTimer); lagTimer = null;
    const commit = (() => { try { return execFileSync('git', ['rev-parse', '--short=9', 'HEAD'], { cwd: REPO_ROOT, encoding: 'utf8' }).trim(); } catch { return null; } })();
    return summarise({ message, event, lags, stepMs, commit, date: new Date().toISOString().slice(0, 10),
      machine: { cores: cpus().length, load: Math.round(loadavg()[0] * 100) / 100 } });
  } finally {
    process.off('SIGINT', quit); process.off('SIGTERM', quit);
    if (!stopping) await cleanup();
  }
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  const runs = Number(opt('runs') ?? 10), stepMs = Number(opt('step-ms') ?? 5000);
  if (argv[0] !== 'run' || !opt('dir') || !(runs >= 1 && runs <= 100) || !(stepMs >= 0)) {
    console.error('usage: node tools/speed/intent.mjs run --dir <fresh folder> [--runs 10] [--step-ms 5000] [--out speed.json]');
    process.exit(2);
  }
  const result = await run({ dir: opt('dir'), runs, stepMs });
  console.log(table(result));
  console.log(JSON.stringify(result));
  if (opt('out')) writeFileSync(opt('out'), JSON.stringify(result, null, 2) + '\n');
  process.exit(result.failures.length ? 1 : 0);
}
