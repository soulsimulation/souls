// observer/evidence.mjs — one evidence pack per owner request (DESIGN §4.2), from what the new engine publishes while
// the request is open: the Soul's body in the public stream (where it is, its posture) and the owner's message in the
// directory's mailbox (open, then closed done or failed with an outcome). Writes <runDir>/evidence/<requestId>.json.
// The world's receipts for the request are not copied here: the seat's command log (seats/<id>/turns.jsonl) holds each
// act's receipt as the world answered it, keyed by the message, and the review reads them there (review/oracles.mjs).
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { now } from '../lib/clock.mjs';

const iso = (ms) => (Number.isFinite(ms) ? new Date(ms).toISOString() : null);
const xz = (p) => (!p ? null : Array.isArray(p) ? [p[0], p.at(-1)] : [p.x, p.z]);
const bodyKey = (s) => { if (!s) return null; const p = xz(s.pos); return JSON.stringify([s.place, s.posture, p ? [Math.round(p[0] * 10), Math.round(p[1] * 10)] : null]); };

/** openRequest({runDir, seat, soulId, requestId, messageId, text, channel, sentAt, budgetSec?}) → RequestEvidence
 *  sentAt: epoch ms or ISO. messageId: the mailbox message the owner's text went in as (card channel). */
export function openRequest({ runDir, seat, soulId = null, requestId, messageId = null, text, channel = 'card', sentAt = Date.now(), budgetSec = null }) {
  const sentMs = typeof sentAt === 'number' ? sentAt : Date.parse(sentAt);
  const ev = { requestId, seat, soulId, messageId, text, channel, sentAt: iso(sentMs), budgetSec, queuedSec: null, budgetStartAt: null,
    mailbox: [], resultAt: null, resultState: null, resultText: null, cutoffAt: null, cutoffReason: null, samples: [], shots: [], chatTurns: [],
    firstBodyChangeAt: null, firstBodyChangeMono: null, serverErrors: 0, cost: {} };
  let baseKey = null, closed = false;
  const mine = (m) => m && (messageId ? m.id === messageId : m.id === requestId);
  /** recordCard(message, observedAt): the mailbox's record of this request's message ({id, state, outcome}); each change
   *  of state or outcome is kept, and a closed one (done, failed) is the request's result. */
  const recordCard = (m, observedAt) => {
    if (closed || !mine(m)) return;
    const row = { state: m.state ?? null, outcome: m.outcome ?? null, at: observedAt };
    const last = ev.mailbox.at(-1);
    if (!last || last.state !== row.state || last.outcome !== row.outcome) ev.mailbox.push(row);
    if ((row.state === 'done' || row.state === 'failed') && !ev.resultAt) { ev.resultAt = row.at; ev.resultState = row.state; ev.resultText = row.outcome; }
  };
  const api = {
    evidence: ev,
    recordCard,
    /** sample({snap, shot}) — on each sampler tick: the Soul as the public stream shows it ({t, place, placePath, posture,
     *  pos}), and the camera's shot when one ran. */
    sample({ snap = null, shot = null } = {}) {
      if (closed) return;
      if (shot) ev.shots.push(typeof shot === 'string' ? shot : shot.path);
      if (!snap) return;
      if (!snap.t) snap = { t: now().t, ...snap };
      ev.samples.push(snap);
      const k = bodyKey(snap);
      if (baseKey == null) baseKey = k; else if (!ev.firstBodyChangeAt && k !== baseKey) { ev.firstBodyChangeAt = snap.t; ev.firstBodyChangeMono = snap.mono; }
    },
    addChatTurn(id) { if (id != null && !ev.chatTurns.includes(id)) ev.chatTurns.push(id); },
    /** A chat message waits for the seat's running turn: queuedSec = sentAt → start of the turn that carried it. */
    setQueue({ queuedSec = null, budgetStartAt = null } = {}) { ev.queuedSec = queuedSec; ev.budgetStartAt = budgetStartAt; },
    addServerErrors(n) { ev.serverErrors += n | 0; },
    setCost(cost) { ev.cost = { ...ev.cost, ...cost }; },
    /** close({cutoffReason, cutoffAt?}) → the written pack (with `file`). */
    close({ cutoffReason = 'closed', cutoffAt = null } = {}) {
      closed = true;
      ev.cutoffAt = cutoffAt ?? now().t; ev.cutoffReason = cutoffReason;
      const file = join(runDir, 'evidence', `${requestId}.json`);
      mkdirSync(join(runDir, 'evidence'), { recursive: true });
      writeFileSync(file, JSON.stringify(ev, null, 1) + '\n');
      return { ...ev, file };
    },
  };
  return api;
}
