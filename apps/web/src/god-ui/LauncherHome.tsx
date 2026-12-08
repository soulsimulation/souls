// The homepage when the page is served by the world launcher
// (tools/world-launcher): the worlds on this computer, and a New world dialog
// that names a world, picks its template, starts it and opens it.
import type { ClerkSatellite } from '../clerk-satellite.ts';
import { EdenMark } from '../EdenMark.tsx';
import { BASE } from '../base-path.ts';
import { whenVisible } from '../poll-pace.ts';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import './launcher-home.css';
import { useSession, userAuthHeaders, type Session } from '../auth-session.ts';
import { AccountPicture } from '../AccountPicture.tsx';
import { HomeSouls } from './HomeSouls.tsx';
import { HomeHero } from './HomeHero.tsx';
import { local } from '../browser-storage.ts';
import { keepMakersHint } from './god-early.ts';
import { agentOnboarding } from '../auth-ui.ts';

export type LauncherTemplate = { id: string; name: string; description: string; batches: number; ops?: number };
export type LauncherWorldCard = { thumbnail?: string | null; thumbnailSource?: 'owner' | 'drawn' | 'template' | 'place' | null; slug: string; name: string; basePath: string; url: string; template: string; templateName: string; createdAt: number; god: boolean; godName?: string | null; nameTag?: string | null; claimable?: boolean; souls?: number | null; entities: number | null; seq: number | null; status: string; restarts: number };
/** How people sign in on this launcher's worlds (the public Clerk settings; never a secret). */
export type LauncherAuth = { provider: 'clerk' | 'dev'; clerkSatellite?: ClerkSatellite; clerkPublishableKey?: string; clerkIssuer?: string; authenticationOrigin?: string };
export type LauncherList = { contract: 'local-worlds/1'; launcher: string; worlds: LauncherWorldCard[]; templates: LauncherTemplate[]; auth?: LauncherAuth };

const ago = (t: number) => { const s = Math.max(0, (Date.now() - t) / 1000); if (s < 90) return 'just now'; if (s < 3600) return `${Math.round(s / 60)} minutes ago`; if (s < 86400 * 2) { const h = Math.round(s / 3600); return `${h} hour${h === 1 ? '' : 's'} ago`; } return new Date(t).toLocaleDateString(undefined, { month: 'short', day: 'numeric' }); };
const STATUS: Record<string, string> = { running: 'Live', starting: 'Waking up…', restarting: 'Waking up…', stopped: 'Asleep', asleep: 'Asleep', failed: 'Could not start', 'not-answering': 'Not answering' };

/** Top right: who is signed in, behind one round button (their picture, as on a world page); the menu holds the address and Sign out. */
function AccountMenu({ label, avatarUrl, onSignOut }: { label: string | null; avatarUrl?: string | null; onSignOut: () => void }) {
  const [open, setOpen] = useState(false), root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => { if (!root.current?.contains(e.target as Node)) setOpen(false); };
    const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') setOpen(false); };
    addEventListener('mousedown', away); addEventListener('keydown', esc);
    return () => { removeEventListener('mousedown', away); removeEventListener('keydown', esc); };
  }, [open]);
  return (
    <div className="lh-account" ref={root} data-signed-in="1">
      <button className="lh-avatar" aria-label={`Account: ${label ?? 'signed in'}`} aria-expanded={open} aria-haspopup="menu" onClick={() => setOpen(!open)}><AccountPicture avatarUrl={avatarUrl} label={label}/></button>
      {open && <div className="lh-menu" role="menu">
        <p className="lh-menu-who">{label ?? 'Signed in'}</p>
        <button role="menuitem" onClick={onSignOut}>Sign out</button>
      </div>}
    </div>
  );
}

/** Sign in from the homepage and come back to it. Only "+ New world" marks the return (?new=1) so New world opens then; "Sign in" alone opens nothing. */
export function homeSignIn(session: Pick<Session, 'signInUrl' | 'login'>, newWorld: boolean) {
  const then = newWorld ? '?new=1' : '';
  if (session.signInUrl) location.assign(session.signInUrl + then);
  else { if (newWorld) history.replaceState(null, '', location.pathname + then); session.login(); }
}

export function LauncherHome({ initial }: { initial: LauncherList }) {
  const [list, setList] = useState(initial);
  const [dialog, setDialogRaw] = useState(() => new URLSearchParams(location.search).has('new'));
  // Clerk: a new world belongs to whoever makes it, so making one starts with signing in.
  const session = useSession();
  const needsSignIn = (session.mode === 'clerk' || session.mode === 'dev') && !session.authed;
  // a new world belongs to whoever makes it: signing in comes first, and the dialog opens once they are back (?new)
  const setDialog = (open: boolean) => {
    if (open && needsSignIn) return homeSignIn(session, true);
    setDialogRaw(open);
  };
  useEffect(() => { if (dialog && needsSignIn && session.ready) setDialogRaw(false); }, [dialog, needsSignIn, session.ready]);
  // #2305: every 6 s while the page is shown; a hidden page does not poll, and reads once as soon as it is shown again
  useEffect(() => {
    let t: ReturnType<typeof setTimeout> | undefined, cancel = () => {}, stopped = false;
    const poll = () => { cancel = whenVisible(() => { void fetch(`${BASE}/__sim/worlds.json`).then((r) => (r.ok ? r.json() : null)).then((d) => { if (d?.launcher && !stopped) setList(d); }).catch(() => {}).finally(() => { if (!stopped) t = setTimeout(poll, 6000); }); }); };
    t = setTimeout(poll, 6000);
    return () => { stopped = true; clearTimeout(t); cancel(); };
  }, []);
  // the list's own order (featured first, then the most Souls, then the newest: tools/world-launcher/listing.mjs); a
  // world the new engine runs has no "things" count, so sorting by it here sank those below every old one (26 Nov)
  const worlds = list.worlds;
  // two worlds with one name are told apart by their address, shown only on those cards
  const shared = new Set(worlds.map((w) => w.name).filter((n, i, all) => all.indexOf(n) !== i));
  return (
    <main className="world-list lh">
      <header className="lh-bar">
        <div className="lh-title"><EdenMark/><span className="lh-wordmark">Souls</span></div>
        <div className="lh-actions">
          {session.authed ? <AccountMenu label={session.label} avatarUrl={session.avatarUrl} onSignOut={() => void session.logout()}/>
            : session.mode === 'clerk' ? (!session.ready ? <span className="dim">Signing in…</span>
              : <button className="lh-signin" data-home-signin="1" onClick={() => homeSignIn(session, false)}>Sign in</button>)
            : session.mode === 'dev' && <button className="lh-signin" data-home-signin="1" onClick={() => session.login()}>Sign in</button>}
        </div>
      </header>
      {/* #6422: what Souls is, three choices and a short film of Eden come first, above the worlds */}
      <HomeHero worlds={worlds} onMakeWorld={() => setDialog(true)}/>
      {worlds.length === 0 && (
        <div className="lh-empty">
          <p>No worlds yet. Be the first.</p>
          <p className="dim">Name it, pick how it starts, and hand your agent one line. About a minute.</p>
          <button className="lh-new" data-new-world="1" onClick={() => setDialog(true)}>+ New world</button>
        </div>
      )}
      {/* #2465: New world sits with the list it adds to, across from the count; the empty state above has its own */}
      {worlds.length > 0 && <div className="lh-list-head">
        <h1 className="lh-h">Worlds <span className="lh-count">{worlds.length}</span></h1>
        <button className="lh-new" data-new-world="1" onClick={() => setDialog(true)}>+ New world</button>
      </div>}
      <div className="lh-cards">
        {worlds.map((w) => (
          <a key={w.slug} href={w.url} data-world={w.slug} className="lh-card" title={`${w.slug} · made ${ago(w.createdAt)}`}>
            {/* #887: the owner's picture, else the launcher's drawing of the world, else the template's default (one shared, immutable URL); lazy, never shifts the card */}
            {w.thumbnail && <img className="lh-thumb" src={w.thumbnail} width={1280} height={720} loading="lazy" decoding="async" data-thumbnail-source={w.thumbnailSource ?? ''}
              alt={w.thumbnailSource !== 'template' ? `A view of ${w.name}` : `${w.templateName}, the template ${w.name} started from`} onError={(e) => { e.currentTarget.hidden = true; }} />}
            <span className="lh-label-over">
              <h2>{w.name}{w.nameTag && <span className="lh-tag" data-name-tag={w.nameTag}>{w.nameTag}</span>}</h2>
              {shared.has(w.name) && <p className="lh-world-slug" title={`World address: ${w.slug}`}>{w.slug}</p>}
              <p className="lh-meta" data-world-souls={w.souls ?? ''}>
                <span className={`lh-dot lh-${w.status}`} />{STATUS[w.status] ?? w.status}
                {w.souls ? ` · ${w.souls} Soul${w.souls === 1 ? '' : 's'}` : ''}{w.entities ? ` · ${w.entities.toLocaleString()} things` : ''}
                {w.god ? (w.godName ? ` · god: ${w.godName}` : '') : w.claimable === false ? <span data-not-claimable="1"> · open to visit</span> : <span className="lh-unclaimed"> · no god yet</span>}
              </p>
            </span>
          </a>
        ))}
      </div>
      {/* #2466: the signed-in person's own Souls, below the worlds, only when they have some */}
      <HomeSouls/>
      {/* #6422: the one line to hand an agent, below the worlds and the person's Souls */}
      <ForAgents worlds={worlds}/>
      {/* #388: the public changelog, a static page the launcher serves beside this list (apps/web/changelog.html); #897: the docs */}
      <footer className="lh-footer">
        <nav className="lh-footer-links"><a href={`${BASE}/docs`} data-docs-link="1">Docs</a><a href={`${BASE}/docs/for-agents`} data-for-agents-link="1">For agents</a><a href={`${BASE}/changelog`} data-changelog-link="1">Changelog</a><a href={`${BASE}/docs/terms#terms`} data-terms-link="1">Terms</a><a href={`${BASE}/docs/terms#privacy`} data-privacy-link="1">Privacy</a><a href="https://x.com/soulsimulation" rel="noopener" target="_blank">X</a><a href="https://github.com/soulsimulation/souls" rel="noopener" target="_blank">GitHub</a></nav>
        <p className="lh-credit">Souls is an experiment by <a href="https://genekogan.com" rel="noopener" target="_blank">Gene Kogan</a></p>
      </footer>
      {dialog && <NewWorldDialog templates={list.templates} onClose={() => { setDialog(false); const q = new URLSearchParams(location.search); if (q.has('new')) history.replaceState(null, '', location.pathname); }} />}
    </main>
  );
}

/** #6565: the one line a person gives their agent to start here is Eden's New Soul line (the first listed world when
 *  there is no Eden), the same sentence the world's New Soul dialog, the docs and the README give. With no world listed
 *  it is #897's line to the agents' page, which `How it works` links beside it in any case. */
export const agentPrompt = (origin: string, worlds: Pick<LauncherWorldCard, 'slug' | 'name' | 'basePath'>[]) => {
  const w = worlds.find((x) => x.slug === 'eden') ?? worlds[0];
  return w ? agentOnboarding(origin + w.basePath, w.name).text : `Read ${origin}${BASE}/docs/for-agents and help me take part in Souls: watch a world, run a Soul for me, or build my world as its god.`;
};

function ForAgents({ worlds }: { worlds: LauncherWorldCard[] }) {
  const prompt = agentPrompt(location.origin, worlds), [copied, setCopied] = useState(false), box = useRef<HTMLParagraphElement>(null);
  useEffect(() => { if (!copied) return; const t = setTimeout(() => setCopied(false), 2000); return () => clearTimeout(t); }, [copied]);
  // no clipboard (an insecure origin, a refusal): select the line so the person can copy it themselves
  const selectLine = () => { const s = getSelection(); if (box.current && s) { s.selectAllChildren(box.current); } };
  const copy = () => { if (navigator.clipboard) void navigator.clipboard.writeText(prompt).then(() => setCopied(true), selectLine); else selectLine(); };
  return (
    <section className="lh-agents" aria-labelledby="lh-agents-h" data-for-agents="1">
      <div className="lh-agents-head">
        <h2 className="lh-h" id="lh-agents-h">If your agent is reading this</h2>
        <p className="dim">It starts from this line. You can also copy it and paste it to yours.</p>
        <a className="lh-agents-more" href={`${BASE}/docs/for-agents`}>How it works →</a>
      </div>
      <div className="lh-prompt">
        <p ref={box} className="lh-prompt-line" aria-label="Prompt for your agent">{prompt}</p>
        <button className="lh-copy" onClick={copy} aria-live="polite">{copied ? 'Copied' : 'Copy'}</button>
      </div>
    </section>
  );
}

/** #6420: the New world dialog opens with a name filled in: two words from these short lists, never from the account's
 *  name. The person can change it; a world's name is public and its address is made from it. */
const NAME_FIRST = ['Willow', 'Amber', 'Quiet', 'Copper', 'Silver', 'Mossy', 'Golden', 'Hidden', 'Misty', 'Cedar', 'Bright', 'Hazel', 'Stony', 'Lantern', 'Clover', 'Juniper'];
const NAME_SECOND = ['Hollow', 'Meadow', 'Harbor', 'Glen', 'Ridge', 'Vale', 'Grove', 'Crossing', 'Brook', 'Field', 'Haven', 'Landing', 'Common', 'Green', 'Bend', 'Rise'];
export function suggestName(random: () => number = Math.random): string {
  const pick = (l: string[]) => l[Math.min(l.length - 1, Math.floor(random() * l.length))];
  return `${pick(NAME_FIRST)} ${pick(NAME_SECOND)}`;
}
/** #6420: the template a new world starts as unless the person picks another: the first of `starter`, `hello-hamlet` the
 *  list holds, else the first listed that is not `empty`, else `empty`. */
export function defaultTemplate(templates: Pick<LauncherTemplate, 'id'>[]): string {
  for (const id of ['starter', 'hello-hamlet']) if (templates.some((t) => t.id === id)) return id;
  return templates.find((t) => t.id !== 'empty')?.id ?? 'empty';
}
/** #6420: the new world's address with `#god`, so its page opens God Mode for its owner (GodButton). */
export function godArrival(url: string, base: string): string { const u = new URL(url, base); u.hash = 'god'; return u.href; }

export function NewWorldDialog({ templates, onClose }: { templates: LauncherTemplate[]; onClose: () => void }) {
  // made when the dialog opens, so after a sign-in round trip (?new=1), never before it
  const [name, setName] = useState(() => suggestName());
  const session = useSession();
  // shown on the homepage as this world's god; prefilled from the sign-in name, never from an email address
  const [godName, setGodName] = useState(() => { const l = (session.label ?? local()?.getItem('sim.dev') ?? '').replace(/^dev:/, ''); return l.includes('@') ? '' : l.slice(0, 32); });
  const [template, setTemplate] = useState(() => defaultTemplate(templates));
  // #1649: the world's time zone; its clock is the real local time there. The creator's own zone by default.
  const [timeZone, setTimeZone] = useState(browserTimeZone);
  const zones = useMemo(timeZoneNames, []);
  const zoneOk = isTimeZoneName(timeZone.trim());
  const [state, setState] = useState<{ phase: 'edit' | 'creating' | 'starting' | 'error'; message?: string; started?: number }>({ phase: 'edit' });
  const [now, setNow] = useState(Date.now());
  const input = useRef<HTMLInputElement>(null), createButton = useRef<HTMLButtonElement>(null);
  // closing (Cancel, Escape, the backdrop) works while creating too: the page stops asking; a world already begun still
  // appears on the list when it is ready
  const closed = useRef(false);
  const close = useCallback(() => { closed.current = true; onClose(); }, [onClose]);
  // #6420: everything is filled in, so one click (or Enter) makes the world; the dialog stays at its top, on the name
  useEffect(() => { createButton.current?.focus({ preventScroll: true }); }, []);
  useEffect(() => { if (state.phase !== 'creating') return; const t = setInterval(() => setNow(Date.now()), 250); return () => clearInterval(t); }, [state.phase]);
  useEffect(() => { const k = (e: KeyboardEvent) => { if (e.key === 'Escape') close(); }; addEventListener('keydown', k); return () => removeEventListener('keydown', k); }, [close]);
  const slugPreview = name.trim().toLowerCase().normalize('NFKD').replace(/[̀-ͯ]/g, '').replace(/['’]/g, '').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 28);
  const create = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) { input.current?.focus(); return; }
    if (!zoneOk) return;
    setState({ phase: 'creating', started: Date.now() });
    try {
      // the creator's sign-in goes along: the launcher has the new world claim them as its god at birth
      let headers = await userAuthHeaders();
      let creator = local()?.getItem('sim.dev') ?? undefined;
      // local test launcher (dev sign-in): the name typed here is also the local sign-in, so the creator is its god at birth, as in production
      if (session.mode === 'dev' && !headers.authorization && godName.trim()) {
        const n = godName.trim().toLowerCase().replace(/[^a-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 36);
        if (n) { try { local()?.setItem('sim.dev', n); } catch { /* storage full */ } creator = n; headers = { authorization: `Bearer dev:${n}` }; }
      }
      // 0.135 W1: a world on the new engine may still be starting (202, or 503 with its key): ask again for the same world,
      // with its key and address and a fresh sign-in token each time, until it is made; after five minutes the dialog
      // says it is still starting and can be closed (the world appears on the list when it is ready)
      const deadline = Date.now() + 5 * 60_000;
      let resume: { key: string; slug: string } | null = null;
      for (;;) {
        if (resume) { const fresh = await userAuthHeaders(); if (fresh.authorization) headers = fresh; }
        const r: Response = await fetch(`${BASE}/__sim/worlds`, { method: 'POST', headers: { 'content-type': 'application/json', ...headers }, body: JSON.stringify({ name: name.trim(), template, creator, godName: godName.trim() || undefined, timeZone: timeZone.trim(), ...(resume ?? {}) }) });
        const d: { url?: string; key?: string; slug?: string; retry_after?: number; message?: string } = await r.json().catch(() => ({}));
        if (closed.current) return;
        if (r.ok && d.url) { await keepMakersHint(d.url, { mode: session.mode, creator, headers }); location.href = godArrival(d.url, location.href); return; }
        if ((r.status === 202 || r.status === 503) && typeof d.key === 'string' && typeof d.slug === 'string') {
          const wait = Math.min(10, Math.max(1, Number(d.retry_after) || 2)) * 1000;
          if (Date.now() + wait > deadline) { setState({ phase: 'starting', message: 'Your world is still starting. It will appear on the world list when it is ready.' }); return; }
          resume = { key: d.key, slug: d.slug };
          await new Promise((ok) => setTimeout(ok, wait));
          if (closed.current) return;
          continue;
        }
        throw new Error(d.message ?? `the launcher answered ${r.status}`);
      }
    } catch (err) { if (!closed.current) setState({ phase: 'error', message: String((err as Error).message) }); }
  };
  const secs = state.started ? Math.round((now - state.started) / 1000) : 0;
  return (
    <div className="lh-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) close(); }}>
      <form className="lh-dialog" role="dialog" aria-modal="true" aria-labelledby="lh-dialog-title" data-new-world-dialog="1" onSubmit={create}>
        <h2 id="lh-dialog-title">A new world</h2>
        <label className="lh-label" htmlFor="lh-name">Name</label>
        <input id="lh-name" ref={input} data-world-name="1" value={name} maxLength={40} placeholder="e.g. Willow Hollow" onChange={(e) => setName(e.target.value)} onFocus={(e) => e.currentTarget.select()} disabled={state.phase === 'creating'} autoComplete="off" />
        <p className="lh-slug dim">{slugPreview ? <>It will live at <code>{BASE}/w/{/^[a-z]/.test(slugPreview) ? slugPreview : 'world-' + slugPreview}</code></> : <>&nbsp;</>}</p>
        <label className="lh-label" htmlFor="lh-god">Your name, as its god <span className="lh-opt">(shown on the world list)</span></label>
        <input id="lh-god" data-god-name="1" value={godName} maxLength={32} placeholder="e.g. Gene" onChange={(e) => setGodName(e.target.value)} disabled={state.phase === 'creating'} autoComplete="off" />
        <label className="lh-label" htmlFor="lh-zone">Time zone <span className="lh-opt">(the world's clock is the local time there)</span></label>
        <input id="lh-zone" data-time-zone="1" list="lh-zones" value={timeZone} maxLength={64} spellCheck={false} placeholder="e.g. America/New_York" onChange={(e) => setTimeZone(e.target.value)} disabled={state.phase === 'creating'} autoComplete="off" aria-invalid={!zoneOk || undefined} />
        <datalist id="lh-zones">{zones.map((z) => <option key={z} value={z} />)}</datalist>
        <p className={'lh-slug ' + (zoneOk ? 'dim' : 'bad')}>{zoneOk ? <>Now {zoneClock(timeZone.trim())} there</> : <>Not a time zone name; pick one from the list</>}</p>
        <fieldset className="lh-templates" disabled={state.phase === 'creating'}>
          <legend className="lh-label">Starts as</legend>
          {templates.map((t) => (
            <label key={t.id} className={'lh-template' + (template === t.id ? ' on' : '')} data-template={t.id}>
              <input type="radio" name="template" value={t.id} checked={template === t.id} onChange={() => setTemplate(t.id)} />
              <span><b>{t.name}</b><span className="lh-desc" title={t.description}>{t.description || (t.batches ? `${t.batches} building steps` : '')}</span></span>
            </label>
          ))}
        </fieldset>
        <p className="lh-after dim">Next: the world opens and gives you one line to paste to your agent (Claude Code, Codex…). Approve the code it shows, and it starts building.</p>
        {state.phase === 'error' && <p className="bad" data-create-error="1">Could not create the world: {state.message}</p>}
        {state.phase === 'starting' && <p className="lh-wait" data-create-starting="1">{state.message}</p>}
        <div className="lh-actions">
          <button type="button" className="lh-cancel" data-cancel="1" onClick={close}>{state.phase === 'starting' ? 'Close' : 'Cancel'}</button>
          <button type="submit" ref={createButton} className="lh-create" data-create="1" disabled={state.phase === 'creating' || state.phase === 'starting' || !name.trim() || !zoneOk}>{state.phase === 'creating' ? `Building your world… ${secs} s` : 'Create world'}</button>
        </div>
        {state.phase === 'creating' && <p className="lh-wait dim" data-create-wait="1">This takes 10–30 seconds. Then the world opens and you will get one line to give your agent.</p>}
      </form>
    </div>
  );
}

/** #1649: the creator's own time zone (the New world dialog's default). */
export function browserTimeZone(): string { try { return Intl.DateTimeFormat().resolvedOptions().timeZone || 'America/New_York'; } catch { return 'America/New_York'; } }
/** An IANA zone name this browser knows (the server checks it again). */
export function isTimeZoneName(v: string): boolean {
  if (!v || v.length > 64 || !/^[A-Za-z][A-Za-z0-9_+\-/]*$/.test(v)) return false;
  try { new Intl.DateTimeFormat('en-US', { timeZone: v }); return true; } catch { return false; }
}
function timeZoneNames(): string[] { try { return (Intl as unknown as { supportedValuesOf?: (k: string) => string[] }).supportedValuesOf?.('timeZone') ?? []; } catch { return []; } }
const zoneClock = (timeZone: string) => new Intl.DateTimeFormat('en-GB', { timeZone, hour: '2-digit', minute: '2-digit' }).format(new Date());
