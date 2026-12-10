// #6303: God Mode came up about 10 s after the page opened. The God button waited for the world's answer (after the
// sign-in loads), and the God modal for the arrival card to go (GodPanel mounted only after `card-done`): a click on
// God before then did nothing. Now a returning owner's button is drawn with the page, from this browser's last answer
// for this world, and the panel mounts the moment God is opened. The world's answer still decides: a hint is only
// shown until the sign-in or the answer says otherwise, and never opens anything by itself.
import { worldKey } from '../world-path.ts';
import { BASE } from '../base-path.ts';
import { worldKeyFrom } from '../snapshot-prefetch.ts';
import { local } from '../browser-storage.ts';

/** The page's sign-in as far as the hint needs it (auth-session.ts Session). */
export type HintSession = { ready: boolean; authed: boolean; scope?: string | null; label: string | null };

const PREFIX = 'sim.godHint:';
const KEY = PREFIX + worldKey;
/** The account a hint is for: the stable scope (an account id, a dev name), else what the page shows. */
export const hintAccount = (s: HintSession): string | null => s.scope ?? s.label ?? null;

/** The account this browser last saw as this world's god, or null. */
export function godHint(): string | null { try { return localStorage.getItem(KEY); } catch { return null; } }
export function keepGodHint(account: string) { try { if (localStorage.getItem(KEY) !== account) localStorage.setItem(KEY, account); } catch { /* storage disabled */ } }
/** #6461: the browser that makes a world keeps its maker's hint for it, so the new world's page draws God from its first
 *  paint as for a returning owner. `account` is what `hintAccount` will give on that world's page. */
export function keepGodHintFor(world: string, account: string) { try { local()?.setItem(PREFIX + world, account); } catch { /* storage full */ } }
/** #6461: after "New world" is made (LauncherHome), before the browser goes to it: keep the maker's hint under the account
 *  the world's page will name them by (`hintAccount` there): a local sign-in is `dev:<name>`; a provider sign-in is the
 *  account the world's own sign-in check answers (ClerkBridge asks the same `/v1/account/session`). An address off this
 *  origin or not a world, or an account not known, writes nothing; the world's answer then brings God as before. */
export async function keepMakersHint(url: string, made: { mode: string; creator?: string; headers: Record<string, string> }) {
  const to = new URL(url, location.href), world = worldKeyFrom(to.pathname, BASE);
  if (to.origin !== location.origin || !to.pathname.startsWith(`${BASE}/w/${world}`)) return;
  if (made.mode === 'dev') { if (made.creator) keepGodHintFor(world, `dev:${made.creator}`); return; }
  if (!made.headers.authorization) return;
  try {
    const r = await fetch(`${BASE}/w/${world}/v1/account/session`, { headers: made.headers, cache: 'no-store', signal: AbortSignal.timeout(1500) });
    const d: unknown = await r.json();
    const account = d !== null && typeof d === 'object' ? (d as { accountId?: unknown }).accountId : null;
    if (r.ok && typeof account === 'string' && account.startsWith('acct_')) keepGodHintFor(world, account);
  } catch { /* not known in time: nothing kept */ }
}
export function dropGodHint() { try { localStorage.removeItem(KEY); localStorage.removeItem(GRANT); } catch { /* storage disabled */ } }

/** #7516: the creator grant the world last gave this browser's owner (its agent's line), kept with the hint's account,
 *  so God Mode opened before the world answers again shows the line at once. Pairing with it still asks the owner. */
const GRANT = 'sim.godGrant:' + worldKey;
export function forgetGodGrant() { try { localStorage.removeItem(GRANT); } catch { /* storage disabled */ } }
export function keepGodGrant(account: string, grant: string) { try { const v = JSON.stringify({ account, grant }); if (localStorage.getItem(GRANT) !== v) localStorage.setItem(GRANT, v); } catch { /* storage disabled */ } }
/** #7516: whether the creator socket may ask the world's exchange without the directory's view first: only for the
 *  hint's own signed-in account (anyone else is checked against the view, as before). */
export const asksExchangeFirst = (hint: string | null, s: HintSession): boolean => s.ready && s.authed && hintedOwner(hint, s);
export function keptGodGrant(account: string | null): string | null {
  try { const k = JSON.parse(localStorage.getItem(GRANT) ?? 'null') as { account?: unknown; grant?: unknown } | null; return account && k?.account === account && typeof k.grant === 'string' ? k.grant : null; } catch { return null; }
}

/** Whether the hint draws the God button now: there is one, the page is not known to be signed out, and a known
 *  sign-in is the hint's own account. While the sign-in is still loading the hint stands (a status read before it is
 *  an anonymous one and says nothing about this person). */
export function hintedOwner(hint: string | null, s: HintSession): boolean {
  if (!hint) return false;
  if (!s.ready) return true;
  return s.authed && hintAccount(s) === hint;
}

/** What to keep after the world's answer for a signed-in page: the owner's account, or nothing. A page still signing
 *  in, or signed out, keeps the hint (signed out, `hintedOwner` draws nothing from it). */
export function hintAfter(owner: boolean, s: HintSession, hint: string | null): string | null {
  if (!s.ready || !s.authed) return hint;
  return owner ? hintAccount(s) : null;
}

/** LiveWorld: the God panel (and its modal) mounts after the arrival card as before, or at once when God is opened on a
 *  new world (the click must not wait for the card, #6303). */
export function godPanelNow(o: { newWorld: boolean; entityWorld: boolean; afterCard: boolean; open: boolean }): boolean {
  return (o.entityWorld && o.afterCard) || (o.newWorld && o.open);
}
