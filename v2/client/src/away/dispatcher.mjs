// One owner, one turn. Snapshots never consume work. The per-Soul daemon owns wake claims and the send barrier.
import { randomUUID } from 'node:crypto';
import { existsSync } from 'node:fs';
import { call, request } from '../daemon/client.mjs';
import { fileURLToPath } from 'node:url';
import { clientOf, outdated, runtimeOf, soulsWithTokens } from '../home/home.mjs';
import { jobLoaded, launchError } from './install.mjs';
import { lock, readState, writeState, withControl } from './state.mjs';
import { costCap, ownerBudget } from './budget.mjs';
import { settingsView } from './settings.mjs';
import { droppedLogRows, logWake, plainRow, readLog, tokenSummary, turnTokens } from './log.mjs';
/** K30: Away's cost cap from its own log: the turns of the last day and what each harness reported. */
export const costOf = (state, log, now) => costCap(state, [...turnTokens(log, now - 86_400_000).values()], now);
import { readAutomation, recordTurn } from '../wake/turns.mjs';
/** Only Souls holding a token can be served. Off and status ask running daemons alone, and never start one. The owner's
 * `quit` leaves a marker in the Soul's runtime folder (its next start removes it): dispatch restarts, once per dispatch,
 * only a daemon that is not running and has no marker, one that crashed or was ended by a signal. A quit Soul stays down. */
const askDaemon = (home) => (soul, req) => req.do === 'mode' && req.enabled ? call(home, soul, req) : request(runtimeOf(home, soul).socket, req);
const notRunning = (e) => ['ENOENT', 'ECONNREFUSED'].includes(e?.code);
// #5893: the client this dispatcher runs; null from source, where no daemon is taken as older.
const MINE = clientOf(fileURLToPath(import.meta.url)).version;
const defaults = (o) => ({ ...o, souls: o.souls ?? soulsWithTokens(o.home), ask: o.ask ?? askDaemon(o.home), now: o.now ?? Date.now, client: o.client === undefined ? MINE : o.client,
  restart: o.restart ?? ((soul, req) => call(o.home, soul, req)), quit: o.quit ?? ((soul) => existsSync(runtimeOf(o.home, soul).quit)) });
/** A Soul whose daemon is not running and was not quit is started again, asked for this snapshot. A failure is kept with
 * its reason for status to show; a later success clears it. Gives the snapshot, or null. */
async function restarted(o, soul, generation) {
  if (o.quit(soul)) return null;
  let snap = null, failure = null;
  try { snap = await o.restart(soul, { op: 'away', do: 'snapshot' }); }
  catch (e) { failure = { code: e.code ?? 'daemon-not-started', say: String(e.message ?? e).slice(0, 300), at: new Date(o.now()).toISOString() }; }
  await withControl(o.home, () => {
    const current = readState(o.home); if (current.generation !== generation) return;
    const { [soul]: _gone, ...rest } = current.restartFailed ?? {};
    current.restartFailed = failure ? { ...rest, [soul]: failure } : rest; writeState(o.home, current);
  });
  return snap;
}
/** #5893: a daemon on a client older than this dispatcher's (after an upgrade it did not hand over) is stopped and
 * started again from this one. Gives the new daemon's snapshot; the old one's when it would not stop; null when the
 * new one did not start. */
async function renewed(o, soul, generation, snap) {
  try { if ((await o.ask(soul, { op: 'stop' }))?.ok !== true) return snap; } catch { return snap; }
  return restarted(o, soul, generation);
}
/** `launch` (harness, command, PATH) is saved in the same write that enables; off keeps none of it. */
export async function setMode(options, enabled, launch) {
  const o = defaults(options);
  return withControl(o.home, async () => {
    const prior = readState(o.home), { path: _p, harness: _h, command: _c, template: _t, ...kept } = prior;
    // #5887: since when away has been on, for its tokens per away hour.
    const enabledAt = enabled ? (prior.enabled && prior.enabledAt ? prior.enabledAt : o.now()) : null;
    // A new launch replaces the last one's template too, so a custom harness's is never kept for claude or codex.
    const state = { ...(enabled ? { ...prior, ...(launch ? { template: undefined } : {}), ...launch } : kept), enabled, enabledAt, generation: randomUUID(), failedStarts: 0, restingReason: null };
    // Disable locally first: even a disconnected daemon cannot let the dispatcher start another turn.
    writeState(o.home, state);
    const failures = [];
    for (const soul of o.souls) {
      try {
        const a = await o.ask(soul, { op: 'away', do: 'mode', enabled, generation: state.generation });
        if (a.ok !== true) failures.push({ soul, code: a.code ?? 'away-mode-refused' });
      } catch (e) {
        // A daemon that is not running cannot act: for off it is already off, and it is not started just to be told.
        if (!enabled && notRunning(e)) continue;
        failures.push({ soul, code: e.code ?? 'daemon-unavailable' });
      }
    }
    return { ok: failures.length === 0, enabled, generation: state.generation, failures };
  });
}
const matches = (home, generation) => { const state = readState(home); return state.enabled && state.generation === generation; };
export async function awayStatus(options) {
  const o = defaults(options), state = readState(o.home), souls = [];
  for (const soul of o.souls) {
    try { souls.push({ soul, ...await o.ask(soul, { op: 'away', do: 'snapshot' }) }); }
    catch (e) {
      const down = notRunning(e), failed = down ? state.restartFailed?.[soul] : null;
      souls.push({ soul, connected: false, code: !down ? e.code ?? 'daemon-unavailable' : o.quit(soul) ? 'owner-quit' : 'not-running',
        ...(failed ? { restartFailed: failed } : {}) });
    }
  }
  const log = readLog(o.home), recent = log.slice(-20);
  // `enabled` is the saved switch; `job.loaded` is what the OS scheduler holds now (null: it could not say).
  const loaded = state.job ? await (o.jobLoaded ?? jobLoaded)({ ...o, job: state.job }) : false;
  const missing = state.enabled && loaded === false, launch = state.enabled ? launchError(o.home) : null;
  const running = state.enabled && loaded === true && !launch, b = ownerBudget(state, o.now());
  const budget = { ...b, hourLeft: Math.max(0, b.hour - b.deliveredLastHour), dayLeft: Math.max(0, b.day - b.deliveredLast24h) };
  const cost = costOf(state, log, o.now());
  const restingReason = launch?.reason ?? state.restingReason ?? cost.restingReason ?? b.restingReason;
  const view = awayView(state, { log, budget, cost, souls, loaded, running, restingReason });
  return { ok: true, enabled: state.enabled, running, job: view.job, fallback: FALLBACK, cost: { ...cost, nextAt: cost.nextAt ? new Date(cost.nextAt).toISOString() : null },
    ...(missing ? { code: 'away-job-not-loaded', say: 'Away is switched on, but its background job is not loaded, so no away turn can start. Run away on again.' }
      : launch ? { code: launch.reason, say: 'Away is switched on, but its job could not find node or the Souls client (moved or upgraded), so no away turn can start. Run away on again.' } : {}),
    restingReason, failedStarts: state.failedStarts ?? 0,
    budget, settings: settingsView(state), runs: view.runs, tokens: tokenSummary(log, { now: o.now(), enabledAt: state.enabled ? state.enabledAt ?? null : null }),
    souls, summary: view.summary, recent, lines: recent.map(plainRow), discardedLogRows: droppedLogRows(o.home),
    note: 'This computer must stay awake. A closed or sleeping computer cannot run its Souls. The local log keeps the newest 1000 rows.' };
}
const SCHEDULER = { darwin: 'launchd', linux: 'systemd user timer', win32: 'Task Scheduler' };
/** K30: how Away is labelled wherever it is shown (the automation contract's recipe F). */
export const FALLBACK = 'Away is the fallback (recipe F) for when your agent app is closed: a fresh run, slower and without the chat\'s memory. With the app open, a listener in the chat (stream, help listening) answers sooner and is the better way.';
/**
 * #5923: what away installed and where, its last turn and when the next can start, the budget left, and each Soul's
 * presence and bell, as fields and as plain lines for the owner.
 */
export function awayView(state, { log = [], budget, cost = costCap(state, [], 0), souls = [], loaded = false, running = false, restingReason = null }) {
  const j = state.job;
  const job = j ? { installed: true, id: j.id ?? null, platform: j.platform ?? null, scheduler: SCHEDULER[j.platform] ?? null, file: j.file ?? null, ...(j.service ? { service: j.service } : {}), loaded }
    : { installed: false, platform: null, loaded: false };
  const started = log.findLast((r) => r.event === 'started');
  const ended = started && log.findLast((r) => r.turnId === started.turnId && ['completed', 'failed', 'cancelled'].includes(r.event));
  const next = state.enabled && running && budget.nextAt ? new Date(budget.nextAt).toISOString() : null;
  const costAt = cost.nextAt ? new Date(cost.nextAt).toISOString() : null;
  const nextSay = !state.enabled ? 'none: away is off.'
    : !running ? `none: ${restingReason ?? (loaded === null ? 'the scheduler could not say whether the job is loaded' : 'the job is not loaded')}; run away on again.`
      : restingReason === 'away-cost-cap' ? `none: Away is paused, its cap of ${cost.tokensDay} tokens a day is reached (${cost.spentLastDay} in the last 24 hours); it starts again by itself at ${costAt}, owner messages too, or sooner if the owner raises it (away cost).`
        : restingReason && restingReason !== 'wake-budget-exhausted' ? `none: resting (${restingReason}); run away on to retry.`
          : next ? `Away is paused for wakes: its cap of ${budget.hourLeft === 0 ? `${budget.hour} turns an hour` : `${budget.day} turns a day`} is reached; wake turns wait until ${next}; owner messages are served at the next check.`
            : 'the job checks each minute and starts a turn only when work waits.';
  const runs = { last: started?.at ?? null, lastOutcome: ended ? `${ended.event}: ${ended.outcome ?? 'no outcome'}` : started ? 'still running or unknown' : null, next, say: nextSay };
  const where = j?.file ? ` at ${j.file}${j.service ? ` and ${j.service}` : ''}` : '';
  const summary = [
    FALLBACK,
    job.installed ? `Installed: the ${job.scheduler ?? job.platform} job ${job.id}${where}, ${loaded === true ? 'loaded' : loaded === false ? 'not loaded' : 'load state unknown'}.` : 'Installed: nothing. away on installs one job.',
    `Last turn: ${runs.last ?? 'none yet'}${runs.lastOutcome ? ` (${runs.lastOutcome})` : ''}.`,
    `Next turn: ${nextSay}`,
    `Budget left: ${budget.hourLeft} of ${budget.hour} wake turns this hour, ${budget.dayLeft} of ${budget.day} today; owner messages are outside it.`,
    `Cost cap: ${cost.tokensDay === null ? 'none set (away cost <tokens a day> sets one)' : `${cost.tokensDay} tokens a day, ${cost.spentLastDay} spent in the last 24 hours`}${cost.unreported ? `; ${cost.unreported} turn${cost.unreported === 1 ? '' : 's'} reported no cost, so only the turn cap holds that harness` : ''}.`,
    ...souls.map((s) => `${s.soul}: ${s.code ? `client not answering (${s.code})` : `${s.connected === false ? 'not connected to its world, ' : ''}${s.ownerPresent ? 'owner present, so no away turn starts' : 'owner away'}`}; bell ${s.bell ? `on: ${String(s.bell.say).replace(/\.$/, '')}` : 'off'}.`),
  ];
  return { job, runs, summary };
}
export async function dispatch(options) {
  const o = defaults(options), state = readState(o.home);
  if (!state.enabled) return { ok: true, reason: 'off' };
  if (state.restingReason) return { ok: true, reason: state.restingReason };
  // K29: the owner paused automation: Away starts no turn, for wakes or messages.
  if (readAutomation(o.home).paused) return { ok: true, reason: 'automation-paused' };
  // K30: Away's daily cost cap reached: Away is paused, owner messages too, until the day's spending ages out.
  const cost = costOf(state, readLog(o.home), o.now());
  if (cost.over) return { ok: true, reason: cost.restingReason, nextAt: cost.nextAt };
  const unlock = lock(o.home);
  if (!unlock) return { ok: true, reason: 'turn-running' };
  const budget = ownerBudget(readState(o.home), o.now());
  const generation = state.generation, turnId = randomUUID(), claims = [];
  const controller = new AbortController(); let timer, cancelReason;
  const eachWake = (event, outcome, tokens) => { for (const c of claims) for (const w of c.pending) logWake(o.home, w, event, { soul: c.soul, turnId, outcome, tokens, now: o.now() }); };
  const release = async (complete) => { for (const c of claims) await o.ask(c.soul, { op: 'away', do: complete ? 'confirm' : 'release', generation, turnId }).catch(() => {}); };
  try {
    // Re-read after the atomic lock: another setup/off may have run while this process waited.
    if (!matches(o.home, generation)) return { ok: true, reason: 'off' };
    // #5889: a Soul the owner skipped is left out of away turns; status still lists it.
    const skipped = new Set(state.skip ?? []);
    for (const soul of o.souls) {
      if (skipped.has(soul)) continue;
      let snap;
      try { snap = await o.ask(soul, { op: 'away', do: 'snapshot' }); }
      catch (e) { if (!notRunning(e) || !(snap = await restarted(o, soul, generation))) continue; }
      if (snap.ok === true && outdated(snap.daemonClient, o.client) && !(snap = await renewed(o, soul, generation, snap))) continue;
      if (snap.ok !== true) continue;
      const observed = readState(o.home).observed?.[soul] ?? [];
      for (const wake of snap.pending ?? []) if (!observed.includes(wake.wakeId)) logWake(o.home, wake, 'queued', { soul, now: o.now(), outcome: wake.kind !== 'message' && (wake.eligible === false || budget.restingReason) ? 'waiting for wake budget' : snap.ownerPresent ? 'waiting in the owner chat' : 'waiting for review' });
      await withControl(o.home, () => {
        const current = readState(o.home); if (current.generation !== generation) return;
        current.observed = { ...current.observed, [soul]: (snap.pending ?? []).map((w) => w.wakeId) }; writeState(o.home, current);
      });
      if (snap.ownerPresent) continue;
      await o.ask(soul, { op: 'away', do: 'resting', generation, reason: budget.restingReason, nextAt: budget.nextAt }).catch(() => {});
      const pending = (snap.pending ?? []).filter((w) => w.kind === 'message' || (!budget.restingReason && w.eligible !== false));
      if (!pending.length) continue;
      if (!matches(o.home, generation)) break;
      const claim = await o.ask(soul, { op: 'away', do: 'claim', turnId, generation, wakeIds: pending.map((w) => w.wakeId) });
      if (claim.ok === true && claim.pending?.length) claims.push({ soul, pending: claim.pending });
    }
    if (!claims.length) return { ok: true, reason: budget.restingReason ?? 'idle', budget };
    if (!matches(o.home, generation)) { await release(false); eachWake('cancelled', 'away off'); return { ok: true, reason: 'off' }; }
    // Presence is checked again before launch; the daemon repeats this check before every act.
    for (const c of claims) {
      const snap = await o.ask(c.soul, { op: 'away', do: 'snapshot' });
      if (snap.ownerPresent) { await release(false); eachWake('cancelled', 'owner returned'); return { ok: true, reason: 'owner-present' }; }
    }
    let checking = false;
    if (o.monitor !== false) {
      timer = setInterval(async () => {
        if (checking || controller.signal.aborted) return; checking = true;
        try {
          if (!matches(o.home, generation)) cancelReason = 'away off';
          else for (const c of claims) { const s = await o.ask(c.soul, { op: 'away', do: 'snapshot' }); if (s.ownerPresent) { cancelReason = 'owner returned'; break; } }
          if (cancelReason) controller.abort(cancelReason);
        } catch { cancelReason = 'connection lost'; controller.abort(cancelReason); }
        finally { checking = false; }
      }, o.pollMs ?? 250); timer.unref();
    }
    if (!matches(o.home, generation)) { await release(false); eachWake('cancelled', 'away off'); return { ok: true, reason: 'off' }; }
    // The owner budget is charged only once the last presence and off checks pass, just before launch.
    // K29: the turn is one row on the home's list, charged to the one budget unless an owner's message rides with it.
    const withMessage = claims.some((c) => c.pending.some((w) => w.kind === 'message'));
    recordTurn(o.home, { at: o.now(), mode: 'away', turnId, souls: claims.map((c) => c.soul), charged: !withMessage,
      ...(withMessage ? { why: 'with an owner message' } : {}),
      cause: claims.flatMap((c) => c.pending.map((w) => w.kind === 'message' ? 'owner message' : w.reason ?? w.why ?? 'a wake')).join('; ') });
    if (claims.some((c) => c.pending.some((w) => w.kind !== 'message'))) {
      await withControl(o.home, () => {
        const current = readState(o.home);
        if (current.generation !== generation) return;
        current.delivered = [...(current.delivered ?? []).filter((t) => o.now() - t < 86_400_000), o.now()];
        writeState(o.home, current);
      });
    }
    let loggedStart = false;
    const turn = { turnId, generation, souls: claims, signal: controller.signal, onStarted: () => { loggedStart = true; eachWake('started', 'agent turn started'); } };
    let result;
    try { result = await o.run(turn); } catch (e) { result = { ok: false, started: false, code: e.code ?? 'agent-start-failed' }; }
    if (cancelReason || !matches(o.home, generation)) {
      await release(false); eachWake('cancelled', cancelReason ?? 'away off', result?.tokens ?? null); return { ok: true, reason: cancelReason ?? 'off' };
    }
    if (!loggedStart && result?.started !== false && result?.ok !== false) eachWake('started', 'agent turn started');
    // Process exit does not prove a wake handled. The agent confirms handled IDs explicitly; release the rest.
    if (result?.handled) for (const c of claims) {
      const wakeIds = result.handled[c.soul] ?? [];
      if (wakeIds.length) await o.ask(c.soul, { op: 'away', do: 'confirm', generation, turnId, wakeIds });
    }
    await release(false);
    for (const c of claims) {
      let after; try { after = await o.ask(c.soul, { op: 'away', do: 'snapshot' }); } catch { /* unverified */ }
      for (const w of c.pending) {
        const terminal = (after?.outcomes ?? []).findLast((v) => v.wakeId === w.wakeId && v.turnId === turnId);
        const event = terminal?.event === 'completed' ? 'completed' : terminal?.event === 'cancelled' ? 'cancelled' : 'failed';
        logWake(o.home, w, event, { soul: c.soul, turnId, now: o.now(), tokens: result?.tokens ?? null,
          outcome: terminal?.outcome ?? result?.code ?? 'turn ended; handled outcome is unknown without daemon confirmation',
          ...(terminal?.action ? { action: terminal.action } : {}), ...(terminal?.receipt ? { receipt: terminal.receipt } : {}) });
      }
    }
    await withControl(o.home, () => {
      const current = readState(o.home);
      if (current.generation !== generation) return;
      // Spawning a process does not prove the harness ran: login/config errors can exit immediately.
      // Deliberate owner-return/off cancellation already yielded above without counting a failure.
      current.failedStarts = result?.ok === true ? 0 : (current.failedStarts ?? 0) + 1;
      if (current.failedStarts >= 3) { current.restingReason = 'three-failed-starts'; eachWake('resting', 'three failed agent starts; run away on to retry'); }
      writeState(o.home, current);
    });
    if (readState(o.home).restingReason === 'three-failed-starts') for (const soul of o.souls) await o.ask(soul, { op: 'away', do: 'resting', generation, reason: 'three-failed-starts', nextAt: null }).catch(() => {});
    return { ok: result?.ok === true, turnId, served: claims.length, reason: result?.ok === true ? 'completed' : 'agent-start-failed', ...(result?.code ? { code: result.code } : {}) };
  } finally { clearInterval(timer); await release(false); unlock(); }
}
