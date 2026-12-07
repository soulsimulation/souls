// Lane LAP (2026-10-21): the older worlds (/w/eden, mars, littlemartians, toy) show the same approval card as the new
// worlds' god panel (god-ui/ApprovalDialog.tsx): top right, on top, Approve / Refuse, Ask again once a request timed out;
// when the body is ready it closes itself and the Shell's camera follows the new Soul (follow-soul-request.ts). It opens
// from the agent's link (#approve/<id>) or, with no navigation, for a request the person's agent addressed to this window.
// GoatCounter "soul paired" is counted by the card itself (god-ui/ApprovalDialog.tsx -> visitor-counts.ts countPairing).
import { Suspense, useEffect, useState } from 'react';
import { FloatRetry, lazyPart } from './optional-part.tsx';
import { closeApproval, closedApprovals, pickWindowApproval, useWindowApprovals } from './god-ui/window-approvals.ts';
import type { AuthCtx } from './Shell.tsx';
import { v2MailboxPlace } from './v2-engine/owner-mailbox.ts';

const ApprovalDialog = lazyPart('Approval', () => import('./god-ui/ApprovalDialog.tsx').then((m) => m.ApprovalDialog), FloatRetry);
const V2PairApprovals = lazyPart('Approval', () => import('./god-ui/V2PairDialog.tsx').then((m) => m.V2PairApprovals), FloatRetry);

export function OldWorldApprovals({ linkId, auth, accountAuthRequired, onLinkDone }: { linkId: string | null; auth: AuthCtx; accountAuthRequired: boolean; onLinkDone: () => void }) {
  // A world the new engine runs: its Soul requests are the directory's (`eden.mjs pair`), not this world's own list
  const place = v2MailboxPlace();
  if (place) return auth.authed ? <Suspense fallback={null}><V2PairApprovals place={place} /></Suspense> : null;
  return <OldEngineApprovals linkId={linkId} auth={auth} accountAuthRequired={accountAuthRequired} onLinkDone={onLinkDone} />;
}

function OldEngineApprovals({ linkId, auth, accountAuthRequired, onLinkDone }: { linkId: string | null; auth: AuthCtx; accountAuthRequired: boolean; onLinkDone: () => void }) {
  const waiting = useWindowApprovals(auth.authed && accountAuthRequired);
  const [windowId, setWindowId] = useState<string | null>(null);
  useEffect(() => { if (!windowId) setWindowId(pickWindowApproval(waiting, closedApprovals())); }, [waiting, windowId]);
  const shownId = linkId ?? windowId;
  if (!shownId) return null;
  const done = () => { closeApproval(shownId); if (linkId) onLinkDone(); else setWindowId(null); };
  const signIn = !auth.authed && (auth.signInUrl || auth.ready
    ? <button className="ap-btn ap-primary" data-signin="1" onClick={() => { if (auth.signInUrl) location.assign(auth.signInUrl); else auth.login(); }}>Sign in</button>
    : <p>Signing in…</p>);
  return <Suspense fallback={null}><ApprovalDialog id={shownId} signedIn={auth.authed} onDone={done} signIn={signIn} /></Suspense>;
}
