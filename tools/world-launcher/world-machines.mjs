// The machines list and the one check of a route's gateway (#6537, worlds on more than one machine), for every reader
// of the routes file (`souls/world-routes/1`): the viewers' origin and the agents' relay
// (v2/tools/origin/world-routes.mjs, which says what the list holds), this launcher's fence (cutover.mjs) and the
// chat-app connector's worlds (v2/tools/ops/proxy/mcp-worlds.mjs). One copy: it lives here because nothing outside v2/
// may import from v2/; v2's install carries it beside world-routes.mjs. It imports nothing but node:fs.
import { closeSync, fstatSync, openSync, readFileSync } from 'node:fs';

export const MACHINES = '/etc/souls/machines.json';
export const local = (host) => host === 'localhost' || host === '[::1]' || /^127\.(?:\d{1,3}\.){2}\d{1,3}$/.test(host);
const MACHINE = /^[a-z][a-z0-9-]{0,31}$/;
const ipv4 = (s) => typeof s === 'string' && /^(?:0|[1-9]\d{0,2})(?:\.(?:0|[1-9]\d{0,2})){3}$/.test(s) && s.split('.').every(n => Number(n) <= 255);
const port = (n) => Number.isSafeInteger(n) && n >= 1 && n <= 65535;

const refuse = (why) => Object.assign(Error('machines-unconfigured'), { why });

/**
 * The machines list: `{ here, machines: { <name>: { address, origin, memory_bytes, accepts } } }` (`origin` is that
 * machine's own viewers' origin, `http://<address>:<origin_port>`), or null when there is no list (the file is
 * absent): one machine, as before. A list that is present and wrong, or that does not list this machine's own name
 * (`here`, SOULS_MACHINE), throws `machines-unconfigured` with `why`. So does one that is not root's alone: the file
 * must be owned by root and writable by neither its group nor others, since whoever can write it names the addresses
 * every reader dials. `owner` is the uid that must own it: 0, or SOULS_MACHINES_OWNER, which a test or a stand-in that
 * does not run as root sets to its own.
 */
export function readMachines(file = process.env.SOULS_MACHINES || MACHINES, here = process.env.SOULS_MACHINE, { owner = Number(process.env.SOULS_MACHINES_OWNER ?? 0) } = {}) {
  let text;
  try {
    const fd = openSync(file, 'r');
    try {
      // the same open file is checked and read, so it cannot be swapped between the two
      const st = fstatSync(fd);
      if (!st.isFile()) throw refuse('not a file');
      if (!Number.isSafeInteger(owner) || st.uid !== owner) throw refuse(owner === 0 ? 'not owned by root' : `not owned by uid ${owner}`);
      if (st.mode & 0o022) throw refuse('writable by its group or by others');
      text = readFileSync(fd, 'utf8');
    } finally { closeSync(fd); }
  } catch (error) { if (error.code === 'ENOENT') return null; throw error.why ? error : refuse(`unreadable (${error.code ?? 'error'})`); }
  let value;
  try { value = JSON.parse(text); } catch { throw refuse('not JSON'); }
  if (!value || value.schema !== 'souls/machines/1' || !value.machines || typeof value.machines !== 'object' || Array.isArray(value.machines)) throw refuse('not a souls/machines/1 list');
  const machines = Object.create(null), seen = new Set();
  for (const [name, m] of Object.entries(value.machines)) {
    if (!MACHINE.test(name) || !m || typeof m !== 'object' || !ipv4(m.address) || seen.has(m.address) || !Number.isSafeInteger(m.memory_bytes) || m.memory_bytes <= 0
      || typeof m.accepts !== 'boolean' || (m.origin_port !== undefined && !port(m.origin_port))) throw refuse(`a machine's entry is wrong (${MACHINE.test(name) ? name : 'its name'})`);
    seen.add(m.address);
    machines[name] = { address: m.address, origin: `http://${m.address}:${m.origin_port ?? 7320}`, memory_bytes: m.memory_bytes, accepts: m.accepts };
  }
  if (typeof here !== 'string' || !machines[here]) throw refuse('this machine (SOULS_MACHINE) is not in the list');
  return { here, machines };
}

/**
 * The one check of a route's gateway, for every reader: `{ host, port, origin, machine, here }` when it may be dialled,
 * else null. `machine` is the route's machine (null with no list); `here` is whether that is this machine. Accepted:
 * `http://<host>[:<port>]` and nothing after it, where the host is loopback (or this machine's own listed address) for
 * a world here, and exactly the listed address of the machine the route names for a world on another. `machines` is
 * readMachines' value (null: no list, so loopback only and no route may name a machine).
 */
export function gatewayOf(entry, machines = null) {
  if (!entry || typeof entry !== 'object' || typeof entry.gateway !== 'string') return null;
  let u;
  try { u = new URL(entry.gateway); } catch { return null; }
  if (u.protocol !== 'http:' || u.username || u.password || u.search || u.hash || u.pathname !== '/' || entry.gateway !== u.origin) return null;
  let machine = null, here = true;
  if (entry.machine !== undefined) {
    if (typeof entry.machine !== 'string' || !machines || !Object.hasOwn(machines.machines, entry.machine)) return null;
    machine = entry.machine; here = machine === machines.here;
  } else if (machines) machine = machines.here;
  const listed = machine === null ? null : machines.machines[machine].address;
  if (here ? !local(u.hostname) && u.hostname !== listed : u.hostname !== listed) return null;
  return { host: u.hostname, port: u.port ? Number(u.port) : null, origin: u.origin, machine, here };
}

/**
 * Where the launcher and the connector dial a route's gateway, `{ host, port }`, else null: what `gatewayOf` accepts,
 * with a port, narrowed to what they dialled before the list existed. A world here: `http://127.0.0.1:<port>` or
 * `http://localhost:<port>` only, dialled at 127.0.0.1 (no other loopback address), or, with a list, this machine's own
 * listed address. A world on another listed machine: that machine's listed address.
 */
export function dialOf(entry, machines = null) {
  const g = gatewayOf(entry, machines);
  if (!g || !g.port) return null;
  if (g.here && (g.host === '127.0.0.1' || g.host === 'localhost')) return { host: '127.0.0.1', port: g.port };
  return machines && g.host === machines.machines[g.machine].address ? { host: g.host, port: g.port } : null;
}

/**
 * The list for a program that keeps serving when it is wrong: `{ machines, problem }`. `problem` is null, or why a
 * list that is present was refused; `machines` is then null, so only a world here on loopback is dialled and a route
 * that names a machine is dialled nowhere. The caller logs `problem` and shows it on its gauge.
 */
export function machinesOrProblem(file, here) {
  try { return { machines: readMachines(file, here), problem: null }; } catch (error) { return { machines: null, problem: error.why ?? 'unreadable' }; }
}
