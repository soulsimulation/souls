// G4 (Gene 2026-10-20): the God modal, as large as Explore. G5 (Gene 2026-10-20b): "God Mode", one view, no tabs. For the
// world's god: how to connect their agent (only while it is not connected), the command box with undo/redo and the
// weather beside it, prayers waiting for an answer (only when there are any), and the ticket log of every command, newest
// first (pending -> in progress -> done or failed, the agent's reply, and once done a link that flies the camera to what
// it built). At the bottom "Forsake world" takes the modal over: hand the world on, or archive it. Nobody else
// opens it (U3: only the god has the God button). GodPanel (in the world view) owns the data and renders this.
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { closeGod, presenceWord, sendCommand, showSection, ticketStatus, useGod, withdrawCommand, type Ticket } from './god-store.ts';
import { flyTo } from './camera.ts';
import { copyText } from '../clipboard.ts';
import './god-modal.css';
import { useDraft } from '../input-draft.ts';
import { worldKey } from '../world-path.ts';
import { creatorPrompt } from './god-api.ts';
import { CHECKING_MOST_MS, gatewayState } from './god-agent-state.ts';

const BOLT = <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M11.5 2 4.5 11.2h4.6L8 18l7.5-9.6h-4.7z" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round"/></svg>;
const GO = <svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="5.2" fill="none" stroke="currentColor" strokeWidth="1.4"/><circle cx="8" cy="8" r="1.6" fill="currentColor"/><path d="M8 .8v2.6M8 12.6v2.6M.8 8h2.6M12.6 8h2.6" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round"/></svg>;
const BACK = <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M12.5 4.5 7 10l5.5 5.5" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"/></svg>;
const OUT = <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6.5 3.5H3.5v9h9v-3M9 2.5h4.5V7M13.5 2.5 7.5 8.5" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round"/></svg>;

export const ago = (t: number, now = Date.now()) => { const s = Math.max(0, Math.round((now - t) / 1000)); return s < 45 ? 'just now' : s < 3600 ? `${Math.max(1, Math.round(s / 60))} min ago` : s < 86400 ? `${Math.round(s / 3600)} h ago` : `${Math.round(s / 86400)} d ago`; };

/** The native dialog both views share: Escape, a click outside and × close it; the world below stays visible. */
function Frame({ label, children, wide }: { label: string; children: ReactNode; wide?: boolean }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const node = dialog.current; if (!node) return;
    const opener = document.activeElement as HTMLElement | null;
    if (!node.open) node.showModal();
    const outside = (e: PointerEvent) => { if (e.target !== node) return; const b = node.getBoundingClientRect(); if (e.clientX < b.left || e.clientX > b.right || e.clientY < b.top || e.clientY > b.bottom) closeGod(); };
    node.addEventListener('pointerdown', outside);
    return () => { node.removeEventListener('pointerdown', outside); if (node.open) node.close(); opener?.focus?.(); };
  }, []);
  return <dialog ref={dialog} className={'frosted-modal god-modal' + (wide ? ' god-modal-owner' : '')} aria-modal="true" aria-label={label} data-god-modal="1"
    onCancel={(e) => { e.preventDefault(); closeGod(); }}>{children}</dialog>;
}

function Head({ title = 'God Mode', right, back }: { title?: string; right?: ReactNode; back?: () => void }) {
  return <header className={'gm-head' + (back ? ' gm-head-danger' : '')}>
    {back
      ? <button type="button" className="gm-back" data-forsake-back="1" aria-label="Back to God Mode" title="Back to God Mode" onClick={back}>{BACK}</button>
      : <span className="gm-mark" aria-hidden="true">{BOLT}</span>}
    <div className="gm-titles"><h2>{title}</h2></div>
    {right}
    <button type="button" className="gm-x" aria-label="Close God Mode" onClick={closeGod}>×</button>
  </header>;
}

/** The owner's God Mode: one view, or the Forsake danger zone over it. */
export function OwnerGod({ banner, connectUrl, grant, tools, prayers, more, forsake, paired, edits, ownTools = false, loading = false }: { banner?: ReactNode; connectUrl: string | null; grant?: string | null; tools: ReactNode; prayers?: ReactNode; more?: ReactNode; forsake: ReactNode | null; paired: boolean; edits?: ReactNode; ownTools?: boolean; loading?: boolean }) {
  const { section, inbox } = useGod();
  const connected = !!inbox?.connected;
  if (section === 'forsake' && forsake) return <Frame label="Forsake world" wide>
    <Head title="Forsake world" back={() => showSection('agent')} />
    <div className="gm-scroll gm-forsake-pane" data-section="forsake">{forsake}</div>
  </Frame>;
  const pill = paired && inbox ? <span className={'gm-pill ' + (connected ? 'on' : 'off')} data-agent-pill={connected ? 'connected' : 'away'} data-presence={inbox.presence ?? ''} role="status">
    <i aria-hidden="true" />{presenceWord(inbox.presence, connected)}
  </span> : null;
  // #2279: until the agent is paired and connected the sheet is only the gateway (the steps and their state); the prayers,
  // the command box and its tools appear once it is connected, and a drop brings the gateway back (the draft is kept).
  // #5006: on a world the new engine runs the page edits on its own creator socket (`ownTools`), so its tools (Build,
  // undo, weather) are there with or without the agent; only the prayers and the command box wait for it.
  // #7517: until the inbox has said, a 'checking' state, never "Not connected" and the line for an agent already connected
  const asking = gatewayState(paired, inbox, grant ?? null) === 'checking', [waited, setWaited] = useState(false);
  useEffect(() => { if (!asking) return; const t = setTimeout(() => setWaited(true), CHECKING_MOST_MS); return () => { clearTimeout(t); setWaited(false); }; }, [asking]);
  const gate = gatewayState(paired, inbox, grant ?? null, waited), live = gate === null;
  const noLine = gate === 'no-answer' && (loading || !connectUrl);   // nothing to copy yet: what is wrong, in words
  return <Frame label="God Mode" wide>
    <Head right={pill} />
    <div className="gm-scroll" data-god-panel="1" data-section="agent" data-gateway={live ? undefined : '1'}>
      {banner}
      {/* #7516: opened before the world has answered, at once: what is still loading, in place; #7517: a returning owner's
          panel says it is checking, and the line waits until the inbox has said */}
      {loading && gate !== 'checking' && !noLine && <p className="gm-loading" data-god-loading="1" role="status">Loading God Mode for this world…</p>}
      {(gate === 'checking' || noLine) && <Checking late={noLine} />}
      {!loading && gate && gate !== 'checking' && connectUrl && <Connect url={connectUrl} grant={grant ?? null} state={gate} />}
      {!live && ownTools && <div className="gm-tools" data-god-tools="1">{tools}</div>}
      {live && <GodConsole paired={paired} tools={tools} prayers={prayers} />}
      {live && more}
      {edits /* #5006 row 14: the creator's edits on a world the new engine runs, with or without the agent */}
      {forsake && <footer className="gm-foot"><button type="button" className="gm-forsake-open" data-forsake-open="1" onClick={() => showSection('forsake')}>Forsake world</button></footer>}
    </div>
  </Frame>;
}

/** #7517: the inbox has not said yet whether the agent is connected (a page just loaded): it says so, and nothing more. */
function Checking({ late = false }: { late?: boolean }) {
  const { inboxError } = useGod();
  return <section className="gm-connect" data-connect="checking" aria-labelledby="gm-connect-h">
    <h3 id="gm-connect-h"><i className="gm-connect-dot" aria-hidden="true" />Your agent
      <span className="gm-state checking" data-gateway-state="checking" role="status">Checking</span></h3>
    <p className="gm-checking">{late || inboxError ? 'This world has not answered yet. Trying again.' : 'Checking whether your agent is connected.'}</p>
  </section>;
}

const STATE_WORD = { 'not-paired': 'Not paired', connecting: 'Connecting', 'not-connected': 'Not connected', 'no-answer': 'Not known' } as const;
/** Until the agent is connected: its state, the one line to give it, and the steps after it. With `grant` (a world the
 *  new engine runs, #5006) the line names the creator grant the agent pairs with, and the request it makes comes up on
 *  this page as an approval card (V2PairDialog.tsx); the state is only whether the agent is connected now. */
export function Connect({ url, grant = null, state }: { url: string; grant?: string | null; state: keyof typeof STATE_WORD }) {
  const line = grant ? creatorPrompt(url, grant) : `Read ${url} and follow it to build this world as its god.`;
  const [copied, setCopied] = useState(false), [manual, setManual] = useState(false);
  useEffect(() => { if (!copied) return; const t = setTimeout(() => setCopied(false), 2000); return () => clearTimeout(t); }, [copied]);
  const copy = async () => { if (await copyText(line)) setCopied(true); else setManual(true); };
  return <section className="gm-connect" data-connect="1" aria-labelledby="gm-connect-h">
    <h3 id="gm-connect-h"><i className="gm-connect-dot" aria-hidden="true" />Connect your agent to God mode
      <span className={'gm-state ' + state} data-gateway-state={state} role="status">{STATE_WORD[state]}</span></h3>
    {state === 'no-answer' && <p className="gm-checking">This world has not said yet whether your agent is connected. If it is not, go on here.</p>}
    <ol className="gm-steps">
      <li className={state === 'connecting' ? 'done' : 'now'}>Give your agent this line:</li>
    </ol>
    <div className="gm-connect-line">
      <p data-connect-line={line}>Read <a href={url} target="_blank" rel="noreferrer" data-skill-link="1">{url}<span className="gm-out">{OUT}</span></a> and follow it to build this world as its {grant
        ? <>creator, pairing with <code className="gm-grant" data-creator-grant={grant}>--creator {grant}</code>.</> : 'god.'}</p>
      <button type="button" className="gm-copy" data-connect-copy="1" onClick={() => void copy()} aria-label="Copy the line for your agent">{copied ? 'Copied' : 'Copy'}</button>
    </div>
    {manual && <input className="gm-prompt" aria-label="Line for your agent" value={line} readOnly autoFocus onFocus={(e) => e.target.select()} />}
    {grant ? <ol className="gm-steps" start={2}>
      <li>Approve the request it makes: a card comes up on this page. Check its code matches the one your agent shows.</li>
      <li>Wait for it to connect. The command box appears once it is connected.</li>
    </ol> : <ol className="gm-steps" start={2}>
      <li className={state === 'not-paired' ? '' : 'done'}>Approve the pairing request it makes; it shows here, above.</li>
      <li className={state === 'connecting' ? 'now' : ''}>Wait for it to start listening. Prayers and the command box appear once it is connected.</li>
    </ol>}
  </section>;
}

/** The command box (undo/redo and weather under it), prayers waiting, and the ticket log, newest first. */
function GodConsole({ paired, tools, prayers }: { paired: boolean; tools: ReactNode; prayers?: ReactNode }) {
  const { inbox, inboxError, open } = useGod();
  const [text, setText] = useDraft(`god:${worldKey}`), [sending, setSending] = useState(false), [error, setError] = useState('');
  const [now, setNow] = useState(Date.now());
  const box = useRef<HTMLTextAreaElement>(null);
  // phones: no focus on open, so the keyboard does not cover the sheet
  useEffect(() => { if (open && !(typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches)) box.current?.focus(); }, [open]);
  useEffect(() => { const t = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(t); }, []);
  const send = async () => {
    const t = text.trim(); if (sending || !t) return;
    setSending(true); setError('');
    try { await sendCommand(t); setText(''); }
    catch (e) { setError(e instanceof Error ? e.message : 'That did not reach the world. Try again.'); }
    finally { setSending(false); box.current?.focus(); }
  };
  const log = inbox?.log ?? [];
  const waiting = inbox?.queued ?? 0, connected = !!inbox?.connected;
  return <div className="gm-console" data-god-console="1" data-agent-message="god">
    <form className="gm-compose" onSubmit={(e) => { e.preventDefault(); void send(); }}>
      <textarea ref={box} rows={2} aria-label="Command for your agent" placeholder={paired ? 'Tell your agent what to build or change…' : 'Write a command; it waits for your agent…'}
        value={text} maxLength={1000} disabled={sending} onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); void send(); } }} />
      <button type="submit" className="gm-send" disabled={sending || !text.trim()}>{sending ? 'Sending…' : 'Send'}</button>
    </form>
    <p className="gm-under" data-direct-chat="1">You can also give instructions directly in your agent’s chat.</p>
    <p className="gm-under">
      {waiting > 0 ? <b data-queued={waiting}>{waiting === 1 ? '1 command' : `${waiting} commands`} {connected ? 'in the queue' : 'waiting for your agent'}</b>
        : <span>{connected ? 'Your agent takes commands one at a time, in order.' : paired ? 'Commands wait here, in order, until your agent reconnects and starts listening.' : 'Commands wait here, in order, until your agent pairs and starts listening.'}</span>}
    </p>
    {error && <p className="gm-error" role="alert">{error}</p>}
    {inboxError && !inbox && <p className="gm-error">Your agent's commands could not be loaded. Retrying…</p>}
    <div className="gm-tools" data-god-tools="1">{tools}</div>
    {prayers}
    {inbox && !log.length && <p className="gm-empty">Nothing sent yet. Each command you send shows here with what happened to it.</p>}
    {log.length > 0 && <ol className="gm-log" data-god-log="1" aria-label="Commands, newest first">{log.map((t) => <TicketRow key={t.id} t={t} now={now} unavailable={!connected} />)}</ol>}
  </div>;
}

function TicketRow({ t, now, unavailable }: { t: Ticket; now: number; unavailable: boolean }) {
  const s = ticketStatus(t), [busy, setBusy] = useState(false);
  const go = t.focus ? () => { const f = t.focus!; closeGod(); flyTo(f.x, f.y, f.z, { distance: Math.max(18, f.span * 1.6) }); } : null;
  const when = t.acknowledgedAt ?? t.deliveredAt ?? t.sentAt;
  const open = s.key === 'pending' || s.key === 'progress';
  return <li className={'gm-ticket ' + s.key + (go ? ' linked' : '')} data-ticket={t.id} data-status={s.key}
    onClick={go ? (e) => { if ((e.target as HTMLElement).closest('button')) return; go(); } : undefined}>
    <span className="gm-glyph" aria-hidden="true" />
    <div className="gm-tbody">
      <p className="gm-cmd">{t.text}</p>
      {t.reply && <p className="gm-reply">{t.reply}</p>}
      {s.key === 'pending' && unavailable && now - t.sentAt >= 8000 && <ListenerNotice />}
      <div className="gm-tmeta">
        <span className="gm-status">{s.word}</span><span className="gm-when" title={new Date(when).toLocaleString()}>{ago(when, now)}</span>
        {go && <button type="button" className="gm-go" data-ticket-go={t.id} onClick={go} title="Fly the camera to it">{GO}<span>{t.focus!.label ? `Go to ${t.focus!.label}` : 'Go there'}{t.focus!.count > 1 ? ` +${t.focus!.count - 1}` : ''}</span></button>}
        {open && <button type="button" className="gm-textbtn gm-withdraw" data-withdraw={t.id} disabled={busy} onClick={async () => { setBusy(true); try { await withdrawCommand(t.id); } catch { /* the next poll shows the truth */ } finally { setBusy(false); } }}>Withdraw</button>}
      </div>
    </div>
  </li>;
}

/** A queued command stays intact; this only explains how to resume the agent's listener. */
function ListenerNotice() {
  const instruction = 'Start listening for this world’s God Mode commands.';
  const [copied, setCopied] = useState(false), [manual, setManual] = useState(false);
  useEffect(() => { if (!copied) return; const timer = setTimeout(() => setCopied(false), 2000); return () => clearTimeout(timer); }, [copied]);
  return <div className="gm-listener-notice" role="status">
    <p>Your command is queued, but your agent doesn’t appear to be listening. In your agent’s chat, ask: ‘Start listening for this world’s God Mode commands.’</p>
    <button type="button" className="gm-textbtn" onClick={async () => { if (await copyText(instruction)) setCopied(true); else setManual(true); }}>{copied ? 'Copied' : 'Copy instruction'}</button>
    {manual && <input className="gm-prompt" aria-label="Instruction for your agent" value={instruction} readOnly onFocus={(e) => e.target.select()} />}
  </div>;
}
