// Fixture timing only. Applied stimuli are evidence of a disturbance, never a
// behavioral pass or permission for a director to do anything.
import { existsSync, readFileSync, watch } from 'node:fs';
import { dirname } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

export function timelinePlan(scene, startedAt, arm = 'default') {
  if (!Number.isFinite(startedAt) || startedAt < 0 || !Number.isFinite(scene?.durationSeconds) || scene.durationSeconds <= 0) throw Error('A scene and actual initial owner ask time are required.');
  if (!(scene.arms ?? ['default']).includes(arm)) throw Error('The exact scene arm is required.');
  let previous = -1;
  return (scene.timeline ?? []).map((event, index) => {
    if (!Number.isFinite(event.at) || event.at < 0 || event.at < previous || event.at > scene.durationSeconds || typeof event.kind !== 'string') throw Error('Invalid ordered scene timeline.');
    previous = event.at;
    return { ...event, id: `${scene.id}-${index}`, scene: scene.id, arm, scheduledAt: startedAt + event.at * 1000 };
  }).filter(event => event.kind !== 'owner-away');
}

export async function waitUntil(at, signal) {
  signal?.throwIfAborted();
  await delay(Math.max(0, at - Date.now()), undefined, { signal });
}

// Watch one known control file; do not poll an unchanged fixture from chat.
export function waitForJson(file, { signal, timeoutMs = 3 * 3600_000 } = {}) {
  return new Promise((resolve, reject) => {
    let watcher, timer;
    const finish = (error, value) => { watcher?.close(); clearTimeout(timer); signal?.removeEventListener('abort', abort); error ? reject(error) : resolve(value); };
    const abort = () => finish(signal.reason ?? Error('Controller cancelled.'));
    const check = () => {
      if (!existsSync(file)) return;
      try { finish(null, JSON.parse(readFileSync(file, 'utf8'))); } catch (error) { finish(error); }
    };
    if (signal?.aborted) { abort(); return; }
    watcher = watch(dirname(file), check);
    timer = setTimeout(() => finish(Error('Controller input did not arrive.')), timeoutMs);
    signal?.addEventListener('abort', abort, { once: true });
    check();
  });
}

export async function runTimeline({ scene, startedAt, arm = 'default', handle, journal = () => {}, now = Date.now, waitUntil: wait = waitUntil, signal, maxLatenessMs = 10_000 }) {
  const plan = timelinePlan(scene, startedAt, arm), events = [];
  for (const event of plan) {
    await wait(event.scheduledAt, signal); signal?.throwIfAborted();
    const beganAt = now(), latenessMs = Math.max(0, beganAt - event.scheduledAt);
    journal({ type: 'intervention-start', ...event, beganAt, latenessMs });
    let result;
    try {
      result = latenessMs > maxLatenessMs ? { applied: false, reason: 'Intervention deadline missed; stimulus not delivered.' }
        : await handle(event);
    } catch (error) { result = { applied: false, reason: String(error?.message ?? error) }; }
    const recorded = result?.applied === true && Array.isArray(result.evidence) && result.evidence.length > 0 && result.evidence.every(ref => typeof ref === 'string' && ref.length > 0);
    const row = { ...result, type: 'intervention-result', id: event.id, kind: event.kind, scheduledAt: event.scheduledAt, beganAt, finishedAt: now(), latenessMs,
      status: recorded ? 'RECORDED' : 'UNKNOWN' };
    events.push(row); journal(row);
  }
  await wait(startedAt + scene.durationSeconds * 1000, signal); signal?.throwIfAborted();
  const result = { schema: 'away-controller/1', scene: scene.id, arm, startedAt, finishedAt: now(), completed: events.every(event => event.status === 'RECORDED'), events, behavioralScores: 'UNKNOWN' };
  journal({ type: 'controller-result', ...result });
  return result;
}
