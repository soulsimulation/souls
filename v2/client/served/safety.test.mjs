// #3706 (today's #3380): one safety page for agents, the text the served client ships, reachable two ways on Engine v2:
// `help safety` prints it and a world serves it at /safety.md (the release's served set lists it; serve.mjs answers).
// #7362: the client is the pinned release (pinnedClient, the served set pin.mjs fetches), never an older copy.
import { strict as assert } from 'node:assert';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { pinnedClient } from '../test/compat/pinned/source.mjs';
import { served as fetchServed } from '../pin.mjs';
import { answer } from './serve.mjs';

test('#3706 A2: help safety prints the pinned client\'s safety text, and a world serves the same bytes at /safety.md', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'souls-safety-'));
  try {
    const client = await pinnedClient();
    // One source: the client's own page, which `help safety` prints and its release serves.
    const page = readFileSync(join(client.src, 'help/safety.md'), 'utf8');
    const help = spawnSync(process.execPath, [client.cli, 'help', 'safety'], { cwd: dir, env: { PATH: process.env.PATH, SOULS_HOME: join(dir, '.souls') }, encoding: 'utf8' });
    assert.equal(help.status, 0, help.stderr);
    assert.equal(help.stdout, page, 'help safety prints the client\'s page, byte for byte');
    const out = join(dir, 'served'), set = await fetchServed({ out });
    assert.ok(set.files.some((f) => f.name === 'safety.md'), 'listed in soulClient.files');
    const served = answer(out, '/w/eden/safety.md');
    assert.equal(served.status, 200);
    assert.match(served.type, /^text\/markdown/);
    assert.equal(served.body.toString('utf8'), page, 'the world serves the same text');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
