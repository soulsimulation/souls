// Transparent fixture transport. No home records or credentials are copied.
import { chmodSync, copyFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export function installBridge({ folder, home, queue, model, maxWallMs = 600_000, source = 'integrated-dispatcher', revision = null }) {
  mkdirSync(folder, { recursive: true, mode: 0o700 });
  const config = join(folder, 'bridge.json');
  writeFileSync(config, JSON.stringify({ home, queue, model, effort: 'high', maxWallMs, source, revision }), { mode: 0o600 });
  const shim = join(folder, 'codex');
  writeFileSync(shim, `#!${process.execPath}\nimport { spawnSync } from 'node:child_process';\nconst r = spawnSync(${JSON.stringify(process.execPath)}, [${JSON.stringify(fileURLToPath(new URL('./bridge.mjs', import.meta.url)))}, '--config', ${JSON.stringify(config)}, ...process.argv.slice(2)], { env: process.env, stdio: 'inherit' });\nprocess.exitCode = r.status ?? 1;\n`);
  chmodSync(shim, 0o700);
  return folder;
}

// The authority is embedded once per actor. A stale actor can never become an
// untagged owner merely because a later request is being served.
export function prepareActor({ folder, home, client, skill, pkg, bridgeBin, authority = {} }) {
  if (Object.keys(authority).some(k => !k.startsWith('SOULS_AWAY_'))) throw Error('Only away authority may be supplied.');
  if (Object.keys(authority).length && (!authority.SOULS_AWAY_TURN_ID || !authority.SOULS_AWAY_GENERATION)) throw Error('Away authority must include turn and generation.');
  mkdirSync(folder, { recursive: true, mode: 0o700 });
  copyFileSync(skill, join(folder, 'skill.md'));
  const fixed = { SOULS_HOME: home, SOULS_REPLICA_PKG: pkg, BRAIN_MODE: 'fake', ...authority };
  writeFileSync(join(folder, 'eden.mjs'), `import { spawnSync } from 'node:child_process';\nimport { appendFileSync } from 'node:fs';\nconst start = Date.now();\nconst env = { PATH: ${JSON.stringify(bridgeBin)} + ':' + process.env.PATH, HOME: process.env.HOME, ...${JSON.stringify(fixed)} };\nconst r = spawnSync(${JSON.stringify(process.execPath)}, [${JSON.stringify(client)}, ...process.argv.slice(2)], { env, stdio: ['inherit','pipe','pipe'], timeout: 120_000 });\nappendFileSync(${JSON.stringify(join(folder, 'commands.jsonl'))}, JSON.stringify({ at: start, finishedAt: Date.now(), args: process.argv.slice(2), authority: ${JSON.stringify(authority)}, exit: r.status, out: String(r.stdout ?? ''), err: String(r.stderr ?? '') }) + '\\n', {mode:0o600});\nprocess.stdout.write(r.stdout ?? ''); process.stderr.write(r.stderr ?? ''); process.exitCode = r.status ?? 1;\n`, { mode: 0o600 });
  return { folder, command: 'node eden.mjs', authority };
}
