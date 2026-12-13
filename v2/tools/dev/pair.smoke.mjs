// A new home pairs with the client served by a standalone run.sh world. Real local programs, fake minds.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';
import { REPO_ROOT } from '../../../tools/lib/paths.mjs';
import { lastJson } from '../../../tools/playtest/arena/new-engine/seat.mjs';
import { startWorld, stopWorld } from '../../../tools/playtest/arena/new-engine/world.mjs';
import { readPin } from '../../client/pin.mjs';

const parent = resolve(process.env.V2_PAIR_SMOKE_DIR ?? join(REPO_ROOT, '.local'));
mkdirSync(parent, { recursive: true });
const dir = mkdtempSync(join(parent, 'p-')), home = join(dir, '.souls'), client = join(dir, 'soul.mjs');
const data = join(dir, 'data');
const env = { PATH: process.env.PATH, HOME: dir, SOULS_HOME: home, BRAIN_MODE: 'fake', DATA_DIR: data };
const run = promisify(execFile);
async function cli(...args) {
  const { stdout } = await run(process.execPath, [client, ...args], { cwd: dir, env, timeout: 45_000 });
  return lastJson(stdout);
}

const world = await startWorld({ dir: data, readyMs: 210_000, env: { V2_PUBLIC_URL: '', BRAIN_MODE: 'fake', DATA_DIR: data } });
let soul;
try {
  const config = await fetch(new URL('v1/config', world.page));
  assert.equal(config.status, 200);
  const { soulClient } = await config.json();
  assert.equal(soulClient.version, readPin().version);
  const download = await fetch(new URL('soul.mjs', world.page));
  assert.equal(download.status, 200);
  writeFileSync(client, Buffer.from(await download.arrayBuffer()));

  const asked = await cli('pair', world.page);
  assert.equal(asked?.step, 'approve');
  const approved = await fetch(new URL('/v1/pair/approve', world.base), {
    method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: asked.code, confirm: true, test_person: 'Ada' }),
  });
  assert.equal(approved.status, 200);

  const started = await cli('start');
  soul = started?.soul;
  assert.deepEqual([started?.step, started?.approved, started?.started], ['started', true, true]);
  console.log(`Standalone pairing passed with pinned client ${soulClient.version}.`);
} finally {
  if (soul) await cli('quit', '--soul', soul).catch(() => {});
  await stopWorld(world);
}
