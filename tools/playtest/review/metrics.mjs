// metrics.json (spec §12.5): objective measures with units and a named basis, from evidence, turns, cost, shots
// index, healthz, oracles and the ledger. Pure: computeMetrics(run, {ledger, oracles, emergence}).
import { join } from 'node:path';
import { existsSync, readFileSync } from 'node:fs';
import { readJson, readJsonl, writeJson } from '../lib/jsonl.mjs';
import { loadRun, secsBetween, xz } from './run.mjs';
import { runOracles, requestIntents, receiptRef } from './oracles.mjs';

const stats = (xs) => { const v = xs.filter((x) => typeof x === 'number' && Number.isFinite(x)).sort((a, b) => a - b); if (!v.length) return { n: 0, median: null, p90: null, max: null, mean: null }; const q = (p) => v[Math.min(v.length - 1, Math.floor(p * v.length))]; const mid = v.length % 2 ? v[(v.length - 1) / 2] : (v[v.length / 2 - 1] + v[v.length / 2]) / 2; return { n: v.length, median: mid, p90: q(0.9), max: v.at(-1), mean: Math.round((v.reduce((a, b) => a + b, 0) / v.length) * 100) / 100 }; };
const count = (rows, id, status = 'fail') => rows.filter((r) => r.id === id && r.status === status).length;

export function readLedger(file) {
  if (!existsSync(file)) return [];
  const [head, ...rows] = readFileSync(file, 'utf8').trim().split('\n'); const cols = head.split('\t');
  return rows.filter(Boolean).map((l) => Object.fromEntries(l.split('\t').map((v, i) => [cols[i], v])));
}

const tok = (row, u, k, alt) => row?.[k] ?? u?.[k] ?? u?.[alt] ?? null;
/** Join seat turns to requests: a turn serves every request of its seat whose window (sentAt..cutoffAt) it overlaps
 *  (startedAt..endedAt), plus the request(s) it is linked to in chatTurns. Tokens and CLI calls of a turn are split evenly
 *  over the requests it served. → Map(requestId → {turns, input, cached, output, calls}). */
export function joinTurns(run) {
  const per = new Map(run.evidence.map((e) => [e.requestId, { turns: 0, input: 0, cached: 0, output: 0, calls: 0, priced: 0 }]));
  for (const [seat, s] of Object.entries(run.seats ?? {})) {
    const costBy = new Map((s.cost ?? []).map((c) => [c.turn, c]));
    const reqs = run.evidence.filter((e) => e.seat === seat);
    for (const t of s.turns ?? []) {
      if (t.reason?.startsWith('onboard')) continue;
      const a = Date.parse(t.startedAt), b = Date.parse(t.endedAt ?? t.startedAt);
      const served = reqs.filter((e) => (e.chatTurns ?? []).includes(t.turn) || (Number.isFinite(a) && a < (Date.parse(e.cutoffAt) || Infinity) && b > Date.parse(e.sentAt)));
      if (!served.length) continue;
      const c = costBy.get(t.turn), u = t.usage ?? {}, k = served.length;
      const vals = { input: tok(c, u, 'inputTokens', 'input_tokens'), cached: tok(c, u, 'cachedTokens', 'cache_read_input_tokens'), output: tok(c, u, 'outputTokens', 'output_tokens') };
      const calls = (t.toolCalls ?? []).filter((x) => /eden(-agent|-god)?\.mjs/.test(x.cmd)).length;
      for (const e of served) { const r = per.get(e.requestId); r.turns += 1; r.calls += calls / k; for (const [key, v] of Object.entries(vals)) if (v != null) { r[key] += v / k; } if (vals.output != null) r.priced += 1; }
    }
  }
  return per;
}
/** Seconds a chat request waited for the seat's running turn: recorded queuedSec, else its linked turn's start. */
export const chatQueuedSec = (run, e) => { if (Number.isFinite(e.queuedSec)) return e.queuedSec; const t = (run.seats?.[e.seat]?.turns ?? []).find((x) => (e.chatTurns ?? []).includes(x.turn)); return t ? Math.max(0, Math.round((Date.parse(t.startedAt) - Date.parse(e.sentAt)) / 100) / 10) : null; };

const WALKREQ = /\b(walk|go|come|head|run|stroll)\b/i;
const WALKVERB = /^(walk|go|visit|stroll|run)$/i;

/** World truth for walk requests (#822): the last walk intent each request sent, as the world's receipt ended it (the
 *  seat's command log). Ended in its place → arrived; ended away from it or refused → not arrived; still going → unknown. */
export function walkTruth(run) {
  return run.evidence.filter((e) => WALKREQ.test(e.text ?? '')).map((e) => {
    const w = requestIntents(run, e).findLast((x) => WALKVERB.test(x.verb));
    if (!w) return { requestId: e.requestId, seat: e.seat, receipt: null, phase: null, arrived: null, why: 'no walk intent for this request' };
    const arrived = w.phase === 'refused' ? false : w.phase === 'going' ? null : w.inPlace === true || (w.inPlace !== false && w.awayM === 0) ? true : w.inPlace === false || w.awayM > 0 ? false : null;
    return { requestId: e.requestId, seat: e.seat, receipt: receiptRef(w), phase: w.phase, awayM: w.awayM, arrived,
      why: w.phase === 'refused' ? `refused: ${w.reason}` : arrived === null ? `${receiptRef(w)} ${w.phase === 'going' ? 'never ended' : 'names no end place'}` : arrived ? 'the receipt ended in its place' : `the receipt ended ${w.awayM} m away` };
  });
}

/** Walking speed per walk receipt: the Soul's path in the public stream (the packs' samples of its seat) between the
 *  world's accepted answer and its receipt, over that wall time. A walk with fewer than two samples inside is skipped with
 *  its reason, never a 0. → {speeds: [{receipt, seat, mps, points}], skipped: [{receipt, why}]} */
export function walkSpeeds(run) {
  const len = (pts) => { let L = 0; for (let i = 1; i < pts.length; i++) L += Math.hypot(pts[i].p[0] - pts[i - 1].p[0], pts[i].p[1] - pts[i - 1].p[1]); return L; };
  const speeds = [], skipped = [];
  for (const seat of [...new Set(run.evidence.map((e) => e.seat).filter(Boolean))]) {
    const evs = run.evidence.filter((e) => e.seat === seat);
    const pool = evs.flatMap((e) => e.samples ?? []).map((s) => ({ ms: Date.parse(s.t), p: xz(s.pos) })).filter((s) => Number.isFinite(s.ms) && s.p).sort((a, b) => a.ms - b.ms);
    for (const w of evs.flatMap((e) => requestIntents(run, e)).filter((x) => WALKVERB.test(x.verb) && x.phase === 'ended')) {
      const a = Date.parse(w.acceptedAt), b = Date.parse(w.endedAt);
      const pts = pool.filter((s) => s.ms >= a && s.ms <= b);
      if (!Number.isFinite(a) || !Number.isFinite(b) || pts.length < 2 || pts.at(-1).ms <= pts[0].ms) { skipped.push({ receipt: receiptRef(w), why: `${pts.length} stream sample(s) inside the walk` }); continue; }
      speeds.push({ receipt: receiptRef(w), seat, mps: len(pts) / ((pts.at(-1).ms - pts[0].ms) / 1000), points: pts.length });
    }
  }
  return { speeds, skipped };
}

export function computeMetrics(run, { ledger = [], oracles = null, emergence = null } = {}) {
  const ors = oracles ?? run.evidence.flatMap((ev) => runOracles(ev, { run }));
  const ev = run.evidence;
  const cardEv = ev.filter((e) => e.channel === 'card');
  // walk speed: displacement per second while a walk receipt was in progress, timely samples only
  const walkSp = walkSpeeds(run), speeds = walkSp.speeds.map((x) => x.mps);
  const allTurns = Object.entries(run.seats).flatMap(([id, s]) => s.turns.map((t) => ({ ...t, seat: id })));
  const joined = joinTurns(run); const J = (e) => joined.get(e.requestId);
  const r0 = (v) => (v == null ? null : Math.round(v));
  const costRows = Object.values(run.seats).flatMap((s) => s.cost);
  const durH = (run.scenario?.durationSec ?? 0) / 3600;
  const sum = (k) => costRows.reduce((a, r) => a + (r[k] ?? 0), 0);
  const fid = { H: 0, P: 0, M: 0, W: 0, unresolved: 0 }; const cls = {};
  ledger.forEach((r) => { fid[r.fidelity] = (fid[r.fidelity] ?? 0) + 1; if (r.class) cls[r.class] = (cls[r.class] ?? 0) + 1; });
  const sampleSec = run.scenario?.observer?.sampleSec ?? 5; const cams = run.scenario?.observer?.cameras?.length ?? 1; const seatsN = (run.scenario?.seats?.length ?? 1) + (run.scenario?.god ? 1 : 0);
  const shotsPlanned = Math.floor((run.scenario?.durationSec ?? 0) / sampleSec) * (cams === 1 ? seatsN : seatsN + cams - 1);
  const lateness = ev.flatMap((e) => { const s = (e.samples ?? []).map((x) => Date.parse(x.t)); return s.slice(1).map((t, i) => (t - s[i]) / 1000 - sampleSec).filter((d) => d > sampleSec * 0.5); });
  const disagreements = existsSync(join(run.runDir, 'coordinator-ledger.tsv')) ? (() => { const c = readLedger(join(run.runDir, 'coordinator-ledger.tsv')); return c.filter((x) => ledger.find((r) => r.requestId === x.requestId && r.fidelity !== x.fidelity)).length; })() : null;
  // Basics scorecard (Gene 2026-10-25): plain walking and acting must work before anything subjective is scored.
  const walkReqs = ev.filter((e) => WALKREQ.test(e.text ?? ''));
  const oracleFor = (e, id) => ors.find((r) => r.requestId === e.requestId && r.id === id);
  const arrived = walkReqs.filter((e) => oracleFor(e, 'arrival')?.status === 'pass').length;
  const arrivalKnown = walkReqs.filter((e) => ['pass', 'fail'].includes(oracleFor(e, 'arrival')?.status)).length;
  const wt = walkTruth(run), truthKnown = wt.filter((t) => t.arrived !== null);
  // The budget clock starts when the turn that carried the request started (budgetStartAt; chat queued behind a running turn).
  const startedInBudget = ev.filter((e) => e.firstBodyChangeAt && (!e.budgetSec || secsBetween(e.budgetStartAt ?? e.sentAt, e.firstBodyChangeAt) <= e.budgetSec)).length;
  const basics = {
    requests: ev.length, walkRequests: walkReqs.length, walksArrived: arrived, walksArrivalKnown: arrivalKnown,
    walkArrivalRate: arrivalKnown ? arrived / arrivalKnown : null,
    walksCompletedWorld: truthKnown.filter((t) => t.arrived).length, walksWorldKnown: truthKnown.length,
    walkArrivalWorldRate: truthKnown.length ? truthKnown.filter((t) => t.arrived).length / truthKnown.length : null,
    bodyMovedInBudget: startedInBudget, bodyMovedRate: ev.length ? startedInBudget / ev.length : null,
    resolved: ledger.filter((r) => r.resolved === 'true' || r.resolved === true).length,
    firstBodyChangeMedianSec: stats(ev.map((e) => secsBetween(e.sentAt, e.firstBodyChangeAt))).median,
    stuck: ors.filter((r) => r.id === 'intent' && r.status === 'fail' && /still going/.test(r.detail)).length, insideSolid: null, oscillations: null,
    wrong: fid.W, hits: fid.H,
    basis: 'walk requests by verb in the owner text; arrival from the arrival oracle, the walk receipt\'s end place (unknown excluded); body moved = first body change in the public stream inside the request budget; walkArrivalWorldRate = the request\'s last walk intent as its receipt ended it (unknown excluded); stuck = intents still going at the cutoff; inside solid and oscillation are not measured (null)',
  };
  return {
    version: 2, scenario: run.scenario?.name ?? null, requests: ev.length, basics,
    speed: {
      firstBodyChangeSec: stats(ev.map((e) => secsBetween(e.sentAt, e.firstBodyChangeAt))), resultSec: stats(ev.map((e) => secsBetween(e.sentAt, e.resultAt))),
      chatQueuedSec: stats(ev.filter((e) => e.channel === 'chat').map((e) => chatQueuedSec(run, e))),
      walkMps: stats(speeds), wallVsBudget: stats(ev.map((e) => (e.budgetSec ? secsBetween(e.sentAt, e.cutoffAt) / e.budgetSec : null))),
      basis: 'seconds from the owner message (sentAt); resultSec = the owner\'s message closed (done or failed) in the mailbox; chatQueuedSec = sentAt to the start of the seat turn that carried a chat message (Claude Code queues typed messages behind a running turn); walk m/s = the body\'s path in the public stream between a walk\'s accepted answer and its receipt, over that wall time',
    },
    uptime: {
      openAtCutoff: cardEv.filter((e) => !e.resultAt || Date.parse(e.resultAt) > Date.parse(e.cutoffAt)).length,
      serverErrors: ev.reduce((a, e) => a + (e.serverErrors ?? 0), 0), seatCrashes: allTurns.filter((t) => t.exit !== 0 && t.exit != null).length, seatTimeouts: allTurns.filter((t) => t.timedOut).length,
      healthzBefore: run.healthz.before?.ok ?? null, healthzAfter: run.healthz.after?.ok ?? null,
      tickRate: (() => { const s = ev.flatMap((e) => e.samples ?? []).filter((x) => x.tick != null).sort((a, b) => Date.parse(a.t) - Date.parse(b.t)); return s.length > 1 ? Math.round(((s.at(-1).tick - s[0].tick) / ((Date.parse(s.at(-1).t) - Date.parse(s[0].t)) / 1000)) * 100) / 100 : null; })(),
      basis: 'openAtCutoff = owner messages the mailbox did not show closed by the cutoff; crashes = seat turns with non-zero exit',
    },
    cost: {
      tokensTotal: { input: sum('inputTokens'), cached: sum('cachedTokens'), output: sum('outputTokens') },
      tokensPerHour: durH ? { input: Math.round(sum('inputTokens') / durH), output: Math.round(sum('outputTokens') / durH) } : null,
      tokensPerRequest: { input: stats(ev.map((e) => (J(e).priced ? r0(J(e).input) : null))).median, output: stats(ev.map((e) => (J(e).priced ? r0(J(e).output) : null))).median, cached: stats(ev.map((e) => (J(e).priced ? r0(J(e).cached) : null))).median },
      outputTokensPerRequest: stats(ev.map((e) => (J(e).priced ? r0(J(e).output) : null))),
      turnsPerRequest: stats(ev.map((e) => J(e).turns)), cardTurnsPerRequest: stats(cardEv.map((e) => J(e).turns)),
      cliCallsPerRequest: stats(ev.map((e) => Math.round(J(e).calls * 10) / 10)),
      resultChars: stats(ev.map((e) => e.resultText?.length)),
      chatReplyChars: stats(allTurns.filter((t) => t.reason === 'chat').map((t) => t.finalText?.length)),
      basis: 'cost.jsonl per seat turn; a turn serves the requests whose window (sentAt..cutoffAt) it overlaps or that it carried (chatTurns); its tokens and CLI calls are split evenly over them; requests served by no turn count 0 turns and no tokens',
    },
    journeys: { rows: ors.filter(r => r.id.startsWith('journey-')), basis: 'ordered frozen geometry/posture predicates and exact receipt target IDs; unknown is never a pass' },
    fidelity: { counts: fid, wrong: fid.W, classes: cls, hitRate: ledger.length ? fid.H / ledger.length : null, resolved: ledger.filter((r) => r.resolved === 'true' || r.resolved === true).length, vetoed: ledger.filter((r) => r.vetoed).length, basis: 'ledger.tsv (Reviewer, oracle-vetoed); P never counts as H' },
    physical: { intentFails: count(ors, 'intent'), arrivalFails: count(ors, 'arrival'), postureFails: count(ors, 'posture'), basis: 'oracle fails per request (review/oracles.mjs)' },
    emergence: emergence?.metric ? { coLocationRatio: emergence.metric.coLocation?.ratio ?? null, conversations: emergence.metric.conversations?.started ?? 0, unpromptedShared: emergence.metric.sharedActivities?.unprompted ?? 0, imitation: emergence.metric.imitationWithin2min ?? 0, meanActivityEntropyBits: emergence.metric.individuality?.meanActivityEntropyBits ?? null, chainsGe2: emergence.metric.chainsGe2 ?? 0, storyRating: emergence.narrative?.storyRating ?? null, o5Count: emergence.narrative?.o5Count ?? null } : null,
    harness: { shotsTaken: run.shotsIndex.length, shotsPlanned, lateSamples: lateness.length, packsWithUnknowns: ev.filter((e) => ors.some((r) => r.requestId === e.requestId && r.status === 'unknown')).length, reviewerCoordinatorDisagreements: disagreements, reviewerLeaks: ledger.filter((r) => r.leaked === 'true' || r.leaked === true).length },
  };
}

export function metricsRun(runDir) {
  const run = loadRun(runDir);
  const m = computeMetrics(run, { ledger: readLedger(join(runDir, 'ledger.tsv')), oracles: readJsonl(join(runDir, 'oracles.jsonl')).length ? readJsonl(join(runDir, 'oracles.jsonl')) : null, emergence: readJson(join(runDir, 'emergence.json'), null) });
  m.journeys.setup = readJsonl(join(runDir, 'fixture-setup.jsonl'));
  m.journeys.infrastructureInvalid = readJsonl(join(runDir, 'infrastructure-invalid.jsonl'));
  writeJson(join(runDir, 'metrics.json'), m);
  return m;
}
