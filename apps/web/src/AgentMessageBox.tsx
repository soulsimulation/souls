import {useCallback, useEffect, useRef, useState} from 'react';
import {useDraft, writeDraft} from './input-draft.ts';
import type {Api} from './useSouls.ts';
import {windowCode} from './god-ui/join-api.ts';
import {clockAt,reportAgentPresence,withLink} from './agent-presence.ts';
import {readLink} from './soul-state.ts';
import {pollInbox} from './inbox-poll.ts';
import {v2OwnerMailbox,watchV2OwnerMailbox} from './v2-engine/owner-mailbox.ts';
import {ASK_SENDS,asksClosed,asksSent,closeAsks,countAskSend} from './soul-asks.ts';
import './AgentMessageBox.css';

export type AgentInbox = {
  connected: boolean;
  lastSeenAt: number | null;
  /** A Soul's box: when its agent last had a listen open (null = never). */
  listenedAt?: number | null;
  /** `readAt` (a v2 world's mailbox): when its agent read it; "Thinking…" lasts only `THINKING_MS` after, while connected. */
  latest: {id: string; text: string; state: 'sent' | 'delivered' | 'acknowledged'; sentAt?: number; readAt?: number; reply?: string | null; result?: string | null; outcome?: 'done' | 'failed' | 'withdrawn'; progress?: string | null} | null;
  /** Messages waiting for the agent (the shown one included), and whether a listener is waiting right now. */
  queued?: number;
  presence?: 'listening' | 'working' | 'recent' | 'away';
  /** LINK (COMMON-LINK §2): the owner's one state, read by `readLink`. */
  link?: unknown;
  /** LINK: the agent's public `now` line, also on the owner view. */
  now?: unknown;
  /** #1313: the owner view's act under way for the newest message, or thinking (read by `readDoing`). */
  doing?: unknown;
  /** #1330: the world or the page's connection to it is down (a v2 world's box socket): nothing can be sent now. */
  unavailable?: boolean;
  /** First-day 27 Nov: how long a message is kept for an agent that is not reading (a v2 world's mailbox), if it lapses. */
  waitsMs?: number;
};
/** #1330: the box's one line while the world is unavailable; what is typed stays in the box. */
export const UNAVAILABLE_LINE = 'The world is unavailable right now, so this can\'t be sent. Your message stays here; send it when the world is back.';
export type Doing = {phase: 'thinking'} | {phase: 'running' | 'done' | 'failed' | 'refused' | 'cut' | 'paused'; text: string; reason?: string; step?: {n: number; of: number}};
const PHASES = ['running', 'done', 'failed', 'refused', 'cut', 'paused'] as const;
const PHASE_WORD: Record<(typeof PHASES)[number], string> = {running: 'running', done: 'done', failed: 'failed', refused: 'refused', cut: 'cut short', paused: 'paused'};
/** #1313: the server's `doing`, checked field by field (anything else reads as nothing: the card never guesses). */
export function readDoing(x: unknown): Doing | null {
  if (!x || typeof x !== 'object') return null;
  const d = x as Record<string, unknown>;
  if (d.phase === 'thinking') return {phase: 'thinking'};
  if (!PHASES.includes(d.phase as never) || typeof d.text !== 'string' || !d.text.trim()) return null;
  const st = d.step as {n?: unknown; of?: unknown} | undefined;
  const step = st && Number.isInteger(st.n) && Number.isInteger(st.of) && (st.n as number) >= 1 && (st.n as number) <= (st.of as number) ? {n: st.n as number, of: st.of as number} : undefined;
  return {phase: d.phase as (typeof PHASES)[number], text: d.text.slice(0, 160), ...(typeof d.reason === 'string' && d.reason ? {reason: d.reason.slice(0, 200)} : {}), ...(step ? {step} : {})};
}
/** The act line: "step 2 of 3 · walk to cottage · running", "sit down · refused: no room there". */
export function doingLine(d: Exclude<Doing, {phase: 'thinking'}>) {
  return [d.step ? `step ${d.step.n} of ${d.step.of}` : '', d.text, `${PHASE_WORD[d.phase]}${d.reason && (d.phase === 'failed' || d.phase === 'refused') ? `: ${d.reason}` : ''}`].filter(Boolean).join(' · ');
}
/** A message still unread after this long says so, with its age. */
export const NOT_PICKED_UP_MS = 10_000;
const ago = (ms: number) => ms < 60_000 ? `${Math.max(0, Math.round(ms / 1000))} s` : ms < 3_600_000 ? `${Math.round(ms / 60_000)} min` : `${Math.round(ms / 3_600_000)} h`;
/** MSG: what the owner can rely on: a listener waiting now, an agent seen recently (handling messages), or away. */
export function presenceLine(inbox: AgentInbox, now: number) {
  const p = inbox.presence ?? (inbox.connected ? 'recent' : 'away');
  if (p === 'listening') return {away: false, text: 'Your agent is listening now'};
  if (p === 'away') return {away: true, text: 'Your agent is away — messages will wait'};
  return {away: false, text: `Your agent was seen recently${inbox.lastSeenAt ? ` (${ago(now - inbox.lastSeenAt)} ago)` : ''}`};
}
export function receiptState(latest: NonNullable<AgentInbox['latest']>, queued: number, now: number) {
  const age = latest.sentAt === undefined ? 0 : now - latest.sentAt;
  const base = latest.state === 'sent' ? age > NOT_PICKED_UP_MS ? `Not picked up yet (${ago(age)})` : 'Sent'
    : latest.state === 'delivered' ? 'Picked up' : latest.outcome === 'failed' ? 'Could not do it' : latest.result ? 'Done' : latest.progress ? 'Under way' : 'Acknowledged';
  return queued > 1 ? `${base} · ${queued} waiting` : base;
}
/** #3378: how long the newest message waits unanswered before the box suggests nudging the agent. */
export const CHECK_MESSAGES_MS = 10_000;
/** #3378: the one thing that usually helps when an agent is not reading its messages, or null once it is on this one
 * (picked up, thinking, acknowledged or under way). Gene, 19 Nov: whatever presence reads, since a listen can be open (or
 * inside its 60 s grace) while the agent never reads it. */
export function checkMessagesHint(inbox: AgentInbox | null, name: string | undefined, now: number): string | null {
  const latest = inbox?.latest;
  if (!inbox || !latest || !name || latest.state !== 'sent' || latest.sentAt === undefined) return null;
  if (inbox.doing) return null;
  return now - latest.sentAt > CHECK_MESSAGES_MS ? `If this is taking long, try telling ${name}'s agent "check your messages".` : null;
}
/** First-day 27 Nov: a Soul's newest message its agent has not read, while the agent is not connected or connected but
 *  not listening (asleep): the plain truth and how long the message waits for it. Null while the agent listens, or
 *  nothing is known: the card never claims what it was not told. */
export function notReadingLine(inbox: AgentInbox | null, now: number): string | null {
  const latest = inbox?.latest, link = readLink(inbox?.link);
  if (!inbox || !latest || latest.state !== 'sent' || !link) return null;
  const why = link.state !== 'connected' ? 'Your agent isn\'t connected.' : link.reason === 'asleep' ? 'Your agent is connected but not listening now (asleep).' : null;
  const until = inbox.waitsMs && latest.sentAt !== undefined ? latest.sentAt + inbox.waitsMs : null;
  // listening, and the directory let it lapse unread all the same
  if (!why) return until !== null && until <= now ? `Your message waited until ${clockAt(until, now)} and was not read: send it again.` : null;
  if (until === null) return `${why} Your message waits until it is back.`;
  return until > now ? `${why} Your message waits for it until ${clockAt(until, now)}.` : `${why} Your message waited until ${clockAt(until, now)} and was not read: send it again when your agent is back.`;
}
/** First-day 27 Nov: how long after its agent read a message the card says "Thinking…" with no answer; then it says
 *  when it was read and that no answer came (an agent's turn can end, or it can go, without answering). */
export const THINKING_MS = 3 * 60_000;
/** A read message with no answer once "Thinking…" no longer holds: when it was read, or that it lapsed unanswered. */
export function readNoAnswer(inbox: AgentInbox | null, now: number): string | null {
  const latest = inbox?.latest, readAt = latest?.readAt;
  if (!inbox || !latest || latest.state !== 'delivered' || readAt === undefined || readDoing(inbox.doing)?.phase !== 'thinking') return null;
  const until = inbox.waitsMs && latest.sentAt !== undefined ? latest.sentAt + inbox.waitsMs : null;
  if (until !== null && now >= until) return `Expired ${clockAt(until, now)}, not answered`;
  const here = readLink(inbox.link)?.state === 'connected';
  return here && now - readAt < THINKING_MS ? null : `Read ${clockAt(readAt, now)}, no answer yet`;
}
type Transport = (text?: string) => Promise<AgentInbox>;

/** A single private note and receipt, deliberately without a conversation history. */
export function AgentMessageBox({request, prompt, kind}: {request: Transport; prompt: string; kind: 'god' | 'soul'}) {
  const [inbox, setInbox] = useState<AgentInbox | null>(null);
  const [text, setText] = useState(''), [sending, setSending] = useState(false), [error, setError] = useState('');
  const [copied, setCopied] = useState(false);
  const mounted = useRef(false), revision = useRef(0);
  useEffect(() => {
    mounted.current = true;
    const stop = pollInbox(() => request(), setInbox, () => revision.current);
    return () => {stop(); mounted.current = false;};
  }, [request]);
  useEffect(() => {if (!copied) return; const t = setTimeout(() => setCopied(false), 2000); return () => clearTimeout(t);}, [copied]);
  const send = async (event: React.FormEvent) => {
    event.preventDefault();
    if (sending || !text.trim()) return;
    setSending(true); setError(''); revision.current++;
    try {const result = await request(text.trim()); if (mounted.current) {setInbox(result); setText('');}}
    catch (e) {if (mounted.current) setError(e instanceof Error ? e.message : 'Message could not be sent. Try again.');}
    finally {revision.current++; if (mounted.current) setSending(false);}
  };
  return <AgentMessageBoxView kind={kind} inbox={inbox} prompt={prompt} text={text} sending={sending} error={error} copied={copied}
    onText={setText} onSend={send} onCopy={async () => {
      try {await navigator.clipboard.writeText(prompt); if (mounted.current) setCopied(true);}
      catch {if (mounted.current) setError('Copy unavailable. Select the start prompt to copy it.');}
    }}/>;
}

export function AgentMessageBoxView({kind, name, inbox, prompt = '', text, sending = false, error = '', copied = false, now = Date.now(), onText, onSend, onCopy, asks, onAsk, onAsksClose}: {
  /** LINK: a Soul's box is only the form and the receipt; the card's status line says whether its agent is listening. */
  kind: 'god' | 'soul'; name?: string; inbox: AgentInbox | null; prompt?: string; text: string; sending?: boolean; error?: string; copied?: boolean; now?: number;
  onText(text: string): void; onSend(event: React.FormEvent): void; onCopy?(): void;
  /** #6518: things to ask, shown under the form as buttons; a tap sends that text as if typed. Empty or absent: none. */
  asks?: readonly string[]; onAsk?(text: string): void; onAsksClose?(): void;
}) {
  const latest = inbox?.latest;
  const soul = kind === 'soul';
  const presence = !soul && inbox ? presenceLine(inbox, now) : null;
  // the owner's newest message; `queued` counts what still waits (the agent works oldest first)
  const doing = soul && latest ? readDoing(inbox?.doing) : null;
  // #1313: picked up and not yet answered or acted on, with the agent here: it is working on it
  // first-day 27 Nov: on a v2 world only while connected and for a while after the read, then when it was read
  const noAnswer = soul ? readNoAnswer(inbox, now) : null;
  const thinking = doing?.phase === 'thinking' && latest?.state === 'delivered' && !noAnswer;
  const act = doing && doing.phase !== 'thinking' ? doing : null;
  const down = soul && inbox?.unavailable === true;
  const notReading = soul && !down ? notReadingLine(inbox, now) : null;
  const notLink = readLink(inbox?.link);
  const notReadingWhy = notLink?.state !== 'connected' ? 'disconnected' : notLink.reason === 'asleep' ? 'asleep' : 'expired';
  const state = latest ? noAnswer ? receiptState(latest, inbox?.queued ?? 0, now).replace(/^Picked up/, noAnswer)
    : thinking ? receiptState(latest, inbox?.queued ?? 0, now).replace(/^Picked up/, 'Thinking…')
    : notReading ? receiptState(latest, inbox?.queued ?? 0, now).replace(/^(Sent|Not picked up yet \([^)]*\))/, notReadingWhy === 'expired' ? 'Expired' : 'Waiting') : receiptState(latest, inbox?.queued ?? 0, now) : '';
  // D3c: until the result, the world's progress line (an act served an earlier step: "now: …; not resting yet")
  const answers = latest ? [latest.reply, latest.result ?? latest.progress].filter((x): x is string => !!x) : [];
  const receipt = latest ? [state, latest.text, ...answers].join(' · ') : '';
  const hint = soul && !down ? checkMessagesHint(inbox, name, now) : null;
  return <div className="agent-message" data-agent-message={kind} data-unavailable={down ? '1' : undefined}>
    {!soul && <div className="agent-message-presence" data-agent-presence={inbox?.presence ?? (inbox ? inbox.connected ? 'recent' : 'away' : 'unknown')}>
      <span>{presence ? presence.text : 'Agent status unavailable'}</span>
      {presence?.away && onCopy && <button type="button" onClick={onCopy} title={prompt}>{copied ? 'Copied' : 'Copy start prompt'}</button>}
    </div>}
    <form className="agent-message-form" onSubmit={onSend}>
      <input aria-label="Message your agent" placeholder="Message your agent…" value={text} onChange={e => onText(e.target.value)} maxLength={1000} disabled={sending} autoComplete="off"/>
      <button type="submit" disabled={sending || down || !text.trim()}>{sending ? 'Sending…' : 'Send'}</button>
    </form>
    {asks && asks.length > 0 && onAsk && <div className="agent-message-asks" role="group" aria-label="Things to ask" data-soul-asks="1">
      {asks.map(a => <button type="button" key={a} className="agent-message-ask" data-ask="1" onClick={() => onAsk(a)}>{a}</button>)}
      {onAsksClose && <button type="button" className="agent-message-asks-close" aria-label="Hide these suggestions" title="Hide these suggestions" onClick={onAsksClose}>×</button>}
    </div>}
    {down && <p className="agent-message-unavailable" role="status" data-world-unavailable="1">{UNAVAILABLE_LINE}</p>}
    {latest && <p className="agent-message-receipt" role="status" title={receipt} data-message-state={latest.state} data-thinking={thinking ? '1' : undefined}>
      <span className="agent-message-state">{state}</span><span aria-hidden="true"> · </span><span className="agent-message-text">{latest.text}</span>
      {answers.map((a, i) => <span key={i} className="agent-message-answer"><span aria-hidden="true"> · </span><span className="agent-message-reply">{a}</span></span>)}
    </p>}
    {notReading && <p className="agent-message-hint" role="status" data-not-reading={notReadingWhy}>{notReading}</p>}
    {hint && <p className="agent-message-hint" data-check-messages="1">{hint}</p>}
    {act && <p className="agent-message-act" data-act-phase={act.phase} title={doingLine(act)}><i aria-hidden="true"/><span>{doingLine(act)}</span></p>}
    {error && <p className="agent-message-error" role="alert">{error}</p>}
    {!soul && error.startsWith('Copy unavailable') && <input className="agent-message-prompt" aria-label="Agent start prompt" value={prompt} readOnly onFocus={e => e.target.select()}/>}
  </div>;
}

/** Lane PAIR-INWINDOW (Gene's review 2026-10-22 #1): the card's start prompt names the exact pair-soul command with this
 * window's code, like the New Soul prompt, so a fresh folder's request comes up in this window instead of only a link. */
export function soulStartPrompt(base: string, soulId: string, name: string | undefined, code: string | null) {
  const pair = `node eden.mjs pair ${JSON.stringify(soulId)}${code ? ` --for ${code}` : ''}`;
  // PROMPT-SHORT (Gene 2026-10-23 #16): two lines; the listen mechanics live in the skill (lane LISTEN-LEAK)
  return `Read ${base}/skill.md and resume my existing Soul ${name ? `${JSON.stringify(name)} (ID ${JSON.stringify(soulId)})` : JSON.stringify(soulId)} in this folder. Do not create another Soul.\n`
    + `If this folder is not paired with it yet, run ${pair}${code ? ' (the request comes up in my open Sim window)' : ' (I approve it in my open Sim window or at the approval link)'}; then start listening as the skill says.`;
}
let codeOnce: Promise<string | null> | null = null;
/** One window-code request per page (the server reuses a code while it has over an hour left); a failure is retried next mount. */
export function useWindowCode() {
  const [code, setCode] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    codeOnce ??= windowCode().then(c => { if (!c) codeOnce = null; return c; }, () => (codeOnce = null));
    void codeOnce.then(c => { if (live && c) setCode(c); });
    return () => { live = false; };
  }, []);
  return code;
}
/** The owner card's inbox: read every 2 s while the page is shown (this also feeds the page's presence and link record), and send one message. */
export function useSoulInbox(api: Api, soulId: string) {
  const request = useCallback<Transport>(async text => {
    // #4178: on a world the new engine runs, the gateway mailbox; its `link` says whether the Soul's agent is connected
    const v2 = v2OwnerMailbox(soulId);
    if (v2) {
      const inbox = await (text === undefined ? v2.read() : v2.send(text));
      if (inbox.link) reportAgentPresence(soulId, inbox);
      return inbox;
    }
    let r;
    try {r = await api(`/v1/edge/owner/${encodeURIComponent(soulId)}/inbox`, text === undefined ? undefined : {text});}
    catch (e) {if (text === undefined) reportAgentPresence(soulId, null); throw e;}
    if (r.status !== 200 || !r.data?.inbox) {
      if (text === undefined) reportAgentPresence(soulId, null);
      throw new Error(r.data?.message ?? r.data?.error?.message ?? 'Message could not be sent. Try again.');
    }
    const inbox = withLink<AgentInbox>(r.data);
    reportAgentPresence(soulId, inbox);
    return inbox;
  }, [api, soulId]);
  const [inbox, setInbox] = useState<AgentInbox | null>(null);
  const revision = useRef(0);
  useEffect(() => {
    setInbox(null);
    const stop = pollInbox(() => request(), setInbox, () => revision.current);
    // first day (28 Nov): a v2 box's change (its agent connected) is read at once, not at the next poll
    const stopWatch = v2OwnerMailbox(soulId) ? watchV2OwnerMailbox(soulId, () => {
      const at = revision.current;
      void request().then(v => {if (at === revision.current) setInbox(v);}, () => {});
    }) : null;
    return () => {stop(); stopWatch?.();};
  }, [request, soulId]);
  const send = useCallback(async (text: string) => {
    revision.current++;
    try {const result = await request(text); setInbox(result); return result;}
    finally {revision.current++;}
  }, [request]);
  return {inbox, send};
}
/** The Connected card's box: the form and the latest receipt; under an empty form, `asks` (#6518) until three sends or "×". */
export function SoulMessageBox({name, inbox, send, draftKey, asks = []}: {name?: string; inbox: AgentInbox | null; send(text: string): Promise<unknown>; draftKey: string; asks?: readonly string[]}) {
  const [text, setText] = useDraft(draftKey), [sending, setSending] = useState(false), [error, setError] = useState('');
  const [sends, setSends] = useState(() => asksSent(draftKey)), [closed, setClosed] = useState(() => asksClosed(draftKey));
  const mounted = useRef(true);
  useEffect(() => {mounted.current = true; return () => {mounted.current = false;};}, []);
  // #1330: the outage's line says why it can't send; an earlier error is from before it
  useEffect(() => {if (inbox?.unavailable) setError('');}, [inbox?.unavailable]);
  const deliver = async (message: string) => {
    if (sending || inbox?.unavailable || !message.trim()) return;
    setSending(true); setError('');
    try {await send(message.trim()); writeDraft(draftKey, ''); const n = countAskSend(draftKey); if (mounted.current) {setText(''); setSends(n);}}
    catch (e) {if (mounted.current) setError(e instanceof Error ? e.message : 'Message could not be sent. Try again.');}
    finally {if (mounted.current) setSending(false);}
  };
  const onSend = (event: React.FormEvent) => {event.preventDefault(); return deliver(text);};
  const shown = !closed && sends < ASK_SENDS && !sending && !inbox?.unavailable && !text.trim() ? asks : [];
  return <AgentMessageBoxView kind="soul" name={name} inbox={inbox} text={text} sending={sending} error={error} onText={setText} onSend={onSend}
    asks={shown} onAsk={message => void deliver(message)} onAsksClose={() => {closeAsks(draftKey); setClosed(true);}}/>;
}
