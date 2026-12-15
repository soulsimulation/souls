// The marked test person on a real site, signed in by a one-time ticket (#7383, #8027): the one way every check that
// needs the test person signed in gets there (the release look, the first-day walk, the post-checks, the pairing
// approver). No check ever asks a person to sign in, and no browser profile is kept signed in anywhere.
//
// The ticket is a one-time sign-in token from the provider (Clerk's Backend API, `POST /v1/sign_in_tokens`), minted
// with CLERK_SECRET_KEY for SIM_FIRST_DAY_USER (the test person's provider user id). Both live in GitHub's `production`
// environment and are read only by a job there (release.yml's look, first-day.yml, watch.yml's hourly check): the key never reaches a
// workstation. Neither is ever printed, and an error never carries the key.

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** The environment names a ticket sign-in needs that are not set. */
export function setupMissing(env = process.env) {
  return ['CLERK_SECRET_KEY', 'SIM_FIRST_DAY_USER'].filter((k) => !env[k]);
}

/** A one-time sign-in token for the test person (Clerk Backend API). Its errors never carry the key. */
export async function mintTicket({ secret, user, request = fetch, seconds = 600 }) {
  const r = await request('https://api.clerk.com/v1/sign_in_tokens', {
    method: 'POST', headers: { authorization: `Bearer ${secret}`, 'content-type': 'application/json' },
    body: JSON.stringify({ user_id: user, expires_in_seconds: seconds }),
  });
  const body = await r.json().catch(() => null);
  if (!r.ok || typeof body?.token !== 'string') throw new Error(`the provider refused a sign-in token (${r.status}${body?.errors?.[0]?.code ? ` ${body.errors[0].code}` : ''})`);
  return body.token;
}

async function until(fn, ms, every = 500) {
  for (const end = Date.now() + ms; ; await sleep(every)) {
    const v = await fn().catch(() => null);
    if (v || Date.now() >= end) return v;
  }
}

/** The page's own Sign in: a world page's account menu (`.account-sign-in`), the home page's header (`.lh-signin`,
 *  apps/web/src/god-ui/LauncherHome.tsx). #8291: the home page, where New world is, has no `.account-sign-in`. */
export const SIGN_IN = '.account-sign-in, .lh-signin';
/** Signed in: a world page's account menu, the home page's account button. */
export const SIGNED_IN = 'summary.account-avatar, .lh-avatar';

/** #2516: a world page loads the provider's script only when a sign-in is asked for, so a visitor's page never has
 *  `window.Clerk` (the release look of 0.160 waited 30 s for it); since #2464 the home page does not either. Ask as a
 *  person does: the page's Sign in, and its own dialog's Sign in when it shows one; once the script has loaded, its
 *  sign-in form is closed again, so the ticket signs in instead. → whether the script loaded within `ms`. */
export async function askProvider(page, ms = 30_000) {
  const loaded = (within) => until(() => page.evaluate(() => !!window.Clerk?.loaded), within);
  if (await loaded(1000)) return true;   // a page that loads it by itself (a browser already signed in)
  await page.locator(SIGN_IN).first().click({ force: true, timeout: 15_000 });
  let ok = await loaded(Math.min(10_000, ms));
  if (!ok) {
    const again = page.locator('[role=dialog] button:has-text("Sign in"), dialog button:has-text("Sign in")').first();
    if (await again.count().catch(() => 0)) await again.click({ timeout: 5000 }).catch(() => {});
    ok = await loaded(ms);
  }
  if (ok) await page.evaluate(() => window.Clerk.closeSignIn?.()).catch(() => {});
  return !!ok;
}

/** Signs `page` (and so its whole browser context) in with `ticket`, on the page it is at. → null, or why not. */
export async function useTicket(page, ticket) {
  if (!await askProvider(page)) return 'the provider\'s script did not load in 30 s';
  const err = await page.evaluate(async (ticket) => {
    try {
      const s = await window.Clerk.client.signIn.create({ strategy: 'ticket', ticket });
      if (s.status !== 'complete') return `the sign-in is ${s.status}`;
      await window.Clerk.setActive({ session: s.createdSessionId });
      return null;
    } catch (e) { return String(e?.errors?.[0]?.code ?? e?.message ?? e).slice(0, 120); }
  }, ticket);
  if (err) return `the provider refused the ticket: ${err}`;
  await page.reload({ waitUntil: 'domcontentloaded' });
  return await page.waitForSelector(SIGNED_IN, { timeout: 30_000 }).then(() => null, () => 'still signed out after 30 s');
}

/** The whole sign-in for a check: mints a ticket from `env`, opens `url` in `page` and signs it in. → null, or why not
 *  (a missing setting is named; the key never is). */
export async function signInByTicket(page, url, { env = process.env, request = fetch } = {}) {
  const missing = setupMissing(env);
  if (missing.length) return `${missing.join(' and ')} not set: the ticket sign-in runs in GitHub's production environment (.github/workflows/first-day.yml)`;
  let ticket;
  try { ticket = await mintTicket({ secret: env.CLERK_SECRET_KEY, user: env.SIM_FIRST_DAY_USER, request }); } catch (e) { return e.message; }
  await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 30_000 });
  return useTicket(page, ticket);
}

/** A signed-in POST to the directory (the site's own origin), as the page sends it. `testPerson`: a local world's dev
 *  sign-in name, which the directory takes in place of the provider's token. → {status, body} */
export function accountPost(page, path, body = {}, { testPerson = null } = {}) {
  return page.evaluate(async ({ path, body, name }) => {
    const token = name ? null : await window.Clerk?.session?.getToken?.().catch(() => null);
    if (!name && !token) return { status: 0 };
    const r = await fetch(path, { method: 'POST', cache: 'no-store', headers: { 'content-type': 'application/json', ...(token ? { authorization: `Bearer ${token}` } : {}) },
      body: JSON.stringify(name ? { ...body, test_person: name } : body) });
    return { status: r.status, body: await r.json().catch(() => null) };
  }, { path, body, name: testPerson });
}

/** Retires every Soul of the test person's named `name`, as the page's Retire sends it, so one an interrupted run left
 *  behind goes too; `code`, when given, is the run's own pairing request, declined first (left waiting, its card was
 *  the next run's first card, #7446). `account(path, body)` → {status, body}. → {result: 'pass'|'fail', note} */
export async function retireNamed(account, name, { code = null } = {}) {
  const declined = code ? (await account('/v1/pair/decline', { code })).status === 200 : false;
  const listed = await account('/v1/account/souls', {});
  const named = Array.isArray(listed.body?.souls) ? listed.body.souls.filter((r) => r.name === name) : [];
  let retired = 0;
  for (const r of named) if ((await account('/v1/account/souls/retire', { soul: r.soul, confirm: true })).status === 200) retired++;
  const left = await account('/v1/account/souls', {});
  const still = Array.isArray(left.body?.souls) ? left.body.souls.filter((r) => r.name === name).length : null;
  return { result: still === 0 ? 'pass' : 'fail',
    note: (still === 0 ? `retired ${retired}; the account lists no ${name}` : `retired ${retired}; ${still ?? 'unknown'} left on the account`) + (declined ? '; its unanswered request declined' : '') };
}
