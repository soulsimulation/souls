#!/usr/bin/env node
// scene.mjs — stage a scene on a throwaway world of the new engine and record it on the old page, in one command
// (#1963; 0.135 P3). Gene: tests, proofs, promotional clips and a Soul's highlights all rest on this.
//
//   node tools/launch-video/scene.mjs <scene.json> [--out .local/launch-video] [--keep] [--size 1280x720] [--headed]
//        [--bodies <dir>: a body catalogue, v2/tools/import-body/presets.ts --out <dir>; each Soul wears its "body"]
//   node tools/launch-video/scene.mjs --span --page <a world's old page> --from <moment> (--to <moment> | --seconds n)
//        --camera '<camera json>' | <file> [--speed 1|2|4|8] [--world-dir <its folder>] [--out <file.mp4>] [--size 1280x720]
//
// --span (0.135 P4) records a past span of a world's history instead: on its old page, from the first tick of the span
// at ×1 or faster (the page's own ×2, ×4, ×8), uncut. A moment is world µs, a moment link (`…#t=<µs>`, the page's "Link
// to this moment"), an ISO time, or `first` (the first moment the world ran). The camera is fixed or a path (`at`
// seconds from the span's start), or `{"follow": "<body id>"}` or `{"plan": {…}}` (the default), planned around the
// world's solids: from its folder when given (--world-dir: `facts.json` and `history/`), else over the network from its
// page, as soul.game serves a world (0.135 P7: people from its public history, solids from its public stream).
//
// 1. The world: tools/playtest/arena/new-engine/old-page.mjs brings up the old page (apps/web) on a new-engine world of
//    the scene's genesis (a committed template, or the scene's own file), with `world.add`'s things placed in it before
//    it starts. Fake minds, loopback, everything under <out>/; it is thrown away afterwards (--keep leaves it up).
// 2. The Souls: each is paired as tools/playtest/arena/new-engine/seat.mjs pairs one, and joins.
// 3. `setup` runs before the take (walk them where the scene opens); then the take starts and each beat runs at its
//    second, one command of the new client's thin command (`v2/client/src/cli/souls.mjs`) per Soul, exactly as an agent
//    would. No model runs, and nothing reaches into the world another way.
// 4. The take: capture.mjs records the canvas and the game's sound, uncut and at real speed, from the scene's camera:
//    `{"follow": "<soul>"}`, `{"fixed": {position, target, fov}}`, or `{"path": [{at, position, target, fov}, …]}`
//    (metres in the world's frame; a path's poses are eased between, its last held), recorded as the scene plays; or
//    `{"plan": {"subjects"?: ["ada"], "moves"?: [...], "framings"?: [...]}}`: the scene plays, @souls/camera's
//    pathfinder plans the best move around the world's solids from its history (shoot.mjs), and the take replays the
//    scene's span on the page from its first tick at ×1 with that camera. No camera: the page's own (Broadcast).
//
// scene/2:
//   { "name", "seconds", "hour"?: "HH:MM", "size"?: "1280x720",
//     "world": { "template": "worlds/templates/<name>.json" | "<file>", "add"?: [<god ops, as a template's batch>] },
//     "souls": [{ "id": "ada", "body"?: "<preset>", "look"?: "<preset>" | {<core/humanoid@2 params>}, "at"?: [x, z] }],
//              (a body needs --bodies: a built catalogue, below; with `at`, the Soul walks to its own open ground there
//              and puts on its body or look before the setup, retried as a body is refused where Souls crowd)
//     "setup"?: [{ "souls": ["ada"] | "*", "do": ["act", "?bench", "--wait"] } | { "each": { "ada": [...], "bo": [[...], [...]] } }],
//     "beats": [{ "at": 0, "souls": ["ada", "bo"] | "*", "do": ["say", "hello"], "stagger"?: 1.5 } | { "at": 0, "each": {…} }],
//              (`each`: each Soul's own command, or its own commands one after another)
//     "camera"?: { "follow": "ada" } | { "fixed": {…} } | { "path": [{…}] } | { "plan": {…} } }
// In a command, "?<words>" is the first thing the Soul's own copy finds for those words (`find`), so a scene carries no
// ids, which differ from world to world, and "@<soul>" is that Soul's body.
//
// Known limits: things are placed before the world starts (`world.add`, in both the engine's world and the page's
// scenery); a thing placed or moved while it runs is not drawn on the old page until it draws things from the stream
// (0.135 K4, W2). A joined Soul starts at the world's entry, which in hello-hamlet is inside a cottage: `setup` walks
// it out.
//
// Written to <out>/<name>/: the clip (<name>.mp4) and its sidecar, run.json (the scene, each Soul's body, every command
// and its answer), the world's folder and logs. Never commit them.
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { startOldPage } from '../playtest/arena/new-engine/old-page.mjs';
import { pairSeat } from '../playtest/arena/new-engine/seat.mjs';
import { wear } from '../playtest/arena/new-engine/strangers-hall-seat.mjs';
import { capture } from './capture.mjs';
import { shoot, TICK_US } from './shoot.mjs';
import { placesIn } from './v2-history.mjs';

const sleep = (s) => new Promise((ok) => setTimeout(ok, s * 1000));

/** Every problem with a scene, as strings (empty when valid). */
export function checkScene(scene) {
  const errs = [], ids = (scene?.souls ?? []).map((s) => s?.id);
  if (!/^[a-z0-9][a-z0-9-]{0,40}$/.test(scene?.name ?? '')) errs.push('name: lowercase letters, digits, dashes');
  if (!(scene?.seconds > 0)) errs.push('seconds: the take\'s length');
  if (typeof scene?.world?.template !== 'string') errs.push('world.template: a template file');
  if (!ids.length || !ids.every((id) => /^[a-z][a-z0-9-]{0,31}$/.test(id ?? ''))) errs.push('souls[].id: lowercase letters, digits, dashes');
  if (!(scene?.souls ?? []).every((s) => s?.body === undefined || /^[a-z][a-z0-9-]{0,40}$/.test(s.body))) errs.push('souls[].body: the name of a body preset');
  const words = (w) => Array.isArray(w) && w.length > 0 && w.every((x) => typeof x === 'string');
  if (!(scene?.souls ?? []).every((s) => s?.at === undefined || (Array.isArray(s.at) && s.at.length === 2 && s.at.every(Number.isFinite)))) errs.push('souls[].at: [x, z]');
  for (const [k, list] of [['setup', scene?.setup ?? []], ['beats', scene?.beats ?? []]]) list.forEach((b, i) => {
    if (b.each) {
      if (!Object.entries(b.each).every(([id, w]) => ids.includes(id) && (words(w) || (Array.isArray(w) && w.length > 0 && w.every(words))))) errs.push(`${k}[${i}].each: a command's words, or a list of them, per Soul of the scene`);
    } else {
      if (b.souls !== '*' && !(Array.isArray(b.souls) && b.souls.every((id) => ids.includes(id)))) errs.push(`${k}[${i}].souls: "*" or ids of the scene's Souls`);
      if (!words(b.do)) errs.push(`${k}[${i}].do: a command's words`);
    }
    if (k === 'beats' && !(b.at >= 0)) errs.push(`beats[${i}].at: seconds into the take`);
  });
  const c = scene?.camera;
  const plan = c?.plan && typeof c.plan === 'object' && (c.plan.subjects === undefined || (Array.isArray(c.plan.subjects) && c.plan.subjects.every((id) => ids.includes(id))));
  if (c && !((typeof c.follow === 'string' && ids.includes(c.follow)) || pose(c.fixed) || (Array.isArray(c.path) && c.path.length && c.path.every((p) => pose(p) && p.at >= 0)) || plan)) errs.push('camera: {follow: <soul>}, {fixed: {position, target, fov}}, {path: [{at, position, target, fov}]} or {plan: {subjects?, moves?, framings?}}');
  return errs;
}
const vec = (v) => Array.isArray(v) && v.length === 3 && v.every(Number.isFinite);
const pose = (p) => !!p && vec(p.position) && vec(p.target) && (p.fov === undefined || p.fov > 0);

/** A fixed pose or a keyframed path as a live `souls-shot/1` track (30 samples a second, eased between keyframes). */
export function cameraShot(camera, seconds, aspect) {
  const keys = camera.fixed ? [{ at: 0, ...camera.fixed }] : [...camera.path].sort((a, b) => a.at - b.at);
  const hz = 30, n = Math.max(1, Math.ceil(seconds * hz)), samples = [];
  const ease = (u) => u * u * (3 - 2 * u);
  for (let i = 0; i <= n; i++) {
    const t = i / hz, k = keys.findIndex((p) => p.at > t), b = k < 0 ? keys.at(-1) : keys[k], a = k <= 0 ? b : keys[k - 1];
    const u = a === b ? 0 : ease((t - a.at) / (b.at - a.at)), l = (p, q) => p.map((x, j) => x + (q[j] - x) * u);
    samples.push({ t, position: l(a.position, b.position), target: l(a.target, b.target), fov: (a.fov ?? 45) + ((b.fov ?? 45) - (a.fov ?? 45)) * u, key: 'desired', cut: false, valid: true, readability: 1 });
  }
  return { schema: 'souls-shot/1', live: true, seconds, aspect, move: camera.fixed ? 'fixed' : 'path', track: { schema: 'mars-camera-track/1', hz, duration: seconds, samples } };
}

/** A command's words with "?<words>" found in the Soul's own copy and "@<soul>" as that Soul's body. */
export async function bind(seat, words, bodies) {
  const out = [];
  for (const word of words) {
    // `<verb>:?<words>` and `<verb>:@<soul>` (`sit:?fire log`): the verb kept, the rest found as below
    const verb = /^([a-z_]+):([?@].*)$/.exec(word), w = verb ? verb[2] : word, put = (v) => out.push(verb ? `${verb[1]}:${v}` : v);
    if (w.startsWith('@') && bodies[w.slice(1)]) put(bodies[w.slice(1)]);
    else if (w.startsWith('?')) {
      const found = ((await seat.cli('find', ...w.slice(1).split(/\s+/))).found ?? []).find((r) => !r.kind?.startsWith('souls:body'));
      if (!found) throw Error(`nothing found for "${w}"`);
      put(found.id);
    } else out.push(word);
  }
  return out;
}

export async function stage(scene, { out, keep = false, size = null, headed = false, bodies = null, log = (s) => console.error(`scene: ${s}`) }) {
  const errs = checkScene(scene);
  if (errs.length) throw Error(`scene: ${errs.join('; ')}`);
  const dir = resolve(out, scene.name);
  // a throwaway world each time: an earlier run's world, Souls and logs go first
  for (const d of ['world', 'seats']) rmSync(join(dir, d), { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  const run = { scene, startedAt: new Date().toISOString(), bodies: {}, commands: [] };
  const save = () => writeFileSync(join(dir, 'run.json'), JSON.stringify(run, null, 1));
  const world = await startOldPage({ template: scene.world.template, add: scene.world.add ?? [], dir: join(dir, 'world'), bodies, log });
  run.page = world.page; // reshoot.mjs films a kept world again from here (private: never published)
  const seats = {};
  let staged = false;
  try {
    log(`old page ${world.page}`);
    for (const s of scene.souls) {
      seats[s.id] = await pairSeat({ world: world.world, dir: join(dir, 'seats'), label: s.id });
      run.bodies[s.id] = (await seats[s.id].join()).body;
      if (s.body && !s.at) run.commands.push({ at: 'join', soul: s.id, words: ['wear', s.body], answer: await seats[s.id].cli('wear', s.body) });
      log(`${s.id}: ${seats[s.id].soul}, body ${run.bodies[s.id]}`);
    }
    // `at`: the Soul's own open ground, where it puts on its body or look before anything else (a body is refused where
    // Souls crowd, as at the world's entry), so no one changes body on camera
    await Promise.all(scene.souls.filter((s) => s.at).map(async (s) => {
      const cli = (...w) => seats[s.id].cli(...w), record = (row, answer) => run.commands.push({ at: 'dress', soul: s.id, ...row, answer });
      if (!s.body && !s.look) { record({ command: 'walk' }, await cli('walk', s.at.join(','), '--wait')); return; }
      let body = s.body ?? null;
      if (s.look) { const f = join(dir, 'looks', `${s.id}.json`); mkdirSync(join(dir, 'looks'), { recursive: true }); writeFileSync(f, JSON.stringify(typeof s.look === 'string' ? { preset: s.look } : s.look)); body = `look:${f}`; }
      if (s.look) record({ command: 'walk' }, await cli('walk', s.at.join(','), '--wait'));
      const end = await wear({ cli, body, away: s.at, record });
      log(`${s.id}: ${s.body ?? 'look'} ${end}`);
    }));
    const doOne = async (id, words, at) => {
      try { const w = await bind(seats[id], words, run.bodies); const answer = await seats[id].cli(...w); run.commands.push({ at, soul: id, words: w, answer }); }
      catch (e) { run.commands.push({ at, soul: id, words, error: e.message }); log(`${id} ${words.join(' ')}: ${e.message}`); }
    };
    // `each`: each Soul's own command, or its own commands in order (`[[…], […]]`), in one step
    const whoOf = (b) => (b.each ? Object.keys(b.each) : b.souls === '*' ? scene.souls.map((s) => s.id) : b.souls);
    const wordsOf = (b, id) => { const w = b.each ? b.each[id] : b.do; return Array.isArray(w[0]) ? w : [w]; };
    const doAll = async (id, b, at) => { for (const w of wordsOf(b, id)) await doOne(id, w, typeof at === 'function' ? at() : at); };
    for (const b of scene.setup ?? []) await Promise.all(whoOf(b).map((id) => doAll(id, b, 'setup')));
    save();
    const [w, h] = (size ?? scene.size ?? '1280x720').split('x').map(Number);
    const camera = scene.camera ?? null;
    let t0 = null;
    const beats = [];
    const play = () => {
      t0 = Date.now();
      for (const b of scene.beats ?? []) whoOf(b).forEach((id, i) => beats.push(sleep(b.at + i * (b.stagger ?? 0)).then(() => doAll(id, b, () => (Date.now() - t0) / 1000))));
    };
    const take = { url: world.page, out: join(dir, `${scene.name}.mp4`), seconds: scene.seconds, size: `${w}x${h}`, hour: scene.hour ?? '12:00', headed, log, meta: { kind: 'staged', recording: { id: scene.name }, world: { template: basename(scene.world.template, '.json') } } };
    let sidecar, planned = null;
    if (camera?.plan) {
      // a planned camera: the scene plays first, then its span is planned from the world's history (shoot.mjs, the
      // pathfinder) and replayed on the page from its first tick at the world's own speed
      play(); await sleep(scene.seconds); await Promise.all(beats);
      run.take = { startedAtMs: t0, seconds: scene.seconds }; save();
      await sleep(3);
      const p = camera.plan;
      // the world's history can lag the take's end by seconds (#5780, on the test farm): plan once it covers the take
      await historyCovering({ history: join(dir, 'world/world/world/history'), fromUs: t0 * 1000, toUs: (t0 + scene.seconds * 1000) * 1000, log });
      planned = (await shoot({ recording: dir, from: 0, seconds: scene.seconds, aspect: w / h, subjects: p.subjects ?? null, moves: p.moves, framings: p.framings, log })).shot;
      writeFileSync(join(dir, `${scene.name}.shot.json`), JSON.stringify(planned));
      sidecar = await capture({ ...take, shot: planned, cameraLog: true }); // its drawn frames: reshoot.mjs checks a re-shoot against them
    } else {
      sidecar = await capture({ ...take, shot: camera && !camera.follow ? cameraShot(camera, scene.seconds, w / h) : null, follow: camera?.follow ? seats[camera.follow].soul : null, onPlay: play });
      await Promise.all(beats);
    }
    run.take = { file: `${scene.name}.mp4`, startedAtMs: t0, seconds: sidecar.seconds, gpu: sidecar.gpu, fps: sidecar.pacing?.fps ?? null, camera: camera ? Object.keys(camera)[0] : 'page', ...(planned ? { move: planned.move, score: planned.score } : {}) };
    save();
    staged = true;
    return { dir, clip: join(dir, `${scene.name}.mp4`), run, sidecar, world };
  } finally {
    for (const s of Object.values(seats)) await s.stop();
    if (!keep || !staged) await world.stop(); // --keep keeps a staged world, never one whose take failed
  }
}

/** Waits, up to `waitS` seconds, until a world's history (`history`: its folder) covers [fromUs, toUs]: read as the page
 *  reads it, the last bundle's window (start + length) reaches `toUs`, or a later bundle follows the span (a still
 *  world writes none). → placesIn's answer; throws naming the gap if it never does. `read` and `pause` are for tests. */
export async function historyCovering({ history, fromUs, toUs, waitS = 90, read = placesIn, pause = sleep, log = () => {} }) {
  let gap = null;
  const s = (us) => ((us - fromUs) / 1e6).toFixed(1);
  for (let i = 0; ; i++) {
    try {
      const r = await read({ history, fromUs, toUs });
      const reaches = Number.isFinite(r.start) && Number.isFinite(r.length) && r.start + r.length >= toUs;
      if (reaches || (r.next !== null && r.next > toUs)) { if (i) log(`history covers the take after ${i} s`); return r; }
      gap = Number.isFinite(r.start) && Number.isFinite(r.length)
        ? `it ends ${s(r.start + r.length)} s into the take, before its end at ${s(toUs)} s`
        : `it ends in the bundle from ${s(r.last)} s into the take, with none after its end at ${s(toUs)} s`;
    } catch (e) { if (!/no history/.test(e.message)) throw e; gap = 'nothing at its start'; }
    if (i >= waitS) throw Error(`the world's history does not cover the take after ${waitS} s: ${gap}`);
    await pause(1);
  }
}

// ---- A past span of a world (0.135 P4) ----------------------------------------------------------------------------

/** A moment as the page names it: world µs, a moment link (`…#t=<µs>`), an ISO time, or `first` (the first moment the
 *  world ran, from its folder's history: the earliest bundle after the seeded record at 0). → µs */
export function momentOf(s, { worldDir = null } = {}) {
  const t = String(s ?? '');
  if (/^\d+$/.test(t)) return Number(t);
  const link = /[#&]t=(\d+)/.exec(t);
  if (link) return Number(link[1]);
  if (t === 'first') {
    if (!worldDir) throw Error('--from first needs --world-dir (the world\'s folder, for its history)');
    const days = readdirSync(join(worldDir, 'history/bundles')).filter((d) => /^\d+$/.test(d) && Number(d) > 0).sort();
    const starts = days.length ? readdirSync(join(worldDir, 'history/bundles', days[0])).map((f) => /^(\d+)-/.exec(f)?.[1]).filter(Boolean).map(Number) : [];
    if (!starts.length) throw Error(`no history in ${worldDir}`);
    return Math.min(...starts);
  }
  const ms = Date.parse(t);
  if (Number.isFinite(ms)) return ms * 1000;
  throw Error(`not a moment: ${t} (µs, a #t= link, an ISO time or first)`);
}

/** A fixed pose or a path (its `at` seconds from the span's start) as a range of take ticks the page replays. */
export function rangeShot(camera, { fromUs, toUs, aspect }) {
  const live = cameraShot(camera, (toUs - fromUs) / 1e6, aspect), { live: _l, seconds: _s, ...rest } = live;
  return { ...rest, fromTick: Math.round(fromUs / TICK_US), toTick: Math.round(toUs / TICK_US), dt: TICK_US / 1e6 };
}

/** Records [fromUs, toUs] of a world's history on its old page (`page`), from the camera's choice: fixed or a path (any
 *  world the page reaches), or planned around its solids, `plan` or `follow` (a body id; the planner's tracking move),
 *  which reads the world's folder (`worldDir`). At ×speed; the take is uncut. */
export async function recordSpan({ page, fromUs, toUs, camera = null, speed = 1, worldDir = null, out, size = '1280x720', hour = null, log = () => {} }) {
  if (!(toUs > fromUs)) throw Error('the span ends before it starts');
  const [w, h] = size.split('x').map(Number), seconds = (toUs - fromUs) / 1e6;
  let shot;
  camera ??= { plan: {} };
  if (camera.plan || camera.follow) {
    // a body by its client id (`<scope>-<n>`) or the page's (`<scope>.<n>`)
    const p = camera.plan ?? { subjects: [String(camera.follow).replace(/-(\d+)$/, '.$1')], moves: ['track', 'lead'] };
    // from the world's folder when given, else over the network from its page (0.135 P7: a live world's, as soul.game's)
    shot = (await shoot({ ...(worldDir ? { world: worldDir } : { page }), fromUs, from: 0, seconds, aspect: w / h, subjects: p.subjects ?? null, moves: p.moves, framings: p.framings, log })).shot;
  } else shot = rangeShot(camera, { fromUs, toUs, aspect: w / h });
  mkdirSync(resolve(out, '..'), { recursive: true });
  writeFileSync(`${out.replace(/\.mp4$/, '')}.shot.json`, JSON.stringify(shot));
  return capture({ url: page, out, shot, speed, size, hour, log });
}

if (isMain(import.meta.url) && process.argv.includes('--span')) {
  const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i >= 0 ? process.argv[i + 1] : d; };
  const worldDir = arg('world-dir', null), cam = arg('camera', null);
  const camera = cam ? JSON.parse(/^\s*\{/.test(cam) ? cam : readFileSync(resolve(cam), 'utf8')) : null;
  const fromUs = momentOf(arg('from'), { worldDir }), toUs = arg('to') ? momentOf(arg('to'), { worldDir }) : fromUs + Number(arg('seconds', 10)) * 1e6;
  const out = resolve(arg('out', join(REPO_ROOT, '.local/launch-video/span.mp4')));
  const r = await recordSpan({ page: arg('page'), fromUs, toUs, camera, speed: Number(arg('speed', 1)), worldDir, out, size: arg('size', '1280x720'), log: (s) => console.error(`span: ${s}`) });
  console.log(JSON.stringify({ clip: out, fromUs, toUs, speed: r.speed, seconds: r.seconds, move: r.shot?.move, shotTick: r.pacing?.shotTick, toTick: r.shot?.toTick, fps: r.pacing?.fps, gpu: r.gpu }));
  process.exit(0);
}

if (isMain(import.meta.url)) {
  const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i >= 0 ? process.argv[i + 1] : d; };
  const file = process.argv[2];
  if (!file || file.startsWith('--')) { console.error(readFileSync(new URL(import.meta.url), 'utf8').split('\n').slice(1, 40).map((l) => l.replace(/^\/\/ ?/, '')).join('\n')); process.exit(2); }
  const scene = JSON.parse(readFileSync(resolve(file), 'utf8'));
  const r = await stage(scene, { out: arg('out', join(REPO_ROOT, '.local/launch-video')), keep: process.argv.includes('--keep'), size: arg('size', null), headed: process.argv.includes('--headed'), bodies: arg('bodies', null) });
  console.log(JSON.stringify({ clip: r.clip, run: join(r.dir, 'run.json'), seconds: r.sidecar.seconds, fps: r.sidecar.pacing?.fps, gpu: r.sidecar.gpu, camera: r.run.take.camera, commands: r.run.commands.length, errors: r.run.commands.filter((c) => c.error).length }));
  if (!process.argv.includes('--keep')) process.exit(0);
  console.error(`scene: kept: ${r.world.page} (Ctrl-C stops it)`);
  const quit = async () => { await r.world.stop(); process.exit(0); };
  process.on('SIGINT', quit); process.on('SIGTERM', quit);
}
