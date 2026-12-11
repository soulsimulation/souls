// Deterministic oracles over one owner request, from what the new engine publishes (DESIGN §4.4): the world's receipt
// for each intent the Soul sent for the request (an intent through its phases: accepted, then its receipt, or refused
// with a reason), as the gateway answered the seat and its command log keeps it (seats/<id>/turns.jsonl, one line per
// act, keyed by the owner's mailbox message), and the Soul's body in the public stream (the evidence pack's samples).
// Code only: pass | fail | unknown with pointers, never a score. Nothing here reads what the agent said.

export const ORACLE_IDS = ['intent', 'arrival', 'posture', 'first-body-change', 'mailbox'];
/** The rows a hit cannot survive: a model's H is vetoed to P when one of these fails. */
export const PHYSICAL = ['intent', 'arrival', 'posture'];
const WALK = /^(walk|go|visit|stroll|run)$/i;
const SIT = /^sit/i;
const ms = (iso) => (iso ? Date.parse(iso) : null);
const secs = (a, b) => Math.round((b - a) / 100) / 10;
const o = (id, status, detail, pointers = []) => ({ id, status, detail, pointers });
const xz = (p) => (!p ? null : Array.isArray(p) ? (p.length === 3 ? [p[0], p[2]] : [p[0], p[1]]) : [p.x, p.z]);
const verbOf = (r) => String(r?.verbs?.[0] ?? '').split(':').at(-1);

/** A receipt as a verdict names it: `receipt <sequence> (<verb> <target>)`, with the event-log version of its last answer. */
export const receiptRef = (i) => `receipt ${i.sequence} (${i.verb}${i.target ? ` ${i.target}` : ''})${i.version ? ` at version ${i.version}` : ''}`;

/** The seat's command-log lines for one request: those carrying its mailbox message, else (a chat request, a message the
 *  pack did not name) those written inside its window. → [{line (1-based), ...record}] */
export function requestLines(run, ev) {
  const lines = (run?.seats?.[ev.seat]?.turns ?? []).map((r, i) => ({ line: i + 1, ...r }));
  if (ev.messageId) return lines.filter((r) => r.message === ev.messageId);
  const sent = ms(ev.sentAt), cut = ms(ev.cutoffAt) ?? Infinity;
  return lines.filter((r) => { const t = ms(r.t); return t != null && t >= sent && t <= cut; });
}

/** The request's intents as the world answered them, in the order sent: one per receipt sequence (a resent wait keeps
 *  the last answer). → [{sequence, verb, target, phase: 'ended'|'refused'|'going', reason, detail, version, acceptedAt,
 *  endedAt, inPlace, awayM, tried, pointer}] */
export function requestIntents(run, ev) {
  const P = `seats/${ev.seat}/turns.jsonl`;
  const by = new Map();
  for (const r of requestLines(run, ev)) {
    const a = r.answer, rc = a?.receipt;
    if (!rc || r.step?.[0] !== 'act') continue;
    const answers = Array.isArray(rc.answers) ? rc.answers : [];
    const refused = answers.find((x) => x.answer === 'refused');
    const accepted = answers.find((x) => x.answer === 'accepted');
    const ended = answers.findLast((x) => x.answer === 'receipt');
    const phase = refused ? 'refused' : ended ? 'ended' : 'going';
    by.set(rc.sequence ?? a.sequence ?? `line ${r.line}`, {
      sequence: rc.sequence ?? a.sequence ?? null, verb: verbOf(rc), target: String(rc.target ?? '').split(' ')[0] || null, phase,
      reason: refused?.reason ?? a.reason ?? null, detail: refused?.detail ?? a.detail ?? null,
      version: (refused ?? ended ?? accepted)?.version ?? null, acceptedAt: accepted?.at ?? null, endedAt: ended?.at ?? refused?.at ?? null,
      inPlace: rc.in_place ?? a.in_place ?? null, awayM: rc.away_m ?? a.away_m ?? null, tried: !!r.tried, pointer: `${P}:${r.line}`,
    });
  }
  return [...by.values()];
}

/** runOracles(evidence, {run}) → oracle rows for one request; ctx.intents replaces the command-log read (tests). */
export function runOracles(ev, ctx = {}) {
  const P = `evidence/${ev.requestId}.json`;
  const intents = ctx.intents ?? requestIntents(ctx.run, ev);
  const lines = ctx.run ? requestLines(ctx.run, ev) : [];
  const sent = ms(ev.sentAt), cutoff = ms(ev.cutoffAt) ?? Infinity;
  const samples = (ev.samples ?? []).map((s, i) => ({ ...s, i, ms: ms(s.t), p: xz(s.pos) })).filter((s) => s.ms == null || s.ms <= cutoff);
  const sp = (s) => `${P}#samples[${s.i}]`;
  const out = [];

  // intent: the request's last intent ended with the world's receipt, and no refusal was left unanswered by a later one
  const last = intents.at(-1);
  const open = intents.filter((x, k) => x.phase === 'refused' && !intents.slice(k + 1).some((y) => y.verb === x.verb && y.phase === 'ended'));
  const stepError = lines.find((r) => r.error);
  if (!intents.length) out.push(o('intent', stepError ? 'fail' : 'unknown', stepError ? `no intent sent: the seat's step failed (${stepError.error})` : 'no intent sent for this request', stepError ? [`seats/${ev.seat}/turns.jsonl:${stepError.line}`] : []));
  else if (open.length) out.push(o('intent', 'fail', `refused: ${open[0].reason ?? 'no reason'}${open[0].detail ? ` (${open[0].detail})` : ''}, ${receiptRef(open[0])}`, [open[0].pointer]));
  else if (last.phase === 'going') out.push(o('intent', 'fail', `${receiptRef(last)} still going at the cutoff`, [last.pointer]));
  else if (stepError) out.push(o('intent', 'fail', `the seat's step failed after ${receiptRef(last)}: ${stepError.error}`, [`seats/${ev.seat}/turns.jsonl:${stepError.line}`]));
  else out.push(o('intent', 'pass', intents.filter((x) => x.phase === 'ended').map(receiptRef).join('; '), intents.filter((x) => x.phase === 'ended').map((x) => x.pointer)));

  // arrival: a walk's receipt says where it ended (in the place, or how far away)
  const walk = intents.findLast((x) => WALK.test(x.verb) && x.phase === 'ended');
  if (!walk) out.push(o('arrival', 'unknown', 'no walk ended in this request'));
  else if (walk.inPlace === true || (walk.inPlace !== false && walk.awayM === 0)) out.push(o('arrival', 'pass', `${receiptRef(walk)} ended in its place`, [walk.pointer]));
  else if (walk.inPlace === false || walk.awayM > 0) out.push(o('arrival', 'fail', `${receiptRef(walk)} ended ${walk.awayM ?? '?'} m away`, [walk.pointer]));
  else out.push(o('arrival', 'unknown', `${receiptRef(walk)} names no end place`, [walk.pointer]));

  // posture: after a sit ended, the public stream shows the body seated
  const sit = intents.findLast((x) => SIT.test(x.verb) && x.phase === 'ended');
  if (!sit) out.push(o('posture', 'unknown', 'no sit ended in this request'));
  else {
    const after = samples.filter((s) => s.ms != null && s.ms >= (ms(sit.endedAt) ?? sent));
    const seated = after.find((s) => s.posture === 'seated');
    out.push(!after.length ? o('posture', 'unknown', `${receiptRef(sit)}; no stream sample after it`, [sit.pointer])
      : seated ? o('posture', 'pass', `seated in the stream +${secs(sent, seated.ms)} s after the message, ${receiptRef(sit)}`, [sit.pointer, sp(seated)])
        : o('posture', 'fail', `${receiptRef(sit)}, but the stream shows ${[...new Set(after.map((s) => s.posture))].join('/')}`, [sit.pointer, sp(after.at(-1))]));
  }

  // first-body-change: the stream shows the body change (place, posture or position) before the cutoff
  const fb = ms(ev.firstBodyChangeAt);
  out.push(fb && fb <= cutoff ? o('first-body-change', 'pass', `first body change in the stream after ${secs(sent, fb)} s`, [`${P}#firstBodyChangeAt`])
    : intents.some((x) => x.phase === 'ended') && samples.length >= 2 ? o('first-body-change', 'fail', 'an intent ended but the stream showed no body change before the cutoff', [`${P}#samples`])
      : o('first-body-change', 'unknown', samples.length >= 2 ? 'no intent ended' : 'fewer than 2 stream samples'));

  // mailbox: the Soul closed the owner's message (its own word: context, never the basis of a verdict)
  const closed = (ev.mailbox ?? []).find((m) => m.state === 'done' || m.state === 'failed');
  out.push(closed ? o('mailbox', 'pass', `closed ${closed.state}${closed.outcome ? `: ${closed.outcome}` : ''} after ${secs(sent, ms(closed.at))} s`, [`${P}#mailbox`])
    : o('mailbox', ev.channel === 'card' ? 'fail' : 'unknown', ev.channel === 'card' ? 'the message was not closed before the cutoff' : 'not a mailbox request', [`${P}#mailbox`]));

  return out.map((r) => ({ requestId: ev.requestId, ...r }));
}

/** verdictOf(rows) → {resolved, rests, why}: resolved when the intent row passed and no physical row failed. `rests`
 *  names the receipts (or the refusal) the verdict rests on, with the command-log lines that hold them. */
export function verdictOf(rows) {
  const intent = rows.find((r) => r.id === 'intent');
  const failed = rows.filter((r) => PHYSICAL.includes(r.id) && r.status === 'fail');
  if (intent?.status === 'pass' && !failed.length) return { resolved: true, rests: intent.detail, pointers: intent.pointers, why: 'the world\'s receipt' };
  const f = failed[0] ?? intent;
  return { resolved: false, rests: f?.detail ?? 'no intent sent for this request', pointers: f?.pointers ?? [], why: f ? `${f.id} ${f.status}` : 'no intent' };
}

/** Oracle results for every request of a run. */
export const runAllOracles = (run) => Object.fromEntries(run.evidence.map((ev) => [ev.requestId, runOracles(ev, { run })]));
export const oracleVetoes = (rows) => rows.filter((r) => PHYSICAL.includes(r.id) && r.status === 'fail').map((r) => r.id);
