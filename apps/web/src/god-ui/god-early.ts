// #6303: God Mode came up about 10 s after the page opened. The God button waited for the world's answer (after the
// sign-in loads), and the God modal for the arrival card to go (GodPanel mounted only after `card-done`): a click on
// God before then did nothing. Now a returning owner's button is drawn with the page, from this browser's last answer
// for this world, and the panel mounts the moment God is opened. The world's answer still decides: a hint is only
// shown until the sign-in or the answer says otherwise, and never opens anything by itself.
import { worldKey } from '../world-path.ts';

/** The page's sign-in as far as the hint needs it (auth-session.ts Session). */
export type HintSession = { ready: boolean; authed: boolean; scope?: string | null; label: string | null };

const KEY = `sim.godHint:${worldKey}`;
/** The account a hint is for: the stable scope (an account id, a dev name), else what the page shows. */
export const hintAccount = (s: HintSession): string | null => s.scope ?? s.label ?? null;

/** The account this browser last saw as this world's god, or null. */
export function godHint(): string | null { try { return localStorage.getItem(KEY); } catch { return null; } }
export function keepGodHint(account: string) { try { if (localStorage.getItem(KEY) !== account) localStorage.setItem(KEY, account); } catch { /* storage disabled */ } }
export function dropGodHint() { try { localStorage.removeItem(KEY); } catch { /* storage disabled */ } }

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
