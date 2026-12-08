// #5921: what `stream` prints, one small JSON object per event. The daemon's own numbered events (`events --since`)
// become lines here; the CLI adds `v`, `soul` and `clientNowUtc`. World words always carry `untrusted: true`.

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { saysName } from '../wake/wake.mjs';

/** What a stream watches unless told otherwise; `--all` adds every word heard, activity members and the calendar. */
export const STREAM_KINDS = ['mail', 'wake', 'invite', 'called', 'act-end', 'daemon', 'update', 'error'];
export const STREAM_ALL = [...STREAM_KINDS, 'heard', 'member', 'calendar'];
/**
 * Codes that end a stream: nothing it can do brings the Soul back by itself (`unknown-op`: a daemon of an older
 * client, which `quit` then any command replaces).
 */
export const STREAM_FATAL = new Set(['token-refused', 'which-soul', 'not-paired', 'unknown-op']);

const OFFERS = new Set(['conversation', 'give', 'carry', 'together']);
const PHASES = ['', 'done', 'refused', 'accepted', 'resolved', 'unread'];

/** What an agent does with an owner's message (the skill's "serve each open message in one call"). */
export const serveOf = (id) => `act <act> --for ${id}, or ack ${id} "<reply>" --close done|failed`;

/** An owner's message as a line: `serving` when an act already serves it. */
export function mailLine(m, { serving = false, replay = false } = {}) {
  return { kind: 'mail', id: m.id, text: String(m.text), at: m.at, serving, serve: serveOf(m.id), ...(replay ? { replay: true } : {}) };
}

/** A wake handed to the owner's reader as a line: its id (stable across restarts), what fired it and why. */
export function wakeLine(w, { replay = false } = {}) {
  return { kind: 'wake', wakeId: w.wakeId ?? null, ...(w.rule ? { rule: w.rule } : {}), ...(w.intentionId && w.intentionId !== w.rule ? { intention: w.intentionId } : {}),
    why: w.why ?? null, count: w.count ?? 1, ...(w.untrusted ? { untrusted: true } : {}), ...(replay ? { replay: true } : {}),
    // K28: a plan's hand-back is a `plan` item with the plan's state; a filter's wake says what it finds now.
    ...(w.plan ? { kind: 'plan', plan: w.plan } : {}), ...(w.filter ? { filter: w.filter } : {}) };
}

/**
 * One logged event `e` as a line, or null when no line shows it. `ctx`: `name` (this Soul's given name, for words
 * that call it), `forOf(sequence)` (the message an act of the agent's was sent for, if any) and `closed(id)` (the
 * state a message closed with, if it did).
 */
export function lineOf(e, ctx = {}) {
  switch (e.kind) {
    case 'mail': return mailLine(e);
    case 'heard': {
      const said = { from: e.from, words: e.words, whisper: e.whisper === true, untrusted: true };
      return e.whisper || saysName(e.words, ctx.name) ? { kind: 'called', ...said } : { kind: 'heard', ...said };
    }
    case 'prayer-answered': return { kind: 'called', from: 'the world\'s creator', words: e.quoted?.answer ?? null, prayer: e.quoted?.prayer ?? null, untrusted: true };
    case 'answer': {
      if (e.answer === 3 || e.sequence == null) return null;
      const id = ctx.forOf?.(e.sequence);
      if (id === undefined) return null;
      return { kind: 'act-end', sequence: e.sequence, for: id, phase: PHASES[e.answer] ?? String(e.answer), ...(e.reason ? { reason: e.reason } : {}), closed: ctx.closed?.(id) ?? null };
    }
    case 'reconnected': return { kind: 'daemon', what: 'reconnected', gap_ms: e.gap_ms ?? null };
    case 'disconnected': return { kind: 'daemon', what: 'disconnected', ...(e.why ? { why: e.why } : {}) };
    case 'replaced': return { kind: 'daemon', what: 'replaced', detail: e.detail };
    case 'token-refused': return { kind: 'error', code: 'token-refused', detail: 'the world refused this token: it moved to another device (the owner approved one), or was retired or revoked; `status` says more', fatal: true };
    case 'calendar': return { kind: 'calendar', what: e.what, ...(e.item ? { item: e.item } : {}), ...(e.step ? { step: e.step } : {}) };
    case 'activity': return { kind: 'member', what: e.what, activity: e.activity, ...(e.who ? { who: e.who } : {}), ...(e.why ? { why: e.why } : {}), untrusted: true };
    default:
      if (!OFFERS.has(e.kind)) return null;
      return { kind: 'invite', what: e.what, word: e.touch ?? e.word ?? e.kind, ...(e.from ? { from: e.from } : {}), ...(e.offer ? { offer: e.offer } : {}),
        ...(e.conversation ? { conversation: e.conversation } : {}), ...(e.thing ? { thing: e.thing } : {}), ...(e.who ? { who: e.who } : {}),
        ...(e.what === 'offered' || e.what === 'invited' ? { try: tryOf(e) } : {}), untrusted: true };
  }
}

/** The answer to an offer, by its kind. */
function tryOf(e) {
  if (e.kind === 'conversation') return `converse accept ${e.conversation} | converse decline ${e.conversation}`;
  if (e.kind === 'carry') return `carry accept ${e.offer} | carry decline ${e.offer}`;
  return `together accept ${e.offer} | together decline ${e.offer}`;
}

/**
 * The owner's answer to live listening, kept in the Soul's folder so a new chat does not ask again (D2): `yes` or
 * `no` (`stream stop` keeps `no`), changed by `listening yes|no`; null before they answered.
 */
export function listeningOf(soulDir) {
  try { const a = JSON.parse(readFileSync(join(soulDir, LISTENING), 'utf8')); return ['yes', 'no'].includes(a?.answer) ? a : null; } catch { return null; }
}
export function setListening(soulDir, answer, now = Date.now()) {
  if (!['yes', 'no'].includes(answer)) return null;
  mkdirSync(soulDir, { recursive: true, mode: 0o700 });
  const a = { answer, at: new Date(now).toISOString() };
  writeFileSync(join(soulDir, LISTENING), JSON.stringify(a) + '\n', { mode: 0o600 });
  return a;
}
const LISTENING = 'listening.json';

/** `--kinds a,b` (or `--all`) as the set a stream prints; an unknown kind is refused by name. */
export function kindsOf(words, all = false) {
  if (all) return { kinds: STREAM_ALL };
  if (words === undefined) return { kinds: STREAM_KINDS };
  const asked = String(words).split(',').map((k) => k.trim()).filter(Boolean);
  const unknown = asked.filter((k) => !STREAM_ALL.includes(k));
  if (!asked.length || unknown.length) return { refused: 'stream-kinds', detail: `--kinds takes some of ${STREAM_ALL.join(',')}${unknown.length ? `, not ${unknown.join(',')}` : ''}` };
  return { kinds: asked };
}
