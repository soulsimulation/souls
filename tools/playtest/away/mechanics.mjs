// Ask the client-owned fake-clock test process for evidence. K14 keeps its
// implementation imports inside v2; this outer harness reads only test output.
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');

export function mechanics(scratch) {
  mkdirSync(scratch, { recursive: true });
  const dir = mkdtempSync(join(scratch, 'parts-'));
  const rows = [];
  try {
    const r = spawnSync(process.execPath, ['--test', '--test-reporter=tap', join(ROOT, 'v2/client/src/wake/wake.test.mjs')], {
      cwd: dir, env: { PATH: process.env.PATH, SOULS_HOME: join(dir, 'home'), TMPDIR: dir, BRAIN_MODE: 'fake' },
      encoding: 'utf8', timeout: 10_000, maxBuffer: 2 << 20,
    });
    writeFileSync(join(scratch, 'wake-parts.tap'), `${r.stdout ?? ''}${r.stderr ?? ''}`);
    const tests = Number(/^# tests (\d+)$/m.exec(r.stdout ?? '')?.[1]);
    const passed = Number(/^# pass (\d+)$/m.exec(r.stdout ?? '')?.[1]);
    const skipped = Number(/^# skipped (\d+)$/m.exec(r.stdout ?? '')?.[1]);
    const complete = r.status === 0 && tests > 0 && passed === tests && skipped === 0;
    rows.push({ name: 'client fake-clock wake tests', status: r.error || !tests ? 'UNKNOWN' : complete ? 'PASS' : 'FAIL',
      detail: r.error ? 'Client test process failed to start or exceeded its time limit.' : `${passed || 0}/${tests || 0} client-owned wake tests passed; no world, dispatcher or agent ran.` });
    for (const name of ['wake at 1 minute', 'wake at 5 minute', 'once each', 'missed appointment told', 'idle hour parts', 'right Soul queue', 'schedule remove']) rows.push({ name, status: 'UNKNOWN', detail: 'Not proved by the black-box wake suite; schedule/daemon proof needs the public client runner.' });
    // These require an actual installed dispatcher, an isolated scheduler and daemon.
    for (const name of ['dispatcher idle hour', 'right Soul world act', 'off and platform uninstall', 'three start failures stop quietly']) rows.push({ name, status: 'UNKNOWN', detail: 'Requires the real dispatcher and scheduler integration; parts checks do not prove it.' });
    return { layer: 'fake-clock-parts', rows };
  } finally { rmSync(dir, { recursive: true, force: true }); }
}
