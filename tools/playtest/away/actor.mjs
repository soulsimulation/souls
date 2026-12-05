// Transparent fixture transport. No home records or credentials are copied.
import { chmodSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export function installBridge({ folder, home, queue, model, maxWallMs = 600_000, source = 'integrated-dispatcher', revision = null }) {
  mkdirSync(folder, { recursive: true, mode: 0o700 });
  const config = join(folder, 'bridge.json');
  writeFileSync(config, JSON.stringify({ home, queue, model, effort: 'high', maxWallMs, source, revision }), { mode: 0o600 });
  const bridge = join(folder, 'bridge.mjs');
  copyFileSync(fileURLToPath(new URL('./bridge.mjs', import.meta.url)), bridge);
  // The same shim under both harness names: whichever `away on --harness` picks, the job reaches the bridge and never
  // an unrecorded real agent binary later on PATH.
  for (const name of ['claude', 'codex']) {
    const shim = join(folder, name);
    writeFileSync(shim, `#!${process.execPath}\nimport { spawnSync } from 'node:child_process';\nconst r = spawnSync(${JSON.stringify(process.execPath)}, [${JSON.stringify(bridge)}, '--config', ${JSON.stringify(config)}, ...process.argv.slice(2)], { env: process.env, stdio: 'inherit' });\nprocess.exitCode = r.status ?? 1;\n`);
    chmodSync(shim, 0o700);
  }
  return folder;
}

// The authority is embedded once per actor. A stale actor can never become an
// untagged owner merely because a later request is being served.
export function prepareActor({ folder, home, client, skill, pkg, bridgeBin, authority = {}, commandScope = join(folder, 'commands'), servedHashes = null }) {
  folder = resolve(folder);
  commandScope = resolve(commandScope);
  if (Object.keys(authority).some(k => !k.startsWith('SOULS_AWAY_'))) throw Error('Only away authority may be supplied.');
  if (Object.keys(authority).length && (!authority.SOULS_AWAY_TURN_ID || !authority.SOULS_AWAY_GENERATION)) throw Error('Away authority must include turn and generation.');
  if (servedHashes) for (const [key, file] of [['servedClient', client], ['servedSkill', skill]]) {
    if (createHash('sha256').update(readFileSync(file)).digest('hex') !== servedHashes[key]) throw Error('A served client or skill differs from the actor pins.');
  }
  mkdirSync(folder, { recursive: true, mode: 0o700 });
  mkdirSync(commandScope, { recursive: true, mode: 0o700 });
  if (existsSync(join(commandScope, 'stop'))) throw Error('Actor command scope is already closed.');
  copyFileSync(skill, join(folder, 'skill.md'));
  const fixed = { SOULS_HOME: home, SOULS_REPLICA_PKG: pkg, BRAIN_MODE: 'fake', ...authority };
  writeFileSync(join(folder, 'eden.mjs'), `import { spawn } from 'node:child_process';
import { appendFileSync, existsSync, rmSync, watch, writeFileSync } from 'node:fs';
import { join } from 'node:path';
const start = Date.now(), scope = ${JSON.stringify(commandScope)}, stop = join(scope, 'stop'), active = join(scope, process.pid + '.active');
if (existsSync(stop)) { console.error('Actor command scope is closed.'); process.exit(1); }
const env = { PATH: ${JSON.stringify(bridgeBin)} + ':' + process.env.PATH, HOME: process.env.HOME, ...${JSON.stringify(fixed)} };
let child, cancelling = false, escalation, out = '', err = '';
const cancel = signal => {
  if (cancelling || !child) return;
  cancelling = true; child.kill(signal);
  escalation = setTimeout(() => child.kill('SIGKILL'), 5000); escalation.unref();
};
const signals = ['SIGINT', 'SIGTERM'];
for (const signal of signals) process.on(signal, () => cancel(signal));
const watcher = watch(scope, { persistent: false }, () => { if (existsSync(stop)) cancel('SIGTERM'); });
writeFileSync(active, '', { mode: 0o600 });
child = spawn(${JSON.stringify(process.execPath)}, [${JSON.stringify(client)}, ...process.argv.slice(2)], { env, stdio: ['inherit', 'pipe', 'pipe'] });
child.stdout.on('data', b => { out += b; process.stdout.write(b); });
child.stderr.on('data', b => { err += b; process.stderr.write(b); });
child.once('error', error => { err += String(error); process.stderr.write(String(error)); });
if (existsSync(stop)) cancel('SIGTERM');
child.once('close', (code, signal) => {
  clearTimeout(escalation); watcher.close();
  try { appendFileSync(${JSON.stringify(join(folder, 'commands.jsonl'))}, JSON.stringify({ at: start, finishedAt: Date.now(), args: process.argv.slice(2), authority: ${JSON.stringify(authority)}, exit: code, signal, out, err }) + '\\n', { mode: 0o600 }); }
  finally { rmSync(active, { force: true }); }
  process.exitCode = code ?? 1;
});
`, { mode: 0o600 });
  return { folder, command: 'node eden.mjs', authority, commandScope, servedHashes };
}

export async function stopActorCommands(commandScope) {
  mkdirSync(commandScope, { recursive: true, mode: 0o700 });
  writeFileSync(join(commandScope, 'stop'), 'Session complete.\n', { mode: 0o600 });
  const deadline = Date.now() + 10_000;
  while (readdirSync(commandScope).some(name => name.endsWith('.active'))) {
    if (Date.now() > deadline) throw Error('Actor commands did not finish explicit cleanup.');
    await new Promise(ok => setTimeout(ok, 20));
  }
}
