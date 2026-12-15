// G4 (Gene 2026-10-20): one God modal under the God button (G5: one view, no tabs). The button lives in Shell's top bar, the modal in LiveWorld
// (GodPanel owns flags and the entity layer), so a tiny store joins them: whether the modal is open, which section, and
// the owner's agent inbox (presence for the button's border, the ticket log for the modal), polled every 2 s while the modal
// is open and every 6 s while it is closed. Visitors never poll the inbox.
import { useSyncExternalStore } from 'react';
import { whenVisible } from '../poll-pace.ts';
import { apiPath } from '../world-path.ts';
import { userAuthHeaders } from '../auth-session.ts';
import { v2Creator } from './god-api.ts';

/** G5: one view ('agent'); 'forsake' is the danger zone that takes the modal over (hand the world on, or archive it). */
export type Section = 'agent' | 'forsake';
export type Outcome = 'done' | 'failed' | 'withdrawn';
export type Presence = 'listening' | 'working' | 'recent' | 'away';
export type TicketFocus = { x: number; y: number; z: number; span: number; label?: string; count: number };
export type Ticket = { id: string; text: string; state: 'sent' | 'delivered' | 'acknowledged'; sentAt: number; deliveredAt?: number; acknowledgedAt?: number; reply?: string; outcome?: Outcome; focus?: TicketFocus; touched?: number };
export type GodInbox = { /** G1: the creator's mailbox on a v2 world (no presence is known there). */ v2?: true; connected: boolean; /** #7517: the gateway has not said yet whether the agent is connected. */ unknown?: true; /** #8060: told by the session exchange, before the creator's box has spoken: the time this word stands until. */ early?: number; presence?: Presence; lastSeenAt: number | null; listenedAt?: number | null; listenerExpiresAt?: number | null; workingUntil?: number | null; latest: Ticket | null; queued?: number; log?: Ticket[] };

type State = { open: boolean; section: Section; inbox: GodInbox | null; inboxError: boolean };
let state: State = { open: false, section: 'agent', inbox: null, inboxError: false };
const subs = new Set<() => void>();
const set = (patch: Partial<State>) => { state = { ...state, ...patch }; for (const f of [...subs]) f(); };
const subscribe = (f: () => void) => { subs.add(f); return () => { subs.delete(f); }; };
const SERVER: State = { open: false, section: 'agent', inbox: null, inboxError: false };
export function useGod(): State { return useSyncExternalStore(subscribe, () => state, () => SERVER); }
export const godState = () => state;

export function openGod(section?: Section) { set({ open: true, ...(section ? { section } : {}) }); void pollNow(); }
export function closeGod() { set({ open: false, section: 'agent' }); }
export function toggleGod() { if (state.open) closeGod(); else openGod(); }
export function showSection(section: Section) { set({ section }); }

/** Ticket status words, as the owner reads them. */
export function ticketStatus(t: Ticket): { key: 'pending' | 'progress' | Outcome; word: string } {
  if (t.state === 'acknowledged') return t.outcome === 'failed' ? { key: 'failed', word: 'Failed' } : t.outcome === 'withdrawn' ? { key: 'withdrawn', word: 'Withdrawn' } : { key: 'done', word: 'Done' };
  return t.state === 'delivered' ? { key: 'progress', word: 'In progress' } : { key: 'pending', word: 'Pending' };
}
export const presenceWord = (p: Presence | undefined, connected: boolean) => p === 'working' && connected ? 'Agent working on a command' : p === 'listening' && connected ? 'Agent listening' : 'Agent not currently listening';

/** Expire server-issued availability even if an owner poll fails. Pairing/general activity is not a listener. */
function freshInbox(inbox: GodInbox, now = Date.now()): GodInbox {
  // #8060: the exchange's word lapses here, so it does whether the box's reads fail, hang or never come: not known again
  if (inbox.v2) { if (!inbox.early || now < inbox.early) return inbox; const { early: _, ...rest } = inbox; return { ...rest, connected: false, presence: 'away', unknown: true }; }
  const working = (inbox.workingUntil ?? 0) > now;
  const listening = (inbox.listenerExpiresAt ?? 0) > now;
  const presence: Presence = listening && inbox.presence === 'listening' ? 'listening' : working ? 'working' : listening ? 'listening' : 'away';
  return inbox.presence === presence && inbox.connected === (presence !== 'away') ? inbox : { ...inbox, presence, connected: presence !== 'away' };
}

async function call(path: string, body?: unknown): Promise<GodInbox> {
  // G1 (0.133): on a v2 world the command box is the creator's mailbox; its agent's `listen` prints each command
  const c = v2Creator();
  if (c) { if (path.endsWith('/withdraw')) throw new Error('A command sent to the mailbox cannot be withdrawn.'); return (await c).inbox((body as { text?: string } | undefined)?.text); }
  const r = await fetch(apiPath(path), { method: body === undefined ? 'GET' : 'POST', headers: { ...(await userAuthHeaders()), 'content-type': 'application/json' }, cache: 'no-store', ...(body === undefined ? {} : { body: JSON.stringify(body) }) });
  const d = await r.json().catch(() => ({}));
  if (!r.ok || !d.inbox) throw new Error(d.message ?? d.error?.message ?? (r.status === 429 ? 'Too many commands are waiting. Withdraw some, or let your agent catch up.' : 'That did not reach the world. Try again.'));
  return freshInbox(d.inbox as GodInbox);
}

// --- polling: only while an owner page has asked for it (GodButton mounts it for the owner) ---
let availabilityTimer: ReturnType<typeof setInterval> | undefined;
let watchers = 0, timer: ReturnType<typeof setTimeout> | undefined, generation = 0, unwatchBox: (() => void) | null = null;
/** The read under way, or null. #8060: dropped when the watching stops, so one that hangs never holds up the next watcher's. */
let inflight: object | null = null;
async function pollNow() {
  if (!watchers || inflight) return;
  const me = inflight = {}, gen = generation; clearTimeout(timer);
  try { const inbox = await call('/v1/god/inbox'); if (gen === generation) set({ inbox, inboxError: false }); }
  catch { if (gen === generation) set({ inboxError: true }); }
  finally { if (inflight === me) { inflight = null; timer = setTimeout(() => whenVisible(() => void pollNow()), state.inbox?.unknown ? (state.inboxError ? 2000 : 250) : state.open ? 2000 : 12000); } }   // PERF-EDEN: 12 s with the panel closed (was 6), never while hidden; #7517: a quarter second while the gateway's word on the agent is still to come (a local read); #8060: 2 s while the read fails
}
/** Start polling the owner's inbox; the returned function stops this watcher. */
export function watchInbox() {
  watchers++; if (watchers === 1) {
    void pollNow();
    availabilityTimer = setInterval(() => { if (state.inbox) { const inbox = freshInbox(state.inbox); if (inbox !== state.inbox) set({ inbox }); } }, 1000);
    // #7516: on a v2 world the creator's mailbox says when the gateway's word on the agent comes, so the panel reads it
    // then (as the Soul card does), not at the next quarter-second poll
    const c = v2Creator(), gen = generation;
    if (c) void c.then((v) => { if (watchers && gen === generation) unwatchBox = v.watch(() => { if (!state.inbox || state.inbox.unknown || state.inbox.early) void pollNow(); }); }).catch(() => {});
  }
  return () => { watchers = Math.max(0, watchers - 1); if (!watchers) { inflight = null; clearTimeout(timer); clearInterval(availabilityTimer); unwatchBox?.(); unwatchBox = null; generation++; set({ inbox: null, inboxError: false }); } };
}
/** Send a command; the answer is the new log. */
export async function sendCommand(text: string) { generation++; const inbox = await call('/v1/god/inbox', { text }); set({ inbox, inboxError: false }); return inbox; }
export async function withdrawCommand(id: string) { generation++; const inbox = await call(`/v1/god/inbox/${encodeURIComponent(id)}/withdraw`, {}); set({ inbox, inboxError: false }); return inbox; }
