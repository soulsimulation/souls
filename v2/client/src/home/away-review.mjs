// Read-only projection of the dispatcher's v1 review log. Never recover authority from history.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { request } from '../daemon/client.mjs';
import { projectInbox } from './inbox-review.mjs';
import { bellView } from '../away/bell.mjs';
import { tokenSummary } from '../away/log.mjs';
import { settingsView } from '../away/settings.mjs';
import { Refused, runtimeOf } from './home.mjs';
const EVENTS = new Set(['queued', 'started', 'completed', 'failed', 'cancelled', 'resting']);
const text = (v) => typeof v === 'string' ? v.slice(0, 2000) : null;
const date = (v) => typeof v === 'string' && Number.isFinite(Date.parse(v));
const evidence = (r) => ({ wakeId: text(r.wakeId), intentionId: text(r.intentionId), turnId: text(r.turnId), happenedAt: r.happenedAt ?? null, event: text(r.event), outcome: text(r.outcome),
  ...(r.action && Number.isSafeInteger(r.action.sequence) ? { action: { sequence: r.action.sequence, verbs: (Array.isArray(r.action.verbs) ? r.action.verbs : []).map(text).filter(Boolean) } } : {}),
  ...(r.receipt && Number.isSafeInteger(r.receipt.sequence) ? { receipt: { sequence: r.receipt.sequence, phase: text(r.receipt.phase), code: text(r.receipt.code) } } : {}) });
export async function readAwayReview(home, souls) {
  let state, mode = 'off', invalid = 0, dropped = 0, unreadable = false, rows = [];
  let launchError = null;
  try { state = JSON.parse(readFileSync(join(home, 'away', 'state.json'), 'utf8')); mode = state.enabled === true ? 'on' : state.enabled === false ? 'off' : 'unknown'; }
  catch (e) { if (e.code !== 'ENOENT') mode = 'unknown'; }
  // The same files `away status` reads. Whether the OS scheduler holds the job now is not probed here; the page says so.
  if (mode === 'on') {
    try { launchError = text(JSON.parse(readFileSync(join(home, 'away', 'launch-error.json'), 'utf8'))?.reason) ?? 'away-launch-error-unreadable'; }
    catch (e) { if (e.code !== 'ENOENT') launchError = 'away-launch-error-unreadable'; }
  }
  const job = { recorded: !!state?.job, platform: text(state?.job?.platform) };
  try { dropped = Math.max(0, Number(readFileSync(join(home, 'away', 'log-dropped'), 'utf8')) || 0); } catch { /* no rotation record */ }
  try {
    const lines = readFileSync(join(home, 'away', 'log.jsonl'), 'utf8').split('\n').filter((l) => l.trim());
    dropped += Math.max(0, lines.length - 1000);
    for (const line of lines.slice(-1000)) {
      try {
        const r = JSON.parse(line);
        if (r.version !== 1 || !EVENTS.has(r.event) || !/^s_[\w-]+$/.test(r.soul) || !text(r.wakeId) || !date(r.happenedAt) || !date(r.at)) throw new Error('invalid row');
        rows.push({ version: 1, wakeId: text(r.wakeId), intentionId: text(r.intentionId), soul: r.soul, happenedAt: r.happenedAt, at: r.at, event: r.event, reason: text(r.reason), turnId: text(r.turnId), outcome: text(r.outcome), ...evidence(r),
          ...('tokens' in r ? { tokens: Number.isFinite(r.tokens?.total) ? { total: r.tokens.total, ...(Number.isFinite(r.tokens.costUsd) ? { costUsd: r.tokens.costUsd } : {}) } : null } : {}) });
      } catch { invalid++; }
    }
  } catch (e) { if (e.code !== 'ENOENT') unreadable = true; }
  const snapshots = await Promise.all(souls.map(async ({ id }) => {
    try {
      const s = await request(runtimeOf(home, id).socket, { op: 'away', do: 'snapshot' }, 1500);
      if (!s?.ok) return { soul: id, available: false };
      return { soul: id, available: true, inbox: projectInbox(s.inbox), bell: bellView(s.bell), connected: !!s.connected, ownerPresent: !!s.ownerPresent,
        discardedOutcomes: Number(s.discardedOutcomes) || 0, discardedCancellations: Number(s.discardedCancellations) || 0, restingReason: text(s.restingReason), nextAt: s.nextAt ?? null,
        intentions: (Array.isArray(s.intentions) ? s.intentions : []).map((i) => ({ intentionId: text(i.intentionId), kind: text(i.kind), reason: text(i.reason), status: text(i.status), setAt: i.setAt ?? null })),
        pending: (Array.isArray(s.pending) ? s.pending : []).map((p) => ({ wakeId: text(p.wakeId), intentionId: text(p.intentionId), kind: text(p.kind), reason: text(p.reason), happenedAt: p.happenedAt ?? null, eligible: p.eligible !== false, missed: p.missed ?? null })),
        cancelled: (Array.isArray(s.cancelled) ? s.cancelled : []).map((i) => ({ intentionId: text(i.intentionId), happenedAt: i.happenedAt ?? null, reason: text(i.reason) })),
        outcomes: (Array.isArray(s.outcomes) ? s.outcomes : []).map(evidence) };
    } catch { return { soul: id, available: false }; }
  }));
  // #5887: the same tokens per turn and per away hour that `away status` gives.
  const tokens = tokenSummary(rows, { now: Date.now(), enabledAt: mode === 'on' ? state?.enabledAt ?? null : null });
  return { version: 1, mode, job, launchError, restingReason: text(state?.restingReason), failedStarts: state?.failedStarts ?? null, settings: settingsView(state ?? {}), tokens, events: rows, dropped, invalid, unreadable, souls: snapshots };
}
export async function cancelIntention(home, soul, intentionId, souls) {
  if (!/^s_[\w-]+$/.test(soul ?? '') || !souls.some((s) => s.id === soul)) throw new Refused('no-such-soul', 'choose a resident Soul');
  if (typeof intentionId !== 'string' || !intentionId.trim() || intentionId.length > 200) throw new Refused('invalid-intention', 'choose an intention from the review');
  try { return await request(runtimeOf(home, soul).socket, { op: 'away', do: 'cancel', intentionId }); }
  catch { return { ok: false, code: 'daemon-unavailable', detail: 'Cancellation was not confirmed. Start this Soul’s client and try again.' }; }
}
