// A Soul pairing request on a world the new engine runs, shown on the world page itself (Gene, 24 Nov: "the approval card
// used to come up on the world page I was signed in to"). The old page's window approvals (window-approvals.ts) ask the
// world's own /v1/account/approvals, which on a moved world is the old launcher's and never holds the new client's
// request: `node eden.mjs pair <world>` asks the directory (/v1/pair/request). So on such a world the page asks the
// directory instead, every 2 s while it is visible and someone is signed in: `/v1/pair/waiting` lists this world's
// requests asked from the same network as this page in the last ten minutes (a new Soul, or one of the person's own).
// The card shows the request's code to compare with the code the person's own terminal shows (RFC 8628 §5.4, as the
// linked /pair card does); Approve is one click (#6304: no box to tick). Decline answers it (`/v1/pair/decline`): the
// agent's `start` ends at once, saying so; × and Escape only hide it in this tab, and its link still answers it.
// #5006: the request of this world's creator's agent (`souls-god.mjs pair <world> --creator <grant>`) comes up the same
// way, for the world's owner alone: the directory lists it only to the account holding the grant, and this page only
// when the grant is its own world's.
import { useEffect, useRef, useState } from 'react';
import { userAuthHeaders } from '../auth-session.ts';
import { worldKey, worldPath } from '../world-path.ts';
import { requestFollowSoul, soulPresent } from '../follow-soul-request.ts';
import { closeApproval, closedApprovals, WINDOW_POLL_MS } from './window-approvals.ts';
import { countPairing } from '../visitor-counts.ts';
import { accountSoulsOf, v2Approved, v2WorldName } from '../v2-engine/owner-mailbox.ts';
import { v2Creator } from './god-api.ts';
import { nameRefusedLine } from './pair-name.ts';
import { alreadyLine, answeredLine, GOD_APPROVED, godHeading, refusedLine, type Answered } from '../pairing/words.ts';
import { worldTitle } from '../world-title.ts';

/** This page's world name, as its title says it (the launcher's config), for a creator's card (#6304 G1). */
const pageWorldName = () => worldTitle((typeof window === 'undefined' ? undefined : (window as unknown as { __simConfig?: { worldName?: unknown } }).__simConfig)?.worldName, worldKey);
import './approval-card.css';

/** `name`: the name a new Soul's agent asked for (`souls.mjs pair --name`), when it asked for one. */
export type WaitingPair = { code: string; device: string; label: string; soul: string | null; age: number; former: string | null; name?: string | null };
type Directory = { directory: string };

/** The request for `path` at the directory, signed in as the view-token exchange signs in: a provider session as the
 *  bearer, a local `dev:<name>` as the directory's test person (join-api.ts `directoryAccount`). */
async function directoryPost(place: Directory, path: string, body: Record<string, unknown>): Promise<Response | null> {
  const headers = await userAuthHeaders(); if (!headers.authorization) return null;
  const token = headers.authorization.replace(/^Bearer\s+/i, ''), dev = token.startsWith('dev:') ? token.slice(4) : null;
  return fetch(`${place.directory}${path}`, { method: 'POST', headers: { 'content-type': 'application/json', ...(dev ? {} : { authorization: `Bearer ${token}` }) },
    body: JSON.stringify(dev ? { ...body, test_person: dev } : body), cache: 'no-store', credentials: 'omit', referrerPolicy: 'no-referrer' });
}

const CODE = /^[B-DF-HJ-NP-TV-XZ]{4}-[B-DF-HJ-NP-TV-XZ]{4}$/;
/** The directory's list, only well-formed entries (every text in it is the agent's, shown as such). */
export function waitingOf(body: unknown): WaitingPair[] {
  const list = (body as { waiting?: unknown } | null)?.waiting;
  if (!Array.isArray(list)) return [];
  return list.filter((w): w is WaitingPair => !!w && typeof w === 'object' && typeof w.code === 'string' && CODE.test(w.code)
    && typeof w.device === 'string' && typeof w.label === 'string' && typeof w.age === 'number' && Number.isFinite(w.age)
    && (w.soul === null || typeof w.soul === 'string') && (w.former === null || w.former === undefined || typeof w.former === 'string')
    && (w.name === null || w.name === undefined || typeof w.name === 'string'));
}

/** A request of a world's creator's agent: its grant is a creator grant (directoryd `is_creator_grant`). */
export const isCreatorRequest = (w: WaitingPair) => !!w.soul && /^creator-[0-9a-f]{32}-\d+$/.test(w.soul);
/** The request to show: the newest not closed in this tab, a creator's only when its grant is this world's creator grant
 *  (`creator`, the signed-in owner's; null for anyone else). */
export function nextWaiting(list: readonly WaitingPair[], closed: ReadonlySet<string>, creator: string | null): WaitingPair | null {
  return list.find((w) => !closed.has(w.code) && (!isCreatorRequest(w) || (!!creator && w.soul === creator))) ?? null;
}

/** The codes the directory's list held at its last answer, and when (a card still asking reads it: approvedElsewhere). */
let lastWaiting: { codes: ReadonlySet<string>; at: number } | null = null;

/** First run (#5764): a card still asking whose request has left the waiting list was answered somewhere else, most
 *  often on the agent's pairing link. The Soul it made is the one Soul of the person's on this world (`now`) that was
 *  not theirs when the card opened (`before`); null while there is not exactly one. */
export function approvedElsewhere(before: ReadonlySet<string> | null, now: readonly { id: string }[]): string | null {
  if (!before) return null;
  const fresh = now.filter((s) => !before.has(s.id));
  return fresh.length === 1 ? fresh[0].id : null;
}

/** #6304 A3: the card shown (`active`) was replaced: it left the directory's list (`listed`, its last answer) and a
 *  newer request for the same seat (the same grant) is waiting (`next`). That one is shown in its place; the old card
 *  goes. A new Soul's request has no grant to match, and keeps its own card. */
export function replacedBy(active: WaitingPair | null, next: WaitingPair | null, listed: ReadonlySet<string> | null): WaitingPair | null {
  return active && next && listed && next.code !== active.code && !listed.has(active.code) && !!active.soul && next.soul === active.soul ? next : null;
}

/** The newest waiting request this tab has not closed, polled while `enabled` and the page is visible. */
export function useV2WaitingPair(place: Directory | null, enabled: boolean, creator: string | null = null): WaitingPair | null {
  const [shown, setShown] = useState<WaitingPair | null>(null);
  useEffect(() => {
    if (!place || !enabled) { setShown(null); return; }
    let live = true, timer: ReturnType<typeof setTimeout> | undefined, asking = false;
    const tick = async () => {
      clearTimeout(timer);
      if (!live || asking || document.hidden) return;
      asking = true;
      try {
        const r = await directoryPost(place, '/v1/pair/waiting', { world: v2WorldName() ?? worldKey });
        if (!live) return;
        if (r && r.status === 404) return;   // a directory without the list: stop asking
        const list = r?.ok ? waitingOf(await r.json().catch(() => null)) : [];
        if (r?.ok) lastWaiting = { codes: new Set(list.map((w) => w.code)), at: Date.now() };
        const next = nextWaiting(list, closedApprovals(), creator);
        setShown((prev) => (prev?.code === next?.code ? prev : next));
      } catch { /* the directory is unreachable now: ask again */ } finally { asking = false; }
      if (live) timer = setTimeout(() => void tick(), WINDOW_POLL_MS);
    };
    const onVisible = () => { if (!document.hidden) void tick(); };
    document.addEventListener('visibilitychange', onVisible);
    void tick();
    return () => { live = false; clearTimeout(timer); document.removeEventListener('visibilitychange', onVisible); };
  }, [place?.directory, enabled, creator]); // eslint-disable-line react-hooks/exhaustive-deps
  return shown;
}

const clip = (s: string, fallback: string) => s.trim().slice(0, 60) || fallback;
/** The agent as its client names itself ("Claude Code on this computer"); an older client's script name ("souls.mjs",
 *  "agent") reads as "An agent". The device's name is never shown: it is the computer's host name (first day, 25 Nov). */
export const agentWords = (label: string) => (/^(agent|[\w.-]+\.m?js)$/i.test(label.trim()) ? 'An agent' : clip(label, 'An agent'));
const ago = (s: number) => (s < 90 ? `${Math.max(0, Math.round(s))} s ago` : `${Math.round(s / 60)} min ago`);
/** #6304 G1: "5 minutes ago", as Gene's card says it (and the /pair page). */
const askedWords = (s: number) => { const n = s < 90 ? Math.max(0, Math.round(s)) : Math.round(s / 60); return `${n} ${s < 90 ? 'second' : 'minute'}${n === 1 ? '' : 's'} ago`; };

/** A Soul's page id from its grant (v2-engine/bridge.ts `soulIdOf`, not imported: that module is the viewer's). */
const soulIdOf = (grant: string) => `s_${grant.replace(/^soul-/, '').replace(/[^0-9a-z_-]/gi, '_')}`;
/** How long the card says the Soul is arriving before it says why it may take longer. */
export const ARRIVING_MS = 90_000;

/** The card, in the browser's top layer as the old page's approval card (ApprovalDialog.tsx) is. Approved, it says the
 *  Soul is arriving until its body is in this page's picture, then closes and the camera follows it (Gene, 25 Nov: the
 *  card was a dead end, and the 20-30 s before the Soul came showed nothing). A new Soul may be named here. */
export function V2PairDialog({ place, request, onDone }: { place: Directory; request: WaitingPair; onDone: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false), [said, setSaid] = useState<string | null>(null);
  // trial of 0.137: the Name field starts with the name the agent asked for
  const asked = request.soul || request.former ? '' : (request.name ?? '').trim().slice(0, 40);
  const [name, setName] = useState(asked), [soul, setSoul] = useState<string | null>(null), [late, setLate] = useState(false);
  const creator = isCreatorRequest(request), [built, setBuilt] = useState(false);
  // #5914: answered already (on its link, or another tab): what the directory says it was, in place of a refusal
  const [over, setOver] = useState<string | null>(null);
  useEffect(() => {
    const node = ref.current;
    if (!node || typeof node.showModal !== 'function') return;
    try { node.showModal(); node.focus({ preventScroll: true }); } catch { /* not in the document */ }
    // #7772: the card stays on top and clickable whatever opens after it (God Mode, Explore): a modal shown later would
    // take the top layer, and its backdrop the Approve click, so the card shows itself again above it
    const raised = new MutationObserver((changes) => {
      if (!node.open || !changes.some((c) => c.target !== node && c.target instanceof HTMLDialogElement && c.target.open)) return;
      try { node.close(); node.showModal(); } catch { /* left the document */ }
    });
    raised.observe(document.body, { subtree: true, attributes: true, attributeFilter: ['open'] });
    return () => { raised.disconnect(); if (node.open) node.close(); };
  }, [request.code]);
  const close = () => { closeApproval(request.code); onDone(); };
  // approved: wait for the Soul's body in this page's picture, then close and follow it
  useEffect(() => {
    if (!soul) return;
    const started = Date.now();
    const t = setInterval(() => {
      if (soulPresent(soul)) { clearInterval(t); requestFollowSoul(soul, window, true); closeApproval(request.code); onDone(); }
      else if (Date.now() - started > ARRIVING_MS) setLate(true);
    }, 500);
    return () => clearInterval(t);
  }, [soul]); // eslint-disable-line react-hooks/exhaustive-deps
  // first run (#5764): approved on the agent's link (or another tab) while this card still asks. It takes the Soul that
  // approval made, so the wait above closes it and the camera follows that Soul as if Approve were pressed here; a
  // request declined or run out elsewhere closes the card after about 10 s.
  const answering = useRef(false);
  useEffect(() => {
    if (soul || built || creator) return;
    let live = true, before: ReadonlySet<string> | null = null, misses = 0;
    const opened = Date.now();
    const mine = async () => {
      const r = await directoryPost(place, '/v1/account/souls', {});
      const body = r?.ok ? await r.json().catch(() => null) : null;
      return body ? accountSoulsOf(body, v2WorldName() ?? worldKey, soulIdOf) : null;
    };
    void mine().then((l) => { if (live && l) before = new Set(l.map((s) => s.id)); }, () => {});
    const t = setInterval(() => {
      const seen = lastWaiting;
      if (!before || answering.current || !seen || seen.at <= opened || seen.codes.has(request.code)) return;
      void mine().then((l) => {
        if (!live || answering.current || !l) return;
        const id = approvedElsewhere(before, l);
        if (id) { clearInterval(t); setSoul(id); v2Approved(id); }
        else if (++misses >= 5) { clearInterval(t); close(); }
      }, () => {});
    }, WINDOW_POLL_MS);
    return () => { live = false; clearInterval(t); };
  }, [soul, built]); // eslint-disable-line react-hooks/exhaustive-deps
  // #6304: a creator's card whose request left the directory's list (answered on its link, replaced by a newer one, or
  // refused) says how it was answered, as the /pair page does, instead of staying up offering Approve
  useEffect(() => {
    if (!creator || built || over) return;
    let live = true;
    const opened = Date.now();
    const t = setInterval(() => {
      const seen = lastWaiting;
      if (answering.current || !seen || seen.at <= opened || seen.codes.has(request.code)) return;
      clearInterval(t);
      void directoryPost(place, '/v1/pair/show', { code: request.code }).then(async (r) => {
        const body = await r?.json().catch(() => null) as { answered?: Answered } | null | undefined;
        if (!live) return;
        if (r?.status === 410 && body?.answered) setOver(answeredLine(body.answered, { device: false }));
        else close();
      }, () => { if (live) close(); });
    }, WINDOW_POLL_MS);
    return () => { live = false; clearInterval(t); };
  }, [built, over]); // eslint-disable-line react-hooks/exhaustive-deps
  const approve = async () => {
    if (busy) return;
    answering.current = true;
    setBusy(true); setSaid(null);
    try {
      const r = await directoryPost(place, '/v1/pair/approve', { code: request.code, confirm: true });
      const body = await r?.json().catch(() => ({})) as { approved?: boolean; soul?: string; refused?: string; device?: string } | undefined;
      if (r?.ok && body?.approved === true && creator) setBuilt(true);   // no Soul to wait for: the agent builds
      else if (r?.ok && body?.approved === true && typeof body.soul === 'string') {
        countPairing('pair:' + request.code);
        setSoul(soulIdOf(body.soul));
        v2Approved(soulIdOf(body.soul));   // the navbar lists it as arriving at once; its card's box starts now
        // the name the person gave: written beside the arrival, never before it (first day, 28 Nov)
        const given = name.trim();
        if (given && !request.soul && !request.former) {
          void directoryPost(place, '/v1/account/souls/profile', { soul: body.soul, name: given })
            .then(async (n) => { if (n?.ok) return; const why = await n?.json().catch(() => null) as { refused?: string } | null | undefined; setSaid(nameRefusedLine(why?.refused)); })
            .catch(() => setSaid(nameRefusedLine(null)));
        }
      } else if (alreadyLine(body?.refused)) setOver(alreadyLine(body?.refused));
      // #6304 A2: in plain words, with what fixes it; the device's name is never shown here (first day, 25 Nov)
      else setSaid(!r ? 'Sign in first.' : refusedLine(body?.refused ?? r.status));
    } catch { setSaid('The directory could not be reached. Try again.'); } finally { setBusy(false); answering.current = false; }
  };
  // first day (28 Nov): Decline tells the directory, so the agent's `start` ends now instead of waiting out its 90 s
  const decline = async () => {
    if (busy) return;
    answering.current = true;
    setBusy(true); setSaid(null);
    let declined = false, already: string | null = null;
    try {
      const r = await directoryPost(place, '/v1/pair/decline', { code: request.code });
      declined = r?.status === 200;
      if (r && !declined) already = alreadyLine((await r.json().catch(() => null) as { refused?: string } | null)?.refused);
    } catch { /* said below */ }
    setBusy(false);
    answering.current = false;
    if (declined) close(); else if (already) setOver(already); else setSaid('Could not decline. Try again.');
  };
  const fresh = !request.soul && !request.former;
  const what = request.soul ?'reconnect your Soul and control it' : request.former ? 'bring over your Soul from the old client and control it' : 'make a new Soul and control it';
  return <dialog ref={ref} className="ap-dialog" data-pair-dialog={request.code} aria-label="Approve your agent" tabIndex={-1}
    onCancel={(e) => { e.preventDefault(); close(); }}>
    <div className="ap-card" data-pair-request={request.code} data-pair-scope={creator ? 'creator' : 'soul'} data-pair-state={over ? 'answered' : built ? 'approved' : soul ? 'arriving' : 'pending'}>
      <button type="button" className="ap-close" aria-label="Close" onClick={close}>×</button>
      {creator ? <div className="ap-head"><div className="ap-who"><b className="ap-name ap-name-whole" data-pair-heading="1">{godHeading(pageWorldName())}</b></div></div>
        : <div className="ap-head"><div className="ap-who">
        <span className="ap-kicker">{request.soul ? 'Connect your Soul' : 'New Soul'}</span>
        <b className="ap-name">{(soul || asked) && name.trim() ? clip(name, 'Your Soul') : agentWords(request.label)}</b>
      </div></div>}
      {over ? <>
        <p className="ap-line" role="status" data-pair-answered={request.code}>{over}</p>
        <div className="ap-actions"><button type="button" className="ap-btn ap-primary" onClick={close}>Close</button></div>
      </> : built ? <>
        <p className="ap-line" role="status" data-pair-approved="creator">{GOD_APPROVED}</p>
        <div className="ap-actions"><button type="button" className="ap-btn ap-primary" onClick={close}>Close</button></div>
      </> : creator ? <>
        {/* #6304 G1 (Gene, 6 Dec): Code, Device, Asked, then Approve this device and Decline, and nothing more */}
        <dl className="ap-rows">
          <dt>Code</dt><dd className="ap-code" data-pair-code={request.code}><b>{request.code}</b></dd>
          <dt>Device</dt><dd>{clip(request.device, 'a computer')}</dd>
          <dt>Asked</dt><dd>{askedWords(request.age)}</dd>
        </dl>
        <div className="ap-actions">
          <button type="button" className="ap-btn ap-primary" data-pair-approve={request.code} disabled={busy} onClick={() => void approve()}>Approve this device</button>
          <button type="button" className="ap-btn" data-pair-decline={request.code} disabled={busy} onClick={() => void decline()}>Decline</button>
        </div>
      </> : soul ? <>
        <p className="ap-line ap-wait" role="status" data-pair-arriving={soul}><span className="ap-spinner" aria-hidden="true" />Approved. Your Soul is arriving…</p>
        {late && <p className="ap-ask">It appears once its agent joins it to the world; that can take a little longer.</p>}
        <div className="ap-actions">
          <a className="ap-btn ap-primary" data-pair-open={soul} href={`${worldPath}/?follow=1#soul/${soul}`}>Go to your Soul</a>
          <button type="button" className="ap-btn" onClick={close}>Close</button>
        </div>
      </> : <>
        <p className="ap-state"><span className="ap-pairing"><i aria-hidden="true" />Pairing</span><span className="ap-dim">asked {ago(request.age)}</span></p>
        <p className="ap-ask ap-code" data-pair-code={request.code}>Code <b>{request.code}</b>: check it matches the one your terminal shows.</p>
        <p className="ap-ask"><b>{agentWords(request.label)}</b> asks to {what}.</p>
        <p className="ap-warn">Approve only if you started it yourself, just now.</p>
        {fresh && <label className="ap-ask">Name (optional) <input type="text" data-pair-name="1" maxLength={40} value={name} onChange={(e) => setName(e.target.value)} placeholder="its agent can name it later" /></label>}
        <div className="ap-actions">
          <button type="button" className="ap-btn ap-primary" data-pair-approve={request.code} disabled={busy} onClick={() => void approve()}>Approve</button>
          <button type="button" className="ap-btn" data-pair-decline={request.code} disabled={busy} onClick={() => void decline()}>Decline</button>
        </div>
      </>}
      {said && <p className="ap-line ap-bad" role="alert">{said}</p>}
    </div>
  </dialog>;
}

/** The page's part: on a world the new engine runs, with someone signed in, the newest waiting request's card; the card
 *  stays while it is answered (an approved request leaves the waiting list at once). */
export function V2PairApprovals({ place }: { place: Directory }) {
  const [active, setActive] = useState<WaitingPair | null>(null);
  // the world's creator grant, when the signed-in person is its creator: its agent's request shows here too (#5006)
  const [creator, setCreator] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    void v2Creator()?.then((c) => c.who()).then((w) => { if (live && w.creator) setCreator(w.grant); }).catch(() => {});
    return () => { live = false; };
  }, []);
  const waiting = useV2WaitingPair(place, true, creator);
  useEffect(() => {
    if (!active && waiting && !closedApprovals().has(waiting.code)) { setActive(waiting); return; }
    // #6304 A3: a newer request for the same seat replaced the card shown: the old card goes, the newer one shows
    const next = replacedBy(active, waiting, lastWaiting?.codes ?? null);
    if (next && active) { closeApproval(active.code); setActive(next); }
  }, [waiting, active]);
  return active ? <V2PairDialog key={active.code} place={place} request={active} onDone={() => setActive(null)} /> : null;
}
