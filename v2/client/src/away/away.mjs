// CLI orchestration. Installation follows owner consent in chat; this command never asks terminal questions.
import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { FALLBACK, dispatch, awayStatus, setMode } from './dispatcher.mjs';
import { detectHarness, installJob, removeJob } from './install.mjs';
import { harnessCommand, runAgent } from './runner.mjs';
import { parseTemplate, resolveProgram } from './custom.mjs';
import { area, lock, readState, writeState, withControl } from './state.mjs';
import { stopOwnedChild } from './process.mjs';
import { call } from '../daemon/client.mjs';
import { soulsWithTokens } from '../home/home.mjs';
import { BELL_HOW, bellUrl, bellView } from './bell.mjs';
import { settingsCommand } from './settings.mjs';
export async function awayCommand(args, options) {
  if (['on', 'off'].includes(args[0]) && !options.setupLocked) return withControl(options.home, () => awayCommand(args, { ...options, setupLocked: true }), 'setup');
  const { home, env = process.env, script } = options;
  const [sub = 'status', ...rest] = args;
  if (sub === 'status') return awayStatus(options);
  if (sub === 'bell') return bellCommand(rest, options);
  if (['budget', 'cost', 'quiet', 'limit', 'model', 'skip'].includes(sub)) return settingsCommand(sub, rest, options);
  if (sub === 'on') {
    const k = rest.indexOf('--harness'), custom = k >= 0 && rest[k + 1] === 'custom' ? parseTemplate(rest[k + 2]) : null;
    // #5890: a custom harness is the owner's own program and template; claude and codex as before.
    const harness = custom ? 'custom' : detectHarness(env, k >= 0 ? rest[k + 1] : undefined);
    const command = custom ? (options.resolveProgram ?? resolveProgram)(custom.program, env) : (options.resolveHarness ?? harnessCommand)(harness, env);
    // OS install starts immediately, so enable first, with the launch details in the same write. A failed install
    // always restores the off barrier and uninstalls. The scheduler starts jobs with a minimal PATH; the turn gets
    // the PATH the owner's harness runs with now.
    const mode = await setMode(options, true, { harness, command, ...(custom ? { template: custom.args } : {}), path: env.PATH ?? null });
    if (!mode.ok) { await setMode(options, false); return { ...mode, ok: false, enabled: false, code: 'away-daemon-barrier', say: 'A Soul did not accept away mode. Nothing was installed; retry when its client is connected.' }; }
    let job;
    try { job = await (options.install ?? installJob)({ ...options, script }); }
    catch (e) { await setMode(options, false); throw e; }
    writeState(home, { ...readState(home), job });
    return { ok: true, enabled: true, harness, job: { platform: job.platform, installed: true }, budget: { hour: 4, day: 24 },
      fallback: FALLBACK, say: 'Away is on for every Soul in this home, as the fallback for when your agent app is closed. One background job checks each minute and starts one agent turn only when work waits. Default wake budget: 4 an hour, 24 a day; owner messages are outside it. Your computer must stay awake. Run away off to remove the job.', approval: job.approval };
  }
  if (sub === 'off') {
    const state = readState(home);
    const barrier = await setMode(options, false);
    // Always remove the job, even if a daemon is disconnected.
    let removed, childStopped = false;
    try { removed = await (options.remove ?? removeJob)({ ...options, ...(state.job ? { job: state.job } : {}) }); }
    finally { childStopped = await stopOwnedChild(home, options); }
    const quiet = childStopped && await waitForDispatcher(home), what = removedOf(removed);
    if (!quiet) return { ok: false, enabled: false, removed: removed?.removed === true, ...what.fields, code: 'away-turn-stopping', say: `Away is disabled and its background job is removed. A turn is still yielding; run away status and retry away off before considering it fully stopped.${what.said}` };
    return { ...barrier, removed: removed?.removed === true, ...what.fields, say: (barrier.ok ? 'Away is off and its background job is removed. No away turn starts, so none of the acts an away turn would take runs. Your own reflexes and scheduled acts are kept and keep running.' : 'Away dispatch is off and its background job is removed. A disconnected Soul could not confirm the act barrier; reconnect it and run away off again.') + what.said, ...(barrier.ok ? {} : { code: 'away-daemon-barrier' }) };
  }
  if (sub === 'dispatch') {
    const state = readState(home);
    return dispatch({ ...options, run: options.run ?? ((turn) => runAgent({ home, script, command: state.command, harness: state.harness, template: state.template, env, turn, spawnAgent: options.spawnAgent, model: state.models?.[state.harness], ...(state.turnLimitMin ? { limitMs: state.turnLimitMin * 60_000 } : {}) })) });
  }
  throw Object.assign(new Error('away on [--harness claude|codex | --harness custom "<program> <args with {prompt}, and {cli} or {mcp}>"] | away off | away status | away bell <https url>|off --soul <id> | away budget|quiet|limit|model|skip ... | away dispatch | away cancel <intentionId> --soul <id> | away confirm <wakeId> [--receipt <sequence>] [--outcome <line>] --soul <id>'), { code: 'away-usage' });
}
/** #5923: what `away off` removed: the scheduler's job and each file that was there. */
function removedOf(r) {
  if (r?.removed !== true || !r.id) return { fields: {}, said: '' };
  const files = r.files ?? [];
  return { fields: { removedJob: { id: r.id, platform: r.platform ?? null }, removedFiles: files },
    said: ` Removed: the job ${r.id} from this computer's scheduler${files.length ? `, and ${files.join(', ')}` : ''}.` };
}
/** #5923: `retire` and `quit` name the other Souls an away job still serves; null when away is off or serves none. */
export function awayServesOthers(home, soul, souls = soulsWithTokens(home)) {
  if (!readState(home).enabled) return null;
  const others = souls.filter((s) => s !== soul);
  if (!others.length) return null;
  return { servesOthers: others, say: `Away mode stays on for this folder and still serves ${others.join(', ')}. away off removes its job for all of them.` };
}
/** `away bell <url>|off [--soul <id>]`: one endpoint of the owner's own agent, rung by the gateway (#5864). */
async function bellCommand(args, options) {
  const rest = [...args], k = rest.indexOf('--soul'), named = k >= 0 ? rest[k + 1] : undefined;
  if (k >= 0) rest.splice(k, 2);
  const souls = (options.souls ?? soulsWithTokens(options.home)), soul = named ?? (souls.length === 1 ? souls[0] : undefined);
  const usage = 'away bell <https url> --soul <id> registers your agent; away bell off --soul <id> removes it.';
  if (rest.length !== 1 || !soul || !souls.includes(soul)) return { ok: false, code: 'away-bell-usage', say: souls.length > 1 && !named ? `Name the Soul: ${usage}` : usage };
  const off = rest[0] === 'off', url = off ? null : bellUrl(rest[0]);
  if (!off && !url) return { ok: false, code: 'bell-url-invalid', say: 'Give the full address of your agent, starting https://.' };
  const a = await (options.ask ?? ((s, r) => call(options.home, s, r)))(soul, { op: 'bell', url });
  if (a.ok !== true) return { ok: false, soul, code: a.code ?? 'bell-unconfirmed', say: a.say ?? 'The bell was not set.' };
  if (off) return { ok: true, soul, bell: null, say: 'The bell is off. Words kept while this computer is away wait for it, as before.' };
  return { ok: true, soul, bell: bellView(a.bell), key: a.key, how: BELL_HOW,
    say: `The bell is on for ${soul}. Give your agent this key now; it is shown once. Nothing is sent until a word is kept while this computer is away.` };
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
