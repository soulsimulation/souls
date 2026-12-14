// The operator binds the old registry identity to one canonical v2 route. The canonical flag is the only switch.
import { closeSync, existsSync, fstatSync, mkdirSync, openSync, readFileSync, readSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { isAbsolute, join } from 'node:path';
import { worldIdOf } from './registry.mjs';
import { scriptJson } from './page-meta.mjs';
import { dialOf, machinesOrProblem } from './world-machines.mjs';

// #6341: the client files a world serves are the ones its release's soul-client.json lists (`files[].name`), beside two
// fixed addresses, /v1/config and /llms.txt (the instructions). No list of names is kept here; a file's type comes from
// its ending.
const TYPE_BY_ENDING = { mjs: 'text/javascript; charset=utf-8', js: 'text/javascript; charset=utf-8', md: 'text/markdown; charset=utf-8',
  wasm: 'application/wasm', sha256: 'text/plain; charset=utf-8' };
const typeOf = (name) => TYPE_BY_ENDING[/\.([a-z0-9]+)$/.exec(name)?.[1]] ?? 'application/octet-stream';
// Installed artifacts and operator activation are data. The old runtime never imports or evaluates v2 code.
function readBounded(file, maximum) {
  const fd = openSync(file, 'r');
  try {
    const stat = fstatSync(fd);
    if (!stat.isFile() || stat.size > maximum) throw Error('cutover.data-invalid');
    const bytes = Buffer.alloc(stat.size);
    for (let at = 0; at < bytes.length;) {
      const n = readSync(fd, bytes, at, bytes.length - at, at);
      if (!n) throw Error('cutover.data-changed');
      at += n;
    }
    if (readSync(fd, Buffer.alloc(1), 0, 1, bytes.length)) throw Error('cutover.data-changed');
    return bytes;
  } finally { closeSync(fd); }
}
// A served name is one plain file name: no slash, no dot segment.
const PLAIN_NAME = /^[A-Za-z0-9_-][A-Za-z0-9_.-]*$/;
let listed = { dir: null, key: null, names: new Set() };
/** The names `dir`'s soul-client.json lists, read again only when that file changes (its size or time); none when unreadable. */
function servedNames(dir) {
  try {
    const file = join(dir, 'soul-client.json'), s = statSync(file), key = `${s.size}:${s.mtimeMs}`;
    if (listed.dir !== dir || listed.key !== key) {
      const c = JSON.parse(readBounded(file, 64 * 1024));
      const names = (Array.isArray(c?.files) ? c.files : []).map((f) => f?.name).filter((n) => typeof n === 'string' && PLAIN_NAME.test(n));
      listed = { dir, key, names: new Set(names) };
    }
    return listed.names;
  } catch { return new Set(); }
}
const servedPath = (dir, path) => path === '/v1/config' || path === '/llms.txt' || (path.startsWith('/') && servedNames(dir).has(path.slice(1)));
/**
 * #6398: `/v1/config`'s client part: the set's soul-client.json as `soulClient`, and, when the set carries the pin's copy
 * (release.json, v2/client/pin.mjs `served`), the world's window (minVersion, supported) laid over it and the world
 * beside it, `{release, protocol, kit}`. As v2/client/served/serve.mjs `config` gives it; read here as data.
 */
function clientConfig(dir) {
  const soulClient = JSON.parse(readBounded(join(dir, 'soul-client.json'), 64 * 1024));
  let pin;
  try { pin = JSON.parse(readBounded(join(dir, 'release.json'), 64 * 1024)); } catch { return { soulClient }; }
  const window = {
    ...(typeof pin?.minVersion === 'string' ? { minVersion: pin.minVersion } : {}),
    ...(Array.isArray(pin?.supported) ? { supported: pin.supported.map((r) => r?.version).filter((v) => typeof v === 'string') } : {}),
  };
  const w = pin?.world;
  return { soulClient: { ...soulClient, ...window }, ...(w && typeof w === 'object' ? { world: { release: w.release ?? null, protocol: w.protocol ?? null, kit: w.kit ?? null } } : {}) };
}
function answer(dir, path) {
  if (!servedPath(dir, path)) return null;
  try {
    if (path === '/v1/config') return { status: 200, type: 'application/json', body: Buffer.from(JSON.stringify(clientConfig(dir))) };
    const name = path === '/llms.txt' ? 'instructions.md' : path.slice(1);
    return { status: 200, type: typeOf(name), body: readBounded(join(dir, name), 32 * 1024 * 1024) };
  } catch { return null; }
}
// The same public stream path the v2 origin's routes accept (v2/tools/origin/world-routes.mjs): `/s/…/`, no dot segments.
export const publicStream = (s) => typeof s === 'string' && /^\/s\/[A-Za-z0-9._/-]+\/$/.test(s) && !s.split('/').some(p => p === '.' || p === '..');
// A world's gateway paths its agents use (the front door's `moved-gateway`): the socket, a creator's posts, the entries,
// the kinds text and allowed uploads, each at `/v2/<path>` on that world's gatewayd.
const AGENT_PATH = /^\/v2\/(ws|creator-token|creator-upload|creator-edit|creator-helper|entries|kinds|uploads|uploads\/1220[0-9a-f]{64})$/;
// #6340: the directory's world routes a god and a creator's client post to at the site's root (God Mode's Forsake,
// `souls-god welcome|visitors`, and the release checks' clean-up listing a creator's own worlds, #7589). The front door sends them to the directory (its directory matcher); when a front-door
// file lacks them, the launcher relays them there itself (launcher.mjs `relayDirectoryWorld`). Not `/v1/worlds` itself nor
// `/v1/worlds/settings`: the launcher asks those on the page's behalf, with its own checks.
export const DIRECTORY_WORLD_ROUTES = Object.freeze(['/v1/worlds/handoff/offer', '/v1/worlds/handoff/cancel', '/v1/worlds/handoff/accept', '/v1/worlds/archive', '/v1/worlds/welcome', '/v1/worlds/visitors', '/v1/worlds/mine']);
// The machines list (#6537), read once for each file and name the environment gives. One that is present and wrong is
// said once on stderr (`machines-unconfigured`); the worlds here are still dialled, a world that names a machine is not.
let machineList, machineListFor;
const machines = () => {
  const key = `${process.env.SOULS_MACHINES ?? ''}\n${process.env.SOULS_MACHINE ?? ''}\n${process.env.SOULS_MACHINES_OWNER ?? ''}`;
  if (machineListFor !== key) {
    machineListFor = key;
    const read = machinesOrProblem();
    machineList = read.machines;
    if (read.problem) console.error(`cutover: machines-unconfigured: the machines list is refused (${read.problem}): a world that names a machine is not dialled until it is fixed and the launcher restarted`);
  }
  return machineList;
};
// Where the launcher dials a route's gateway, `{ host, port }`, else null (world-machines.mjs `dialOf`): 127.0.0.1 for
// a world here, exactly as before the list; its machine's listed address for a world on another listed machine. The
// host comes from the two root-owned files alone.
const gatewayDial = (route) => dialOf(route, machines());
// B3-2b: the owner's box reaches the world's gateway (a same-origin WebSocket path) and the directory (this origin's
// `/v1/account/*`, which the front door sends to it), as the v2 page does on soul.game (v2/tools/ops/proxy/soul-game.caddy)
const samePath = (s) => typeof s === 'string' && /^\/[A-Za-z0-9._/-]*$/.test(s) && !s.startsWith('//') && !s.split('/').some(p => p === '.' || p === '..');
const sameOriginDir = (s) => typeof s === 'string' && /^\/[A-Za-z0-9._/-]*\/$/.test(s) && !s.startsWith('//') && !s.split('/').some(p => p === '.' || p === '..');
// #4159: the CDN origin the page reads the live stream from (`https://<host>`, nothing after it); apps/web stream-cdn.ts
// follows only the one it knows, so a binding naming any other is read from the page's origin as before.
const httpsOrigin = (s) => typeof s === 'string' && /^https:\/\/[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)+$/.test(s);
const CONFIG = /<script>window\.__simConfig=(\{.*?\})<\/script>/s;
// #4986: copies on the asset CDN of what a new viewer downloads first, so those bytes come from an edge and not from
// this host. The binding names the CDN (`firstLoadOrigin`); tools/cdn/mirror-first-load.mjs puts the copies there:
// - the replica this launcher serves, at `<origin>/assets/replica/<version>/` (the same version, so the same bytes);
// - the web build's own files (its `assets/` folder: scripts, styles, data), at `<origin>/assets/app/<name>`, with a
//   marker `<origin>/assets/app/sets/<set>.json` written last, `<set>` naming exactly this build's files (app-files.mjs).
// The page is told of a copy (`v2ReplicaCdn`, `appCdn`) only once this launcher has seen it answer there as a browser
// needs it (the right type, immutable); until then, and after a release whose files are not mirrored yet, the page loads
// this host's copies as before. Asked at most once a minute per version until it is there; a version seen is never
// asked again (the objects are never removed).
export const EDGE_LOOK_MS = 60_000;
/** -> `seen(key, files)`: true once every `[url, type]` of `files` has answered 200 as that type, immutable. */
export function edgeLook({ fetcher = globalThis.fetch, now = () => Date.now() } = {}) {
  const looks = new Map(); // key -> { ok, at, flight }
  return (key, files) => {
    let s = looks.get(key);
    if (!s) { if (looks.size >= 32) looks.clear(); looks.set(key, s = { ok: false, at: -Infinity, flight: null }); }
    if (s.ok) return true;
    if (!s.flight && now() - s.at >= EDGE_LOOK_MS && typeof fetcher === 'function') {
      s.at = now();
      s.flight = Promise.all(files.map(async ([url, type]) => {
        const r = await fetcher(url, { method: 'HEAD', redirect: 'error', signal: AbortSignal.timeout(5000) });
        return r.status === 200 && type.test(r.headers.get('content-type') ?? '') && /\bimmutable\b/.test(r.headers.get('cache-control') ?? '');
      })).then((all) => { s.ok = all.every(Boolean); }, () => { /* unreachable: this host's copy stays */ }).finally(() => { s.flight = null; });
    }
    return false;
  };
}
// 24 Nov: Explore's places of a moved world, from its published snapshot: the model the new engine's world was imported
// from (W4), so the same things by the same ids. Each thing at the world root, as the old process lists it
// (apps/server god/context-view-scene.ts contextTargetRows: its point, radius and viewpoint; meaning.ts humanTitle):
// `about` marks the ones a plain listing shows (context-views.ts `discoverable`); a search reads them all.
export const searchText = (text) => String(text).normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
const humanTitle = (ref) => { const t = ref.replace(/^(land|place|region|g)-/, '').replace(/[-_]+/g, ' ').replace(/\//g, ' / '); return t.charAt(0).toUpperCase() + t.slice(1); };
const num = (v) => (Number.isFinite(v) ? v : 0);
const wordsOf = (text) => searchText(text).split(/[^a-z0-9]+/).filter(Boolean);
/** #7927: whether a description only repeats an internal name (`names`: an import name, an id): it is a slug itself
 *  ("noticeboard-1"), or its words are a run of one name's words ("noticeboard 1" of "street-notice-board-noticeboard-1").
 *  A card shows no such line. */
export function internalWhat(what, names) {
  const w = wordsOf(what);
  if (!w.length || /^[\p{L}\p{N}]+([-_][\p{L}\p{N}]+)+$/u.test(what.trim())) return true;
  return names.some((n) => { const v = wordsOf(n); return v.some((_, i) => w.every((x, k) => v[i + k] === x)); });
}
/** #7963: the point halfway along a line of `[x, z]` points, on the line itself, and the line's length. */
function halfwayAlong(line) {
  const legs = line.slice(1).map((q, i) => Math.hypot(q[0] - line[i][0], q[1] - line[i][1])), length = legs.reduce((n, l) => n + l, 0);
  let left = length / 2;
  for (const [i, l] of legs.entries()) {
    if (left <= l && l > 0) { const f = left / l, [a, b] = [line[i], line[i + 1]]; return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]; }
    left -= l;
  }
  return line[0];
}
const xz = (list) => (Array.isArray(list) ? list.filter((q) => Array.isArray(q) && Number.isFinite(q[0]) && Number.isFinite(q[1])) : []);
/**
 * Explore's places of a published snapshot. A place's point and radius come from its own geometry: an outline (`shape.area`,
 * at `params.level`), a line with a width (`shape.path`, a deck, a road or a range: halfway along it, at
 * `params.level`, else `params.height`, the top it is drawn to), else its position and its kind's box. #7963: a place
 * whose shape has neither, or none that can be read, is left out and named to `unread` (`place.geometry-unreadable`),
 * never put at its position by default (a pier at the origin flew Explore to Commons Field).
 */
export function snapshotPlaces(s, { unread = () => {} } = {}) {
  const box = new Map((Array.isArray(s?.defs) ? s.defs : []).map((d) => [`${d?.name}@${d?.version}`, d?.size?.box]));
  const out = [];
  for (const e of Array.isArray(s?.entities) ? s.entities : []) {
    if (typeof e?.id !== 'string' || e.id.startsWith('h_') || e.in?.parent !== 'world' || !Array.isArray(e.p) || e.p.length !== 3) continue;
    const [x, y, z] = e.p.map(num), yaw = num(e.r), sc = Number.isFinite(e.s) && e.s > 0 ? e.s : 1, b = box.get(e.def);
    const [bx, by, bz] = Array.isArray(b) ? b.map(num) : [1, 1, 1];
    // a thing-local point (an authored viewpoint's eye and at) in the world, as localContextPoint carries it
    const at = (v) => { const [u, h, w] = v.map(num), c = Math.cos(yaw), si = Math.sin(yaw); return [x + (u * c + w * si) * sc, y + h * sc, z + (-u * si + w * c) * sc]; };
    let point = [x, y + by * sc / 2, z], radius = Math.max(0.5, Math.hypot(bx, bz) * sc / 2);
    const area = xz(e.shape?.area), line = area.length ? [] : xz(e.shape?.path);
    if (area.length) {
      point = [area.reduce((n, q) => n + q[0], 0) / area.length, num(e.params?.level), area.reduce((n, q) => n + q[1], 0) / area.length];
      radius = Math.max(...area.map((q) => Math.hypot(q[0] - point[0], q[1] - point[2])));
    } else if (line.length) {
      const [px, pz] = halfwayAlong(line), top = Number.isFinite(e.params?.level) ? e.params.level : num(e.params?.height);
      point = [px, top, pz];
      radius = Math.max(0.5, ...line.map((q) => Math.hypot(q[0] - px, q[1] - pz) + num(e.params?.width) / 2));
    } else if (e.shape != null) {
      unread({ code: 'place.geometry-unreadable', ref: e.id });
      continue;
    }
    const a = e.about && typeof e.about === 'object' ? e.about : null, v = a?.viewpoint;
    const viewpoint = Array.isArray(v?.eye) && Array.isArray(v?.at) && v.eye.length === 3 && v.at.length === 3 ? { eye: at(v.eye), at: at(v.at) } : undefined;
    const title = typeof a?.title === 'string' && a.title ? a.title : humanTitle(typeof e.name === 'string' && e.name ? e.name : e.id);
    const aliases = Array.isArray(a?.aliases) ? a.aliases.filter((s) => typeof s === 'string') : [];
    const what = typeof a?.what === 'string' && !internalWhat(a.what, [e.id, ...(typeof e.name === 'string' ? [e.name] : [])]) ? a.what : null;
    out.push({ target: { ref: e.id, title, ...(what ? { what } : {}), point, radius, enclosed: false, ...(viewpoint ? { viewpoint } : {}) },
      shown: !!a, text: searchText(`${title} ${what ?? ''} ${aliases.join(' ')}`) });
  }
  return out;
}
/** 27 Nov (first day): Explore's search, `places` (snapshotPlaces) that match `q` (searchText), best first. A search for
 *  "park" listed 51 things in id order, "Park pond lilies 3" first and Town Park 26th. #7927: a search lists what the
 *  plain listing lists, the places with an authored meaning (`shown`); a thing with none (a lily, a light string, a
 *  table) is not a place, and is never listed ("Street notice board noticeboard 1" was). By how the title matches: the
 *  title itself, then its last words (English names a thing last: "Town Park" is a park, "Park Gazebo" a gazebo), then
 *  a word of it, then any part of it, then only the description or an alias; then the shorter title, then by title. */
export function searchPlaces(places, q) {
  const word = new RegExp(`(^|[^a-z0-9])${q.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}`);
  const rank = (title) => {
    if (title === q) return 0;
    if (title.endsWith(q) && word.test(title.slice(-q.length - 1))) return 1;
    return word.test(title) ? 2 : title.includes(q) ? 3 : 4;
  };
  return places.filter((p) => p.shown && p.text.includes(q))
    .map((p) => { const title = searchText(p.target.title); return { p, title, key: [rank(title), title.length] }; })
    .sort((a, b) => a.key[0] - b.key[0] || a.key[1] - b.key[1] || (a.title < b.title ? -1 : a.title > b.title ? 1 : 0) || (a.p.target.ref < b.p.target.ref ? -1 : 1))
    .map((x) => x.p);
}
/** #4177: the world page with `v2Stream` (and `v2Bodies`, when given) written into its inline config
 *  (page-meta.mjs writes that `<script>` first in <head>; the page's v2-engine reads the fields).
 *  `fields` is the body catalogue's directory, or (B3-2b) an object of the page's other v2 fields (`v2Bodies`,
 *  `v2Gateway`, `v2Directory`). A page without one is returned unchanged. */
export function withV2Stream(html, stream, fields = null) {
  const extra = typeof fields === 'string' ? { v2Bodies: fields } : Object.fromEntries(Object.entries(fields ?? {}).filter(([, v]) => v));
  const m = CONFIG.exec(html);
  if (!m) return html;
  let config;
  try { config = JSON.parse(m[1]); } catch { return html; }
  if (!config || typeof config !== 'object' || Array.isArray(config)) return html;
  return html.slice(0, m.index) + `<script>window.__simConfig=${scriptJson({ ...config, v2Stream: stream, ...extra })}</script>` + html.slice(m.index + m[0].length);
}
// #4177: the old page's static content of a world routed to v2 (its scene, snapshot, items, platforms, config and kernel),
// published once at route time from the old world's own read-only views into the binding's `staticDir`, the directory the
// v2 origin serves beside the world's stream (`<stream>static/`). While routed, the page's reads of them are answered from
// those files, so the page loads no captured file and the old world is not asked again. /v1/config keeps its client answer.
const STATIC = { 'scene.json': '/v1/scene', 'snapshot.json': '/v1/world/snapshot', 'items.json': '/v1/edge/items',
  'platforms.json': '/v1/edge/platforms', 'config.json': '/v1/config', 'kernel.json': '/v1/kernel' };
const SERVED = new Map(Object.entries(STATIC).filter(([name]) => name !== 'config.json').map(([name, path]) => [path, name]));
const unavailable = () => Object.assign(Error('cutover.activation-unavailable'), { code: 'cutover.activation-unavailable' });
export const bindingId = ({ oldWorldId, canonicalSlug, routesFile, clientDir }) => createHash('sha256').update(JSON.stringify([oldWorldId, canonicalSlug, routesFile, clientDir])).digest('hex');

// B3-1: the body catalogue's files a routed page may read from the binding's `bodiesDir` (v2/web/body-assets.ts's names)
const BODY_FILE = /^(?:[a-z][a-z0-9_]*\.(?:json|diag)|[a-z0-9-]+\.mesh\.glb|clips-[a-z0-9-]+\.glb|models\/[a-f0-9]{64}\.(?:glb|json|mesh)|decoder\/draco_[a-z_]+\.(?:js|wasm))$/;
const bodyType = (name) => ({ json: 'application/json', glb: 'model/gltf-binary', wasm: 'application/wasm', js: 'text/javascript; charset=utf-8' })[name.split('.').pop()] ?? 'application/octet-stream';

/** The launcher's fence. A binding is one world's (`{oldWorldId, canonicalSlug, routesFile, clientDir, …}`, Eden's file
 *  as installed) or, W1 (0.133), a list of them (`{schema: 'souls/cutover-binding/2', worlds: [one world's, …]}`), each
 *  with its own route, static folder and published views; the launcher passes each request's world and the fence answers
 *  for that world's own binding. Given `binding`, that binding; otherwise the binding file (`SOULS_CUTOVER_BINDING`, else
 *  /etc/souls/cutover-binding.json), read again when it changes (looked at once a second), so the switch command
 *  (v2-switch.mjs) takes effect without a restart. No file: an ordinary old launcher until one is written. An invalid
 *  file refuses startup; written invalid later, the last valid binding stays and `log` says so. */
export function cutoverFence({ binding, file = process.env.SOULS_CUTOVER_BINDING || '/etc/souls/cutover-binding.json', log = () => {}, now = () => Date.now(), fetcher = globalThis.fetch, appSet = () => null } = {}) {
  // #4986: one memory of what the CDN holds, kept across binding reloads; `appSet()` names the web build's files (app-files.mjs)
  const edge = { seen: edgeLook({ fetcher, now }), appSet };
  if (binding !== undefined) return fenceOf(binding, edge);
  let seen, current = null, checked = -Infinity;
  const load = (first = false) => {
    if (!first && now() - checked < 1000) return current;
    checked = now();
    let st = null; try { st = statSync(file); } catch { /* no binding (yet) */ }
    const key = st ? `${st.ino}:${st.size}:${st.mtimeMs}` : null;
    if (key === seen) return current;
    seen = key;
    if (!st) return (current = null);
    try { current = fenceOf(JSON.parse(readFileSync(file, 'utf8')), edge); }
    catch { if (first) throw Error('cutover.binding-invalid'); log(`cutover: ${file} is not a valid binding; the last valid one stays`); }
    return current;
  };
  load(true);
  return {
    bound: () => !!load(),
    routeOnly: () => load()?.routeOnly() ?? [],
    agent: (slug, path) => load()?.agent(slug, path) ?? null,
    inspect: (registry) => load()?.inspect(registry),
    v2Stream: (w) => load()?.v2Stream(w) ?? null,
    v2World: (w) => load()?.v2World(w) ?? null,
    gatewayAt: (w) => load()?.gatewayAt(w) ?? null,
    v2Bodies: (w) => load()?.v2Bodies(w) ?? null,
    replicaFiles: (w) => load()?.replicaFiles(w) ?? null,
    v2Fields: (w) => load()?.v2Fields(w) ?? null,
    publish: (w, read) => load()?.publish(w, read) ?? Promise.resolve(null),
    published: (w) => load()?.published(w) ?? false,
    publishedSeq: (w) => load()?.publishedSeq(w) ?? null,
    publishedPlaces: (w) => load()?.publishedPlaces(w) ?? null,
    handle: (req, res, w, url, o) => load()?.handle(req, res, w, url, o) ?? false,
  };
}

export const BINDINGS = 'souls/cutover-binding/2';
/** The bindings a binding file holds: a list's worlds, or the one world of a single binding. */
export const bindingsOf = (binding) => (Array.isArray(binding?.worlds) ? binding.worlds : [binding]);

/** D2 (0.134): the registry id the launcher gives a world with no old twin, one the routes file routes to the new engine
 *  that no binding binds (registry ids are `<slug>-<n>`, so the two never meet). */
export const routeOnlyId = (slug) => `v2:${slug}`;

/** D2 (0.134): a world with no old twin. Every world the binding's routes file routes to the new engine (`canonical`, not
 *  `archived`, a public stream) that no binding binds is served as one: the launcher builds its page (the old page) and
 *  lists it, and the fence answers its client, body and refused-write reads as for a bound world. It takes the first
 *  binding's routes file, client and body folders; it has no static folder (no old views: the page draws from the stream). */
function withRouteOnly(fence, bindings, edge, site) {
  const first = bindings[0], bound = new Set(bindings.map((b) => b.canonicalSlug)), fences = new Map();
  const table = () => {
    let value; try { value = JSON.parse(readBounded(first.routesFile, 32 * 1024 * 1024)); } catch { return {}; }
    if (value?.schema !== 'souls/world-routes/1' || !value.worlds || typeof value.worlds !== 'object' || Array.isArray(value.worlds)) return {};
    return value.worlds;
  };
  // #6553: a row the table routes to the new engine (canonical, not archived, a public stream), bound or not; `routed`
  // is such a row no binding binds (a world with no old twin)
  const routedAny = (slug, r) => /^[a-z0-9][a-z0-9-]{0,62}$/.test(slug) && r && typeof r === 'object'
    && r.canonical === true && r.archived !== true && publicStream(r.stream);
  const routed = (slug, r) => !bound.has(slug) && routedAny(slug, r);
  const routeOnly = () => Object.entries(table()).filter(([slug, r]) => routed(slug, r)).map(([slug]) => slug);
  // 26 Nov: a world with no old twin answers its agents here, as the front door's own routes answer a moved world's
  // (v2/tools/ops/proxy/soul-game-moved.caddy `moved-world`): the bootstrap (and world.json) the client pairs from,
  // built from the routes file as the v2 origin builds it (v2/tools/origin/world-routes.mjs), and its gateway's agent
  // paths, which the launcher passes to that world's gatewayd. A created world is in no caddy line, so without this its
  // bootstrap was this launcher's 404 and no agent could pair with it or reach its gateway.
  // #6553: a bound world's too, by its canonical slug (its table row), so a front door that lacks one of its agent
  // paths costs a hop here, never 404 world.new-engine.
  const agent = (slug, path) => {
    const bootstrap = path === '/v1/bootstrap' || path === '/views/world.json';
    if (!bootstrap && !AGENT_PATH.test(path)) return null;
    const worlds = table(), r = Object.hasOwn(worlds, slug) ? worlds[slug] : null;
    if (!routedAny(slug, r)) return null;
    const base = `/w/${slug}`;
    if (bootstrap) return { bootstrap: { world: slug, stream: r.stream, ...(publicStream(r.history) ? { history: r.history } : {}), directory: '/', gateway: `${base}/v2/ws`, creatorToken: `${base}/v2/creator-token` } };
    return { port: null, ...gatewayDial(r) };
  };
  const of = (w) => {
    const slug = typeof w?.worldId === 'string' && w.worldId.startsWith('v2:') ? w.worldId.slice(3) : null;
    if (!slug || bound.has(slug) || !routeOnly().includes(slug)) return null;
    let f = fences.get(slug);
    if (!f) fences.set(slug, f = oneFence({ oldWorldId: routeOnlyId(slug), canonicalSlug: slug, routesFile: first.routesFile, clientDir: first.clientDir,
      ...(first.bodiesDir ? { bodiesDir: first.bodiesDir } : first.v2Bodies ? { v2Bodies: first.v2Bodies } : {}), ...(first.v2Directory ? { v2Directory: first.v2Directory } : {}),
      ...(first.firstLoadOrigin ? { firstLoadOrigin: first.firstLoadOrigin } : {}),
      // #6530: its own stream switch, if the binding file has one for it; else the site's default, as a bound world's
      ...(site.routeOnlyWorlds[slug]?.v2StreamOrigin !== undefined ? { v2StreamOrigin: site.routeOnlyWorlds[slug].v2StreamOrigin } : {}) }, edge, site));
    return f;
  };
  return {
    routeOnly,
    agent,
    inspect: (registry) => ({ ...fence.inspect(registry), routeOnly: routeOnly() }),
    v2Stream: (w) => (of(w) ?? fence).v2Stream(w),
    v2World: (w) => (of(w) ?? fence).v2World(w),
    gatewayAt: (w) => (of(w) ?? fence).gatewayAt(w),
    v2Bodies: (w) => (of(w) ?? fence).v2Bodies(w),
    replicaFiles: (w) => (of(w) ?? fence).replicaFiles(w),
    v2Fields: (w) => (of(w) ?? fence).v2Fields(w),
    publish: (w, read) => (of(w) ? Promise.resolve(null) : fence.publish(w, read)),
    published: (w) => (of(w) ? false : fence.published(w)),
    publishedSeq: (w) => (of(w) ? null : fence.publishedSeq(w)),
    publishedPlaces: (w) => (of(w) ? null : fence.publishedPlaces(w)),
    handle: (req, res, w, url, o) => (of(w) ?? fence).handle(req, res, w, url, o),
  };
}

/** #6530: the binding file's site-wide fields (siteOf): a tool that rewrites the file keeps them at its top level. */
export const SITE_FIELDS = ['streamOriginDefault', 'routeOnlyWorlds'];
/** #6530: the binding file's site-wide settings, at its top level (beside `worlds`, or on the one world's binding):
 *  `streamOriginDefault`, the stream CDN every routed world's page reads from unless its own binding says otherwise
 *  (`v2StreamOrigin`: another origin, or `false` for its own), or `false`: none, the owner's off, which a release keeps
 *  (release.sh `stream binding` sets the CDN only on a file with no `streamOriginDefault`); and `routeOnlyWorlds`, `{ <slug>: { v2StreamOrigin } }`,
 *  the same per-world switch for a world no binding binds (a created world). */
function siteOf(binding) {
  const { streamOriginDefault, routeOnlyWorlds } = binding ?? {};
  const switchOk = (v) => v === undefined || v === false || httpsOrigin(v);
  if (streamOriginDefault !== undefined && streamOriginDefault !== false && !httpsOrigin(streamOriginDefault)) throw Error('cutover.binding-invalid');
  if (routeOnlyWorlds !== undefined && (!routeOnlyWorlds || typeof routeOnlyWorlds !== 'object' || Array.isArray(routeOnlyWorlds)
      || Object.entries(routeOnlyWorlds).some(([slug, w]) => !/^[a-z0-9][a-z0-9-]{0,62}$/.test(slug) || !w || typeof w !== 'object' || Array.isArray(w)
        || Object.keys(w).some((k) => k !== 'v2StreamOrigin') || !switchOk(w.v2StreamOrigin)))) throw Error('cutover.binding-invalid');
  return { streamOriginDefault: streamOriginDefault || null, routeOnlyWorlds: routeOnlyWorlds ?? {} };
}

function fenceOf(binding, edge) {
  const site = siteOf(binding);
  if (!binding || typeof binding !== 'object' || (binding.worlds === undefined && binding.schema === undefined)) return withRouteOnly(oneFence(binding, edge, site), [binding], edge, site);
  if (binding.schema !== BINDINGS || !Array.isArray(binding.worlds) || !binding.worlds.length) throw Error('cutover.binding-invalid');
  const fences = binding.worlds.map((b) => oneFence(b, edge, site));
  const distinct = (key) => { const v = binding.worlds.map((b) => b[key]).filter((x) => x !== undefined); return new Set(v).size === v.length; };
  // one entry per world, and never two worlds publishing into one static folder (each clears its own on rollback)
  if (!distinct('canonicalSlug') || !distinct('oldWorldId') || !distinct('staticDir')) throw Error('cutover.binding-invalid');
  const of = (w) => fences.find((f) => f.bound(w));
  return withRouteOnly({
    inspect: (registry) => ({ configured: true, worlds: fences.map((f) => f.inspect(registry)) }),
    v2Stream: (w) => of(w)?.v2Stream(w) ?? null,
    v2World: (w) => of(w)?.v2World(w) ?? null,
    gatewayAt: (w) => of(w)?.gatewayAt(w) ?? null,
    v2Bodies: (w) => of(w)?.v2Bodies(w) ?? null,
    replicaFiles: (w) => of(w)?.replicaFiles(w) ?? null,
    v2Fields: (w) => of(w)?.v2Fields(w) ?? null,
    publish: (w, read) => of(w)?.publish(w, read) ?? Promise.resolve(null),
    published: (w) => of(w)?.published(w) ?? false,
    publishedSeq: (w) => of(w)?.publishedSeq(w) ?? null,
    publishedPlaces: (w) => of(w)?.publishedPlaces(w) ?? null,
    handle: (req, res, w, url, o) => of(w)?.handle(req, res, w, url, o) ?? false,
  }, binding.worlds, edge, site);
}

function oneFence(binding, edge = { seen: () => false, appSet: () => null }, site = { streamOriginDefault: null }) {
  if (!binding || typeof binding.oldWorldId !== 'string' || !binding.oldWorldId.length || binding.oldWorldId.length > 256 || /[\x00-\x1f\x7f]/.test(binding.oldWorldId) || !/^[a-z0-9][a-z0-9-]{0,62}$/.test(binding.canonicalSlug)
      || !isAbsolute(binding.routesFile ?? '') || !isAbsolute(binding.clientDir ?? '') || (binding.staticDir !== undefined && !isAbsolute(binding.staticDir)) || (binding.v2Bodies !== undefined && !sameOriginDir(binding.v2Bodies)) || (binding.bodiesDir !== undefined && !isAbsolute(binding.bodiesDir))
      || (binding.appearance !== undefined && (!isAbsolute(binding.appearance.file ?? '') || !/^[a-f0-9]{64}$/.test(binding.appearance.sha256 ?? '') || binding.appearance.world !== binding.canonicalSlug || !publicStream(binding.appearance.stream)))
      || (binding.v2Gateway !== undefined && !samePath(binding.v2Gateway)) || (binding.v2Directory !== undefined && binding.v2Directory !== '/')
      || (binding.v2StreamOrigin !== undefined && binding.v2StreamOrigin !== false && !httpsOrigin(binding.v2StreamOrigin))
      || (binding.firstLoadOrigin !== undefined && !httpsOrigin(binding.firstLoadOrigin))) throw Error('cutover.binding-invalid');
  // v2Bodies: the same-origin directory serving the v2 body catalogue (bodies.json and its models), as the operator places it.
  // bodiesDir (B3-1): a built body-assets folder (V2_BODY_ASSETS) this launcher serves at the world's `v2/bodies/` while
  // routed; v2Bodies then defaults to that path.
  const { oldWorldId, canonicalSlug, routesFile, clientDir, staticDir, bodiesDir } = binding;
  const v2Bodies = binding.v2Bodies ?? (bodiesDir ? `/w/${canonicalSlug}/v2/bodies/` : null);
  let publishing = null, published = null; // the flight, and the stream the files in staticDir were published for
  // 24 Nov: a static folder the launcher cannot write (its unit's ProtectSystem=strict sandbox) never leaves a routed page
  // without its views: they are held here instead, for the stream they were read for, and served as the files would be
  let held = null, seqOf = null; // seqOf: the published snapshot's seq answer and places, by its sha256 (publishedSnapshot)
  // The manifest goes first: without it nothing here is served, so a reader never mixes one routing's files with another's
  // while they are removed or rewritten. Then the six files (and any `.tmp` a stopped publish left).
  const clear = () => {
    held = null;
    if (!staticDir) return;
    rmSync(join(staticDir, 'manifest.json'), { force: true });
    for (const name of [...Object.keys(STATIC), 'manifest.json']) { rmSync(join(staticDir, name), { force: true }); rmSync(join(staticDir, `${name}.tmp`), { force: true }); }
  };
  const manifest = () => { try { return JSON.parse(readBounded(join(staticDir, 'manifest.json'), 1024 * 1024)); } catch { return null; } };
  // one published view for `stream`: the file in staticDir, else the view held in memory, else null (the old world answers)
  const view = (stream, name) => {
    if (!staticDir || !stream) return null;
    const m = manifest();
    if (m?.files?.[name] && m.stream === stream) return readBounded(join(staticDir, name), 64 * 1024 * 1024);
    return held?.m.stream === stream && held.m.files[name] ? held.bodies[name] : null;
  };
  const route = () => {
    try {
      const value = JSON.parse(readBounded(routesFile, 32 * 1024 * 1024));
      if (!value || value.schema !== 'souls/world-routes/1' || !value.worlds || typeof value.worlds !== 'object' || Array.isArray(value.worlds)
          || !Object.hasOwn(value.worlds, canonicalSlug)) throw unavailable();
      const route = value.worlds[canonicalSlug];
      if (!route || typeof route !== 'object' || Array.isArray(route) || (route.canonical !== undefined && typeof route.canonical !== 'boolean')) throw unavailable();
      return route;
    } catch { throw unavailable(); }
  };
  const active = () => route().canonical === true;
  // The replica the routed page loads, by version (cdn-walk, 24 Nov: `/replica_bg.wasm` answered no-store, so every
  // viewer fetched its 2 MB again). `<world>/v2/replica/<version>/` holds replica.js and the replica_bg.wasm it loads
  // beside itself, the version being the first 16 hex of sha256 over both files, so the page's two files always match
  // and the current version's answers are immutable. The plain `/replica.js` and `/replica_bg.wasm` the Soul client's
  // upgrade reads keep no-store. Read again when either file's size or time changes.
  let replica = null;
  const replicaNow = () => {
    const key = ['replica.js', 'replica_bg.wasm'].map((n) => { const s = statSync(join(clientDir, n)); return `${s.ino}:${s.size}:${s.mtimeMs}`; }).join('/');
    if (replica?.key !== key) {
      const js = readBounded(join(clientDir, 'replica.js'), 32 * 1024 * 1024), wasm = readBounded(join(clientDir, 'replica_bg.wasm'), 32 * 1024 * 1024);
      replica = { key, js, wasm, version: createHash('sha256').update(js).update(wasm).digest('hex').slice(0, 16) };
    }
    return replica;
  };
  const replicaVersion = () => { try { return replicaNow().version; } catch { return null; } };
  const bound = (w) => !!w && worldIdOf(w) === oldWorldId;
  return {
    bound,
    inspect(registry) {
      const w = registry.worlds.find(bound);
      if (!w) throw Error('cutover.binding-world-missing');
      try {
        const c = JSON.parse(answer(clientDir, '/v1/config').body).soulClient;
        if (c.contract !== 'souls-v2/1' || !/^\d+\.\d+\.\d+$/.test(c.version) || !Array.isArray(c.files)) throw Error();
        for (const [name, described] of [['eden.mjs', c], ['skill.md', c.skill], ...['replica.js', 'replica_bg.wasm'].map(name => [name, c.files.find(f => f.name === name)])]) {
          const got = answer(clientDir, `/${name}`)?.body;
          if (!got || got.length !== described?.bytes || createHash('sha256').update(got).digest('hex') !== described.sha256) throw Error();
        }
      } catch { throw Error('cutover.client-unavailable'); }
      return { configured: true, oldWorldId, canonicalSlug, bindingId: bindingId(binding), active: active() };
    },
    /** #4177: the v2 stream the bound world's page reads (its route's `stream`) while the world is routed to v2, else
     *  null: another world, the switch off, or an activation that cannot be verified (its reads answer 503 then). */
    v2Stream(w) {
      if (!bound(w)) return null;
      let stream = null;
      try { const r = route(); stream = r.canonical === true && publicStream(r.stream) ? r.stream : null; } catch { /* unverifiable: not routed */ }
      if (stream !== published) published = null; // rolled back (or re-routed): the next routing publishes afresh
      // rolled back (or the routing cannot be verified): the previous routing's files go, so a re-route never serves them
      if (!stream && staticDir && !publishing && (held || existsSync(join(staticDir, 'manifest.json')))) { try { clear(); } catch { /* an unwritable folder: nothing of it is served */ } }
      return stream;
    },
    /** The world's name in the new engine (its routes key, the `world` its Souls are paired for), under the same rule as
     *  `v2Stream` (routed, else null): the home page's My Souls reads a moved world's Souls from the directory by it. */
    v2World(w) { return this.v2Stream(w) ? canonicalSlug : null; },
    /** #6381: where the world's gatewayd is dialled, `{ host, port }` (its route's `gateway`; #6537: on its machine), under the same rule as `v2Stream`
     *  (routed, else null): the world list asks it whether the world answers (launcher.mjs `lookGateways`). */
    gatewayAt(w) {
      if (!this.v2Stream(w)) return null;
      try { return gatewayDial(route()); } catch { return null; }
    },
    /** #4177: the body catalogue's directory for the page, under the same rule as `v2Stream` (routed, else null). */
    v2Bodies(w) { return v2Bodies && this.v2Stream(w) ? v2Bodies : null; },
    /** #8167: the replica the routed page loads, as its two files here (soul-names.mjs), under the same rule (routed, else null). */
    replicaFiles(w) { return this.v2Stream(w) ? { js: join(clientDir, 'replica.js'), wasm: join(clientDir, 'replica_bg.wasm') } : null; },
    /** B3-2b: every v2 field the routed page's inline config carries beside `v2Stream` (null when not routed): the body
     *  catalogue's directory, the world's name in the new engine, and where the owner's box finds the gateway and the directory (the binding's, else the
     *  front door's paths: `/w/<world>/v2/ws` and `/`). */
    v2Fields(w) {
      if (!this.v2Stream(w)) return null;
      // R2 (0.133): the world's public history export (its route's `history`, `/s/…/`), for the page's past time
      let history = null;
      try { const r = route(); history = publicStream(r.history) ? r.history : null; } catch { /* none */ }
      const version = replicaVersion(), cdn = binding.firstLoadOrigin ?? null;
      let set = null; try { set = cdn ? edge.appSet() : null; } catch { set = null; }
      if (typeof set !== 'string' || !/^[0-9a-f]{32}$/.test(set)) set = null;
      // v2Views: whether the old views (snapshot, scene, items, platforms, kernel) are published; the page asks for none
      // when they are not (apps/web scene-offer.ts oldViews), since each would answer 404
      // v2World: the world's name in the new engine, which the navbar's "your Souls" asks the directory by (the stream's
      // folder is the world's id, not its name)
      // v2StreamOrigin (#4159): the CDN in front of the stream, when the binding names one (docs/operations/cdn.md);
      // #6530: the world's own (`false`: none), else the binding file's site-wide `streamOriginDefault`
      const streamOrigin = binding.v2StreamOrigin === false ? null : binding.v2StreamOrigin ?? site.streamOriginDefault;
      return { ...(v2Bodies ? { v2Bodies } : {}), ...(streamOrigin ? { v2StreamOrigin: streamOrigin } : {}), v2World: canonicalSlug, v2Gateway: binding.v2Gateway ?? `/w/${canonicalSlug}/v2/ws`, v2Directory: binding.v2Directory ?? '/', ...(history ? { v2History: history } : {}),
        v2Views: this.published(w),
        ...(binding.appearance?.stream === this.v2Stream(w) ? {v2Appearance:{url:`/w/${canonicalSlug}/v2/appearance/${binding.appearance.sha256}.json`,sha256:binding.appearance.sha256,world:canonicalSlug,stream:binding.appearance.stream}} : {}),
        ...(version ? { v2Replica: `/w/${canonicalSlug}/v2/replica/${version}/replica.js` } : {}),
        // #4986: the copies on the asset CDN, each once this launcher has seen it there (edgeLook): the same version's
        // replica (`v2ReplicaCdn`), and the folder holding this web build's own files (`appCdn`)
        ...(version && cdn && edge.seen(`replica ${cdn} ${version}`, [[`${cdn}/assets/replica/${version}/replica.js`, /^text\/javascript\b/], [`${cdn}/assets/replica/${version}/replica_bg.wasm`, /^application\/wasm\b/]])
          ? { v2ReplicaCdn: `${cdn}/assets/replica/${version}/replica.js` } : {}),
        ...(set && edge.seen(`app ${cdn} ${set}`, [[`${cdn}/assets/app/sets/${set}.json`, /^application\/json\b/]]) ? { appCdn: `${cdn}/assets/app/` } : {}) };
    },
    /** #4177: at route time, the old world's static views (`read(path)` -> `{ status, body }` from its process) written
     *  into staticDir, each file whole (`.tmp`, then renamed; the origin never serves a `.tmp`), the manifest last. Once
     *  per routing: a later call for the same stream does nothing. Resolves to the manifest, or null (not routed, or no
     *  staticDir); rejects when the old world does not answer its snapshot (nothing is then served: its views answer live).
     *  A staticDir the launcher cannot write (24 Nov: EROFS under the unit's sandbox) holds the views in memory instead:
     *  that flight's manifest names why (`unwritable`, for the launcher's log line) and the page is served the same. */
    publish(w, read) {
      const stream = staticDir ? this.v2Stream(w) : null;
      if (!stream) { published = null; return Promise.resolve(null); }
      if (published === stream) return Promise.resolve(held?.m.stream === stream ? held.m : manifest());
      return publishing ??= (async () => {
        const files = {}, bodies = {};
        let unwritable = null;
        try { mkdirSync(staticDir, { recursive: true }); clear(); } catch (e) { unwritable = e; held = null; }
        for (const [name, path] of Object.entries(STATIC)) {
          let a; try { a = await read(path); } catch { a = null; }
          if (a?.status !== 200) { if (name === 'snapshot.json') { try { clear(); } catch { /* unwritable */ } throw Error('cutover.static-snapshot-unavailable'); } continue; }
          bodies[name] = a.body;
          files[name] = { from: path, bytes: a.body.length, sha256: createHash('sha256').update(a.body).digest('hex') };
        }
        const m = { schema: 'souls/old-static/1', world: canonicalSlug, oldWorldId, stream, files };
        try {
          if (unwritable) throw unwritable;
          for (const name of Object.keys(files)) { writeFileSync(join(staticDir, `${name}.tmp`), bodies[name]); renameSync(join(staticDir, `${name}.tmp`), join(staticDir, name)); }
          writeFileSync(join(staticDir, 'manifest.json.tmp'), JSON.stringify(m)); renameSync(join(staticDir, 'manifest.json.tmp'), join(staticDir, 'manifest.json'));
        } catch (e) {
          try { clear(); } catch { /* the folder stays as it was; its manifest, if any, names another stream */ }
          held = { m, bodies };
          published = stream;
          return { ...m, unwritable: `${staticDir}: ${e?.code ?? e?.message ?? e}` };
        }
        published = stream;
        return m;
      })().finally(() => { publishing = null; });
    },
    /** `o.config()`: the routed world's page config, which its `/v1/config` answers beside `soulClient` (else only that).
     *  `o.cold`: the world has no old process to ask (24 Nov; D2b: every moved world, launcher.mjs oldCold): a view not
     *  published for this stream is then answered 404 `world.new-engine`, as for a world with no old twin, and the page
     *  draws the world from its stream (W2, stream-scene.ts). */
    /** Whether the old views are published for the world's current stream (its snapshot, in staticDir or held). */
    published(w) {
      const stream = this.v2Stream(w);
      if (!stream || !staticDir) return false;
      const m = manifest();
      return (m?.stream === stream && !!m.files?.['snapshot.json']) || (held?.m.stream === stream && !!held.m.files['snapshot.json']);
    },
    /** 24 Nov: the published snapshot's `/v1/world/seq` answer ({seq, entities, builds}, as apps/server god/routes.ts
     *  gives it), for the page's heartbeat while the old process sleeps (launcher.mjs oldCold); null when none is
     *  published. Parsed once per published snapshot (its sha256), not once per poll. */
    publishedSeq(w) { return this.publishedSnapshot(w)?.v ?? null; },
    /** 24 Nov: the published snapshot's places (`snapshotPlaces`) and its seq, for Explore's `/v1/world/context` while
     *  the old process sleeps; null when none is published. Read with the seq, once per published snapshot. */
    publishedPlaces(w) { const p = this.publishedSnapshot(w); return p ? { seq: p.v.seq, places: p.places } : null; },
    publishedSnapshot(w) {
      const stream = this.v2Stream(w);
      if (!stream || !staticDir) return null;
      const m = manifest(), f = m?.stream === stream ? m.files?.['snapshot.json'] : held?.m.stream === stream ? held.m.files['snapshot.json'] : null;
      if (!f) return null;
      if (seqOf && seqOf.stream === stream && f.sha256 && seqOf.sha === f.sha256) return seqOf;
      let s; try { s = JSON.parse(view(stream, 'snapshot.json')); } catch { return null; }
      const v = { seq: Number.isFinite(s?.seq) ? s.seq : 0, entities: Array.isArray(s?.entities) ? s.entities.length : 0, ...(Number.isFinite(s?.buildsRev) ? { builds: s.buildsRev } : {}) };
      // #7963: a place whose geometry cannot be read is left out of Explore's listing, and named here once a snapshot
      const unread = [];
      seqOf = { stream, sha: f.sha256 ?? null, v, places: snapshotPlaces(s, { unread: (d) => unread.push(d.ref) }) };
      if (unread.length) console.error(`cutover: place.geometry-unreadable: ${unread.length} place(s) of ${stream} left out of the listing: ${unread.slice(0, 10).join(', ')}`);
      return seqOf;
    },
    handle(req, res, w, url, o) {
      if (!bound(w)) return false; // A damaged Eden activation never prevents another world from operating.
      const path = url.pathname.replace(/^.*\/(?:w|__sim\/worlds)\/[^/]+/, '') || '/';
      const read = req.method === 'GET' || req.method === 'HEAD';
      // V4 (0.133): Explore's place pictures are asked for by POST but change nothing: the old world renders its own
      // architecture, which a moved world keeps (its ground and buildings are the old twin's), so they pass through.
      const mutating = (!read && !(req.method === 'POST' && path === '/v1/world/context/views')) || (path === '/v1/edge/view' && url.searchParams.has('gaze'));
      const appearance = binding.appearance && path.startsWith('/v2/appearance/') ? binding.appearance : null;
      const body = bodiesDir && !mutating && path.startsWith('/v2/bodies/') ? path.slice('/v2/bodies/'.length) : null;
      const bodyAsset = bodiesDir && read && !url.search ? /^\/v1\/edge\/body\/assets\/body_([a-f0-9]{64})\.glb$/.exec(path)?.[1] ?? null : null;
      const capture = mutating ? null : /^\/v1\/scenes\/([a-f0-9]{64})$/.exec(path)?.[1] ?? null;
      const versioned = mutating ? null : /^\/v2\/replica\/([0-9a-f]{16})\/(replica\.js|replica_bg\.wasm)$/.exec(path);
      if (!mutating && !servedPath(clientDir, path) && !SERVED.has(path) && body === null && bodyAsset === null && capture === null && !versioned && !appearance) return false;
      let on;
      try { on = active(); } catch {
        res.writeHead(503, { 'content-type': 'application/json', 'cache-control': 'no-store' });
        res.end(req.method === 'HEAD' ? undefined : JSON.stringify({ ok: false, code: 'cutover.activation-unavailable', message: 'The engine switch cannot be verified. Try again after the operator restores its activation record.' }));
        return true;
      }
      if (!on) {
        if (read && path === '/v1/config') res.setHeader('x-souls-engine', 'old');
        return false;
      }
      if (appearance && read) {
        if (appearance.stream !== this.v2Stream(w) || path !== `/v2/appearance/${appearance.sha256}.json` || url.search) {
          res.writeHead(404, {'content-type':'application/json','cache-control':'no-store'}).end(req.method==='HEAD'?undefined:JSON.stringify({ok:false,code:'not-found'})); return true;
        }
        let bytes; try { bytes=readBounded(appearance.file,8*1024*1024); } catch { /* Invalid bound bytes fail closed. */ }
        if (!bytes || createHash('sha256').update(bytes).digest('hex') !== appearance.sha256) {
          res.writeHead(503, {'content-type':'application/json','cache-control':'no-store'}).end(req.method==='HEAD'?undefined:JSON.stringify({ok:false,code:'cutover.appearance-invalid'})); return true;
        }
        res.writeHead(200, {'content-type':'application/json','content-length':bytes.length,'cache-control':'no-cache'}).end(req.method==='HEAD'?undefined:bytes); return true;
      }
      if (bodyAsset !== null) {
        // The catalogue's legacy look uses the admitted upload URL. Its bound package contains the SAME bytes.
        // Unknown hashes still belong to the old upload handler; a present but damaged package is never substituted.
        let bytes;
        try { bytes = readBounded(join(bodiesDir, 'models', `${bodyAsset}.glb`), 64 * 1024 * 1024); }
        catch (error) { if (error.code === 'ENOENT') return false; }
        if (!bytes || createHash('sha256').update(bytes).digest('hex') !== bodyAsset) {
          res.writeHead(503, { 'content-type': 'application/json', 'cache-control': 'no-store' }).end(req.method === 'HEAD' ? undefined : JSON.stringify({ ok: false, code: 'cutover.body-asset-invalid' }));
          return true;
        }
        res.writeHead(200, { 'content-type': 'model/gltf-binary', 'content-length': bytes.length, 'cache-control': 'no-cache' }).end(req.method === 'HEAD' ? undefined : bytes);
        return true;
      }
      if (body !== null) {
        // B3-1: the routed page's body catalogue, from the binding's bodiesDir; a name outside the catalogue's is not here
        let bytes = null;
        try { if (BODY_FILE.test(body) && !url.search) bytes = readBounded(join(bodiesDir, body), 64 * 1024 * 1024); } catch { bytes = null; }
        if (!bytes) { res.writeHead(404, { 'content-type': 'application/json', 'cache-control': 'no-store' }).end(req.method === 'HEAD' ? undefined : JSON.stringify({ ok: false, code: 'not-found' })); return true; }
        res.writeHead(200, { 'content-type': bodyType(body), 'content-length': bytes.length, 'cache-control': 'no-cache' }).end(req.method === 'HEAD' ? undefined : bytes);
        return true;
      }
      if (versioned) {
        // The current version is immutable; another (a page loaded before the client changed) gets today's bytes, kept nowhere.
        let r = null;
        try { r = replicaNow(); } catch { r = null; }
        if (!r) { res.writeHead(503, { 'content-type': 'application/json', 'cache-control': 'no-store' }).end(req.method === 'HEAD' ? undefined : JSON.stringify({ ok: false, code: 'cutover.client-unavailable', message: 'The new engine client is unavailable. Ask the operator to restore the served bundle.' })); return true; }
        const bytes = versioned[2] === 'replica.js' ? r.js : r.wasm, current = versioned[1] === r.version && !url.search;
        res.writeHead(200, { 'content-type': typeOf(versioned[2]), 'content-length': bytes.length, 'cache-control': current ? 'public, max-age=31536000, immutable' : 'no-store' }).end(req.method === 'HEAD' ? undefined : bytes);
        return true;
      }
      if (capture !== null) {
        // W4 prep (0.133): the page binds the scenery the published scene.json names, by its hash. The old world keeps a
        // scene's capture only once one of its takes carried it, so a world loaded for the switch (or one nobody watched
        // since its scene last changed) answers 404 and the page stops at "World layout could not be prepared". The
        // published scene is that capture: answered as the old world answers it (`{worldId, ...capture}`, http.ts),
        // only for this stream's file and this world; any other hash passes through.
        const world = url.searchParams.get('world');
        let json = null;
        try {
          const published = (world === null || world === oldWorldId) && [...url.searchParams.keys()].every((k) => k === 'world') ? view(this.v2Stream(w), 'scene.json') : null;
          if (published) {
            const { renderSceneRef: ref, ...scene } = JSON.parse(published);
            if (ref?.hash === capture) json = JSON.stringify({ worldId: oldWorldId, contract: 'render-scene-capture/1', ref, body: scene });
          }
        } catch { json = null; }
        if (json === null) return false;
        res.writeHead(200, { 'content-type': 'application/json', 'content-length': Buffer.byteLength(json), 'cache-control': 'no-store', 'x-souls-static': 'published' })
          .end(req.method === 'HEAD' ? undefined : json);
        return true;
      }
      if (SERVED.has(path)) {
        // #4177: published for this stream: the page reads the file; not yet (or none): the old world's live view answers,
        // or, its process not running, none does (the page draws from the stream). The snapshot's wire forms (`?defs=ref`,
        // `&cols=1`, `&v=<key>`; apps/web/src/snapshot-wire.ts) are answered with the plain one: an answer without
        // x-defs-ref and x-ground-ref is the plain snapshot to the page. Any other query passes through.
        const plain = !url.search || (path === '/v1/world/snapshot' && [...url.searchParams.keys()].every((k) => k === 'defs' || k === 'cols' || k === 'v'));
        let body = null;
        try { if (plain) body = view(this.v2Stream(w), SERVED.get(path)); } catch { body = null; }
        if (!body && plain && o?.cold) {
          res.writeHead(404, { 'content-type': 'application/json', 'cache-control': 'no-store' })
            .end(req.method === 'HEAD' ? undefined : JSON.stringify({ ok: false, code: 'world.new-engine', message: 'This world runs on the new engine; its old view is not published, and the page draws it from its stream.' }));
          return true;
        }
        if (!body) return false;
        res.writeHead(200, { 'content-type': 'application/json', 'content-length': body.length, 'cache-control': 'no-cache', 'x-souls-static': 'published' }).end(req.method === 'HEAD' ? undefined : body);
        return true;
      }
      if (mutating) {
        res.writeHead(409, { 'content-type': 'application/json', 'cache-control': 'no-store' });
        res.end(req.method === 'HEAD' ? undefined : JSON.stringify({ ok: false, code: 'world.new-engine', message: 'This world uses the new engine. Run: node eden.mjs upgrade' }));
        return true;
      }
      let a = answer(clientDir, path);
      // the routed world's page config (launcher.mjs movedConfig, `o.config`) beside the client's `soulClient` and the
      // world's `world` (#6398), as an old world's /v1/config gives both: a page that reads the route gets what its
      // inline config says
      if (a && path === '/v1/config' && o?.config) {
        let page = null; try { page = o.config(); } catch { page = null; }
        if (page) a = { ...a, body: Buffer.from(JSON.stringify({ ...page, ...JSON.parse(a.body) })) };
      }
      if (!a) {
        res.writeHead(503, { 'content-type': 'application/json', 'cache-control': 'no-store' });
        res.end(req.method === 'HEAD' ? undefined : JSON.stringify({ ok: false, code: 'cutover.client-unavailable', message: 'The new engine client is unavailable. Ask the operator to restore the served bundle.' }));
      } else res.writeHead(a.status, { 'content-type': a.type, 'content-length': a.body.length, 'cache-control': 'no-store' }).end(req.method === 'HEAD' ? undefined : a.body);
      return true;
    },
  };
}
