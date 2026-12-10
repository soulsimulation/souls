#!/usr/bin/env node
// souls-host (#6538, worlds on more than one machine): the one service on a world machine that the directory talks to.
// It does, for one machine, the seven things the directory does today on its own disk, and nothing else:
//
//   request   run one placement or archive request, in turn: a create's placement (placeRequest) from the records the
//             call carries (`create`: the stored create, the name's record, the list's row; #7105), never from a store
//             of its own; a call with none is an archive request (archiveRequest). The answer names the request's
//             last refusal (`last_refused`) until a run of it succeeds
//   status    whether a world (its name and lineage) was placed here, by the rule of directoryd's `placed`
//   tokens    write one world's `tokens` and `tokens.souls`, whole, renamed into place, answered after the folder's sync
//   presence  ask one world's gateway (its control socket, `presence/1 <grant>`) about one grant
//   souls     the Souls and activities a world's health.json counts, with the file's age
//   facts     the machine's facts line (machine-facts.sh) and the slice's four numbers (directoryd's worlds::list::fit)
//   route     write the front's route of a world placed on another listed machine (#6540): its machine, its gateway
//             at that machine's listed address, and the stream and history paths that machine's own route names
//
// `POST /v1/<verb>` with `authorization: Bearer <host key>` and a JSON body; the answer is JSON, a refusal
// `{"refused": "<name>"}`. A call must come from loopback or from the directory's listed address, carry the machine's
// host key (compared in constant time) and name a world by its folder's form (`<lineage>-<zone>`) and, for every verb
// but `request`, a folder on this machine. Anything else is refused by name and logged without the key or the body.
// Bounds: a body of 1 MiB for `tokens` and 64 KiB for the rest, 10 s to send it, 16 calls at once.
//
// It runs as souls-host.service, as root in the group souls like the placement, from $LIB/ops/host-agent, reading the
// placement's settings (/etc/souls/placement.json), the key (/etc/souls/host.key) and the machines list. It listens on
// loopback and on this machine's listed private address (SOULS_MACHINE in the list), never on a public one;
// SOULS_HOST_DIRECTORY names the machine whose address may call it besides loopback; SOULS_HOST_PORT its port (7340).
import { isMain } from '../is-main.mjs';
import { createServer } from 'node:http';
import { connect } from 'node:net';
import { createHash, randomUUID, timingSafeEqual } from 'node:crypto';
import { constants } from 'node:fs';
import { lstat, open, readdir, readFile, rename, unlink } from 'node:fs/promises';
import { execFile, spawn } from 'node:child_process';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { beneath, bucketNamed, checkedConfig, data, placeRequest, readStoreSettings } from '../place-created-world.mjs';
import { archiveRequest } from '../archive-world.mjs';
import { readMachines, readWorldRoutes } from '../../origin/world-routes.mjs';
import { updateWorldRoute } from '../proxy/route-config.mjs';

export const VERBS = ['request', 'status', 'tokens', 'presence', 'souls', 'facts', 'route'];
export const PORT = 7340;
const KEY_FILE = '/etc/souls/host.key', CONFIG = '/etc/souls/placement.json', SLICE = '/sys/fs/cgroup/souls.slice';
const BODY = 64 << 10, TOKENS_BODY = 1 << 20, SEND_MS = 10_000, AT_ONCE = 16;
/** How recently a placement status written but not ready may still be a placement running (directoryd's PLACING_FOR). */
const PLACING_FOR_MS = 600_000;
/** At most how long a create's records may be placed from after the call that carried them (directoryd's RECORDS_FOR).
 * The call names its own bound (`for_s`, 1 to 60 s), counted on this machine's monotonic clock: the placement re-reads
 * the records after writing its status (rule 10 of the directory's list), and the directory sets the bound so that
 * re-read still comes before rule 10 could end the create, as a re-read of the store itself would. */
export const RECORDS_FOR_MS = 60_000;
const REQUEST = /^[a-f0-9]{64}$/, WORLD = /^[a-f0-9]{32}-[a-f0-9]{32}-[0-9]{1,20}$/, LINEAGE = /^[a-f0-9]{32}$/;
const SLUG = /^(?!-)[a-z0-9-]{1,40}(?<!-)$/, GRANT = /^soul-[a-f0-9]{32}-[0-9]{1,20}$/, KEY = /^[a-f0-9]{64}$/;
const HERE = fileURLToPath(import.meta.url);

/**
 * The store placeRequest reads, over one create's records as the directory sent them (#7105): `world-create/<request>`,
 * `world-name/<name>` and `world-list` (the one row). `current()` is the newest records with when they hold
 * until (`{ create, until }`, on `clock`); records past it refuse `placement-records-stale`. `kind` is how the world
 * ships its history: the machine's bucket, the directory's folder (its own machine only), or none.
 */
export function givenStore(request, current, { clock = () => performance.now(), kind = 'none' } = {}) {
  const get = async key => {
    const entry = current();
    if (!entry || clock() > entry.until) throw Error('placement-records-stale');
    const { intent, name, row } = entry.create;
    if (key === `world-create/${request}`) return Buffer.from(JSON.stringify(intent));
    if (key === `world-name/${intent.row?.name}`) return Buffer.from(name, 'hex');
    if (key === 'world-list') return Buffer.from(JSON.stringify({ worlds: [row] }));
    throw Object.assign(Error('placement-store-absent'), { code: 'ENOENT' });
  };
  return { kind, get };
}
const object = v => Boolean(v) && typeof v === 'object' && !Array.isArray(v);
const records = c => object(c) && object(c.intent) && object(c.row) && typeof c.name === 'string' && /^(?:[a-f0-9]{2}){1,4096}$/.test(c.name);
/** How this machine's worlds ship their history: its bucket if the secrets file names one, else the directory's folder
 * where the directory keeps it (its own machine), else none. Only the store's settings are read, never a record. */
async function storeKind(config) {
  if (bucketNamed(await readStoreSettings())) return 'bucket';
  try { return (await lstat(join(config.worldsRoot, 'directory'))).isDirectory() ? 'folder' : 'none'; } catch { return 'none'; }
}

class Refused extends Error {
  constructor(name, status) { super(name); this.status = status; }
}
const refuse = (name, status = 400) => { throw new Refused(name, status); };
const digest = text => createHash('sha256').update(text).digest();
const loopback = address => /^127\.(?:\d{1,3}\.){2}\d{1,3}$/.test(address) || address === '::1';
/** An address a private network uses (RFC 1918, shared 100.64/10) or loopback: the only kind this listens on. */
export const privateAddress = a => loopback(a) || /^10\./.test(a) || /^192\.168\./.test(a)
  || /^172\.(1[6-9]|2\d|3[01])\./.test(a) || /^100\.(6[4-9]|[7-9]\d|1[01]\d|12[0-7])\./.test(a);

/** The name a failed request's asker is shown: the step's refusal (`archive-stop-pending`, the leading name of
 * `placement-command-failed: ...`), else the system's error code (`request-failed-enoent`), never a message's text,
 * which may hold a path or a command's output. */
export function refusalName(error) {
  const named = /^([a-z][a-z0-9-]{1,63})(?::|$)/.exec(String(error?.message ?? ''))?.[1];
  if (named) return named;
  return typeof error?.code === 'string' && /^E[A-Z0-9]{1,30}$/.test(error.code) ? `request-failed-${error.code.toLowerCase()}` : 'request-failed';
}

/** Bytes a child prints, bounded in time and size. */
function output(program, args, { most = BODY, within = SEND_MS, ...options } = {}) {
  return new Promise((yes, no) => execFile(program, args, { encoding: 'utf8', maxBuffer: most, timeout: within, env: { PATH: '/usr/bin:/bin' }, ...options },
    (error, stdout) => (error ? no(error) : yes(stdout))));
}

/** One world's gateway, asked over its control socket in a child that is the socket's owner (the gateway answers no
 * other account): `connected`, `disconnected`, `unavailable` or `invalid`. */
export async function askGateway(folder, grant) {
  let st;
  try { st = await lstat(join(folder, 'ctl.sock')); } catch { return 'unavailable'; }
  if (!st.isSocket() || (st.mode & 0o777) !== 0o600) return 'invalid';
  const as = process.getuid?.() === 0 && st.uid !== 0 ? { uid: st.uid, gid: st.gid } : {};
  try {
    const word = (await output(process.execPath, [HERE, '--presence', folder, grant], { most: 64, within: 2000, ...as })).trim();
    return ['connected', 'disconnected', 'unavailable', 'invalid'].includes(word) ? word : 'invalid';
  } catch { return 'unavailable'; }
}

/** One world's `tokens` and `tokens.souls`, written by a child that is the folder's owner, so the files are written
 * with no more right than the account that owns the folder (root never writes through a path that account controls).
 * `files` is `[[name, text], ...]`; the child answers `written` only after the renames and the folder's sync. */
export async function writeTokens(folder, files) {
  const owner = await lstat(folder);
  const as = process.getuid?.() === 0 && owner.uid !== 0 ? { uid: owner.uid, gid: owner.gid } : {};
  const child = spawn(process.execPath, [HERE, '--tokens', folder], { stdio: ['pipe', 'pipe', 'pipe'], env: { PATH: '/usr/bin:/bin' }, ...as });
  let out = '', err = '';
  child.stdout.on('data', d => { out = (out + d).slice(-64); });
  child.stderr.on('data', d => { err = (err + d).slice(-300); });
  const timer = setTimeout(() => child.kill('SIGKILL'), SEND_MS);
  child.stdin.on('error', () => {});
  child.stdin.end(JSON.stringify(files));
  const code = await new Promise(yes => child.once('close', yes)).finally(() => clearTimeout(timer));
  if (code !== 0 || out.trim() !== 'written') throw Error(err.trim() || `tokens-child-${code}`);
}
/** The child's half: each file whole under a new name, synced, renamed into place, then the folder synced. */
async function tokensChild(folder) {
  const chunks = [];
  for await (const chunk of process.stdin) chunks.push(chunk);
  const files = JSON.parse(Buffer.concat(chunks).toString('utf8')), temps = [];
  try {
    for (const [name, value] of files) {
      if (!['tokens', 'tokens.souls'].includes(name) || typeof value !== 'string') throw Error('tokens-invalid');
      const temp = join(folder, `${name}.host-${randomUUID()}`), handle = await open(temp, constants.O_WRONLY | constants.O_CREAT | constants.O_EXCL | constants.O_NOFOLLOW, 0o644);
      temps.push(temp);
      try { await handle.writeFile(value); await handle.sync(); } finally { await handle.close(); }
    }
    for (const [i, [name]] of files.entries()) await rename(temps[i], join(folder, name));
    // A revoke holds only once it is on the disk: `written` waits for the folder's sync.
    const dir = await open(folder, constants.O_RDONLY | constants.O_DIRECTORY | constants.O_NOFOLLOW);
    try { await dir.sync(); } finally { await dir.close(); }
    console.log('written');
  } catch (error) {
    await Promise.all(temps.map(t => unlink(t).catch(() => {})));
    console.error(error.code ?? error.message); process.exitCode = 1;
  }
}
/** The child's half: one line to the socket, the reply printed (control.rs: at most 129 bytes in, one word out). */
function presenceChild(folder, grant) {
  // A socket's path has at most 107 bytes; the folder's own is short.
  process.chdir(folder);
  const socket = connect('ctl.sock'), chunks = [];
  let failed = false;
  const say = word => { clearTimeout(timer); socket.removeAllListeners('close'); socket.destroy(); console.log(word); };
  const timer = setTimeout(() => say('unavailable'), 1000);
  socket.on('connect', () => socket.end(`presence/1 ${grant}\n`));
  socket.on('data', chunk => { chunks.push(chunk); if (Buffer.concat(chunks).length > 16) say('invalid'); });
  socket.on('error', () => { failed = true; });
  socket.on('close', () => {
    const reply = Buffer.concat(chunks).toString('utf8');
    say(failed ? 'unavailable' : ['connected\n', 'disconnected\n', 'unavailable\n'].includes(reply) ? reply.trim() : 'invalid');
  });
}

/** The slice's four numbers, as directoryd's `fit::read` reads them: null when memory.stat has no `anon` line; a cap
 * of `max` or one not readable is null. */
export async function sliceNumbers(slice) {
  const file = async name => { try { return (await readFile(join(slice, name), 'utf8')).trim(); } catch { return null; } };
  const number = async name => { const t = await file(name); return t !== null && /^\d+$/.test(t) ? Number(t) : null; };
  const anon = (await file('memory.stat'))?.split('\n').map(l => l.split(' ')).find(([k]) => k === 'anon')?.[1];
  if (!anon || !/^\d+$/.test(anon)) return null;
  const tasks = await number('pids.current');
  return { anon: Number(anon), cap: await number('memory.max'), tasks: tasks ?? 0, tasks_max: tasks === null ? null : await number('pids.max') };
}

/**
 * The seven verbs over one machine's placement settings. `run`, `now` and the rest are injected so a test needs no root:
 * `place` and `archive` with their own options (`placeOptions`, `archiveOptions`), `ask` the gateway, `facts` the facts
 * line, `slice` the slice's folder. → `{ answer(verb, body), idle() }`; `answer` throws Refused for a refusal.
 */
export function verbs(config, { now = Date.now, clock = () => performance.now(), kind = () => storeKind(config), place = placeRequest, archive = archiveRequest, placeOptions, archiveOptions, ask = askGateway, write = writeTokens,
  facts = () => output('/bin/bash', [join(config.library, 'ops', 'machine-facts.sh')]), slice = SLICE, log = console.error, machines = () => readMachines() } = {}) {
  checkedConfig(config);
  // One placement at a time, as systemd runs the inbox's: a repeated request while its own is waiting is the same one.
  // A request is held in memory only: the caller asks again until `status` says placed (the directory asks again at
  // each click today), and the placement finds its own receipt when asked twice.
  let chain = Promise.resolve();
  const waiting = new Map(), given = new Map();
  // Each request's last refusal, by name, until a run of it succeeds: the next ask of it is answered with that name
  // (#7507), so its asker sees which step stopped it instead of a bare `pending`. One entry per request that failed.
  const refused = new Map();
  const worldFolder = async world => {
    if (typeof world !== 'string' || !WORLD.test(world)) refuse('host-world-invalid');
    const folder = join(config.worldsRoot, 'worlds', world);
    try { await beneath(config.worldsRoot, folder); if ((await lstat(folder)).isDirectory()) return folder; } catch { /* below */ }
    refuse('host-world-unknown', 404);
  };
  const text = value => value === undefined || (typeof value === 'string' && !value.includes('\0'));

  const answer = {
    async request({ request, create, for_s: holds }) {
      if (typeof request !== 'string' || !REQUEST.test(request)) refuse('host-request-invalid');
      const last = refused.get(request);
      if (create !== undefined && (!records(create) || !Number.isInteger(holds) || holds < 1 || holds * 1000 > RECORDS_FOR_MS)) refuse('host-body-invalid');
      // The newest records win: a click asked again while its placement waits sends them anew. One that comes after
      // the placement finished but before its job ends is dropped with the job's; the click after it asks again.
      if (create) given.set(request, { create, until: clock() + holds * 1000 });
      if (!waiting.has(request)) {
        const job = chain.then(async () => {
          try {
            if (given.has(request)) {
              const store = givenStore(request, () => given.get(request), { clock, kind: await kind() });
              await place(config, request, { ...placeOptions, store });
            } else if (!await archive(config, request, archiveOptions)) throw Error('placement-records-missing');
            refused.delete(request);
          } catch (error) {
            log(`host: request ${request} refused (${error?.message ?? error})`);
            refused.set(request, refusalName(error));
          } finally { waiting.delete(request); given.delete(request); }
        });
        waiting.set(request, job); chain = job;
      }
      // Not `refused`: that key makes the directory's client take the whole call as refused (host.rs `http`).
      return last ? { request, accepted: true, last_refused: last } : { request, accepted: true };
    },
    // directoryd's `placed` (worlds/list/placement.rs): a status of this name and lineage that is ready is placed; one
    // not ready and written in the last ten minutes, or one that cannot be read, is not known yet; else none.
    async status({ name, lineage }) {
      if (typeof name !== 'string' || !SLUG.test(name) || typeof lineage !== 'string' || !LINEAGE.test(lineage)) refuse('host-world-invalid');
      const folder = join(config.placement, 'status');
      let unknown = null;
      for (const file of await readdir(folder)) {
        if (!REQUEST.test(file)) continue;
        // As `placed`: a status that cannot be read or parsed makes the answer not known at once.
        let value, st;
        try { st = await lstat(join(folder, file)); value = st.isFile() ? JSON.parse(await data(join(folder, file))) : null; } catch { /* below */ }
        if (!value || typeof value !== 'object') return { state: 'unknown', why: 'unreadable' };
        if (value.name !== name || value.lineage !== lineage) continue;
        if (value.ready === true) {
          // The world's own route here (place-created-world's publishData): the paths the front's route names (#6540).
          let own = null;
          try { own = readWorldRoutes(config.worldRoutes)[name] ?? null; } catch { /* none */ }
          const route = own ? { stream: own.stream, history: own.history } : null;
          return { state: 'placed', request: value.request, instance: value.instance, creator: value.creator, port: value.port, route };
        }
        if (now() < st.mtimeMs + PLACING_FOR_MS) unknown = 'placing';
      }
      return unknown ? { state: 'unknown', why: unknown } : { state: 'none' };
    },
    async tokens({ world, tokens, souls }) {
      if (!text(tokens) || !text(souls) || (tokens === undefined && souls === undefined)) refuse('host-body-invalid');
      const folder = await worldFolder(world);
      const files = [['tokens', tokens], ['tokens.souls', souls]].filter(([, value]) => value !== undefined);
      try { await write(folder, files); } catch (error) {
        log(`host: tokens for ${world} not written (${error.message})`);
        refuse('host-tokens-failed', 500);
      }
      return { world, written: files.map(([name]) => name) };
    },
    async presence({ world, grant }) {
      const folder = await worldFolder(world);
      if (typeof grant !== 'string' || !GRANT.test(grant)) refuse('host-body-invalid');
      return { world, presence: await ask(folder, grant) };
    },
    async souls({ world }) {
      const folder = await worldFolder(world);
      let health;
      // Only a regular file is opened: a FIFO would hold the read.
      try { if (!(await lstat(join(folder, 'health.json'))).isFile()) throw Error('not a file'); health = JSON.parse(await data(join(folder, 'health.json'))); } catch { return { world, souls: null, activities: null, at_unix_ms: null, age_ms: null }; }
      const n = v => (Number.isSafeInteger(v) && v >= 0 ? v : null), at = n(health?.at_unix_ms);
      return { world, souls: n(health?.souls), activities: n(health?.activities), at_unix_ms: at, age_ms: at === null ? null : Math.max(0, now() - at) };
    },
    // #6540: the front's route of a world placed on another machine, written once its placement is confirmed there; the
    // gateway is that machine's listed address, never one the caller names.
    async route({ name, machine, port, stream, history }) {
      const list = machines();
      const path = (p) => typeof p === 'string' && /^\/s\/w\/[A-Za-z0-9._/-]{1,300}\/$/.test(p) && !p.includes('..');
      if (typeof name !== 'string' || !SLUG.test(name) || !Number.isInteger(port) || port < 1 || port > 65535 || !path(stream) || !path(history)) refuse('host-body-invalid');
      if (!list || typeof machine !== 'string' || !Object.hasOwn(list.machines, machine) || machine === list.here) refuse('host-machine-unlisted');
      await updateWorldRoute(config.worldRoutes, name, { canonical: true, machine, gateway: `http://${list.machines[machine].address}:${port}`, stream, history }, { machines: list });
      return { name, machine, written: true };
    },
    async facts() {
      const line = (await facts()).split('\n')[0];
      return { facts: line, slice: await sliceNumbers(slice) };
    },
  };
  return { answer: (verb, body) => answer[verb](body), idle: () => chain };
}

/**
 * The HTTP side: source, key, verb, body bound, then the verb. `key` is the host key's text; `directory` the address
 * besides loopback that may call; `source(req)` the caller's address (a test sets it); `calls` the count of calls at
 * once, shared by every listener of one agent; `sendMs` the time to send a request (a test shortens it). → a node
 * http server, not listening.
 */
export function server(agent, { key, directory = null, source = req => req.socket.remoteAddress, log = console.error, calls = { busy: 0 }, sendMs = SEND_MS }) {
  if (typeof key !== 'string' || !KEY.test(key)) throw Error('host-key-invalid');
  const want = digest(key);
  // Node looks at a request's time every 30 s unless told otherwise: once a second, so 10 s means 10 s.
  const http = createServer({ connectionsCheckingInterval: Math.min(1000, sendMs), requestTimeout: sendMs, headersTimeout: sendMs }, async (req, res) => {
    const from = String(source(req) ?? '').replace(/^::ffff:/, ''), verb = /^\/v1\/([a-z]{1,16})$/.exec(req.url ?? '')?.[1] ?? null;
    const send = (status, body) => { if (!res.headersSent) res.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store' }); res.end(`${JSON.stringify(body)}\n`); };
    calls.busy++;
    try {
      if (calls.busy > AT_ONCE) refuse('host-busy', 503);
      if (!loopback(from) && from !== directory) refuse('host-source-unlisted', 403);
      const given = /^Bearer ([^\s]+)$/.exec(req.headers.authorization ?? '')?.[1] ?? '';
      if (!timingSafeEqual(digest(given), want)) refuse('host-key-refused', 401);
      if (req.method !== 'POST' || !VERBS.includes(verb)) refuse('host-verb-unknown', 404);
      const most = verb === 'tokens' ? TOKENS_BODY : BODY;
      if (Number(req.headers['content-length'] ?? 0) > most) refuse('host-body-too-large', 413);
      const chunks = [];
      let size = 0;
      for await (const chunk of req) { size += chunk.length; if (size > most) refuse('host-body-too-large', 413); chunks.push(chunk); }
      let body;
      try { body = size ? JSON.parse(Buffer.concat(chunks).toString('utf8')) : {}; } catch { refuse('host-body-invalid'); }
      if (!body || typeof body !== 'object' || Array.isArray(body)) refuse('host-body-invalid');
      send(verb === 'request' ? 202 : 200, await agent.answer(verb, body));
    } catch (error) {
      const name = error instanceof Refused ? error.message : 'host-failed';
      log(`host: refused ${name} (${VERBS.includes(verb) ? verb : 'unknown verb'} from ${from})${error instanceof Refused ? '' : `: ${error?.message ?? error}`}`);
      // The rest of a refused body is read and dropped (within the 10 s), so the caller reads the refusal's name.
      req.resume();
      send(error instanceof Refused ? error.status : 500, { refused: name });
    } finally { calls.busy--; }
  });
  return http;
}

/** A root-owned file's text, writable by neither its group nor others. */
async function rootFile(path, what) {
  const handle = await open(path, constants.O_RDONLY | constants.O_NOFOLLOW);
  try {
    const st = await handle.stat();
    if (!st.isFile() || st.uid !== 0 || (st.mode & 0o022)) throw Error(`host-${what}-untrusted`);
    return await handle.readFile('utf8');
  } finally { await handle.close(); }
}

if (isMain(import.meta.url)) setImmediate(async () => {
  const [, , child, folder, grant] = process.argv, world = WORLD.test(folder?.split('/').at(-1) ?? '');
  if (child === '--presence' && process.argv.length === 5 && world && GRANT.test(grant)) return presenceChild(folder, grant);
  if (child === '--tokens' && process.argv.length === 4 && world) return tokensChild(folder);
  try {
    if (process.getuid?.() !== 0) throw Error('host-root-only');
    if (process.argv.length !== 2) throw Error('host-arguments-refused');
    const config = JSON.parse(await rootFile(CONFIG, 'config'));
    // The installed paths only, as the placement's own entry requires them.
    if (config.worldRoutes !== '/var/lib/souls/routes/worlds.json' || config.routesOut !== '/var/lib/souls-routes') throw Error('host-route-config-invalid');
    const key = (await rootFile(KEY_FILE, 'key')).trim();
    const machines = readMachines();
    const here = machines ? machines.machines[machines.here].address : null;
    const named = process.env.SOULS_HOST_DIRECTORY;
    if (named && !machines?.machines[named]) throw Error('host-directory-unlisted');
    const directory = named ? machines.machines[named].address : null;
    if (here && !privateAddress(here)) throw Error('host-address-public');
    const port = Number(process.env.SOULS_HOST_PORT ?? PORT);
    const agent = verbs(config), calls = { busy: 0 }, servers = [];
    // A stop (a release's renames) takes no new call and waits for the placement in flight to finish, so a world is
    // never left half made: the unit's KillMode=mixed spares its children and TimeoutStopSec bounds the wait.
    process.once('SIGTERM', async () => {
      for (const http of servers) http.close();
      for (let last; last !== agent.idle();) { last = agent.idle(); await last; }
      process.exit(0);
    });
    for (const address of here && !loopback(here) ? ['127.0.0.1', here] : ['127.0.0.1']) {
      const http = server(agent, { key, directory, calls });
      await new Promise((yes, no) => http.once('error', no).listen(port, address, yes));
      servers.push(http);
      console.log(`host: listening ${address}:${port}`);
    }
  } catch (error) { console.error(`host: ${error.message}`); process.exitCode = 1; }
});
