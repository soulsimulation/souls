#!/usr/bin/env node
// scene.mjs — stage a scene on a throwaway world of the new engine and record it on the old page, in one command
// (#1963; 0.135 P3). Gene: tests, proofs, promotional clips and a Soul's highlights all rest on this.
//
//   node tools/launch-video/scene.mjs <scene.json> [--out .local/launch-video] [--keep] [--size 1280x720] [--headed]
//        [--realtime]
//        [--bodies <dir>: a body catalogue, v2/tools/import-body/presets.ts --out <dir>; each Soul wears its "body"]
//   node tools/launch-video/scene.mjs --span --page <a world's old page> --from <moment> (--to <moment> | --seconds n)
//        --camera follow:<body id> | wide:<thing id> | wide:<x>,<z> | broadcast | '<camera json>' | <file>
//        [--speed 1|2|4|8] [--world-dir <its folder>] [--out <file.mp4>] [--size 1280x720] [--realtime]
//
// #6992: a take is stepped by default: the scene plays, then its span is replayed on the page with the page's clock
// stepped one output frame at a time (capture.mjs --step), so a 60 fps clip has 60 drawn moments a second however
// slowly the page draws. No sound. --realtime records as the scene plays, on the wall clock, with the game's sound.
//
// --span (0.135 P4) records a past span of a world's history instead: on its old page, from the first tick of the span
// at ×1 or faster (the page's own ×2, ×4, ×8), uncut. A moment is world µs, a moment link (`…#t=<µs>`, the page's "Link
// to this moment"), an ISO time, or `first` (the first moment the world ran). The camera is fixed or a path (`at`
// seconds from the span's start), or `{"follow": "<body id>"}` or `{"plan": {…}}` (the default), planned around the
// world's solids: from its folder when given (--world-dir: `facts.json` and `history/`), else over the network from its
// page, as soul.game serves a world (0.135 P7: people from its public history, solids from its public stream).
// #6515: `follow:<body id>`, `wide:<thing id>`, `wide:<x>,<z>` and `broadcast` name a camera of the page's own in the
// shot file instead: its Follow on that body (the planner), one fixed wide from its own framing of a thing or a point,
// or Broadcast seeded by the span's first tick (the same span gives the same cuts). Nothing is planned outside the page.
//
// 1. The world: tools/playtest/arena/new-engine/old-page.mjs brings up the old page (apps/web) on a new-engine world of
//    the scene's genesis (a committed template, or the scene's own file), with `world.add`'s things placed in it before
//    it starts. Fake minds, loopback, everything under <out>/; it is thrown away afterwards (--keep leaves it up).
// 2. The Souls: each is paired as tools/playtest/arena/new-engine/seat.mjs pairs one, and joins.
// 3. `setup` runs before the take (walk them where the scene opens); then the take starts and each beat runs at its
//    second, one command of the new client's thin command (soul's `src/cli/souls.mjs`) per Soul, exactly as an agent
//    would. No model runs, and nothing reaches into the world another way.
// 4. The take: capture.mjs records the canvas and the game's sound, uncut and at real speed, from the scene's camera:
//    `{"follow": "<soul>"}`, `{"fixed": {position, target, fov}}`, or `{"path": [{at, position, target, fov}, …]}`
//    (metres in the world's frame; a path's poses are eased between, its last held), recorded as the scene plays; or
//    `{"plan": {"subjects"?: ["ada"], "moves"?: [...], "framings"?: [...]}}`: the scene plays, @souls/camera's
//    pathfinder plans the best move around the world's solids from its history (shoot.mjs), and the take replays the
//    scene's span on the page from its first tick at ×1 with that camera. No camera: the page's own (Broadcast).
//
// scene/2:
//   { "name", "seconds", "hour"?: "HH:MM", "size"?: "1280x720", "music"?: true (the page's Music switch on for a --realtime
//     take: a dance floor's track and the world's playlist follow it; off by default, #8133),
//     "world": { "template": "worlds/templates/<name>.json" | "<file>", "add"?: [<god ops, as a template's batch>],
//                "map"?: "content/worlds/<world>/map.json", "rows"?: [<map rows>], "entries"?: ["content/kinds/<…>.json"] },
//     "souls": [{ "id": "ada", "body"?: "<preset>" | "look:<casual|punk|woman | a file in scenes/looks/>",
//                 "look"?: "<preset>" | {<core/humanoid@2 params>}, "at"?: [x, z] }],   ("away" is another name for "at")
//              (a body needs --bodies: a built catalogue, below; with `at`, the Soul walks to its own open ground there
//              and puts on its body or look before the setup, retried as a body is refused where Souls crowd; a
//              `look:` body is put on where the Soul stands)
//     "setup"?: [{ "souls": ["ada"] | "*", "do": ["act", "?bench", "--wait"], "stagger"?: 1, "capture"?: {"crew": "crew"} }
//                | { "each": { "ada": [...], "bo": [[...], [...]] } }],
//                (a step with "late": true runs once the take's page is up, and with "lead": s the take starts s seconds
//                before the take-off its answer names: a balloon boarded while the page loads would leave without it)
//     "beats": [{ "at": 0, "souls": ["ada", "bo"] | "*", "do": ["say", "hello"], "stagger"?: 1.5, "then"?: [[<words>], …], "retry"?: 3 }
//               | { "at": 0, "each": {…} }],
//              (`each`: each Soul's own command, or its own commands one after another)
//     "camera"?: { "follow": "ada" } | { "fixed": {…} } | { "path": [{…}], "smooth"?: true } | { "plan": {…} } }
// (`then`: commands sent one after another, each once the one before it has ended (its receipt), `["sleep", s]` a pause; `smooth`: one curve through the
// path's poses, at rest only at its ends, where a plain path eases in and out of each pose; `?<words>` may follow a
// verb, as in `sit:?fire-bench-east`)
// In a command, "?<words>" is the first thing the Soul's own copy finds for those words (`find`), so a scene carries no
// ids, which differ from world to world, "@<soul>" is that Soul's body, and "{name}" a value a setup step captured (the
// first `capture.name` key anywhere in its answer, as a crew's id in `carry offer`'s). Every body is put on before setup
// runs, and a setup step runs to its end (its receipt) before the next.
//
// Known limits: things are placed before the world starts (`world.add`, in both the engine's world and the page's
// scenery); a thing placed or moved while it runs is not drawn on the old page until it draws things from the stream
// (0.135 K4, W2). A joined Soul starts at the world's entry, which in hello-hamlet is inside a cottage: `setup` walks
// it out.
//
// Written to <out>/<name>/: the clip (<name>.mp4) and its sidecar, run.json (the scene, each Soul's body, every command
// and its answer), the world's folder and logs. Never commit them.
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { genesisFor, startOldPage } from '../playtest/arena/new-engine/old-page.mjs';
import { exportFacts, mapFor } from '../playtest/arena/new-engine/world.mjs';
import { defOf } from '../entry/look.mjs';
import { pairSeat } from '../playtest/arena/new-engine/seat.mjs';
import { wear } from '../playtest/arena/new-engine/strangers-hall-seat.mjs';
import { capture } from './capture.mjs';
import { amendCamera, shotCameraMeta } from '../recording-meta/meta.mjs';
import { shoot, TICK_US } from './shoot.mjs';
import { placesIn } from './v2-history.mjs';

const sleep = (s) => new Promise((ok) => setTimeout(ok, s * 1000));

/** Every problem with a scene, as strings (empty when valid). */
export function checkScene(scene) {
  const errs = [], ids = (scene?.souls ?? []).map((s) => s?.id);
  if (!/^[a-z0-9][a-z0-9-]{0,40}$/.test(scene?.name ?? '')) errs.push('name: lowercase letters, digits, dashes');
  if (!(scene?.seconds > 0)) errs.push('seconds: the take\'s length');
  if (scene?.music !== undefined && typeof scene.music !== 'boolean') errs.push('music: true or false');
  if (typeof scene?.world?.template !== 'string') errs.push('world.template: a template file');
  if (!ids.length || !ids.every((id) => /^[a-z][a-z0-9-]{0,31}$/.test(id ?? ''))) errs.push('souls[].id: lowercase letters, digits, dashes');
  if (!(scene?.souls ?? []).every((s) => s?.body === undefined || /^(look:)?[a-z][a-z0-9-]{0,40}$/.test(s.body))) errs.push('souls[].body: the name of a body preset, or look:<preset>');
  const words = (w) => Array.isArray(w) && w.length > 0 && w.every((x) => typeof x === 'string');
  const place = (p) => p === undefined || (Array.isArray(p) && p.length === 2 && p.every(Number.isFinite));
  if (!(scene?.souls ?? []).every((s) => place(s?.at))) errs.push('souls[].at: [x, z]');
  if (!(scene?.souls ?? []).every((s) => place(s?.away))) errs.push('souls[].away: [x, z]');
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
  const pose = (p) => [...p.position, ...p.target, p.fov ?? 45];
  // `smooth`: one curve through every pose (cubic Hermite, each pose's velocity from its neighbours), at rest only at the
  // first and last; otherwise each move eases in and out of its own poses
  // (monotone per coordinate: still where a coordinate turns back, and never faster than three times a neighbouring
  // move's mean, so the camera never overshoots a pose, as into the ground below a low one)
  const vel = keys.map((k, i) => pose(k).map((x, j) => {
    if (!camera.smooth || i === 0 || i === keys.length - 1) return 0;
    const d0 = (x - pose(keys[i - 1])[j]) / (k.at - keys[i - 1].at), d1 = (pose(keys[i + 1])[j] - x) / (keys[i + 1].at - k.at);
    if (d0 * d1 <= 0) return 0;
    const m = (pose(keys[i + 1])[j] - pose(keys[i - 1])[j]) / (keys[i + 1].at - keys[i - 1].at);
    return Math.sign(m) * Math.min(Math.abs(m), 3 * Math.abs(d0), 3 * Math.abs(d1));
  }));
  for (let i = 0; i <= n; i++) {
    const t = i / hz, k = keys.findIndex((p) => p.at > t), bi = k < 0 ? keys.length - 1 : k, ai = k <= 0 ? bi : k - 1;
    const a = keys[ai], b = keys[bi], d = b.at - a.at, u = a === b ? 0 : (t - a.at) / d;
    const v = a === b ? pose(a) : camera.smooth
      ? pose(a).map((x, j) => { const y = pose(b)[j], u2 = u * u, u3 = u2 * u; return (2 * u3 - 3 * u2 + 1) * x + (u3 - 2 * u2 + u) * d * vel[ai][j] + (-2 * u3 + 3 * u2) * y + (u3 - u2) * d * vel[bi][j]; })
      : pose(a).map((x, j) => x + (pose(b)[j] - x) * ease(u));
    samples.push({ t, position: v.slice(0, 3), target: v.slice(3, 6), fov: v[6], key: 'desired', cut: false, valid: true, readability: 1 });
  }
  return { schema: 'souls-shot/1', live: true, seconds, aspect, move: camera.fixed ? 'fixed' : 'path', track: { schema: 'mars-camera-track/1', hz, duration: seconds, samples } };
}

/** The client's presets (`look set casual|punk|woman`); any other `look:<name>` is the params file `scenes/looks/<name>.json`. */
const LOOK_PRESETS = ['casual', 'punk', 'woman'];
export const LOOKS_DIR = join(REPO_ROOT, 'tools/launch-video/scenes/looks');
export const bodyOf = (body) => { const m = /^look:(.+)$/.exec(body); return m && !LOOK_PRESETS.includes(m[1]) ? `look:${join(LOOKS_DIR, `${m[1]}.json`)}` : body; };

/** The first value under `key` anywhere in an answer (a crew's id in `carry offer`'s), or undefined. */
export function findKey(v, key) {
  if (!v || typeof v !== 'object') return undefined;
  if (Object.hasOwn(v, key) && (typeof v[key] === 'string' || typeof v[key] === 'number')) return v[key];
  for (const x of Object.values(v)) { const f = findKey(x, key); if (f !== undefined) return f; }
  return undefined;
}

/** A command's words with "?<words>" found in the Soul's own copy and "@<soul>" as that Soul's body. */
export async function bind(seat, words, bodies, vars = {}) {
  const out = [];
  for (const word of words) {
    // `{name}`: a value a setup step captured
    if (/^\{\w+\}$/.test(word) && vars[word.slice(1, -1)] !== undefined) { out.push(String(vars[word.slice(1, -1)])); continue; }
    // `<verb>:?<words>` and `<verb>:@<soul>` (`sit:?fire log`): the verb kept, the rest found as below
    const verb = /^(\w+):([?@].*)$/.exec(word), w = verb ? verb[2] : word, put = (v) => out.push(verb ? `${verb[1]}:${v}` : v);
    if (w.startsWith('@') && bodies[w.slice(1)]) put(bodies[w.slice(1)]);
    else if (w.startsWith('?')) {
      const found = ((await seat.cli('find', ...w.slice(1).split(/\s+/))).found ?? []).find((r) => !r.kind?.startsWith('souls:body'));
      if (!found) throw Error(`nothing found for "${w}"`);
      put(found.id);
    } else out.push(word);
  }
  return out;
}

/** The scene's world: its `add`, with a `define` for each of `entries` (kinds' entries under content/kinds, placed as
 *  `core/<kind>@1`, as join-once places its activities), and, with `map`, `rows` or `entries`, the world's facts
 *  exported with that map (rides, seats and loads offer their acts only then), its extra `rows` (a def the world's own
 *  map does not name, as Mars's has no bench seat) and a row for each entry. → {add, facts: null | file} */
export function worldOf(w, dir) {
  const entries = (w.entries ?? []).map((f) => JSON.parse(readFileSync(resolve(REPO_ROOT, f), 'utf8')));
  const add = [...entries.map((e) => ({ op: 'define', def: defOf(e) })), ...(w.add ?? [])];
  const mapFile = w.map ? resolve(REPO_ROOT, w.map) : mapFor(w.template);
  if (!w.map && !entries.length && !w.rows?.length) return { add, facts: null };
  const map = mapFile ? JSON.parse(readFileSync(mapFile, 'utf8')) : { rows: [] };
  map.rows = [...(map.rows ?? []), ...(w.rows ?? []), ...entries.map((e) => ({ def: `core/${e.kind.split(':')[1]}@1`, kind: e.kind, entry: e.kind, forms: 'own' }))];
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'map.json'), JSON.stringify(map));
  const g = genesisFor({ template: w.template, add, dir: join(dir, 'world') });
  return { add, facts: exportFacts(g.template, join(dir, 'facts.json'), join(dir, 'map.json')) };
}

export async function stage(scene, { out, keep = false, size = null, headed = false, bodies = null, realtime = false, log = (s) => console.error(`scene: ${s}`) }) {
  const errs = checkScene(scene);
  if (errs.length) throw Error(`scene: ${errs.join('; ')}`);
  const dir = resolve(out, scene.name);
  // a throwaway world each time: an earlier run's world, Souls and logs go first
  for (const d of ['world', 'seats']) rmSync(join(dir, d), { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  const run = { scene, startedAt: new Date().toISOString(), bodies: {}, commands: [] };
  const save = () => writeFileSync(join(dir, 'run.json'), JSON.stringify(run, null, 1));
  const { add, facts } = worldOf(scene.world, dir);
  const world = await startOldPage({ template: scene.world.template, add, facts, dir: join(dir, 'world'), bodies, log });
  run.page = world.page; // reshoot.mjs films a kept world again from here (private: never published)
  const seats = {};
  let staged = false;
  try {
    log(`old page ${world.page}`);
    for (const s of scene.souls) {
      seats[s.id] = await pairSeat({ world: world.world, dir: join(dir, 'seats'), label: s.id });
      run.bodies[s.id] = (await seats[s.id].join()).body;
      // a body with no place of its own (`at`) is put on where the Soul joined; a `look:` body where it stands, below
      if (s.body && !s.at && !s.away && !s.body.startsWith('look:')) run.commands.push({ at: 'join', soul: s.id, words: ['wear', s.body], answer: await seats[s.id].cli('wear', s.body) });
      log(`${s.id}: ${seats[s.id].soul}, body ${run.bodies[s.id]}`);
    }
    // each Soul's body before any setup or take (a body changed on camera reads as a glitch). `at` (or `away`): the
    // Soul's own open ground, where it puts on its body or look before anything else (a body is refused where Souls
    // crowd, as at the world's entry); a humanoid look named as its body (`look:<preset>`) is put on where it stands
    await Promise.all(scene.souls.filter((s) => s.at || s.away || s.look || s.body?.startsWith('look:')).map(async (s) => {
      const place = s.at ?? s.away ?? null;
      const cli = (...w) => seats[s.id].cli(...w), record = (row, answer) => run.commands.push({ at: 'dress', soul: s.id, ...row, answer });
      if (!s.body && !s.look) { record({ command: 'walk' }, await cli('walk', place.join(','), '--wait')); return; }
      let body = s.body ? bodyOf(s.body) : null;
      if (s.look) { const f = join(dir, 'looks', `${s.id}.json`); mkdirSync(join(dir, 'looks'), { recursive: true }); writeFileSync(f, JSON.stringify(typeof s.look === 'string' ? { preset: s.look } : s.look)); body = `look:${f}`; }
      if (s.look && place) record({ command: 'walk' }, await cli('walk', place.join(','), '--wait'));
      const end = await wear({ cli, body, away: place ?? [0, 0], record });
      log(`${s.id}: ${s.body ?? 'look'} ${end}`);
    }));
    const vars = {};
    // a setup step runs to its end: a `--wait` the world still runs is waited for by its receipt (90 s at most)
    // (a command that sent a walk and answers at once, as a crew's `carry to`, is waited for by that walk's receipt)
    const settle = async (seat, answer) => {
      const seq = answer?.stillRunning ? answer.sequence : answer?.sent?.find?.((x) => x.verb === 'dev:walk')?.sequence;
      if (seq == null || answer?.ok === false) return answer;
      for (let i = 0; i < 360; i++) { const r = (await seat.cli('receipt', String(seq)))?.receipt; if (r && r.going !== true && r.answers?.length) return { ...answer, settled: r.answers.at(-1) }; await sleep(0.25); }
      return answer;
    };
    const doOne = async (id, words, at, b = {}) => {
      // `sleep <s>`: the scene waits, nothing is sent (a Soul's own `wait` returns at its next event)
      if (words[0] === 'sleep') { await sleep(Number(words[1])); return { ok: true }; }
      try {
        const w = await bind(seats[id], words, run.bodies, vars);
        let answer = await seats[id].cli(...w);
        // a setup step refused while its ride is away (`boarding-frame-away`, "... in N s") is asked again once it is back
        const back = at === 'setup' && answer?.code === 'boarding-frame-away' && /in (\d+) s/.exec(answer.detail ?? '')?.[1];
        if (back) { run.commands.push({ at, soul: id, words: w, answer }); await sleep(Number(back) + 1); answer = await seats[id].cli(...w); }
        if (at === 'setup' || b.settle) answer = await settle(seats[id], answer);
        for (const [v, key] of Object.entries(b.capture ?? {})) vars[v] ??= findKey(answer, key);
        run.commands.push({ at, soul: id, words: w, answer });
        return answer;
      } catch (e) { run.commands.push({ at, soul: id, words, error: e.message }); log(`${id} ${words.join(' ')}: ${e.message}`); return null; }
    };
    // `each`: each Soul's own command, or its own commands in order (`[[…], […]]`), in one step, all Souls at once
    const whoOf = (b) => (b.each ? Object.keys(b.each) : b.souls === '*' ? scene.souls.map((s) => s.id) : b.souls);
    const wordsOf = (b, id) => { const w = b.each ? b.each[id] : b.do; return Array.isArray(w[0]) ? w : [w]; };
    const doAll = async (id, b, at) => { for (const w of wordsOf(b, id)) await doOne(id, w, typeof at === 'function' ? at() : at, b); };
    const runSetup = (b) => Promise.all(whoOf(b).map((id, i) => sleep(i * (b.stagger ?? 0)).then(() => doAll(id, b, 'setup'))));
    for (const b of (scene.setup ?? []).filter((b) => !b.late)) await runSetup(b);
    // `late` steps run once the take's page shows the world, just before it records (a boarding whose ride leaves soon);
    // `lead`: the take starts that many seconds before the take-off the step's answer names ("takes off in N s")
    const late = async () => {
      let at = null;
      for (const b of (scene.setup ?? []).filter((b) => b.late)) {
        const from = run.commands.length;
        await runSetup(b);
        const n = run.commands.slice(from).map((c) => /takes off in (\d+) s/.exec(JSON.stringify(c.answer ?? ''))?.[1]).find(Boolean);
        if (b.lead !== undefined && n) at = Date.now() + (Number(n) - b.lead) * 1000;
      }
      save();
      return at;
    };
    save();
    const [w, h] = (size ?? scene.size ?? '1280x720').split('x').map(Number);
    const camera = scene.camera ?? null;
    let t0 = null;
    const beats = [];
    const play = () => {
      t0 = Date.now();
      const now = () => (Date.now() - t0) / 1000;
      // a beat's `then`: more commands, each sent once the one before it has answered (a carry's `to` answers on arrival)
      // `retry`: a refused first command is sent again, 3 s later, up to that many times (a place another took meanwhile)
      const chain = async (id, b) => {
        const then = b.then ?? [], next = (i) => ({ settle: i < then.length });  // each but the last runs to its end
        for (let k = 0; ; k++) { const a = await doOne(id, b.do, now(), next(0)); if (a?.ok !== false || k >= (b.retry ?? 0)) break; await sleep(3); }
        for (const [i, words] of then.entries()) await doOne(id, words, now(), next(i + 1));
      };
      // a beat with neither: each Soul's command, or its commands one after another (`each`)
      for (const b of scene.beats ?? []) whoOf(b).forEach((id, i) => beats.push(sleep(b.at + i * (b.stagger ?? 0)).then(() => (b.then || b.retry ? chain(id, b) : doAll(id, b, now)))));
    };
    const take = { url: world.page, out: join(dir, `${scene.name}.mp4`), seconds: scene.seconds, size: `${w}x${h}`, hour: scene.hour ?? '12:00', music: scene.music === true, headed, log, meta: { kind: 'staged', recording: { id: scene.name }, world: { template: basename(scene.world.template, '.json') } } };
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
      sidecar = await capture({ ...take, shot: planned, cameraLog: true, step: !realtime }); // its drawn frames: reshoot.mjs checks a re-shoot against them
    } else if (!realtime) {
      // #6992: the scene plays, then its span is replayed on the page frame by frame with the scene's camera: a fixed
      // or path camera as a range track, a follow as the page's own Follow, none as the page's Broadcast
      const startAt = await late();
      if (startAt) await sleep(Math.max(0, (startAt - Date.now()) / 1000));
      play(); await sleep(scene.seconds); await Promise.all(beats);
      run.take = { startedAtMs: t0, seconds: scene.seconds }; save();
      await sleep(3);
      const fromUs = t0 * 1000, toUs = (t0 + scene.seconds * 1000) * 1000;
      await historyCovering({ history: join(dir, 'world/world/world/history'), fromUs, toUs, log });
      const shot = camera?.follow ? namedShot({ follow: run.bodies[camera.follow] ?? camera.follow }, { fromUs, toUs })
        : camera ? rangeShot(camera, { fromUs, toUs, aspect: w / h }) : namedShot({ broadcast: true }, { fromUs, toUs });
      writeFileSync(join(dir, `${scene.name}.shot.json`), JSON.stringify(shot));
      sidecar = await capture({ ...take, shot, step: true });
    } else {
      sidecar = await capture({ ...take, shot: camera && !camera.follow ? cameraShot(camera, scene.seconds, w / h) : null, follow: camera?.follow ? seats[camera.follow].soul : null, onReady: late, onPlay: play });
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

/** #6515: `follow:<body id>`, `wide:<thing id>`, `wide:<x>,<z>` or `broadcast`, a camera of the page's own named in the
 *  shot file (apps/web/src/WorldShotTrack.ts `ShotCamera`); null for any other text (a camera's JSON or its file). */
export function namedCamera(text) {
  const m = /^(follow|wide|broadcast)(?::(.*))?$/.exec(String(text ?? '').trim());
  if (!m) return null;
  if (m[1] === 'broadcast') { if (m[2] !== undefined) throw Error('--camera broadcast names nothing more'); return { broadcast: true }; }
  if (!m[2]) throw Error(`--camera ${m[1]}:<${m[1] === 'follow' ? 'body id' : 'thing id, or x,z'}>`);
  if (m[1] === 'follow') return { follow: m[2] };
  const at = m[2].split(',').map((x) => (x.trim() === '' ? NaN : Number(x)));
  return { wide: at.length === 2 && at.every(Number.isFinite) ? { at } : { thing: m[2] } };
}
/** A named camera over [fromUs, toUs] as a `souls-shot/1` range. */
export const namedShot = (camera, { fromUs, toUs }) => ({ schema: 'souls-shot/1', fromTick: Math.round(fromUs / TICK_US), toTick: Math.round(toUs / TICK_US), dt: TICK_US / 1e6, move: Object.keys(camera)[0], camera });

/** Records [fromUs, toUs] of a world's history on its old page (`page`), from the camera's choice: fixed or a path (any
 *  world the page reaches), or planned around its solids, `plan` or `follow` (a body id; the planner's tracking move),
 *  which reads the world's folder (`worldDir`), or a camera of the page's own named in the file (`namedCamera`'s text).
 *  At ×speed; the take is uncut. */
export async function recordSpan({ page, fromUs, toUs, camera = null, speed = 1, worldDir = null, out, size = '1280x720', hour = null, realtime = false, log = () => {} }) {
  if (!(toUs > fromUs)) throw Error('the span ends before it starts');
  const [w, h] = size.split('x').map(Number), seconds = (toUs - fromUs) / 1e6;
  let shot;
  const named = typeof camera === 'string' ? namedCamera(camera) : null;
  if (typeof camera === 'string' && !named) throw Error(`--camera: not a camera: ${camera}`);
  camera ??= { plan: {} };
  if (named) shot = namedShot(named, { fromUs, toUs });
  else if (camera.plan || camera.follow) {
    // a body by its client id (`<scope>-<n>`) or the page's (`<scope>.<n>`)
    const p = camera.plan ?? { subjects: [String(camera.follow).replace(/-(\d+)$/, '.$1')], moves: ['track', 'lead'] };
    // from the world's folder when given, else over the network from its page (0.135 P7: a live world's, as soul.game's)
    shot = (await shoot({ ...(worldDir ? { world: worldDir } : { page }), fromUs, from: 0, seconds, aspect: w / h, subjects: p.subjects ?? null, moves: p.moves, framings: p.framings, log })).shot;
  } else shot = rangeShot(camera, { fromUs, toUs, aspect: w / h });
  mkdirSync(resolve(out, '..'), { recursive: true });
  writeFileSync(`${out.replace(/\.mp4$/, '')}.shot.json`, JSON.stringify(shot));
  const r = await capture({ url: page, out, shot, speed, size, hour, log, step: !realtime, ...(named ? { meta: { camera: shotCameraMeta(shot) } } : {}) });
  // a Follow whose body the page never drew filmed a wide of its first known place: its description says so
  const shown = r.pacing?.cameraShot ?? null;
  if (named && shown?.startsWith('wide:fallback:') && existsSync(`${out}.meta.json`)) { log(`follow: ${named.follow} was not drawn; filmed a wide of its first known place`); amendCamera(out, shotCameraMeta(shot, shown), { warn: log }); }
  return r;
}

if (isMain(import.meta.url) && process.argv.includes('--span')) {
  const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i >= 0 ? process.argv[i + 1] : d; };
  const worldDir = arg('world-dir', null), cam = arg('camera', null);
  const camera = !cam ? null : namedCamera(cam) ? cam : JSON.parse(/^\s*\{/.test(cam) ? cam : readFileSync(resolve(cam), 'utf8'));
  const fromUs = momentOf(arg('from'), { worldDir }), toUs = arg('to') ? momentOf(arg('to'), { worldDir }) : fromUs + Number(arg('seconds', 10)) * 1e6;
  const out = resolve(arg('out', join(REPO_ROOT, '.local/launch-video/span.mp4')));
  const r = await recordSpan({ page: arg('page'), fromUs, toUs, camera, speed: Number(arg('speed', 1)), worldDir, out, size: arg('size', '1280x720'), realtime: process.argv.includes('--realtime'), log: (s) => console.error(`span: ${s}`) });
  console.log(JSON.stringify({ clip: out, fromUs, toUs, speed: r.speed, seconds: r.seconds, move: r.shot?.move, shotTick: r.pacing?.shotTick, toTick: r.shot?.toTick, fps: r.pacing?.fps, gpu: r.gpu }));
  process.exit(0);
}

if (isMain(import.meta.url)) {
  const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i >= 0 ? process.argv[i + 1] : d; };
  const file = process.argv[2];
  if (!file || file.startsWith('--')) { console.error(readFileSync(new URL(import.meta.url), 'utf8').split('\n').slice(1, 40).map((l) => l.replace(/^\/\/ ?/, '')).join('\n')); process.exit(2); }
  const scene = JSON.parse(readFileSync(resolve(file), 'utf8'));
  const r = await stage(scene, { out: arg('out', join(REPO_ROOT, '.local/launch-video')), keep: process.argv.includes('--keep'), size: arg('size', null), headed: process.argv.includes('--headed'), bodies: arg('bodies', null), realtime: process.argv.includes('--realtime') });
  console.log(JSON.stringify({ clip: r.clip, run: join(r.dir, 'run.json'), seconds: r.sidecar.seconds, fps: r.sidecar.pacing?.fps, gpu: r.sidecar.gpu, camera: r.run.take.camera, commands: r.run.commands.length, errors: r.run.commands.filter((c) => c.error).length }));
  if (!process.argv.includes('--keep')) process.exit(0);
  console.error(`scene: kept: ${r.world.page} (Ctrl-C stops it)`);
  const quit = async () => { await r.world.stop(); process.exit(0); };
  process.on('SIGINT', quit); process.on('SIGTERM', quit);
}
