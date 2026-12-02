// CLI orchestration. Installation follows owner consent in chat; this command never asks terminal questions.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { dispatch, awayStatus, setMode, homeSouls } from './dispatcher.mjs';
import { detectHarness, installJob, removeJob } from './install.mjs';
import { harnessCommand, runAgent } from './runner.mjs';
import { area, lock, readState, writeState } from './state.mjs';
export async function awayCommand(args, options) {
  const { home, env = process.env, script } = options;
  const [sub = 'status', ...rest] = args;
  if (sub === 'status') return awayStatus(options);
  if (sub === 'on') {
    const k = rest.indexOf('--harness'), harness = detectHarness(env, k >= 0 ? rest[k + 1] : undefined), command = (options.resolveHarness ?? harnessCommand)(harness, env);
    // OS install starts immediately, so enable first. A failed install always restores the off barrier and uninstalls.
    const mode = await setMode(options, true);
    if (!mode.ok) { await setMode(options, false); return { ...mode, ok: false, enabled: false, code: 'away-daemon-barrier', say: 'A Soul did not accept away mode. Nothing was installed; retry when its client is connected.' }; }
    writeState(home, { ...readState(home), harness, command });
    let job;
    try { job = await (options.install ?? installJob)({ ...options, script }); }
    catch (e) { await setMode(options, false); throw e; }
    writeState(home, { ...readState(home), job });
    return { ok: true, enabled: true, harness, job: { platform: job.platform, installed: true }, budget: { hour: 4, day: 24 },
      say: 'Away is on for every Soul in this home. One background job checks each minute and starts one agent turn only when work waits. Default wake budget: 4 an hour, 24 a day; owner messages are outside it. Your computer must stay awake. Run away off to remove the job.', approval: job.approval };
  }
  if (sub === 'off') {
    const state = readState(home);
    const barrier = await setMode(options, false);
    // Always remove the job, even if a daemon is disconnected.
    let removed;
    try { removed = await (options.remove ?? removeJob)({ ...options, ...(state.job ? { job: state.job } : {}) }); }
    finally { await stopChild(home, options); }
    const quiet = await waitForDispatcher(home);
    if (!quiet) return { ok: false, enabled: false, removed: removed?.removed === true, code: 'away-turn-stopping', say: 'Away is disabled and its background job is removed. A turn is still yielding; run away status and retry away off before considering it fully stopped.' };
    return { ...barrier, removed: removed?.removed === true, say: barrier.ok ? 'Away is off and its background job is removed. Your rules are kept; no away turns or autonomous acts will run.' : 'Away dispatch is off and its background job is removed. A disconnected Soul could not confirm the act barrier; reconnect it and run away off again.', ...(barrier.ok ? {} : { code: 'away-daemon-barrier' }) };
  }
  if (sub === 'dispatch') {
    const state = readState(home);
    return dispatch({ ...options, run: options.run ?? ((turn) => runAgent({ home, script, command: state.command, harness: state.harness, env, turn })) });
  }
  throw Object.assign(new Error('away on [--harness claude|codex] | away off | away status | away dispatch | away confirm <wakeId> --soul <id>'), { code: 'away-usage' });
}
async function stopChild(home, { kill = process.kill, waitMs = 3000 } = {}) {
  let child; try { child = JSON.parse(readFileSync(join(area(home), 'child.json'), 'utf8')); } catch { return; }
  if (!Number.isInteger(child.pid) || child.pid < 2) return;
  try { kill(process.platform === 'win32' ? child.pid : -child.pid, 'SIGTERM'); } catch { return; }
  const until = Date.now() + waitMs;
  while (Date.now() < until) {
    try { kill(child.pid, 0); } catch { return; }
    await new Promise((r) => setTimeout(r, 20));
  }
  try { kill(process.platform === 'win32' ? child.pid : -child.pid, 'SIGKILL'); } catch { /* already gone */ }
}

async function waitForDispatcher(home) {
  const until = Date.now() + 10_000;
  while (existsSync(join(area(home), 'turn.lock'))) {
    const release = lock(home); if (release) { release(); return true; }
    if (Date.now() >= until) return false;
    await new Promise((r) => setTimeout(r, 20));
  }
  return true;
}
