// Owner-wide away state. This contains no credentials and lives only inside the Souls home.
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { childAlive } from './process.mjs';
import { randomUUID } from 'node:crypto';
export const area = (home) => join(home, 'away');
export function readState(home) {
  try { return JSON.parse(readFileSync(join(area(home), 'state.json'), 'utf8')); }
  catch (e) { if (e.code === 'ENOENT') return { enabled: false, generation: null, failedStarts: 0 }; throw e; }
}
export function writeState(home, state) {
  mkdirSync(area(home), { recursive: true, mode: 0o700 });
  const file = join(area(home), 'state.json'), tmp = `${file}.${randomUUID()}.tmp`;
  writeFileSync(tmp, JSON.stringify(state), { mode: 0o600 }); renameSync(tmp, file);
}
export function alive(pid) {
  if (!Number.isInteger(pid) || pid < 2) return false;
  try { process.kill(pid, 0); return true; } catch (e) { return e.code === 'EPERM'; }
}
/** Atomic directory creation excludes all other owners. No stale timeout may steal a live turn. */
export function lock(home, name = 'turn') {
  mkdirSync(area(home), { recursive: true, mode: 0o700 });
  if (name === 'turn' && childAlive(home)) return null;
  const dir = join(area(home), `${name}.lock`), token = randomUUID();
  try { mkdirSync(dir, { mode: 0o700 }); }
  catch (e) {
    if (e.code !== 'EEXIST') throw e;
    // Serialize stale recovery separately; a delayed recoverer must re-read the new owner's identity.
    const reap = join(area(home), `${name}.reap`);
    try { mkdirSync(reap, { mode: 0o700 }); } catch { return null; }
    try {
      let owner;
      try { owner = JSON.parse(readFileSync(join(dir, 'owner.json'), 'utf8')); }
      catch { if (Date.now() - statSync(dir).mtimeMs < 60_000) return null; }
      if (owner && alive(owner.pid)) return null;
      if (name === 'turn' && childAlive(home)) return null;
      rmSync(dir, { recursive: true, force: true });
    } finally { rmSync(reap, { recursive: true, force: true }); }
    return lock(home, name);
  }
  writeFileSync(join(dir, 'owner.json'), JSON.stringify({ pid: process.pid, token }), { mode: 0o600 });
  return () => {
    if (!existsSync(dir)) return;
    try { if (JSON.parse(readFileSync(join(dir, 'owner.json'), 'utf8')).token === token) rmSync(dir, { recursive: true, force: true }); } catch { /* already removed */ }
  };
}
export async function withControl(home, fn, name = 'control') {
  const until = Date.now() + 10_000;
  for (;;) {
    const release = lock(home, name);
    if (release) { try { return await fn(); } finally { release(); } }
    if (Date.now() >= until) throw Object.assign(new Error('Another away setup command is still running; try again.'), { code: 'away-setup-busy' });
    await new Promise((r) => setTimeout(r, 10));
  }
}
