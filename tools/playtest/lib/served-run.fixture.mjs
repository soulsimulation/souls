// A short served run for served-run.test.mjs: two seats, each a home with a Soul's credential and the pinned release's
// own client (no world: the gateway is a closed port, and the client runs on, reconnecting, as after its world ended).
//   node served-run.fixture.mjs <pass|fail|hold|deaf|shared-throw|shared-hold|shared-own> <dir> <served set>
// shared-*: the seats are told to the process's shared run (sharedRun, as seat.mjs's pairSeat tells it), and the runner
// never stops it: `throw` ends by an uncaught error, `hold` waits for a signal, `own` has its own signal handler that
// exits.
import { execFile } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { promisify } from 'node:util';
import { clientsOf, servedRun, sharedRun } from './served-run.mjs';

const [mode, dir, served] = process.argv.slice(2), exec = promisify(execFile);
const shared = mode.startsWith('shared-');
const run = shared ? sharedRun() : servedRun({ log: (l) => console.log(l), ...(mode === 'deaf' ? { quitMs: 600 } : {}) });
function seat(name) {
  const home = join(dir, name, '.souls'), soul = `s_${name}`;
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1/', gateway: 'ws://127.0.0.1:1/v2/ws' } } }));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [soul]: { local: { token: `soul-${'5d'.repeat(16)}-2.${randomBytes(32).toString('hex')}` } } } }), { mode: 0o600 });
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: home, SOULS_REPLICA_PKG: served, BRAIN_MODE: 'fake' };
  const send = async (...words) => JSON.parse((await exec(process.execPath, [join(served, 'eden.mjs'), ...words], { cwd: join(dir, name), env })).stdout.trim().split('\n').at(-1));
  // `deaf`: the command a runner sent before #8220, which ends an act and leaves the client running
  return { home, cli: run.seat(home, (...words) => send(...(mode === 'deaf' && words[0] === 'quit' ? ['stop'] : words))) };
}
if (shared) {
  if (mode === 'shared-own') process.on('SIGTERM', () => process.exit(3));
  const seats = [seat('ama'), seat('bea')];
  for (const s of seats) { const a = await s.cli('start'); if (!a.ok) throw new Error(JSON.stringify(a)); }
  console.log(`running ${seats.flatMap((s) => clientsOf(s.home)).length}`);
  if (mode === 'shared-throw') throw new Error('the case failed, and nothing stops the run');
  await new Promise(() => setInterval(() => {}, 1 << 30));
}
try {
  const seats = [seat('ama'), seat('bea')];
  for (const s of seats) { const a = await s.cli('start'); if (!a.ok) throw new Error(JSON.stringify(a)); }
  console.log(`running ${seats.flatMap((s) => clientsOf(s.home)).length}`);
  if (mode === 'fail') throw new Error('the case failed');
  if (mode === 'hold') await new Promise(() => setInterval(() => {}, 1 << 30));
} catch (e) { console.log(e.message); process.exitCode = 1; } finally { await run.stop(); }
console.log('stopped');
