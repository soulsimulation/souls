// two-machines.sh's port choice (#8669), run from the script's own lines: every port the run listens on must be free on
// every address it is listened on. Machine 2's gateway listens on machine 2's address and on loopback (stand-in.mjs, as
// place-world.sh), and in the stand-in that loopback is machine 1's address, where machine 1's gateway, the front origin
// and the relay listen. The kernel draws a port-0 bind on each address on its own, so a port drawn on machine 2's address
// can be one machine 1 was given: the relay then fails with EADDRINUSE (one CI run in some thousands). A preload forces
// that draw, so the collision is shown every time, not by rerunning until red.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const lines = readFileSync(new URL('./two-machines.sh', import.meta.url), 'utf8').split('\n');
const from = lines.findIndex((l) => l.startsWith('ports() {'));
const to = lines.findIndex((l, i) => i >= from && l.endsWith('"; }'));
assert.ok(from >= 0 && to >= from, 'two-machines.sh defines ports()');
const helper = lines.slice(from, to + 1).join('\n');
const picks = lines.filter((l) => /^read -r .*< <\(ports /.test(l));
assert.ok(picks.length > 0, 'two-machines.sh chooses its ports with ports()');

const bindable = (host, port = 0) => new Promise((yes) => {
  const s = createServer().once('error', () => yes(null));
  s.listen(port, host, () => yes(s));
});
const close = (servers) => Promise.all(servers.map((s) => new Promise((yes) => s.close(yes))));

// Machine 1 is 127.0.0.1. Machine 2 is 127.0.0.2 where the system has it (Linux, as in CI), else ::1: either is a
// loopback address on which the same port is bound apart from 127.0.0.1's.
const A1 = '127.0.0.1';
const A2 = await (async () => { const s = await bindable('127.0.0.2'); if (s) { await close([s]); return '127.0.0.2'; } return '::1'; })();

// The forced draw: machine 2's `FORCE`th port-0 bind in a process is given the port of machine 1's third draw (the
// relay's), as the kernel's own draw on machine 2's address can be.
const dir = mkdtempSync(join(tmpdir(), 'two-machines-ports-'));
test.after(() => rmSync(dir, { recursive: true, force: true }));
const preload = join(dir, 'force.mjs');
writeFileSync(preload, `import net from 'node:net';
import { appendFileSync, readFileSync } from 'node:fs';
const { DRAWS, FORCE, A1, A2 } = process.env;
const listen = net.Server.prototype.listen, bind = net.Server.prototype._listen2;
let on1 = 0, on2 = 0;
net.Server.prototype.listen = function (port, host, ...rest) {
  if (port === 0 && host === A2 && ++on2 === Number(FORCE)) {
    port = Number(readFileSync(DRAWS, 'utf8').split('\\n').find((l) => l.startsWith('3 ')).split(' ')[1]);
    appendFileSync(DRAWS, 'forced ' + port + '\\n');
  } else if (port === 0 && host === A1) this.draw = ++on1;
  return listen.call(this, port, host, ...rest);
};
// Recorded when the port is bound, not on 'listening': a helper that closes its servers in the first 'listening'
// callback (main's one-line ports()) never lets the later ones emit it.
net.Server.prototype._listen2 = function (...args) {
  const bound = bind.apply(this, args);
  if (this.draw && this._handle) appendFileSync(DRAWS, this.draw + ' ' + this.address().port + '\\n');
  return bound;
};
`);

/** Runs the script's own port choice; → { GP1, O1, AG, O2, HP2, GP2 }. */
function choose(force) {
  const draws = join(dir, `draws-${force}`);
  writeFileSync(draws, '');
  const env = { ...process.env, A1, A2, DRAWS: draws, FORCE: String(force ?? 0),
    NODE_OPTIONS: force ? `--import=${preload}` : (process.env.NODE_OPTIONS ?? '') };
  const out = execFileSync('bash', ['-c', `set -euo pipefail
die() { echo "$*" >&2; exit 1; }
${helper}
${picks.join('\n')}
echo "$GP1 $O1 $AG $O2 $HP2 $GP2"`], { env, encoding: 'utf8' });
  const [GP1, O1, AG, O2, HP2, GP2] = out.trim().split(' ').map(Number);
  const forced = readFileSync(draws, 'utf8').match(/^forced (\d+)$/m)?.[1];
  return { GP1, O1, AG, O2, HP2, GP2, forced: forced && Number(forced) };
}

/** Listens on every port where the run does at once: → the listeners that could not start. */
async function listenAsTheRun(p) {
  const where = [
    ["machine 1's gateway", A1, p.GP1], ['the front origin', A1, p.O1], ['the relay', A1, p.AG],
    ["machine 2's origin", A2, p.O2], ["machine 2's host agent", A2, p.HP2],
    ["machine 2's gateway", A2, p.GP2], ["machine 2's gateway on loopback", A1, p.GP2],
  ];
  const up = [], failed = [];
  for (const [what, at, port] of where) {
    assert.ok(Number.isInteger(port) && port > 0, `${what} has a port`);
    const s = await bindable(at, port);
    if (s) up.push(s); else failed.push(what);
  }
  await close(up);
  return failed;
}

test('every listener of the run starts on the ports chosen for it', async () => {
  assert.deepEqual(await listenAsTheRun(choose()), []);
});

test("a draw on machine 2's address that lands on machine 1's relay port is not given to machine 2's gateway", async () => {
  // Machine 2's third port-0 draw is its gateway's: forced onto the port machine 1's relay was given.
  const p = choose(3);
  assert.equal(p.forced, p.AG, "machine 2's gateway's draw was forced onto the relay's port");
  assert.notEqual(p.GP2, p.AG, "machine 2's gateway was given the relay's port");
  assert.deepEqual(await listenAsTheRun(p), []);
});
