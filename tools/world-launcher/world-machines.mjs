// The machines list and the one check of a route's gateway (#6537, worlds on more than one machine), for every reader
// of the routes file (`souls/world-routes/1`): the viewers' origin and the agents' relay
// (v2/tools/origin/world-routes.mjs, which says what the list holds), this launcher's fence (cutover.mjs) and the
// chat-app connector's worlds (v2/tools/ops/proxy/mcp-worlds.mjs). One copy: it lives here because nothing outside v2/
// may import from v2/; v2's install carries it beside world-routes.mjs. It imports nothing but node:fs.
import { readFileSync } from 'node:fs';

export const MACHINES = '/etc/souls/machines.json';
export const local = (host) => host === 'localhost' || host === '[::1]' || /^127\.(?:\d{1,3}\.){2}\d{1,3}$/.test(host);
const MACHINE = /^[a-z][a-z0-9-]{0,31}$/;
const ipv4 = (s) => typeof s === 'string' && /^(?:0|[1-9]\d{0,2})(?:\.(?:0|[1-9]\d{0,2})){3}$/.test(s) && s.split('.').every(n => Number(n) <= 255);
const port = (n) => Number.isSafeInteger(n) && n >= 1 && n <= 65535;

/**
 * The machines list: `{ here, machines: { <name>: { address, origin, memory_bytes, accepts } } }` (`origin` is that
 * machine's own viewers' origin, `http://<address>:<origin_port>`), or null when there is no list (the file is
 * absent): one machine, as before. A list that is present and wrong, or that does not list this machine's own name
 * (`here`, SOULS_MACHINE), throws `machines-unconfigured`: the readers then refuse closed.
 */
export function readMachines(file = process.env.SOULS_MACHINES || MACHINES, here = process.env.SOULS_MACHINE) {
  let text;
  try { text = readFileSync(file, 'utf8'); } catch (error) { if (error.code === 'ENOENT') return null; throw Error('machines-unconfigured'); }
  let value;
  try { value = JSON.parse(text); } catch { throw Error('machines-unconfigured'); }
  if (!value || value.schema !== 'souls/machines/1' || !value.machines || typeof value.machines !== 'object' || Array.isArray(value.machines)) throw Error('machines-unconfigured');
  const machines = Object.create(null), seen = new Set();
  for (const [name, m] of Object.entries(value.machines)) {
    if (!MACHINE.test(name) || !m || typeof m !== 'object' || !ipv4(m.address) || seen.has(m.address) || !Number.isSafeInteger(m.memory_bytes) || m.memory_bytes <= 0
      || typeof m.accepts !== 'boolean' || (m.origin_port !== undefined && !port(m.origin_port))) throw Error('machines-unconfigured');
    seen.add(m.address);
    machines[name] = { address: m.address, origin: `http://${m.address}:${m.origin_port ?? 7320}`, memory_bytes: m.memory_bytes, accepts: m.accepts };
  }
  if (typeof here !== 'string' || !machines[here]) throw Error('machines-unconfigured');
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
