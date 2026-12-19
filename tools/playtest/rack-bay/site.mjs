import { execFile } from 'node:child_process';
import { mkdir, mkdtemp, readFile, readdir, realpath, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { promisify } from 'node:util';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { isMain } from '../../lib/is-main.mjs';
import { answersOf, finalBySequence } from '../observer/new-engine/receipts.mjs';
import { readPlan } from './v1-build-plan.mjs';
import { setupParts } from './build-setup.mjs';
import { sharedRun } from '../lib/served-run.mjs';

const LIST_ORIGIN = { x: 4, z: 8.5 };

function shifted([x, y, z], at) {
  return [x + (at.x - LIST_ORIGIN.x), y, z + (at.z - LIST_ORIGIN.z)];
}

/** Absolute placements in metres, for one numeric creator batch operation per call. */
export function siteOps(list, { plan, ground, at }) {
  return [
    { op: 'place', name: 1, kind: plan, in: ground, at: [at.x, 0, at.z], title: 'joined build' },
    ...list.map(({ op }) => ({ ...op, in: ground, name: 1, at: shifted(op.at, at) })),
  ];
}

/**
 * Data for a souls-scene/1 file. The plan is the point given to `god scene place --at x,z`.
 * Supply the footprint in metres around that point, including the extents of the staged parts.
 * Scene result keys part-1, part-2, ... correspond to the site-list rows in order.
 */
export function siteScene(list, { plan, name, what, about, footprint_m }) {
  const ops = siteOps(list, { plan, ground: 'spot', at: { x: 0, z: 0 } });
  return {
    schema: 'souls-scene/1',
    name,
    what,
    about,
    footprint_m: [...footprint_m],
    ops: ops.map(({ yaw, ...op }, i) => ({
      ...op,
      name: i === 0 ? 'plan' : `part-${i}`,
      ...(yaw === undefined ? {} : { yaw: (yaw / 180_000) * Math.PI }),
    })),
  };
}

/** The exact Soul client act, accepting either spelling of the creator's plan id. */
export function openRequest(planId, servedName) {
  return { op: 'act', verb: 'activity:propose', target: planId.replace(/\.(\d+)$/, '-$1'), params: { 1: servedName } };
}

/** The four builder points in metres, in the order the builders take them. */
export function stations(at) {
  return [
    [at.x - 3, 0, at.z - 5],
    [at.x - 3.5, 0, at.z - 4.134],
    [at.x - 4.5, 0, at.z - 4.134],
    [at.x - 5, 0, at.z - 5],
  ];
}

/** The foreman opens the build from this point in metres. */
export function foremanPoint(at) {
  return [at.x - 10, 0, at.z - 14.5];
}

const SITES = {
  'mars:deck_single': {
    name: 'rack-deck-site', what: 'A deck bay ready to build.',
    about: 'One deck plan and thirteen loose parts.', footprint_m: [18, 14],
  },
  'mars:shade_site': {
    name: 'timber-shade-site', what: 'A timber shade ready to build.',
    about: 'One shade plan and five loose parts.', footprint_m: [4, 6],
  },
};
const LOCAL_AT = { x: 4, z: 8.5 };
const BUILD_MS = 600_000;
const PROCESS_MS = 70_000;
const ID = /^[0-9a-f]{32}[.-]\d+$/;
const STOCK_KEYS = new Set(['op', 'name', 'in', 'kind', 'at', 'yaw', 'title']);
const plainKind = kind => String(kind ?? '').split('@')[0];
const clientId = id => String(id).replace(/\.(\d+)$/, '-$1');
const point = ([x, , z]) => `${x},${z}`;
// CLI responses may contain private paths and other untrusted text. Publish only known codes.
const PUBLIC_REFUSALS = new Set([
  'activity-expired', 'activity-full', 'activity-missing', 'already-member', 'cancelled',
  'carry-holding', 'carry-lifted', 'carry-grip-out-of-reach', 'command-no-answer', 'command-unavailable',
  'edit.not-the-creator', 'edit.overlaps-thing', 'edit.stale', 'edit.would-bury', 'edit.would-cut-off',
  'interrupted', 'role-taken', 'role-unknown', 'scene.format', 'scene.kind-missing', 'scene.no-room',
  'scene.unknown', 'scene.where', 'site.occupied', 'unread', 'walk.stopped-short',
]);

function fault(step, code, detail, place) {
  return Object.assign(new Error(code), { step, code, detail, place });
}

function checked(answer, step) {
  if (answer?.ok !== true) {
    const reason = answer?.code ?? answer?.receipt?.reason ?? answer?.reason;
    throw fault(step, PUBLIC_REFUSALS.has(reason) ? reason : 'command-failed');
  }
  return answer;
}

async function until(step, deadline, observe) {
  while (Date.now() < deadline) {
    const result = await observe();
    if (result !== undefined) return result;
    await sleep(Math.min(250, Math.max(0, deadline - Date.now())));
  }
  throw fault(step, 'stalled');
}

function commandsByKind(list, plan) {
  const slots = readPlan(plan).slots;
  if (!Array.isArray(list) || list.length !== Object.keys(slots).length) throw fault('list', 'wrong-stock-count');
  const places = new Set();
  for (const row of list) {
    const { place, op } = row ?? {};
    const slot = Object.hasOwn(slots, place) && slots[place];
    if (!slot || places.has(place) || !slot.kinds.includes(op?.kind) || op.op !== 'place' ||
        Object.keys(op).some(key => !STOCK_KEYS.has(key)) ||
        !Array.isArray(op.at) || op.at.length !== 3 || op.at[1] !== 0 || !op.at.every(Number.isFinite) ||
        (op.yaw !== undefined && !Number.isSafeInteger(op.yaw)) ||
        typeof op.title !== 'string' || !op.title.trim() || /[\r\n]/.test(op.title)) {
      throw fault('list', 'invalid-stock-row');
    }
    places.add(place);
  }
  return slots;
}

/** Place the scene once, then learn the served ids from the creator's copy. */
export async function placeSite({ list, plan, at, god, dir, deadline = Date.now() + PROCESS_MS }) {
  if (!Object.hasOwn(SITES, plan) || !Number.isFinite(at?.x) || !Number.isFinite(at?.z)) throw fault('site', 'invalid-site');
  commandsByKind(list, plan);
  const scene = siteScene(list, { plan, ...SITES[plan] });
  const file = join(dir, `${scene.name}.json`);
  await writeFile(file, JSON.stringify(scene), { mode: 0o600 });
  const reply = await god('scene', 'place', file, '--at', point([at.x, 0, at.z]));
  if (reply?.ok !== true) {
    try {
      checked(reply, 'scene place');
    } catch (error) {
      const op = reply?.op;
      if (Number.isInteger(op)) error.place = op === 0 ? 'plan' : list[op - 1]?.place;
      throw error;
    }
  }
  const sceneIds = scene.ops.map(op => reply.things?.[op.name]);
  if (reply.placed !== sceneIds.length || Object.keys(reply.things ?? {}).length !== sceneIds.length ||
      !sceneIds.every(id => typeof id === 'string' && ID.test(id)) ||
      new Set(sceneIds.map(clientId)).size !== sceneIds.length) throw fault('scene place', 'scene-ids');
  const ids = sceneIds.map(clientId);
  const [planId] = ids;
  const served = await until('scene visibility', deadline, async () => {
    const state = checked(await god('describe'), 'describe');
    const nodes = new Map((state.nodes ?? []).map(node => [clientId(node.id), node]));
    if (ids.some(id => !nodes.has(id))) return;
    const ground = nodes.get(clientId(nodes.get(planId).parent));
    if (!plainKind(ground?.kind).endsWith(':ground') || ids.some((id, i) => {
      const node = nodes.get(id);
      return plainKind(node.kind) !== scene.ops[i].kind || clientId(node.parent) !== clientId(ground.id) || node.slot != null;
    })) throw fault('scene visibility', 'scene-stock-identity');
    if ([...nodes.values()].some(node => clientId(node.parent) === planId && node.slot != null)) {
      throw fault('scene visibility', 'scene-plan-not-empty');
    }
    const pins = Object.keys(state.kinds ?? {}).filter(kind => kind.startsWith('mars:carry_activity@'));
    if (pins.length !== 1 || !/^mars:carry_activity@1220[0-9a-f]{64}$/.test(pins[0])) {
      throw fault('describe', 'activity-kind-pin');
    }
    return pins[0];
  });
  return {
    planId, stock: Object.fromEntries(list.map((row, i) => [row.place, ids[i + 1]])),
    open: openRequest(planId, served), foreman: foremanPoint(at), stations: stations(at),
  };
}

function occupied(state, site, slots) {
  const stock = new Set(Object.values(site.stock));
  const names = Object.keys(slots);
  const placed = new Map();
  for (const node of state.nodes ?? []) {
    const id = clientId(node.id);
    if (clientId(node.parent) !== site.planId || node.slot == null) continue;
    const place = names[node.slot - 1];
    if (!stock.has(id) || !place || !slots[place].kinds.includes(plainKind(node.kind)) || placed.has(place) ||
        [...placed.values()].includes(id)) throw fault('occupancy', 'wrong-slot-stock', undefined, place);
    placed.set(place, id);
  }
  return placed;
}

function jointCount(snapshot, placed, slots) {
  const pair = (a, b) => [a, b].sort().join('/');
  const expected = new Map(Object.entries(slots).flatMap(([place, slot]) =>
    (slot.joins ?? []).map(({ to }) => [pair(placed.get(place), placed.get(to)), place])));
  const stock = new Map([...placed].map(([place, id]) => [id, place]));
  const links = new Set(), pairs = new Set();
  for (const { id, links: owned = [] } of snapshot.nodes ?? []) {
    for (const link of owned) {
      if (plainKind(link.type) !== 'mars:joint') continue;
      const ends = (link.ends ?? []).map(clientId);
      if (!ends.some(end => stock.has(end))) continue;
      const key = pair(...ends);
      if (ends.length !== 2 || !ends.every(end => stock.has(end)) || !expected.has(key) ||
          pairs.has(key) || !ID.test(link.id ?? '') || links.has(clientId(link.id))) {
        const place = expected.get(key) ?? stock.get(clientId(id)) ?? ends.map(end => stock.get(end)).find(Boolean);
        throw fault('joints', 'wrong-joint', undefined, place);
      }
      pairs.add(key);
      links.add(clientId(link.id));
    }
  }
  const missing = [...expected].find(([key]) => !pairs.has(key));
  if (missing) throw fault('joints', 'missing-joint', undefined, missing[1]);
  return pairs.size;
}

function eventAnswer(reply, step) {
  checked(reply, step);
  if (!Number.isSafeInteger(reply.cursor) || reply.older || !Array.isArray(reply.events)) {
    throw fault(step, 'events-unavailable');
  }
  return reply.cursor;
}

function terminalIntent(reply, index) {
  const step = index === 0 ? 'propose' : `join ${index}`;
  eventAnswer(reply, step);
  const answers = finalBySequence(answersOf(reply));
  if (answers.size > 1) throw fault(step, 'extra-controller-intent');
  const terminal = [...answers.values()][0];
  if (terminal?.outcome === 'resolved' && terminal.reason !== 'completed') {
    throw fault(step, PUBLIC_REFUSALS.has(terminal.reason) ? terminal.reason : 'intent-not-completed');
  }
  if (terminal?.outcome === 'refused' || terminal?.outcome === 'unread') {
    checked({ code: terminal.reason ?? terminal.outcome }, step);
  }
  return terminal?.outcome === 'receipt' || terminal?.outcome === 'resolved' ? terminal.sequence : undefined;
}

function nearbyActivity(state, site) {
  const kind = site.open.params[1];
  return (state.nodes ?? []).filter(node => clientId(node.parent) === site.planId &&
    (node.kind === kind || node.kind === plainKind(kind)));
}

function onePart(plan, place) {
  if (plan === 'mars:shade_site') {
    if (place?.startsWith('bent')) return 'member_frame::shade_bent_started_and_walked_to_under_the_joins';
    if (place?.startsWith('rail')) return 'deck_kinds::member_beam::member_shade_rail_on_held_bents';
    return place === 'cloth' ? 'one cloth fitted on two held rails by four joined members' : null;
  }
  if (place?.startsWith('frame')) return 'deck_kinds::member_part::member_frame_laid_then_raised';
  if (place?.startsWith('beam')) return 'deck_kinds::member_beam::member_beam_after_joins';
  if (place?.startsWith('joist')) return 'deck_kinds::member_part::member_two_by_four';
  if (place === 'sheet_1_2') return 'deck_kinds::member_part::member_bay_final_sheet_with_four_joins';
  return place?.startsWith('sheet') ? 'deck_kinds::member_part::member_sheet' : null;
}

/** Rehearse through the normal Souls and creator commands. The harness owns all resources it makes. */
export async function rehearse({ plan, list, dir, harness, buildMs = BUILD_MS }) {
  let step = 'start', place, placed = new Map(), started, activity;
  const acts = [];
  let report;
  try {
    const slots = commandsByKind(list, plan);
    const expectedJoints = plan === 'mars:deck_single' ? 24 : 6;
    const { god, addSeat } = await harness.start();
    step = 'scene place';
    const site = await placeSite({ list, plan, at: LOCAL_AT, god, dir });
    const seats = [];
    const labels = ['Foreman', 'Ada', 'Bo', 'Cy', 'Di'];
    const points = [site.foreman, ...site.stations];
    const cursors = [];
    for (const [i, label] of labels.entries()) {
      step = `pair ${label}`;
      const seat = await addSeat(label);
      if (!ID.test(seat.body ?? '') || seats.some(s => clientId(s.body) === clientId(seat.body))) throw fault(step, 'seat-body');
      seats.push(seat);
      step = `walk ${label}`;
      checked(await seat.cli('walk', point(points[i]), '--wait'), step);
      await until(step, Date.now() + PROCESS_MS, async () => {
        const d = checked(await god('describe'), 'describe');
        const at = d.nodes?.find(node => clientId(node.id) === clientId(seat.body))?.at;
        if (at && Math.hypot(at[0] - points[i][0], at[2] - points[i][2]) <= 0.05) return true;
      });
      cursors.push(eventAnswer(await seat.cli('events'), step));
    }
    const before = checked(await god('describe'), 'describe');
    if (nearbyActivity(before, site).length) throw fault('propose', 'activity-already-present');

    started = Date.now();
    const deadline = started + buildMs;
    const call = (seat, ...words) => {
      const left = deadline - Date.now();
      if (left <= 0) throw fault(step, 'stalled');
      return seat.run ? seat.run(words, Math.min(PROCESS_MS, left)).then(r => r.answer) : seat.cli(...words);
    };
    const describe = () => god.run ? call(god, 'describe') : god('describe');
    const auditSeat = async i => terminalIntent(await call(seats[i], 'events', '--since', String(cursors[i])), i);
    step = 'propose';
    checked(await call(seats[0], 'act', '--request-json', JSON.stringify(site.open)), step);
    acts.push(await until(step, deadline, () => auditSeat(0)));
    activity = await until('activity visibility', deadline, async () => {
      const nodes = nearbyActivity(checked(await describe(), 'describe'), site);
      if (nodes.length > 1) throw fault('activity visibility', 'activity-ambiguous');
      if (nodes.length === 1) {
        if (!ID.test(nodes[0].id ?? '')) throw fault('activity visibility', 'activity-id');
        return clientId(nodes[0].id);
      }
    });
    for (let i = 1; i < seats.length; i++) {
      step = `join ${i}`;
      const answer = checked(await call(seats[i], 'join', activity), step);
      if (!answer.pending && clientId(answer.joined) !== activity) throw fault(step, 'join-target');
      acts.push(await until(step, deadline, () => auditSeat(i)));
    }

    step = 'build';
    const slotNames = Object.keys(slots);
    place = slotNames[0];
    let lastMotion, lastChange = Date.now();
    const joints = await until(step, deadline, async () => {
      for (const [i, sequence] of acts.entries()) {
        if (await auditSeat(i) !== sequence) throw fault(step, 'missing-controller-intent');
      }
      const d = checked(await describe(), 'describe');
      const tracked = new Set([...Object.values(site.stock), ...seats.map(seat => clientId(seat.body))]);
      const motion = JSON.stringify(d.nodes?.filter(node => tracked.has(clientId(node.id)))
        .map(({ id, parent, slot, at }) => [id, parent, slot, at]));
      if (motion !== lastMotion) { lastMotion = motion; lastChange = Date.now(); }
      placed = occupied(d, site, slots);
      if (Date.now() - lastChange >= 90_000) throw fault(step, 'stalled');
      place = slotNames.find(name => !placed.has(name));
      if (placed.size !== slotNames.length) return;
      step = 'joints';
      const file = join(dir, 'assembled.json');
      checked(await (god.run ? call(god, 'export', file) : god('export', file)), 'export');
      const snapshot = JSON.parse(await readFile(file, 'utf8'));
      // Check the same fresh snapshot for slot identities and joint endpoints.
      const saved = occupied({ nodes: snapshot.nodes?.map(node => ({ ...node, slot: node.pose?.slot })) }, site, slots);
      if (saved.size !== placed.size || [...placed].some(([key, id]) => saved.get(key) !== id)) {
        throw fault('joints', 'export-slot-mismatch');
      }
      const count = jointCount(snapshot, saved, slots);
      if (count !== expectedJoints) throw fault('joints', 'joint-count');
      return count;
    });
    report = { ok: true, plan, activity, placed: placed.size, joints, acts: acts.length, seconds: (Date.now() - started) / 1000 };
  } catch (error) {
    const failedPlace = error.place ?? place;
    report = { ok: false, plan, placed: placed.size, acts: acts.length,
      ...(started === undefined ? {} : { seconds: (Date.now() - started) / 1000 }),
      failed: { step: error.step ?? step, code: error.step ? error.code : 'rehearsal-failed',
        detail: error.step ? error.detail : undefined, place: failedPlace, onePart: onePart(plan, failedPlace) } };
  } finally {
    try { await harness.close(); } catch {
      report = { ...report, ok: false, cleanup: 'cleanup-failed' };
    }
  }
  return report;
}

const execute = promisify(execFile);

function command(executable, fixed, options = {}) {
  return async (words, timeout = PROCESS_MS, signal = options.signal) => {
    let stdout;
    try {
      ({ stdout } = await execute(executable, [...fixed, ...words], {
        ...options, signal: signal ?? undefined, timeout, killSignal: 'SIGKILL', maxBuffer: 4 * 1024 * 1024,
      }));
    } catch (error) {
      if (typeof error.code !== 'number' || error.killed || signal?.aborted) {
        return { lines: [], answer: { ok: false, code: signal?.aborted ? 'interrupted' : 'command-unavailable' } };
      }
      stdout = error.stdout;
    }
    const lines = String(stdout ?? '').split('\n').flatMap(line => {
      try {
        const parsed = JSON.parse(line);
        return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? [parsed] : [];
      } catch { return []; }
    });
    return { lines, answer: lines.at(-1) ?? { ok: false, code: 'command-no-answer' } };
  };
}

// Soul daemons start detached. Use quit first, then check the locks in the owned
// home so even a failed pairing cannot leave a daemon running.
async function stopHome(home) {
  const souls = await readdir(join(home, 'souls')).catch(error => {
    if (error.code === 'ENOENT') return [];
    throw error;
  });
  for (const soul of souls.filter(s => /^[sc]_[a-f0-9]{32}-\d+$/.test(s))) {
    const file = join(home, 'souls', soul, 'runtime', 'daemon.lock');
    let lock;
    try { lock = JSON.parse(await readFile(file, 'utf8')); } catch (error) {
      if (error.code === 'ENOENT') continue;
      throw error;
    }
    if (lock.soul !== soul || !Number.isSafeInteger(lock.pid) || lock.pid <= 1) throw fault('cleanup', 'daemon-ownership');
    let stdout;
    try {
      ({ stdout } = await execute('ps', ['-p', String(lock.pid), '-o', 'command='], { timeout: 2000 }));
    } catch (error) {
      if (error.code === 1) continue;
      throw error;
    }
    if (!stdout.includes(`--home ${home} --soul ${soul}`)) throw fault('cleanup', 'daemon-ownership');
    try { process.kill(lock.pid, 'SIGKILL'); } catch (error) {
      if (error.code !== 'ESRCH') throw error;
    }
  }
}

async function simulatedHarness(dir, signal) {
  const { startOldPage } = await import('../arena/new-engine/old-page.mjs');
  const { creatorGrantOf, newWorld, pairFolder, testOwner } = await import('./staged.mjs');
  const cleanups = [];
  return {
    async start() {
      const stack = await startOldPage({
        template: 'worlds/templates/empty/genesis.json', dir: join(dir, 'stack'),
        create: true, history: false, pinnedArtifacts: true, signal,
      });
      cleanups.push(() => stack.stop());
      const owner = testOwner(stack.base);
      cleanups.push(() => owner.close());
      const boundedPost = async (path, body) => {
        const controller = new AbortController();
        try {
          return await Promise.race([
            owner.post(path, body),
            sleep(15_000, undefined, { signal: controller.signal }).then(() => {
              throw fault('owner', 'owner-timeout');
            }),
          ]);
        } finally { controller.abort(); }
      };
      const slug = await newWorld({ post: boundedPost }, { name: 'Joined build rehearsal', template: 'genesis', waitMs: 60_000 });
      const world = new URL(`/w/${slug}/`, stack.base).href;
      const binary = await fetch(new URL('eden.mjs', world), {
        signal: AbortSignal.any([signal, AbortSignal.timeout(30_000)].filter(Boolean)), redirect: 'error',
      });
      if (!binary.ok) throw fault('client download', 'client-unavailable');
      const file = join(dir, 'eden.mjs');
      await writeFile(file, Buffer.from(await binary.arrayBuffer()), { mode: 0o600 });

      const pair = async (label, creator) => {
        const folder = join(dir, label);
        const home = join(folder, '.souls');
        await mkdir(folder, { mode: 0o700 });
        const env = { PATH: process.env.PATH, HOME: folder, SOULS_HOME: home, BRAIN_MODE: 'fake' };
        const run = command(process.execPath, [file], { cwd: folder, env, signal });
        sharedRun().home(home, () => run(creator ? ['god', 'quit'] : ['quit'], 7000, null));  // #8262: ended at the process's exit too
        cleanups.push(async () => {
          await run(creator ? ['god', 'quit'] : ['quit'], 7000, null);
          await stopHome(home);
        });
        try {
          const words = creator ? [
            'god', 'pair', world, '--creator',
            creatorGrantOf((await boundedPost('/v1/account/view-token')).body.owned),
          ] : ['pair', world];
          await pairFolder({ home, run }, words, { post: boundedPost }, { waitMs: 10_000 });
        } catch {
          throw fault(`pair ${label}`, 'pairing-failed');
        }
        return run;
      };
      const godRun = await pair('creator', true);
      const god = async (...words) => (await godRun(['god', ...words])).answer;
      god.run = (words, timeout) => godRun(['god', ...words], timeout);
      await until('creator connection', Date.now() + PROCESS_MS, async () => {
        if ((await god('status')).connected) return true;
      });
      return {
        god,
        async addSeat(label) {
          const run = await pair(label, false);
          const cli = async (...words) => (await run(words)).answer;
          checked(await cli('profile', 'name', label), `name ${label}`);
          checked(await cli('act', 'life:join', '--wait'), `birth ${label}`);
          const body = await until(`birth ${label}`, Date.now() + PROCESS_MS, async () => {
            const state = checked(await cli('status'), `birth ${label}`);
            return state.body ?? undefined;
          });
          return { run, cli, body };
        },
      };
    },
    async close() {
      let failed = false;
      for (const cleanup of cleanups.reverse()) {
        try { await cleanup(); } catch { failed = true; }
      }
      if (failed) throw fault('cleanup', 'cleanup-failed');
    },
  };
}

function input(argv) {
  const usage = () => fault('arguments', 'usage',
    'site.mjs place --god <executable or JSON argv> --list <file> --plan <kind> --at <x,z> | site.mjs local --list <file> --plan <kind> | site.mjs list --plan <kind>');
  const [verb, ...words] = argv;
  const allowed = verb === 'place' ? ['--god', '--list', '--plan', '--at'] : verb === 'local' ? ['--list', '--plan'] : verb === 'list' ? ['--plan'] : [];
  if (!allowed.length || words.length !== allowed.length * 2) throw usage();
  const opts = new Map();
  for (let i = 0; i < words.length; i += 2) {
    if (!allowed.includes(words[i]) || opts.has(words[i]) || !words[i + 1]) throw usage();
    opts.set(words[i], words[i + 1]);
  }
  const plan = opts.get('--plan');
  if (!Object.hasOwn(SITES, plan)) throw usage();
  if (verb === 'local' || verb === 'list') return { verb, plan, listFile: opts.get('--list') };
  const xy = opts.get('--at');
  if (!/^-?\d+(?:\.\d+)?,-?\d+(?:\.\d+)?$/.test(xy)) throw usage();
  const [x, z] = xy.split(',').map(Number);
  if (!Number.isFinite(x) || !Number.isFinite(z)) throw usage();
  let god = opts.get('--god');
  try { god = god.startsWith('[') ? JSON.parse(god) : [god]; } catch { throw usage(); }
  if (!Array.isArray(god) || !god.length || !god.every(s => typeof s === 'string' && s.length && !s.includes('\0'))) throw usage();
  return { verb, plan, at: { x, z }, god, listFile: opts.get('--list') };
}

async function main(argv, signal) {
  const { verb, plan, at, god, listFile } = input(argv);
  // the plan's own site list, for --list: the deck's fixture, the shade's rows made from its plan (#8291)
  if (verb === 'list') return setupParts(plan);
  let list;
  try { list = JSON.parse(await readFile(listFile, 'utf8')); } catch { throw fault('list', 'list-unreadable'); }
  commandsByKind(list, plan);
  const local = join(REPO_ROOT, '.local');
  await mkdir(local, { recursive: true, mode: 0o700 });
  // A linked .local could move disposable homes outside the checkout.
  if (await realpath(local) !== local) throw fault('scratch', 'scratch-not-local');
  const dir = await mkdtemp(join(local, 'rack-site-'));
  let result;
  try {
    if (verb === 'local') {
      result = await rehearse({ plan, list, dir, harness: await simulatedHarness(dir, signal) });
    } else {
      const run = command(god[0], god.slice(1), { signal });
      result = { ok: true, ...await placeSite({ plan, list, at, dir, god: async (...words) => (await run(words)).answer }) };
    }
  } finally {
    if (!result?.cleanup) await rm(dir, { recursive: true, force: true });
  }
  return result;
}

if (isMain(import.meta.url)) {
  const controller = new AbortController();
  const abort = () => controller.abort();
  process.once('SIGINT', abort);
  process.once('SIGTERM', abort);
  main(process.argv.slice(2), controller.signal).then(result => {
    console.log(JSON.stringify(result));
    if (!Array.isArray(result) && !result.ok) process.exitCode = 1;
  }).catch(error => {
    console.log(JSON.stringify({ ok: false, failed: error.step ?
      { step: error.step, code: error.code, detail: error.detail, place: error.place } : { code: 'site-failed' } }));
    process.exitCode = 1;
  }).finally(() => {
    process.off('SIGINT', abort);
    process.off('SIGTERM', abort);
  });
}
