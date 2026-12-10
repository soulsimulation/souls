// The host agent on two-machines.sh's machine 2 (#6538): host.mjs's own verbs and server, over a machine in one folder,
// with the placement's real placeRequest. Only what needs root and systemd stands in: preparing the world is
// `worldd seed` (one Soul, and its tokens set aside for the directory, so the world starts with none), and starting it
// is `worldd serve` and `gatewayd` on this machine's address. Never installed.
//
//   node stand-in.mjs create <machine folder> <world name> <records file>
//        the directory's records of one create, written to <records file> (the directory's side, never the machine's
//        folder: the machine holds no copy of the directory's store, #7105), and the template on the machine
//        → `<request> <lineage>`
//   node stand-in.mjs serve <machine folder> <bin folder> <address> <host port> <gateway port> <seed facts> <entries> <key file>
//   node stand-in.mjs call <address:port> <key file> <verb> <json>   the directory's call; `"@file:<path>"` is that file's
//        text, `"@json:<path>"` its JSON
import { spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { server, verbs } from './host.mjs';

const [mode, ...args] = process.argv.slice(2);
const hex = n => randomBytes(n).toString('hex');
const json = async (file, value) => { await mkdir(join(file, '..'), { recursive: true }); await writeFile(file, JSON.stringify(value)); };
// The directory's identity records are CBOR (placement's `record` reads them): byte strings, small numbers, arrays, maps.
const cbor = value => {
  const head = (major, n) => (n < 24 ? Buffer.from([major * 32 + n]) : Buffer.from([major * 32 + 24, n]));
  if (typeof value === 'number') return head(0, value);
  if (Buffer.isBuffer(value)) return Buffer.concat([head(2, value.length), value]);
  if (Array.isArray(value)) return Buffer.concat([head(4, value.length), ...value.map(cbor)]);
  return Buffer.concat([head(5, value.size), ...[...value].flatMap(([k, v]) => [cbor(k), cbor(v)])]);
};
const configOf = (dir, port, build) => ({ format: 'souls/placement/1', build, worldsRoot: join(dir, 'w'), templates: join(dir, 'templates'),
  library: join(dir, 'lib'), placement: join(dir, 'placement'), backup: join(dir, 'backup'), worldRoutes: join(dir, 'routes/worlds.json'),
  routesOut: join(dir, 'routes-out'), portFirst: port, portLast: port, directory: 'http://localhost:7310', originUpstream: 'http://localhost:7320' });

if (mode === 'create') {
  // What the directory sends with its request for a placement (directoryd's create, #7105): the create, the name's
  // record and the list row's four fields.
  const [dir, name, file] = args, request = hex(32), lineage = hex(16), zone = hex(16), creator = `${hex(16)}:0`, template = 'stand-in';
  const row = { name, label: 'Stand-in', template, lineage, zone: `${zone}:0`, creator, ready: false };
  await json(file, { intent: { request, row, ask: { name, label: row.label, template, creator } },
    name: cbor(new Map([[1, Buffer.from(name)], [2, Buffer.from(lineage, 'hex')], [3, [Buffer.from(zone, 'hex'), 0]],
      [4, [Buffer.from(creator.split(':')[0], 'hex'), 0]], [5, Buffer.from(zone, 'hex')]])).toString('hex'),
    row: { name, lineage, zone: row.zone, creator } });
  await mkdir(join(dir, 'templates', template), { recursive: true });
  await writeFile(join(dir, 'templates', template, 'template'), cbor(new Map([[1, Buffer.from(template)], [2, Buffer.from(zone, 'hex')],
    [3, [Buffer.from(zone, 'hex'), 0]], [4, Buffer.alloc(34)]])));
  for (const d of ['placement/status', 'backup', 'lib']) await mkdir(join(dir, d), { recursive: true });
  console.log(`${request} ${lineage}`);
} else if (mode === 'serve') {
  const [dir, bin, address, hostPort, gatewayPort, facts, entries, keyFile] = args;
  const build = `1220${createHash('sha256').update(readFileSync(join(bin, 'worldd'))).digest('hex')}`;
  const config = configOf(dir, Number(gatewayPort), build), children = [];
  const phase = async request => JSON.parse(await readFile(join(config.placement, 'status', request), 'utf8'));
  const child = (program, argv) => {
    const c = spawn(program, argv, { stdio: ['ignore', 'pipe', 'pipe'] });
    let text = ''; for (const s of [c.stdout, c.stderr]) s.on('data', d => { text = (text + d).slice(-4096); }); children.push(c);
    return { c, log: () => text };
  };
  // Up to 60 s for a started program to be ready; one that ends first ends the wait, with its last words.
  const until = async (what, running, test) => {
    for (let i = 0; i < 600; i++) {
      if (await test()) return;
      if (running.c.exitCode !== null) break;
      await new Promise(r => setTimeout(r, 100));
    }
    throw Error(`stand-in: ${what} not ready: ${running.log().slice(-300)}`);
  };
  let placing;
  const placeOptions = {
    asSouls: async (step, request) => {
      const p = await phase(request), folder = join(config.worldsRoot, 'worlds', p.instance);
      placing = p;
      if (step === 'prepare' && !existsSync(join(folder, 'world.json'))) {
        await new Promise((yes, no) => spawn(join(bin, 'worldd'), ['seed', '--facts', facts, '--dir', folder, '--souls', '1', '--at', '0,0', '--entries', entries], { stdio: 'ignore' })
          .once('exit', code => (code === 0 ? yes() : no(Error(`stand-in: worldd seed ${code}`)))));
        // The Soul's token's hash is the directory's to give: set aside, and the world starts with none.
        await rename(join(folder, 'tokens'), join(dir, 'seeded.tokens'));
        await writeFile(join(folder, 'tokens'), '');
      }
    },
    run: async (program, argv) => {
      const folder = join(config.worldsRoot, 'worlds', placing.instance);
      if (program === '/usr/bin/systemctl') {
        await mkdir(join(config.routesOut, 'slugs'), { recursive: true });
        return writeFile(join(config.routesOut, 'slugs', placing.name), '');
      }
      if (argv[1] !== '--configuration-only' || argv[3] !== placing.instance) throw Error('stand-in: unexpected command');
      // The world's socket beside the machine's folder: a socket's path has at most 107 bytes.
      const sock = join(dir, 'w.sock');
      const world = child(join(bin, 'worldd'), ['serve', '--dir', folder, '--socket', sock]);
      await until('worldd', world, () => existsSync(sock));
      // #7348: on a machine of a machines list (SOULS_MACHINES, SOULS_MACHINE), as place-world.sh writes it: loopback,
      // and this machine's listed address for the listed machines alone.
      const { SOULS_MACHINES: list, SOULS_MACHINE: machine } = process.env;
      const listen = list && machine ? ['--listen', `127.0.0.1:${placing.port}`, '--machines', list, '--machine', machine] : ['--listen', `${address}:${placing.port}`];
      const gateway = child(join(bin, 'gatewayd'), [...listen, '--world', sock, '--tokens', join(folder, 'tokens'),
        '--build', `1220${'0'.repeat(64)}`, '--entries', join(folder, 'entries')]);
      const ready = list && machine ? `listening on ${address}:${placing.port} for the listed machines` : `listening ${address}:${placing.port}`;
      await until('gatewayd', gateway, () => gateway.log().includes(ready));
    },
  };
  const agent = verbs(config, { kind: async () => 'none', placeOptions, archiveOptions: { getState: async () => null }, facts: async () => 'machine-facts/1 stand-in\n' });
  const http = server(agent, { key: readFileSync(keyFile, 'utf8').trim() });
  const stop = () => { for (const c of children) c.kill('SIGTERM'); http.close(); process.exit(0); };
  process.on('SIGTERM', stop); process.on('SIGINT', stop);
  http.listen(Number(hostPort), address, () => console.log(`host: listening ${address}:${hostPort}`));
} else if (mode === 'call') {
  const [at, keyFile, verb, body] = args;
  const value = JSON.parse(body, (k, v) => (typeof v !== 'string' ? v : v.startsWith('@file:') ? readFileSync(v.slice(6), 'utf8')
    : v.startsWith('@json:') ? JSON.parse(readFileSync(v.slice(6), 'utf8')) : v));
  const res = await fetch(`http://${at}/v1/${verb}`, { method: 'POST', body: JSON.stringify(value),
    headers: { authorization: `Bearer ${readFileSync(keyFile, 'utf8').trim()}`, 'content-type': 'application/json' } });
  console.log(await res.text().then(t => t.trim()));
  if (!res.ok) process.exitCode = 1;
} else {
  console.error('stand-in: create|serve|call (see the top of the file)'); process.exitCode = 2;
}
