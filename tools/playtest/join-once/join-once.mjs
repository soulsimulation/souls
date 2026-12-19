#!/usr/bin/env node
// Join once (#5381, after #5676): a thing with roles that Souls join with one command each and leave with one, on a
// local fake-mind world, as an agent sees it. Each seat reads its own `look`, takes the command its `to_join` line
// gives (the lead role's by name, a plain `join` otherwise), holds, sends `leave <id>`, then walks away on its own.
// Nothing here moves a body or sends a form: each command is the served client's, through the world's own checks.
//
// A case is data (cases.mjs): the entry, where its thing stands, the seats around it, who joins in which role and
// where each walks after leaving. The meal is the first; another activity adds its own case, nothing else.
//
//   node tools/playtest/join-once/join-once.mjs scene --case meal --dir .local/<fresh>      the world files only
//   node tools/playtest/join-once/join-once.mjs run --case meal --dir .local/<fresh> [--film] [--bodies <catalogue>]
//
// `run` starts the old page on a new-engine world (arena/new-engine/old-page.mjs: needs a built apps/web, the viewer's
// character set, the replica package and the release programs, V2_BIN), pairs one served client per seat, and writes
// `report-private.json` (private: local addresses). `--film` takes the world's canvas by the take path, uncut and at
// real speed (`take.mp4`, FILM's size and rate; `take.mp4.json` says what the page drew). `--bodies <catalogue>`
// (v2/tools/import-body/presets.ts --out <dir>) lets a case's people wear presets. Fake minds only; loopback only.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { defOf } from '../../entry/look.mjs';
import { servedRun } from '../lib/served-run.mjs';
import { CASES } from './cases.mjs';

const exec = promisify(execFile);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** The world for a case: the core kit's furniture it names (`core/bench@1`, as Eden places it), and the case's entry
 *  drawn from its looks (`defOf`), placed as the case says. → {template, map, entry}: a genesis template and the map
 *  naming each def's entry (Eden's rows for the furniture). */
export function sceneOf(c) {
  // the case's thing, then its aids (#5881: a whiteboard, a TV, a projector beside a lecture), each drawn from its entry
  const placed = [{ ...c.thing, entry: c.entry }, ...(c.aids ?? [])].map((t) => {
    const entry = JSON.parse(readFileSync(join(REPO_ROOT, t.entry), 'utf8')), def = defOf(entry);
    assert(def, `${t.entry} has no picture (looks.shape)`);
    return { t, entry, def, ref: `core/${entry.kind.split(':')[1]}@1` };
  });
  const at = (s) => ({ name: s.name, p: s.p, ...(s.r !== undefined ? { r: s.r } : {}) });
  const template = {
    schema: 'genesis/1', name: c.title, description: c.description, constants: { extent: 50, ground: 'land' },
    batches: [{ group: `join-once-${c.name}`, ops: [...placed.map(({ def }) => ({ op: 'define', def })),
      ...placed.map(({ t, ref }) => ({ op: 'place', def: ref, ...at(t) })),
      ...c.seats.map((s) => ({ op: 'place', def: s.def, ...at(s) })),
    ] }],
  };
  const eden0 = JSON.parse(readFileSync(join(REPO_ROOT, 'content/worlds/eden/map.json'), 'utf8'));
  const rows = [...eden0.rows.filter((r) => c.seats.some((s) => s.def === r.def)),
    ...placed.map(({ entry, ref }) => ({ def: ref, kind: entry.kind, entry: entry.kind, forms: 'own' }))];
  return { template, map: { ...eden0, rows }, entry: placed[0].entry };
}

/** Writes a case's template, map and the world's facts (v2/tools/import-eden) into `dir`. → {template, map, facts} */
export async function writeScene(c, dir) {
  mkdirSync(dir, { recursive: true });
  const scene = sceneOf(c), template = join(dir, `${c.name}.json`), map = join(dir, `${c.name}-map.json`), facts = join(dir, `${c.name}.facts.json`);
  writeFileSync(template, JSON.stringify(scene.template)); writeFileSync(map, JSON.stringify(scene.map));
  await exec(process.execPath, [join(REPO_ROOT, 'v2/tools/import-eden/export/export.ts'), '--template', template, '--map', map, '--out', facts], { cwd: REPO_ROOT, timeout: 180_000 });
  return { template, map, facts };
}

/** The `to_join` line of `look` that names thing `id`, or null. */
export const lineFor = (look, id) => (look?.to_join ?? []).find((l) => typeof l === 'string' && (l.includes(`(${id},`) || l.includes(`(${id})`))) ?? null;

/** The command a seat takes from its line: the lead role's by name when it asks for one (`join <id> cook`), otherwise
 *  the line's last command (the plain `join <id>`), as the strangers' policy does. null when the line has none. */
export function commandFrom(line, role = null) {
  const cmds = [...String(line ?? '').matchAll(/`([^`]+)`/g)].map((m) => m[1]).filter((c) => /^join /.test(c));
  return (role ? cmds.find((c) => c.split(' ')[2] === role) : cmds.at(-1)) ?? null;
}

/** Who has the floor in a `to_join` line (#6090): a name ('you' for oneself), 'open', or null when the line says
 *  nothing of a floor (an entry whose floor is a role). */
export function floorOf(line) {
  const s = String(line ?? '');
  if (/(^|, )the floor is open\b/.test(s)) return 'open';
  return s.match(/, ([^,()]+?) (?:has|have) the floor\b/)?.[1] ?? null;
}

/** A public end for this exact activity, with its reason and ordinary leave command. */
export function publishedEnd(answer, id, why) {
  return (answer?.events ?? []).find((event) => event.what === 'ended' && event.activity === id
    && event.why === why && event.next === `it is over: \`leave ${id}\``) ?? null;
}

/** The things of kind `kind` (by its plain name) that `look` says this Soul holds (#8219: `holding`, 'nothing' for none). */
export const heldOf = (look, kind) => (Array.isArray(look?.holding) ? look.holding : []).filter((h) => String(h?.kind ?? '').split('@')[0] === kind.split('@')[0]);

/** How far `look` says thing `id` is, metres, from its `here` list (`<name> (<id>, <n> m)`), or null. */
export function metresTo(look, id) {
  for (const h of look?.here ?? []) {
    const m = typeof h === 'string' ? h.match(new RegExp(`\\(${id.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}, ([0-9.]+) m\\)`)) : null;
    if (m) return Number(m[1]);
  }
  return null;
}

/** One seat: a fresh home running the exact client the world serves, paired through the ordinary flow and approved
 *  by a test person. Every command and its answer goes to the report. */
async function pairSeat({ run, world, page, dir, client, name, index, record }) {
  const folder = join(dir, 'people', String(index));
  mkdirSync(folder, { recursive: true });
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: join(folder, '.souls'), BRAIN_MODE: 'fake' };
  const seat = { name, body: null, cli: run.seat(env.SOULS_HOME, async (...words) => {
    const at = Date.now(), r = await exec(process.execPath, [client, ...words], { cwd: folder, env, timeout: 120_000, maxBuffer: 8_000_000 });
    let answer = null;
    for (const line of r.stdout.trim().split('\n').reverse()) { try { answer = JSON.parse(line); break; } catch { /* pair prints its link first */ } }
    assert(answer, `${name} ${words[0]}: no JSON answer`);
    record({ person: name, words, ms: Date.now() - at, answer });
    return answer;
  }) };
  const pairing = await seat.cli('pair', page, '--name', name);
  assert.equal(pairing.step, 'approve', `${name}: owner approval requested`);
  const res = await fetch(new URL('/v1/pair/approve', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: pairing.code, confirm: true, test_person: `join-once-owner-${index}` }) });
  assert.equal(res.status, 200, `${name}: the test owner approves`);
  await seat.cli('start');
  for (let until = Date.now() + 60_000; Date.now() < until; await sleep(250)) {
    const s = await seat.cli('status');
    if (s.connected && !s.syncing && s.body) { seat.body = s.body; seat.soul = s.soul; return seat; }
  }
  throw new Error(`${name}: the paired Soul did not arrive`);
}

/** The film's frame rate and size: the take's own (`take.mp4.json` says what the page drew). */
export const FILM = { fps: 30, size: '1280x720', seconds: 600 };

/** The world filmed by the take path (tools/launch-video/capture.mjs, as the strangers' hall is): the world's canvas on
 *  the GPU, uncut and at real speed, from the case's fixed camera, until stop() (FILM.seconds at most). A screencast of
 *  the page kept about 18 distinct frames a second (#5788). → {stop() → the take's sidecar} */
async function film({ url, dir, camera, log }) {
  const { capture } = await import('../../launch-video/capture.mjs'), { cameraShot } = await import('../../launch-video/scene.mjs');
  let end = null; const until = new Promise((r) => { end = r; });
  const shot = cameraShot({ fixed: { position: camera.eye, target: camera.at, fov: 50 } }, FILM.seconds, 16 / 9);
  let take = null;
  await new Promise((play) => { take = capture({ url, out: join(dir, 'take.mp4'), seconds: FILM.seconds, size: FILM.size, hour: '12:00', shot, fps: FILM.fps, mbps: 8, preset: 'veryfast', until, log, onPlay: play, cameraLog: process.env.LV_TAP === '1' }).catch((e) => { play(); return { failed: String(e.message ?? e) }; }); });
  return { stop: async () => { end(); return take; } };
}

/** A seat's Soul walks to `[x, z]` and puts on body preset `body`, or sets `look` on its default body (#6091: `look
 *  set`), both through its own client; the receipt is read (as the conference's live cast dresses,
 *  stage5/real-agents.mjs). One the world refuses leaves the default body (#5848; each Soul in a different body, Gene 2
 *  Dec), recorded. → what it wears */
async function dress(seat, { body = null, look = null }, [x, z], record) {
  const walked = await seat.cli('walk', `${x},${z}`, '--wait');
  assert.equal(walked.phase, 'done', `${seat.name} walk ${x},${z}: ${walked.phase ?? walked.code}`);
  const words = body ? ['wear', body] : ['look', 'set', look], wears = body ?? `default, look ${look}`;
  const sent = await seat.cli(...words);
  assert(sent.ok === true && Number.isInteger(sent.sequence), `${seat.name}: ${words.join(' ')}: ${sent.code ?? 'not sent'}`);
  for (const until = Date.now() + 20_000; Date.now() < until; await sleep(250)) {
    const r = await seat.cli('receipt', String(sent.sequence));
    const end = r.receipt?.answers?.find((a) => a.answer === 'receipt' || a.answer === 'refused');
    if (end?.answer === 'receipt') return wears;
    if (end) { record({ person: seat.name, words, wears: 'default', refused: end.reason ?? end.detail ?? '' }); return 'default'; }
  }
  throw new Error(`${seat.name}: ${words.join(' ')}: no receipt in 20 s`);
}

/**
 * A case run end to end: the world, the seats, each seat's one join command from its own `look`, the hold, each one's
 * `leave`, then its own walk away and two reads at rest. Asserts as it goes; the report says what each step answered.
 */
export async function runCase(c, { dir, filmIt = false, bodies = null, log = () => {} }) {
  dir = resolve(dir);
  assert(!existsSync(dir), 'use a fresh output folder');
  mkdirSync(dir, { recursive: true });
  const report = { case: c.name, fakeMinds: true, rows: [], seats: {}, complete: false };
  const save = () => { const f = join(dir, 'report-private.json'); writeFileSync(f + '.tmp', JSON.stringify(report, null, 2)); renameSync(f + '.tmp', f); };
  const record = (row) => { report.rows.push({ at: Date.now(), ...row }); save(); };
  const { template, facts } = await writeScene(c, join(dir, 'scene'));
  const { startOldPage } = await import('../arena/new-engine/old-page.mjs');
  let running = null, camera = null;
  const seats = [], run = servedRun({ log });  // #8220: every client and the world end with the run, however it ends
  try {
    assert(bodies || !c.people.some((p) => p.body), 'a case whose people wear presets needs --bodies <catalogue>');
    const starting = startOldPage({ template, facts, dir: join(dir, 'page'), bodies, log, signal: run.signal });
    run.onStop(() => starting.then((w) => w.stop(), () => {}));  // a start that fails has stopped what it started
    running = await starting;
    const config = await fetch(running.page + 'v1/config').then((r) => r.json());
    const served = Buffer.from(await fetch(running.page + 'eden.mjs').then((r) => r.arrayBuffer()));
    assert.equal(createHash('sha256').update(served).digest('hex'), config.soulClient.sha256, 'the served client is the one the world names');
    const client = join(dir, 'served-client.mjs'); writeFileSync(client, served);
    for (const [i, s] of c.people.entries()) seats.push(await pairSeat({ run, world: running.world, page: running.page, dir, client, name: s.name, index: i, record }));
    // by name and kind, as the conference rehearsal finds its lectern: a name alone can match a place of the thing too
    const kind = JSON.parse(readFileSync(join(REPO_ROOT, c.entry), 'utf8')).kind;
    const named = (await seats[0].cli('find', c.thing.name)).found ?? [], found = named.filter((n) => n.name === c.thing.name && n.kind === kind);
    assert.equal(found.length, 1, `one ${c.thing.name} of kind ${kind} in the world; find gave ${JSON.stringify(named.map((n) => [n.name, n.kind]))}`);
    const id = found[0].id;
    report.thing = id; save();
    // #5881: the aid a speaker shows on (`{aid}` in its commands), found as the thing is: by name and kind
    let aid = null;
    for (const a of c.aids ?? []) {
      const aidKind = JSON.parse(readFileSync(join(REPO_ROOT, a.entry), 'utf8')).kind;
      const hits = ((await seats[0].cli('find', a.name)).found ?? []).filter((n) => n.name === a.name && n.kind === aidKind);
      assert.equal(hits.length, 1, `one ${a.name} of kind ${aidKind} in the world`);
      aid ??= hits[0].id;
    }
    const words = (ws) => ws.map((w) => w.replaceAll('{thing}', id).replaceAll('{aid}', aid ?? '{aid}'));
    report.aid = aid; save();
    // each who wears a preset puts it on first, at its own walk's point, clear of the thing and the seats
    for (const [i, seat] of seats.entries()) {
      const p = c.people[i];
      if (p.body || p.look) { report.seats[seat.name] = { body: p.body ?? 'default', ...(p.look ? { look: p.look } : {}), wears: await dress(seat, p, p.away, record) }; save(); }
    }
    if (filmIt) {
      camera = await film({ url: running.page, dir, camera: c.camera, log });
      await sleep(c.settleMs ?? 15_000);
    }
    report.start = Date.now(); save();
    // join: one command each, taken from the Soul's own look, one after another (one form runs on a thing at a time).
    // `inTurn` (#5873): a join that is a whole turn at its own place (a dancer's) is not waited for to its end: the next
    // Soul joins `inTurn` ms after it, while the earlier ones are still dancing. Each turn holds only its own place, so
    // the world takes the next join at once; a place another took on the way is planned again by the client.
    const joining = [], ended = seats.map(() => false);
    for (const [i, seat] of seats.entries()) {
      // #5880: a bystander never joins: it stands at its walk's point (where it was dressed) beside the activity
      if (c.people[i].bystander) { ended[i] = true; report.seats[seat.name] ??= {}; continue; }
      const p = c.people[i], look = await seat.cli('look'), line = lineFor(look, id), cmd = commandFrom(line, p.role ?? null);
      assert(cmd, `${seat.name}: its look offers ${id} with a join command (${line})`);
      let settled = false;
      const joined = seat.cli(...cmd.split(' ')).then((answer) => {
        settled = true; ended[i] = true;
        assert.equal(answer.ok, true, `${seat.name} ${cmd}: ${answer.code ?? answer.note ?? 'refused'}`);
        if (p.role) assert.equal(answer.role, p.role, `${seat.name} holds the ${p.role}`);
        report.seats[seat.name] = { ...report.seats[seat.name], line, command: cmd, role: answer.role, seat: answer.seat ?? null, joinedMs: Date.now() - report.start }; save();
        log(`${seat.name}: ${cmd} -> ${answer.role}${answer.seat ? ` at ${answer.seat}` : ''}`);
      }, (error) => { settled = true; ended[i] = true; throw error; });
      joining.push(joined); joined.catch(() => {}); // its failure is thrown by Promise.all below
      if (!c.inTurn || p.role) { await joined; } else {
        for (const until = Date.now() + c.inTurn; !settled && Date.now() < until;) await sleep(250);
      }
      // its own next command while it holds its place (a dancer's `act dance`), the client's as any agent sends it
      if (p.then) {
        const then = await seat.cli(...words(p.then));
        assert.equal(then.ok, true, `${seat.name} ${p.then.join(' ')}: ${then.code ?? then.detail ?? 'refused'}`);
        report.seats[seat.name].then = { words: p.then, phase: then.phase ?? null }; save();        log(`${seat.name}: ${p.then.join(' ')} -> ${then.phase ?? 'ok'}`);
      }
    }
    // `leavesEarly` (#5873 review): that Soul leaves as soon as its own join has ended, while later joins still run (the
    // others still dancing), and the world lets it go
    // (a name, or several, #5883 review: each in turn)
    for (const early of [c.leavesEarly ?? []].flat()) {
      const k = seats.findIndex((s) => s.name === early);
      assert(k >= 0, `leavesEarly names a person: ${early}`);
      await joining[k];
      const running = ended.filter((e) => !e).length, left = await seats[k].cli('leave', id);
      assert.equal(left.ok, true, `${seats[k].name} leave while ${running} still dance: ${left.code ?? left.note ?? 'refused'}`);
      assert(running > 0, `${seats[k].name} left while others still danced`);
      report.seats[seats[k].name] = { ...report.seats[seats[k].name], left: true, leftWhileRunning: running }; save();
      log(`${seats[k].name}: leave ${id} while ${running} still dance -> left`);
    }
    await Promise.all(joining);
    // #8219: what a member holds once it is seated (the table hand its sit-in dealt into its free hand), read from its own
    // look; the copy follows the world's stream, so read until it shows, 5 s at most
    const holdsNow = async (seat) => {
      let held = [];
      for (const until = Date.now() + 5000; ; await sleep(250)) { held = heldOf(await seat.cli('look'), c.holds); if (held.length || Date.now() > until) return held; }
    };
    if (c.holds) for (const [i, seat] of seats.entries()) {
      if (c.people[i].bystander) continue;
      const held = await holdsNow(seat);
      report.seats[seat.name].held = { seated: held.map((h) => h.id) }; save();
      log(`${seat.name}: seated holding ${held.map((h) => h.id).join(', ') || 'nothing'}`);
      assert.equal(held.length, 1, `${seat.name}: seated, it holds one ${c.holds}`);
    }
    await sleep(c.holdMs);
    // souls#7911: the activity's time ends (`endsAfterMs`). The world's creator posts it in one edit, a calendar entry
    // and its `place` link to the thing (the ops `souls-god.mjs event --place <thing>` sends), ending that long from the
    // world's now; at its end the world tells each member and lets it out by its role's own exit. Nobody sends leave:
    // each reads the end in its own `events` and holds no place.
    if (c.endsAfterMs) {
      const { pairCreator } = await import('../rack-bay/rack-bay.mjs');
      let god = null;
      run.home(join(dir, 'creator/.souls'), () => god?.quit());
      god = await run.starting(pairCreator({ world: running.world, worldDir: running.world.dir, dir }));
      let ground = null;
      for (let i = 0; i < 40 && !ground; i++) {
        ground = ((await god('describe')).nodes ?? []).find((n) => /ground/.test(n.kind ?? ''))?.id ?? null;
        if (!ground) await sleep(500);
      }
      const now = (await god('status')).worldUs;
      assert(ground && Number.isSafeInteger(now), `the creator reads the ground (${ground}) and the world's time (${now})`);
      const end = now + c.endsAfterMs * 1000;
      const ops = [
        { op: 'place', name: 1, kind: 'eden:calendar_entry', in: ground, at: [c.thing.p[0] + 2.5, 0, c.thing.p[2] - 2],
          fields: { 28: now, 29: end, 30: { words: c.title } } },
        { op: 'link', name: 2, type: 'eden:place', ends: [1, id], owner: 0, bare: true },
      ];
      const posted = await god('batch', JSON.stringify(ops));
      assert.equal(posted.ok, true, `the creator posts the tied entry: ${JSON.stringify(posted).slice(0, 300)}`);
      report.entryEnd = { worldUs: end, postedAt: Date.now(), endsAt: Date.now() + c.endsAfterMs }; save();
      log(`creator: the ${c.thing.name}'s time ends in ${c.endsAfterMs / 1000} s`);
      await sleep(c.endsAfterMs);
      for (const seat of seats) {
        let told = null, free = false, look = null;
        for (const until = Date.now() + 30_000; !(told && free) && Date.now() < until; await sleep(1000)) {
          told = ((await seat.cli('events')).events ?? []).find((e) => e.what === 'ended' && e.activity === id && e.why === 'entry-ended') ?? null;
          look = await seat.cli('look');
          free = !look.seat && !String(lineFor(look, id) ?? '').startsWith('you are the');
        }
        report.seats[seat.name] = { ...report.seats[seat.name], told, released: free, left: free, releasedMs: Date.now() - report.entryEnd.endsAt }; save();
        log(`${seat.name}: ${told ? 'told its party ended' : 'NOT told'}; ${free ? 'released' : 'still holds a place'}`);
        assert(told, `${seat.name}: told the ${c.thing.name}'s time ended`);
        assert(free, `${seat.name}: released, it holds no place (${JSON.stringify(look?.seat ?? null)})`);
      }
      await god.quit();
    }
    // #6091: turns, in order (a panel's floor): one person's own command, then who has the floor, read from the
    // observer's own look; `silent` stops a Soul's client while it holds the floor, `back` starts it again. Every
    // member reads the same place before and after the turns (what holds it: a speaker's is the thing itself, a
    // listener's its bench; and how far the thing is when it is not the one holding it): nobody is moved.
    if (c.turns) {
      const at = (name) => { const s = seats.find((x) => x.name === name); assert(s, `a turn names a person: ${name}`); return s; };
      const observer = at(c.observer);
      const places = async () => Object.fromEntries(await Promise.all(seats.map(async (s) => { const l = await s.cli('look'); return [s.name, [l.seat?.id ?? null, metresTo(l, id)]]; })));
      const before = await places();
      report.turns = []; save();
      for (const t of c.turns) {
        const seat = at(t.person), row = { person: t.person, ms: Date.now() - report.start };
        if (t.silent) {
          const quit = await seat.cli('quit');
          row.silent = quit.ok !== false;
          assert(row.silent, `${seat.name} quit: ${JSON.stringify(quit)}`);
        } else if (t.back) {
          await seat.cli('start');
          for (const until = Date.now() + 60_000; !row.back; await sleep(250)) {
            const s = await seat.cli('status');
            if (s.connected && !s.syncing) row.back = true;
            else assert(Date.now() < until, `${seat.name}: its client did not come back`);
          }
        } else {
          const done = await seat.cli(...words(t.words));
          assert(done.ok === true && done.phase === 'done', `${seat.name} ${t.words.join(' ')}: ${JSON.stringify(done)}`);
          Object.assign(row, { words: t.words, phase: done.phase });
        }
        if (t.floor) {
          // the observer's copy follows the world's stream: read until it shows the change, 5 s at most
          for (const until = Date.now() + 5000; ; await sleep(250)) {
            row.floor = floorOf(lineFor(await observer.cli('look'), id));
            if (row.floor === t.floor || Date.now() > until) break;
          }
          assert.equal(row.floor, t.floor, `after ${t.person}'s turn, ${observer.name} reads who has the floor`);
        }
        // #8132: what the thing says after the turn, read by the observer's own `inspect`: its fields (`state`), and
        // who holds each named link (`linked`, people by name: a link from a Soul ends at that Soul, `s_<id>` in status)
        if (t.inspect) {
          const soulOf = (name) => String(at(name).soul ?? '').replace(/^s_/, '');
          const holds = (seen) => Object.entries(t.inspect.state ?? {}).every(([f, v]) => seen?.state?.[f] === v)
            && Object.entries(t.inspect.linked ?? {}).every(([l, names]) => JSON.stringify((seen?.linked?.[l] ?? []).map((e) => e.id)) === JSON.stringify(names.map(soulOf)));
          let seen = null;
          for (const until = Date.now() + 5000; ; await sleep(250)) {
            seen = await observer.cli('inspect', id);
            if (holds(seen) || Date.now() > until) break;
          }
          row.inspect = { state: seen?.state ?? null, linked: seen?.linked ?? null };
          assert(holds(seen), `after ${t.person}'s turn, ${observer.name}'s inspect reads ${JSON.stringify(t.inspect)}: ${JSON.stringify(row.inspect)}`);
        }
        // #8219: between turns every member still holds its hand
        if (c.holds) {
          row.held = Object.fromEntries(await Promise.all(seats.map(async (s) => [s.name, heldOf(await s.cli('look'), c.holds).map((h) => h.id)])));
          for (const s of seats) assert.equal(row.held[s.name].length, 1, `after ${t.person}'s turn, ${s.name} holds its ${c.holds}`);
        }
        report.turns.push(row); save();
        log(`${t.person}: ${t.silent ? 'stops answering' : t.back ? 'answers again' : t.words.join(' ')}${t.floor ? ` -> floor: ${row.floor}` : ''}`);
      }
      const after = await places();
      report.places = { before, after }; save();
      for (const s of seats) {
        assert(before[s.name].some((v) => v !== null), `${s.name} holds a place before the turns`);
        assert.deepEqual(after[s.name], before[s.name], `${s.name} kept its place through the turns`);
      }
    }
    // #5881: a command one sends after the hold, before anyone leaves (a speaker clearing its aid)
    for (const [i, seat] of seats.entries()) {
      const ws = c.people[i].beforeLeave;
      if (!ws) continue;
      const done = await seat.cli(...words(ws));
      assert.equal(done.ok, true, `${seat.name} ${ws.join(' ')}: ${JSON.stringify(done)}`);
      report.seats[seat.name].beforeLeave = { words: ws, phase: done.phase ?? null, events: done.events ?? null }; save();
      log(`${seat.name}: ${ws.join(' ')} -> ${done.phase ?? 'ok'}`);
      await sleep(c.clearedMs ?? 4000);
    }
    // A published end is read by every member, including the lead, before anyone sends leave.
    // `events` is the client's nondestructive public history, so an earlier `wait` cannot erase this proof.
    if (c.endBeforeLeave) {
      for (const seat of seats) {
        const answer = await seat.cli('events');
        const event = publishedEnd(answer, id, c.endBeforeLeave);
        assert(event, `${seat.name}: no published end with reason and ordinary leave for this activity`);
        report.seats[seat.name].publishedEnd = event; save();
      }
    }
    // each one's own leave, then its own walk away (`leaveInTurn`: right after its leave), then two reads at rest that
    // must agree
    const away = async (i, seat) => {
      const to = c.people[i].away, walked = await seat.cli('walk', to.join(','), '--wait');
      assert.equal(walked.phase, 'done', `${seat.name} walk ${to}: ${walked.phase ?? walked.code}`);
      report.seats[seat.name].walk = { to, phase: walked.phase }; save();
    };
    for (const [i, seat] of seats.entries()) {
      if (report.seats[seat.name]?.left || c.people[i].bystander) continue;
      const left = await seat.cli('leave', id);
      assert.equal(left.ok, true, `${seat.name} leave: ${left.code ?? left.note ?? 'refused'}`);
      report.seats[seat.name].left = true; save();
      if (c.leaveInTurn) await away(i, seat);
    }
    for (const [i, seat] of seats.entries()) if (!report.seats[seat.name]?.walk) await away(i, seat);
    await sleep(2000);
    // the film ends once all are at rest: the reads at rest below show nothing on the page
    if (camera) { report.take = await camera.stop().catch((e) => String(e)); camera = null; save(); }
    for (const [i, seat] of seats.entries()) {
      const a = await seat.cli('look'); await sleep(1500); const b = await seat.cli('look');
      const [ma, mb] = [metresTo(a, id), metresTo(b, id)], want = Math.hypot(c.people[i].away[0] - c.thing.p[0], c.people[i].away[1] - c.thing.p[2]);
      const free = !a.seat && !b.seat && !String(lineFor(b, id) ?? '').startsWith('you are the');
      // #8219: its leave gave the hand back: nothing of that kind is left in its hands
      const still = c.holds ? heldOf(b, c.holds) : [];
      report.seats[seat.name].rest = { metres: [ma, mb], target: Math.round(want * 100) / 100, free, ...(c.holds ? { holding: b.holding ?? null } : {}) }; save();
      assert.equal(still.length, 0, `${seat.name}: left holding no ${c.holds} (${JSON.stringify(b.holding)})`);
      // #5880: whether its first read at rest names the line a case says it should (or should not) have heard
      if (c.hears && (c.people[i].beforeLeave ?? [])[0] !== "say") { // the one who says it reads no copy of its own
        const heard = JSON.stringify(a).includes(c.hears);
        report.seats[seat.name].heard = heard; save();
        log(`${seat.name}: ${heard ? 'heard' : 'did not hear'} "${c.hears}"`);
        assert.equal(heard, !c.people[i].bystander, `${seat.name}: ${c.people[i].bystander ? 'a bystander hears no member' : 'a member hears the speaker'}`);
      }
      assert(ma !== null && ma === mb, `${seat.name}: two reads at rest agree (${ma}, ${mb})`);
      assert(Math.abs(ma - want) <= c.restToleranceM, `${seat.name}: at rest ${ma} m from the ${c.thing.name}, its walk's point is ${want.toFixed(2)} m`);
      assert(free, `${seat.name}: holds no place and no seat`);
    }
    report.end = Date.now(); report.complete = true; save();
    return report;
  } catch (error) { report.failure = String(error.stack ?? error); save(); throw error; }
  finally {
    if (camera) { report.take = await camera.stop().catch((e) => String(e)); save(); }
    await run.stop();
    report.stopped = true; save();
  }
}

export async function main(args = process.argv.slice(2)) {
  const command = args.shift(), opt = (n) => { const i = args.indexOf(`--${n}`); return i < 0 ? undefined : args[i + 1]; };
  const c = CASES[opt('case') ?? ''];
  if (!c || !opt('dir') || !['scene', 'run'].includes(command)) throw new Error(`usage: join-once.mjs scene|run --case ${Object.keys(CASES).join('|')} --dir .local/<fresh> [--film] [--bodies <catalogue>]`);
  const dir = resolve(opt('dir'));
  assert(dir.startsWith(join(REPO_ROOT, '.local') + '/') || process.env.JOIN_ONCE_OUT === dir, 'outputs go under this checkout\'s ignored .local/ (or JOIN_ONCE_OUT)');
  if (command === 'scene') { console.log(JSON.stringify(await writeScene(c, dir))); return; }
  const report = await runCase(c, { dir, filmIt: args.includes('--film'), bodies: opt('bodies') ?? null, log: (l) => console.log(l) });
  console.log(JSON.stringify({ complete: report.complete, seats: report.seats }));
}

if (isMain(import.meta.url)) main().catch((e) => { console.error(e.stack ?? e.message); process.exitCode = 1; });
