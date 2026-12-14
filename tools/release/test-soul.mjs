// The marked test person's Soul that no model drives: the served client in a home of its own, told each command by a
// check's own code. One way to pair it, approve it on the page, see it stand and retire it, for every check that needs
// one: the release's look (look.mjs) and the first-day walk's company (../first-day/company.mjs, #8225). `home` is the
// client's folder and command (`{folder, cli}`, client-eval/cut-proof.mjs `install`); `page` is a page signed in as the
// test person (test-person.mjs).
import { retireNamed } from './test-person.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** `fn`'s first truthy answer, asked again every `every` ms; after `ms`, its last one. An error is no answer. */
export async function until(fn, ms, every = 500) {
  for (const end = Date.now() + ms; ; await sleep(every)) {
    const v = await fn().catch(() => null);
    if (v || Date.now() >= end) return v;
  }
}

/** Asks for a new Soul named `name` in the world at `site`. → {code, why}: the pairing code its owner approves, or why
 *  none came. */
export async function askPair(home, site, name) {
  const asked = await home.cli('pair', site, '--name', name);
  const code = asked.code ?? null;
  return { code, why: asked.step === 'approve' && code ? null : `pair asked no approval: ${asked.code ?? asked.step ?? JSON.stringify(asked).slice(0, 80)}` };
}

/** Run in the page: which of the Approve buttons for `code` is the one to press, the one shown in a pending card,
 *  as {i, of}; null while none shows. A card for another code (an earlier run's request) is never pressed. */
export function approveAt(code, doc = document) {
  const buttons = [...doc.querySelectorAll('[data-pair-approve]')].filter((b) => b.dataset.pairApprove === code);
  const i = buttons.findIndex((b) => b.getClientRects().length > 0 && !b.disabled && !!b.closest('[data-pair-state="pending"]'));
  return i >= 0 ? { i, of: buttons.length } : null;
}

/** Clicks the Approve `at` (approveAt's answer) of the card for `code`. → null, or why it did not take the click. */
export async function pressApprove(page, code, at) {
  const button = page.locator(`[data-pair-approve="${code}"]`).nth(at.i);
  // a test person who owns the world (a local dry run) has God Mode open by itself on a first visit, over the card,
  // whenever the world has loaded: it is closed, and the click tried once more
  const godOver = async () => (await page.locator('dialog[data-god-modal][open]').count()) > 0;
  let err = null;
  for (let k = 0; k < 2; k++) {
    if (await godOver()) { await page.keyboard.press('Escape'); await page.waitForTimeout(300); }
    err = await button.click({ timeout: 10_000 }).then(() => null, (e) => String(e?.message ?? e).split('\n')[0].slice(0, 100));
    if (!err || !await godOver()) break;
  }
  return err ? `Approve (${at.i + 1} of ${at.of}) did not take the click: ${err}` : null;
}

/** Starts the approved Soul's client. → its status once it stands in the world (at most `ms`), or null. */
export async function standing(home, ms = 90_000) {
  await home.cli('start');
  return until(async () => { const x = await home.cli('status'); return x.connected && !x.syncing && x.body ? x : null; }, ms, 1000);
}

/** An act sent by the client; a refusal that names the act to send (`try`) is followed once, as an agent would.
 *  → the act sent and accepted, or null with the refusal's code. */
export async function actFollowing(home, act) {
  const w = await home.cli('act', act);
  if (w.ok === true) return { sent: act, sequence: w.sequence };
  const tried = [w.try?.act, ...(w.try?.acts ?? [])].find((x) => typeof x === 'string');
  const t = tried ? await home.cli('act', tried) : null;
  if (t?.ok === true) return { sent: tried, sequence: t.sequence };
  return { sent: null, why: w.code ?? w.refused ?? JSON.stringify(w).slice(0, 80) };
}

/** Retires the Soul by its owner, as the page's Retire sends it, and ends its client. Every Soul of the test person's
 *  named so goes, so one an interrupted run left behind goes with it; its own request, when no Approve answered it, is
 *  declined: left waiting, its card was the next look's first card and that look's own request waited behind it
 *  (#7446). `account(path, body)` → {status, body}. → {result: 'pass'|'fail', note} */
export async function retireSoul(home, account, name, code) {
  let said;
  try { said = await retireNamed(account, name, { code }); } catch (e) { said = { result: 'fail', note: String(e?.message ?? e).split('\n')[0].slice(0, 200) }; }
  await home.cli('quit').catch(() => {});
  return said;
}
