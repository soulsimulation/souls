// The god panel on an entity world (spec <eden4>/29 WP6): sign in, claim, pairing approvals, undo/redo, weather,
// prayers, and (switched off) flags and the god's previews drawn as ghosts.
// G4 (Gene 2026-10-20): for the world's god all of it lives in the one God modal (GodModal.tsx) under the God button.
// G5 (Gene 2026-10-20b): one view, no tabs: connect the agent (until it is connected), the command box with undo/redo
// and weather, prayers waiting (only if any), the log, and Forsake world (hand on or archive). Start, Edits, Souls (in
// Explore) are gone; flags, previews and the Constitution are switched off (god-ui/features.ts) but their code stays.
// Everyone else has no God Mode (U3: the God button is the god's only): the claim card of a godless world and the offer
// links keep their small floating card. The approval link (#approve/<id>) is a modal on top for everyone (lane HF).
import { Suspense, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { FloatRetry, lazyPart } from './optional-part.tsx';
import { apiPath, worldKey } from './world-path.ts';
import * as G from './god-ui/god-api.ts';
import { pageHidden, whenVisible } from './poll-pace.ts';
import { flyTo } from './god-ui/camera.ts';
import { watchFreshBuilds } from './god-ui/fresh-build.ts';
import { SMALL_SCREEN } from './HudMore.tsx';
import { previewGhost, takePreviewKey, type GhostSummary } from './WorldPreviewGhost.ts';
import { useSession } from './auth-session.ts';
import { forgetGodGrant, godHint, hintAccount, hintedOwner, keepGodGrant, keptGodGrant } from './god-ui/god-early.ts';
import { ApprovalDialog } from './god-ui/ApprovalDialog.tsx';
import { offerApproval, useCardIsOpen } from './pairing-slot.ts';
import { OwnerGod, ago as since } from './god-ui/GodModal.tsx';
import { closeGod, godState, openGod, useGod, watchInbox } from './god-ui/god-store.ts';
import { agentPaired } from './god-ui/god-agent-state.ts';
import { ConstitutionBody } from './god-ui/Constitution.tsx';
import { ForsakeWorld } from './god-ui/WorldOwnerOps.tsx';
import { PrayersWaiting, soulIdOf, type PrayerSource } from './god-ui/Prayers.tsx';
import { godFeature } from './god-ui/features.ts';
import { approvalFromHash, landingHash } from './god-ui/join-api.ts';
import { closeApproval, closedApprovals, pickWindowApproval, useWindowApprovals } from './god-ui/window-approvals.ts';
import { OfferCard, offerFromHash } from './god-ui/OfferCard.tsx';
import { countEvent } from './visitor-counts.ts';
import './god-ui/god-panel.css';
import { local } from './browser-storage.ts';

const query = new URLSearchParams(typeof location === 'undefined' ? '' : location.search);
const shotMode = query.get('shot') === '1';
// Read at module load: Shell rewrites the landing fragment to its tab (#watch) before the scene is ready.
// Taking it also strips it from the URL, so the view key does not stay in browser history.
const landingPreviewKey = typeof location === 'undefined' ? null : takePreviewKey({ location, history });
const PAIRED_KEY = `sim.godPaired:${worldKey}`;
// 0.133 item 6: loaded when the creator opens Build, not with the panel
const BuildBar = lazyPart('Build', () => import('./god-ui/BuildBar.tsx').then((m) => m.BuildBar), FloatRetry);
// #5006 row 14: loaded when the creator opens God Mode on a world the new engine runs
const EditLog = lazyPart('Edits', () => import('./god-ui/EditLog.tsx').then((m) => m.EditLog));
// #5006: Forsake on a new-engine world is loaded when the creator opens it, not with the panel
const V2ForsakeWorld = lazyPart('Forsake', () => import('./god-ui/V2ForsakeWorld.tsx').then((m) => m.V2ForsakeWorld));
const PHONE = () => typeof matchMedia === 'function' && matchMedia(SMALL_SCREEN).matches;  // P6: landscape phones (coarse pointer) too
// Phones keep their own remembered choice and start compact: the open panel covers most of a small screen.
const openKey = () => 'sim.godPanel.open' + (PHONE() ? '.phone' : '');
const INTRO_KEY = `sim.godIntro:${worldKey}`;
/** A modal dialog other than God's own open on the page (a pairing card, Explore). */
const OTHER_MODAL = 'dialog[open]:not([data-god-modal]), [role="dialog"][aria-modal="true"]:not([data-god-modal])';
/** Lane HF: the approval link's dialog was closed on this page (the panel can remount; it must not come back). */
let approvalClosed = false;   // G4: God opens by itself once, for a new owner whose agent is not connected
type Souls = { controls?: { target: { x: number; z: number } } };
/** Where the camera looks (the orbit target), for a strike near the view's centre. */
const viewCentre = (): [number, number] | null => { const t = (window as unknown as { __soulsEntity?: Souls }).__soulsEntity?.controls?.target; return t ? [Math.round(t.x * 10) / 10, Math.round(t.z * 10) / 10] : null; };
const UNDO = <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5.5 3.5 2.5 6.5l3 3M2.8 6.5h6.7a3.5 3.5 0 0 1 0 7H7" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round"/></svg>;
const REDO = <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10.5 3.5l3 3-3 3M13.2 6.5H6.5a3.5 3.5 0 0 0 0 7H9" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round"/></svg>;
const ago = (t: number) => { const s = Math.max(0, Math.round((Date.now() - t) / 1000)); return s < 60 ? `${s}s ago` : s < 3600 ? `${Math.round(s / 60)} min ago` : `${Math.round(s / 3600)} h ago`; };

export function GodPanel({ flagMode, onFlagMode, entitiesAt, soulName }: { flagMode: boolean; onFlagMode: (v: boolean) => void; entitiesAt?: (seq: number) => Iterable<G.FlagSource> | null; soulName?: (soulId: string) => string | null }) {
  const [status, setStatus] = useState<G.Status | null>(null);
  // #join (the link a god shares): open the panel on the Join section / the Souls tab
  const joinHash = landingHash === '#join';
  // #approve/<id> (the link the Soul CLI prints for its human): the approval card, a modal on top of everything (lane HF)
  const [approvalId, setApprovalId] = useState(() => (approvalClosed ? null : approvalFromHash(landingHash)));
  // lane PAIR-UI (Gene's review #1 item 3; PAIR-INWINDOW's draft): an #approve link opened in another tab of this world
  // hands its request here (Shell.tsx sets #approve/<id>); the card opens over this world, no second world starts
  useEffect(() => { const changed = () => { const id = approvalFromHash(location.hash); if (id) { approvalClosed = false; setApprovalId(id); } }; addEventListener('hashchange', changed); return () => removeEventListener('hashchange', changed); }, []);
  // #worldoffer/<code>, #cobuildpair/<code> (the launcher's co-builder and handoff links): that card first
  const [offerLink, setOfferLink] = useState(() => offerFromHash(landingHash));
  const [open, setOpen] = useState<boolean>(() => joinHash || !!approvalId || (PHONE() ? local()?.getItem(openKey()) === '1' : local()?.getItem(openKey()) !== '0'));
  const god = useGod();
  const hashCode = landingHash.startsWith('#godpair/') ? decodeURIComponent(landingHash.slice('#godpair/'.length)) : null;
  const [edits, setEdits] = useState<G.EditRow[] | null>(null);
  const [flags, setFlags] = useState<G.FlagRef[]>([]);
  const [previews, setPreviews] = useState<G.PreviewRow[]>([]);
  const [launcher, setLauncher] = useState<Awaited<ReturnType<typeof G.launcherWorld>>>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [note, setNote] = useState<{ text: string; bad?: boolean } | null>(null);
  const [ghost, setGhost] = useState<GhostSummary | null>(null);
  const [build, setBuild] = useState<'place' | 'select' | null>(null);
  const endBuild = useCallback(() => setBuild(null), []);
  const owner = status?.you === 'owner' || status?.you === 'god';
  const seq = status?.seq;
  // who is signed in on this page (Clerk in production, a local name in dev): auth-session.ts
  const session = useSession();
  const [naming, setNaming] = useState(false);
  const [devName, setDevName] = useState('');
  const wasAuthed = useRef(false);
  useEffect(() => { if (wasAuthed.current && !session.authed) { G.forgetToken(); forgetGodGrant(); } wasAuthed.current = session.authed; }, [session.authed]);

  const refresh = useCallback(async () => { const s = await G.getStatus(); if (s) setStatus(s); }, []);
  useEffect(() => G.watchStatus(setStatus), []);
  useEffect(() => { void refresh(); }, [refresh, session.authed, session.label]);
  useEffect(() => { try { local()?.setItem(openKey(), open ? '1' : '0'); } catch { /* storage full */ } }, [open]);
  // journal, flags: whenever the world's edit counter moves
  useEffect(() => {
    if (seq === undefined) return;
    if (owner && !G.v2Creator()) void G.edits(30).then(setEdits).catch(() => setEdits(null));
    if (!godFeature('flags')) return;   // G5: flags are switched off
    // lane L3h: the entity layer already holds the public snapshot plus its diffs; read the flags there once it has reached
    // this edit (a diff can land just after the status), and download the whole snapshot only when it never does
    let live = true, tries = 0, timer: ReturnType<typeof setTimeout> | undefined;
    const read = () => {
      if (!live) return;
      const here = entitiesAt?.(seq);
      if (here) { setFlags(G.flagRefsOf(here)); return; }
      if (entitiesAt && ++tries < 40) { timer = setTimeout(read, 250); return; }
      void G.flags().then((f) => { if (live) setFlags(f); }).catch(() => {});
    };
    read();
    return () => { live = false; clearTimeout(timer); };
  }, [seq, owner, entitiesAt]);
  // what the launcher saw (the world's name, its template): read once (#6359). Read again every 8 s only while its answer
  // can be shown, the claim card of a world with no owner (a world the new engine runs always has one), and the god's
  // previews; never while the page is hidden, and at once when it is shown again.
  useEffect(() => { void G.launcherWorld().then(setLauncher); }, []);
  const launcherShown = !!status && !status.hasOwner && !owner, previewsShown = owner && godFeature('previews');
  useEffect(() => {
    if (!launcherShown && !previewsShown) return;
    const go = () => { if (launcherShown) void G.launcherWorld().then(setLauncher); if (previewsShown) void G.previews().then(setPreviews); };
    if (previewsShown) void G.previews().then(setPreviews);
    let shown: (() => void) | null = null;
    const t = setInterval(() => {
      if (!pageHidden()) return go();
      shown ??= whenVisible(() => { shown = null; go(); });
    }, 8000);
    return () => { clearInterval(t); shown?.(); };
  }, [launcherShown, previewsShown]);

  // ?preview=<id>: draw it as soon as the world's scene exists, then fly there
  const showPreview = useCallback(async (id: string, fly = true) => {
    let g = previewGhost(apiPath);
    for (let i = 0; !g && i < 100; i++) { await new Promise((r) => setTimeout(r, 300)); g = previewGhost(apiPath); }
    if (!g) { setNote({ text: 'The world view is not ready for a preview.', bad: true }); return; }
    const viewKey = query.get('preview') === id ? landingPreviewKey : null;
    // Never mint here: minting claims an unowned world, and a visitor opening a link must not do that.
    const token = G.storedToken();
    const s = await g.show(id, { token, viewKey }); previewGhost(apiPath); setGhost(s);
    if (fly && s.ok && s.bounds) { const [x0, z0, x1, z1] = s.bounds; const span = Math.max(20, x1 - x0, z1 - z0); flyTo((x0 + x1) / 2, 0, (z0 + z1) / 2, { distance: span * 1.6, aside: 0.3 }); }
  }, []);
  const hideGhost = () => { previewGhost(apiPath)?.clear(); setGhost(null); const q = new URLSearchParams(location.search); if (q.has('preview')) { q.delete('preview'); history.replaceState(null, '', `${location.pathname}${q.size ? '?' + q : ''}${location.hash}`); } };
  useEffect(() => { const id = query.get('preview'); if (id && godFeature('previews')) void showPreview(id); }, [showPreview]);   // G5: switched off by default

  const run = async (key: string, fn: () => Promise<unknown>, ok?: (r: unknown) => string | null) => {
    setBusy(key); setNote(null);
    try { const r = await fn(); const t = ok?.(r); if (t) setNote({ text: t }); await refresh(); }
    catch (e) { setNote({ text: String((e as Error).message), bad: true }); }
    finally { setBusy(null); }
  };
  // Sign in as the page does: Clerk's own sign-in in production; locally, a name typed here (no window.prompt:
  // embedded browsers drop it).
  const signIn = () => {
    if (session.signInUrl) { location.assign(session.signInUrl); return; }
    if (session.mode === 'dev') { setDevName(local()?.getItem('sim.dev') ?? ''); setNaming(true); return; }
    if (session.mode === 'none') { setNote({ text: 'Sign-in is not configured on this server.', bad: true }); return; }
    session.login();
  };
  const devSignIn = (e: React.FormEvent) => {
    e.preventDefault();
    const n = devName.trim().toLowerCase().replace(/[^a-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 36);
    if (!n) return; try { local()?.setItem('sim.dev', n); } catch { /* storage full */ } G.forgetToken(); location.reload();
  };
  const signInForm = naming && (
    <form className="gp-row" data-signin-form="1" onSubmit={devSignIn}>
      <input data-signin-name="1" autoFocus value={devName} onChange={(e) => setDevName(e.target.value)} placeholder="a local name, e.g. gene" maxLength={36} aria-label="local name" />
      <button className="gp-btn gp-primary" data-signin-go="1" type="submit">Sign in</button>
    </form>
  );
  const signInButton = session.mode === 'clerk' && !session.ready ? <p className="gp-dim">Signing in…</p>
    : session.mode === 'clerk' && session.label && !session.authed ? <p className="gp-dim">Signed in as <b>{session.label}</b>; connecting your account to this world…</p>
    : !naming && <button className="gp-btn gp-primary" data-signin="1" onClick={signIn}>Sign in</button>;
  const who = (session.label ?? 'you').replace(/^dev:/, '');
  const claim = () => run('claim', G.claim, () => 'This world is yours.');
  // G1 (0.133): on a v2 world undo, redo and the weather are the creator's own edits on its socket; the note shows the
  // receipt's words or the refusal's name. Strike and flags have no creator verb there and are not shown; Forsake asks
  // the world's directory, which holds its creator (V2ForsakeWorld, #5006).
  // 0.133 item 6: Build (BuildBar.tsx) places, moves and removes things with the same socket's edits.
  const v2 = G.v2Creator();
  // #6933: the creator's agent builds from its own chat; a fresh build the page is not showing comes into view once
  useEffect(() => (owner && v2 ? watchFreshBuilds({ open: () => godState().open }) : undefined), [owner, !!v2]);
  // #5006 row 15: a v2 world's prayers on the creator's socket (the directory's list for this creator's worlds), each
  // named as the page names its Soul
  const nameRef = useRef(soulName); nameRef.current = soulName;
  const prayerSource = useMemo<PrayerSource | undefined>(() => v2 ? {
    waiting: async () => (await v2).prayers(),
    answer: async (id, text) => (await v2).answerPrayer(id, text),
    nameOf: (grant) => nameRef.current?.(soulIdOf(grant)) ?? null,
  } : undefined, [v2]);
  const undoRedo = (which: 'undo' | 'redo') => v2 ? run(which, async () => (await v2).undo(which), (r) => r as string) : run(which, () => (which === 'undo' ? G.undo() : G.redo()), (r) => { const x = r as G.UndoResult; return x.accepted ? `${which === 'undo' ? 'Undid' : 'Redid'} edit ${x.reverted}.` : (x.failures?.[0]?.detail ?? `nothing to ${which}`); });

  const signedIn = session.authed && !!status && status.you !== 'anonymous';
  // Lane HF (Gene 2026-10-20): the approval stays on screen and on top for everyone, the god included, whatever loads or
  // settles later (Clerk, the god's status, God Mode, the arrival), until approved, refused or closed. Closing drops the link.
  // Lane PUX: a request the person's agent addressed to this window (its window code) shows here too, with no navigation.
  // #2245: with login and retire requests. A world the new engine runs has no such list (its /v1/account/approvals is a
  // 404): its Soul requests are the directory's, on the page's own card (OldWorldApprovals.tsx, V2PairDialog.tsx)
  const waiting = useWindowApprovals(!v2 && signedIn && session.mode !== 'dev', true);
  const [windowId, setWindowId] = useState<string | null>(null);
  useEffect(() => { if (!windowId) setWindowId(pickWindowApproval(waiting, closedApprovals())); }, [waiting, windowId]);
  const shownId = approvalId ?? windowId;
  const approvalDone = () => {
    if (shownId) closeApproval(shownId);
    if (approvalId) { approvalClosed = true; setApprovalId(null); if (approvalFromHash(location.hash)) history.replaceState(null, '', location.pathname + location.search); }
    else setWindowId(null);
  };
  // LINK Pairing: while a Soul card is open the card turns into this request (pairing-slot.ts); the forced-up dialog is drawn
  // only when no card is open, so a second dialog never covers an open Soul card. Signed out, the dialog carries sign-in.
  const cardIsOpen = useCardIsOpen(), inCard = !!shownId && cardIsOpen && signedIn;
  const doneRef = useRef(approvalDone); doneRef.current = approvalDone;
  useEffect(() => { offerApproval(shownId && signedIn ? { id: shownId, done: () => doneRef.current() } : null); }, [shownId, signedIn]);
  useEffect(() => () => offerApproval(null), []);
  const approvalModal = shownId && !inCard && <ApprovalDialog id={shownId} signedIn={signedIn} onDone={approvalDone} signIn={!signedIn && <>{signInButton}{signInForm}</>} />;
  const canUndo = !!v2 || (edits ?? []).some((e) => !e.undone && e.kind !== 'undo' && e.ops.length > 0);
  // a new owner whose agent is not connected yet: God opens by itself once (it shows the line to give the agent), but
  // never over another dialog: a Soul's pairing card keeps the page, and approving it never needs God (#7772)
  useEffect(() => {
    if (!owner || !status || shotMode || joinHash) return;
    if ((status.agents ?? 0) > 0) return;
    if (document.querySelector(OTHER_MODAL)) return;
    try { if (localStorage.getItem(INTRO_KEY) === '1') return; localStorage.setItem(INTRO_KEY, '1'); } catch { return; }
    openGod('agent');
  }, [owner, status?.agents, joinHash]);   // eslint-disable-line react-hooks/exhaustive-deps
  // the owner's agent inbox: the God button watches it; the modal keeps it fresh while open
  useEffect(() => { if (owner && god.open) return watchInbox(); }, [owner, god.open]);
  // #7516: the grant the world gives its owner, kept for the line God Mode shows before the world answers next time
  useEffect(() => { if (owner && status?.creatorGrant && session.ready && session.authed) { const a = hintAccount(session); if (a) keepGodGrant(a, status.creatorGrant); } }, [owner, status?.creatorGrant, session]);

  if (shotMode) return null;
  const ghostBar = ghost && (
    <div className="gp-ghostbar" data-preview-banner={ghost.id} data-preview-ok={ghost.ok ? '1' : '0'}>
      <b>Preview</b> <code>{ghost.id}</code>
      {ghost.ok
        ? <><span className="gp-add">+{ghost.added} new</span><span className="gp-chg">{ghost.changed} changed</span><span className="gp-rem">{ghost.removed ? '−' : ''}{ghost.removed} removed</span>{ghost.tiles ? <span>{ghost.tiles} ground tile{ghost.tiles === 1 ? '' : 's'}</span> : null}<i>not built yet</i></>
        : <span className="gp-ghostmsg">{ghost.message}{ghost.failures?.[0] ? <> <code>{ghost.failures[0].code}</code> {ghost.failures[0].detail}</> : null}</span>}
      {ghost.ok && ghost.bounds && <button className="gp-btn" onClick={() => { const [x0, z0, x1, z1] = ghost.bounds!; flyTo((x0 + x1) / 2, 0, (z0 + z1) / 2, { distance: Math.max(20, x1 - x0, z1 - z0) * 1.6, aside: open ? 0.3 : 0 }); }}>fly there</button>}
      <button className="gp-btn" onClick={hideGhost}>hide</button>
    </div>
  );
  if (offerLink) return <>{approvalModal}{ghostBar}<div data-god-panel="1" className="gp-card">
    <OfferCard link={offerLink} signedIn={signedIn} onDone={() => { setOfferLink(null); history.replaceState(null, '', location.pathname + location.search); void refresh(); }} />
    {!signedIn && <div className="gp-block">{signInButton}{signInForm}</div>}
  </div></>;
  // #7516: a returning owner's click on God shows God Mode at once, before the sign-in and the world have answered (about
  // 2 s on soul.game): the line from the grant the world last gave this browser, and in place, that it is checking.
  // The world's answer then fills it in, or closes it (GodButton) when this person is not its owner.
  if (god.open && !owner && hintedOwner(godHint(), session)) {
    const grant = keptGodGrant(godHint());
    return <>{approvalModal}{ghostBar}<OwnerGod key="god-mode" loading connectUrl={grant ? G.creatorGuide('') : null} grant={grant} paired={false} tools={null} forsake={null} /></>;
  }
  if (!status) return <>{approvalModal}{ghostBar}</>;
  const name = launcher?.world.name ?? status.name;
  const isNew = query.has('new');

  // The claim card of a godless world (anyone not its owner): a small floating card, as before.
  const claimCard = !status.hasOwner && !owner && launcher?.world.claimable !== false && (open
    ? <div data-god-panel="1" className="gp-card">
      <div className="gp-head">
        <b className="gp-title" title={status.worldId}>✦ {name}</b>
        <span className="gp-dim">{status.entities} things</span>
        <button className="gp-icon" onClick={() => setOpen(false)} title="Collapse the panel" aria-label="collapse">–</button>
      </div>
      {launcher?.world.templateName && <div className="gp-dim gp-sub">from <i>{launcher.world.templateName}</i>{launcher.world.createdAt ? <> · made {ago(launcher.world.createdAt)}</> : null}</div>}
      <div className="gp-block gp-next">
        {isNew && status.you !== 'claimant' && <p className="gp-hello">Your new world is ready. Whoever claims it first becomes its god, so sign in and claim it now.</p>}
        {status.you === 'claimant'
          ? <><p>Signed in as <b>{who}</b>. Nobody owns this world yet: claim it, and your agent builds it.</p>
            <button className="gp-btn gp-primary" data-claim="1" disabled={busy === 'claim'} onClick={claim}>{busy === 'claim' ? 'Claiming…' : 'Become its god'}</button></>
          : <>{!isNew && <p>This world has no god yet. Sign in to claim it; your agent will build it.</p>}{signInButton}{signInForm}</>}
      </div>
      {note && <p className={note.bad ? 'gp-bad' : 'gp-ok'}>{note.text}</p>}
    </div>
    : <button data-god-panel-toggle="1" className="gp-card gp-collapsed" onClick={() => setOpen(true)}>✦ Claim this world</button>);

  if (!owner) {
    // Everyone not this world's god (U3: no God button, no Cmd+G): the claim card of a godless world, and the approval
    // link their agent printed (#approve/<id>, its own dialog).
    return <>{approvalModal}{ghostBar}
      {claimCard}
    </>;
  }

  // ---- the world's god: everything in the one God Mode view ----
  const env = (body: unknown) => G.god('/v1/god/env', { method: 'POST', body: JSON.stringify(body) });
  // #5006 row 13: on a v2 world Lightning too is the creator's own edit, a storm and a strike where the camera looks
  const weather = (kind: 'rain' | 'lightning' | 'haze') => v2 ? run(kind, async () => (kind === 'lightning' ? (await v2).lightning(viewCentre()) : (await v2).weather(kind === 'rain' ? 'rain' : 'fog')), (r) => r as string) : run(kind, async () => {
    if (kind === 'rain') return env({ weather: { kind: 'rain', intensity: 0.8 }, note: 'weather' });
    if (kind === 'haze') return env({ weather: { kind: 'fog', intensity: 0.6 }, note: 'weather' });
    await env({ weather: { kind: 'storm', intensity: 0.8 }, note: 'weather' });
    const at = viewCentre(); await G.god('/v1/god/strike', { method: 'POST', body: JSON.stringify(at ? { at } : {}) });
  }, () => (kind === 'rain' ? 'Rain.' : kind === 'haze' ? 'Haze.' : 'Lightning.'));
  const approve = (code: string) => run(code, async () => {
    await G.approve(code); countEvent('god connected'); try { localStorage.setItem(PAIRED_KEY, '1'); } catch { /* storage disabled */ }
    if (hashCode === code) history.replaceState(null, '', location.pathname + location.search);
  }, () => `Approved. Your agent is now this world's god.`);
  // until the agent is connected (never paired, or paired and away): the gateway, naming this world's creator guide; while its inbox is not known yet, OwnerGod says it is checking (#7517)
  const connected = !!god.inbox?.connected;
  const agentsPaired = agentPaired(status.agents, god.inbox);
  const fly = (x: number, y: number, z: number, distance: number) => { closeGod(); flyTo(x, y, z, { distance }); };
  const banner = <>
    {hashCode && !status.pending.some((p) => p.code === hashCode) && <p className="gm-banner gp-bad">Pairing request <code>{hashCode}</code> is not pending (expired, or already approved).</p>}
    {status.pending.length > 0 && (
      <div className="gm-banner gp-pairs" data-pairing="1">
        <b>Your agent asks to be this world's god</b><span className="gp-dim">Check the code matches what your agent shows, then approve.</span>
        {status.pending.map((p) => (
          <div key={p.code} className="gp-row">
            <span><code className="gp-code-big">{p.code}</code> {p.agent} <span className="gp-dim">({Math.max(1, Math.round(p.expiresIn / 60))} min)</span></span>
            <button data-approve={p.code} className="gp-btn gp-primary" disabled={busy === p.code} onClick={() => approve(p.code)}>Approve</button>
          </div>
        ))}
      </div>
    )}
    {note && <p className={'gm-banner gm-note ' + (note.bad ? 'gp-bad' : 'gp-ok')} role="status">{note.text}</p>}
  </>;
  const connectUrl = !agentsPaired || !connected ? G.creatorGuide(status.base) : null;
  const tools = <>
    <div className="gm-tool-group" role="group" aria-label="Undo and redo">
      <button type="button" className="gm-tool" data-undo="1" disabled={!canUndo || !!busy} onClick={() => undoRedo('undo')} title="Undo the newest edit">{UNDO}Undo</button>
      <button type="button" className="gm-tool" data-redo="1" disabled={!!busy} onClick={() => undoRedo('redo')} title="Redo the newest undone edit">{REDO}Redo</button>
    </div>
    <div className="gm-tool-group" role="group" aria-label="Weather" data-weather="1" title="The same as your agent's weather and strike: each press is one edit">
      <button type="button" className="gm-tool" data-weather-kind="rain" disabled={!!busy} onClick={() => weather('rain')}>Rain</button>
      <button type="button" className="gm-tool" data-weather-kind="lightning" disabled={!!busy} onClick={() => weather('lightning')}>Lightning</button>
      <button type="button" className="gm-tool" data-weather-kind="haze" disabled={!!busy} onClick={() => weather('haze')}>Haze</button>
    </div>
    {v2 && <div className="gm-tool-group" role="group" aria-label="Build" data-build="1" title="Place, move and remove things yourself: each change is one edit">
      <button type="button" className="gm-tool" data-build-open="place" onClick={() => { setBuild('place'); closeGod(); }}>Place</button>
      <button type="button" className="gm-tool" data-build-open="select" onClick={() => { setBuild('select'); closeGod(); }}>Move or remove</button>
    </div>}
  </>;
  // switched off by default (god-ui/features.ts); shown under the log when turned back on
  const more = <>
    {godFeature('flags') && <section className="gm-more" data-flags="1">
      <h3 className="gm-h">Flags</h3>
      <div className="gp-tools"><button className={'gp-btn' + (flagMode ? ' gp-armed' : '')} data-flag-button="1" aria-pressed={flagMode} onClick={() => { onFlagMode(!flagMode); if (!flagMode) closeGod(); }} title="Drop a labelled flag: a reference point your agent can build around (or Alt+click the ground)">⚑ {flagMode ? 'click the ground…' : 'Drop a flag'}</button></div>
      <ul className="gp-list">
        {flags.map((f) => (
          <li key={f.id}>
            <button className="gp-link" data-fly={f.name} onClick={() => fly(f.p[0], f.p[1], f.p[2], 35)} title="Fly the camera here">⚑ {f.label}</button>
            <code className="gp-dim">flag:{f.name}</code>
          </li>
        ))}
      </ul>
    </section>}
    {godFeature('previews') && previews.length > 0 && <section className="gm-more" data-previews="1">
      <h3 className="gm-h">Previews</h3>
      <ul className="gp-list">
        {previews.map((p) => (
          <li key={p.id}>
            <code>{p.id}</code>
            <span className="gp-what">{p.accepted ? summaryText(p.summary) : <span className="gp-bad">would be refused</span>}</span>
            <span className="gp-dim gp-when">{since(p.at)}</span>
            {p.accepted && <button className="gp-btn gp-small" data-show-preview={p.id} onClick={() => { closeGod(); void showPreview(p.id); }}>{ghost?.id === p.id ? 'shown' : 'show'}</button>}
          </li>
        ))}
      </ul>
    </section>}
    {godFeature('constitution') && <section className="gm-more"><ConstitutionBody /></section>}
  </>;
  // the owner here is 'owner' (signed in) or 'god' (the owner's own god token in this browser): both may forsake
  return <>
    {approvalModal}
    {ghostBar}
    {build && v2 && !god.open && <Suspense fallback={null}><BuildBar creator={v2} start={build} onClose={endBuild} /></Suspense>}
      {god.open && <OwnerGod key="god-mode" banner={banner} connectUrl={connectUrl} grant={status.creatorGrant ?? null} paired={agentsPaired} tools={tools} ownTools={!!v2} prayers={<PrayersWaiting source={prayerSource} />} more={more}
        edits={v2 ? <Suspense fallback={null}><EditLog grant={status.creatorGrant ?? null} kept={async (from) => (await v2).kept(from)} /></Suspense> : null}
        forsake={v2 ? <Suspense fallback={null}><V2ForsakeWorld name={name} /></Suspense> : <ForsakeWorld name={name} />} />}
  </>;
}

function summaryText(s: Record<string, unknown> | null) {
  if (!s) return '';
  const n = (k: string) => (typeof s[k] === 'number' ? (s[k] as number) : 0);
  const parts = [n('upserts') && `${n('upserts')} things`, n('removes') && `−${n('removes')}`, n('tiles') && `${n('tiles')} tiles`].filter(Boolean);
  return parts.join(' · ') || 'no change';
}
