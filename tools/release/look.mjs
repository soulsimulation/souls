#!/usr/bin/env node
// The release's look at the real address (#7383): what a release owner used to do by hand after every deploy, run by
// the release itself (release.yml's job `look`). Two parts, each a list of steps with its seconds:
//
//   look       signed out, headless Chromium: the home page draws, a world draws (the pill says Live and the stream
//              advances), a Soul moves on it, and Sign in's first step answers (the provider's form opens). Read-only.
//   first day  signed in as the marked test person: a fake agent (the served client, `BRAIN_MODE=fake`, no model)
//              pairs a new Soul, the page's own Approve button approves it, the Soul is seen on the page, it is told to
//              walk and the page sees it move, and it is retired at the end (also when a step failed).
//
//   node tools/release/look.mjs [--origin https://soul.game] [--world eden] [--out <dir>] [--md <file>]
//        [--first-day ticket | --first-day test-person:<name>]
//
// --first-day ticket signs the test person in with a one-time sign-in token from the provider (Clerk's Backend API,
// `POST /v1/sign_in_tokens`): CLERK_SECRET_KEY and SIM_FIRST_DAY_USER (the test person's provider user id) from the
// environment. Neither is ever printed. Without them the first day is `not set up` and names what is missing; it does
// not fail the look. --first-day test-person:<name> is a local world's dev sign-in (the page's Sign in asks a name).
// One run at a time holds the test person: another run signed in as it (a playtest's approver, a second look) sees and
// can answer this look's card first (#7446).
//
// A step that fails fails the run (exit 1) and is named in the table; `unproved` (nothing to see, such as no Soul
// walking on its own) and `not set up` do not fail it, and say so. Steps after a failed first-day step are `skipped`.
// Every row is a public line: no address beyond the origin, no id, no token. Run tools/proof/publication.mjs anyway.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { isMain } from '../lib/is-main.mjs';
import { chromium, launchOptions } from '../world-launcher/deploy/ship/browser.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const secs = (t0) => Math.round((Date.now() - t0) / 100) / 10;

/** How long each step may take, in seconds. */
export const LIMITS = { home: 30, world: 120, soulMoves: 30, signIn: 20, pair: 60, approve: 60, see: 120, instruct: 90, remove: 30 };
/** The test Soul's name: one word, so a page or an agent never reads it as two. */
export const SOUL_NAME = 'Lookout';
/** Where the test Soul is told to walk, in order; a refusal's own `try` is followed once, as an agent would. */
export const WALK_TO = ['walk:fountain', 'walk:windmill'];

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

/** Whether any Soul in `b` stands at least `metres` (on the ground plane) from where it stood in `a`, or changed what
 *  it is doing to a walk. `a`, `b`: [{id, p: [x, y, z] | null, doing}] → the moved Soul's name, or null. */
export function movedSoul(a, b, metres = 0.3) {
  const before = new Map(a.map((s) => [s.id, s]));
  for (const s of b) {
    const was = before.get(s.id);
    if (!was) continue;
    if (was.p && s.p && Math.hypot(s.p[0] - was.p[0], s.p[2] - was.p[2]) >= metres) return s.name ?? 'a Soul';
    if (/walk/i.test(s.doing ?? '') && !/walk/i.test(was.doing ?? '')) return s.name ?? 'a Soul';
  }
  return null;
}

/** Rows → the summary's table (Markdown). */
export function table(origin, rows) {
  const word = { pass: 'pass', fail: '**FAIL**', unproved: 'unproved', 'not set up': 'not set up', skipped: 'skipped' };
  return [`The look at ${origin}: ${verdictLine(rows)}`, '',
    '| part | step | result | s | note |', '|---|---|---|---|---|',
    ...rows.map((r) => `| ${r.part} | ${r.step} | ${word[r.result] ?? r.result} | ${r.s ?? ''} | ${String(r.note ?? '').replace(/\|/g, '/').replace(/\s+/g, ' ').slice(0, 200)} |`)].join('\n') + '\n';
}

/** One line: passed, or which steps failed. */
export function verdictLine(rows) {
  const failed = rows.filter((r) => r.result === 'fail' || r.result === 'skipped');
  return failed.length ? `FAILED at ${failed.filter((r) => r.result === 'fail').map((r) => `${r.part}: ${r.step}`).join(', ')}` : 'passed';
}

/** The run's exit code: 1 when any step failed. */
export const exitCode = (rows) => (rows.some((r) => r.result === 'fail') ? 1 : 0);

/** The page's Souls as it draws them: [{id, name, doing, p}]. */
function souls(page) {
  return page.evaluate(() => {
    const v = window.__soulsV2, e = window.__soulsEntity ?? window.__simEntity;
    let f = null; try { f = e?.transportFrame?.() ?? null; } catch { /* not yet */ }
    const ents = f?.entities ?? {};
    return v?.souls ? [...v.souls.values()].map((s) => ({ id: s.id, name: s.name ?? null, doing: s.doing ?? null, p: ents[s.entityId]?.p ?? null })) : [];
  }).catch(() => []);
}

/** The pill's text and the newest tick the page has. */
function liveness(page) {
  return page.evaluate(() => ({ pill: document.querySelector('[data-viewer-status]')?.textContent?.trim() ?? null,
    // the newest tick the stream gave, or the one drawn: a quiet world's stream sends little, but its picture moves on
    tick: Math.max(window.__soulsV2?.takes?.serverTick ?? 0, (window.__soulsEntity ?? window.__simEntity)?.depictedTick ?? 0) || null,
    canvas: !!document.querySelector('canvas') })).catch(() => ({ pill: null, tick: null, canvas: false }));
}

async function until(fn, ms, every = 500) {
  for (const end = Date.now() + ms; ; await sleep(every)) {
    const v = await fn().catch(() => null);
    if (v || Date.now() >= end) return v;
  }
}

/** A step runner: each step returns [result, note] or throws (a fail with the error's first line). */
function stepper(rows, log) {
  return async (part, step, fn) => {
    const t0 = Date.now();
    let result = 'fail', note = '';
    try { [result, note] = await fn(); } catch (e) { note = String(e?.message ?? e).split('\n')[0].slice(0, 200); }
    const row = { part, step, result, s: secs(t0), note };
    rows.push(row);
    log(`${part} / ${step}: ${result} (${row.s} s) ${note}`);
    return result === 'pass';
  };
}

/** The signed-out look. → rows */
export async function look({ origin, world, browser, out, log = console.log }) {
  const rows = [], step = stepper(rows, log);
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'en-US' });
  const page = await ctx.newPage();
  const shot = (name) => (out ? page.screenshot({ path: join(out, `${name}.png`) }).catch(() => {}) : null);
  try {
    await step('look', 'the home page draws', async () => {
      const r = await page.goto(`${origin}/`, { waitUntil: 'domcontentloaded', timeout: LIMITS.home * 1000 });
      if (r?.status() !== 200) return ['fail', `the home page answered ${r?.status()}`];
      const n = await until(async () => { const k = await page.locator('[data-home-hero] , [data-world]').count(); return k >= 2 ? k : null; }, LIMITS.home * 1000);
      await shot('look-home');
      const worlds = await page.locator('[data-world]').count();
      return n ? ['pass', `its hero and ${worlds} worlds listed`] : ['fail', `no hero or no world listed in ${LIMITS.home} s`];
    });
    let live = false;
    await step('look', `a world draws (/w/${world}/)`, async () => {
      const r = await page.goto(`${origin}/w/${world}/`, { waitUntil: 'domcontentloaded', timeout: 30_000 });
      if (r?.status() !== 200) return ['fail', `the world's page answered ${r?.status()}`];
      const first = await until(async () => { const l = await liveness(page); return l.canvas && /^Live/.test(l.pill ?? '') && l.tick ? l : null; }, LIMITS.world * 1000, 1000);
      if (!first) { const l = await liveness(page); await shot('look-world'); return ['fail', `not Live in ${LIMITS.world} s (the pill says ${JSON.stringify(l.pill)}${l.canvas ? '' : ', no canvas'})`]; }
      const later = await until(async () => { const l = await liveness(page); return l.tick > first.tick ? l : null; }, 15_000, 1000);
      await shot('look-world');
      live = !!later;
      return later ? ['pass', 'Live, and its stream advances'] : ['fail', 'Live, but its stream did not advance in 15 s'];
    });
    await step('look', 'a Soul moves', async () => {
      if (!live) return ['fail', 'the world did not draw'];
      const a = await souls(page);
      if (!a.length) return ['unproved', 'no Soul in the world: the first day\'s walk is the check'];
      const moved = await until(async () => movedSoul(a, await souls(page)), LIMITS.soulMoves * 1000, 1000);
      return moved ? ['pass', `${a.length} Souls; one walked`] : ['unproved', `${a.length} Souls, none moved by itself in ${LIMITS.soulMoves} s: the first day's walk is the check`];
    });
    await step('look', 'Sign in answers', async () => {
      if (!/\/w\//.test(page.url())) await page.goto(`${origin}/w/${world}/`, { waitUntil: 'domcontentloaded', timeout: 30_000 });
      const form = () => until(async () => {
        for (const f of page.frames()) {
          if (await f.locator('input[type=email]:visible, input[name=identifier]:visible, input[name=emailAddress]:visible, input[autocomplete=username]:visible').count().catch(() => 0)) return true;
        }
        return null;
      }, LIMITS.signIn * 1000);
      const button = page.locator('.account-sign-in').first();
      if (!await button.waitFor({ state: 'visible', timeout: LIMITS.signIn * 1000 }).then(() => true, () => false)) return ['fail', 'no Sign in on the page'];
      await button.click({ force: true, timeout: 10_000 });
      let ok = await form();
      if (!ok) {
        const again = page.locator('[role=dialog] button:has-text("Sign in"), dialog button:has-text("Sign in")').first();
        if (await again.count()) { await again.click({ timeout: 5000 }).catch(() => {}); ok = await form(); }
      }
      await shot('look-sign-in');
      return ok ? ['pass', 'the provider\'s sign-in form opens'] : ['fail', `no sign-in form in ${LIMITS.signIn} s`];
    });
  } finally {
    await ctx.close().catch(() => {});
  }
  return rows;
}

/** Run in the page: which of the Approve buttons for `code` is the one to press, the one shown in a pending card,
 *  as {i, of}; null while none shows. A card for another code (an earlier run's request) is never pressed. */
export function approveAt(code, doc = document) {
  const buttons = [...doc.querySelectorAll('[data-pair-approve]')].filter((b) => b.dataset.pairApprove === code);
  const i = buttons.findIndex((b) => b.getClientRects().length > 0 && !b.disabled && !!b.closest('[data-pair-state="pending"]'));
  return i >= 0 ? { i, of: buttons.length } : null;
}

/** #2516: a world page loads the provider's script only when a sign-in is asked for, so a visitor's page never has
 *  `window.Clerk` (the release look of 0.160 waited 30 s for it). Ask as a person does: the page's Sign in, and its own
 *  dialog's Sign in when it shows one; once the script has loaded, its sign-in form is closed again, so the ticket
 *  signs in instead. → whether the script loaded within `ms`. */
export async function askProvider(page, ms = 30_000) {
  const loaded = (within) => until(() => page.evaluate(() => !!window.Clerk?.loaded), within);
  await page.locator('.account-sign-in').first().click({ force: true, timeout: 15_000 });
  let ok = await loaded(Math.min(10_000, ms));
  if (!ok) {
    const again = page.locator('[role=dialog] button:has-text("Sign in"), dialog button:has-text("Sign in")').first();
    if (await again.count().catch(() => 0)) await again.click({ timeout: 5000 }).catch(() => {});
    ok = await loaded(ms);
  }
  if (ok) await page.evaluate(() => window.Clerk.closeSignIn?.()).catch(() => {});
  return !!ok;
}

/** The scripted first day, signed in as the test person. `signIn`: {kind: 'ticket', ticket} | {kind: 'test-person', name}.
 *  → rows */
export async function firstDay({ origin, world, browser, signIn, out, log = console.log, installHome }) {
  const rows = [], step = stepper(rows, log);
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'en-US' });
  const page = await ctx.newPage();
  const shot = (name) => (out ? page.screenshot({ path: join(out, `${name}.png`) }).catch(() => {}) : null);
  const site = `${origin}/w/${world}/`;
  const folder = mkdtempSync(join(tmpdir(), 'look-home-'));
  let home = null, code = null, failed = false;
  const run = async (name, fn) => {
    if (failed) { rows.push({ part: 'first day', step: name, result: 'skipped', s: null, note: 'an earlier step failed' }); return false; }
    const ok = await step('first day', name, fn);
    failed = !ok;
    return ok;
  };
  // a signed-in POST to the directory (the site's own origin), as the page sends it
  const account = (path, body) => page.evaluate(async ({ path, body, name }) => {
    const token = name ? null : await window.Clerk?.session?.getToken?.().catch(() => null);
    if (!name && !token) return { status: 0 };
    const r = await fetch(path, { method: 'POST', cache: 'no-store', headers: { 'content-type': 'application/json', ...(token ? { authorization: `Bearer ${token}` } : {}) },
      body: JSON.stringify(name ? { ...body, test_person: name } : body) });
    return { status: r.status, body: await r.json().catch(() => null) };
  }, { path, body, name: signIn.kind === 'test-person' ? signIn.name : null });
  try {
    await run('sign in as the test person', async () => {
      await page.goto(site, { waitUntil: 'domcontentloaded', timeout: 30_000 });
      if (signIn.kind === 'test-person') {
        page.once('dialog', (d) => d.accept(signIn.name).catch(() => {}));
        await page.locator('.account-sign-in').first().click({ force: true, timeout: 15_000 });
      } else {
        if (!await askProvider(page)) return ['fail', 'the provider\'s script did not load in 30 s'];
        const err = await page.evaluate(async (ticket) => {
          try {
            const s = await window.Clerk.client.signIn.create({ strategy: 'ticket', ticket });
            if (s.status !== 'complete') return `the sign-in is ${s.status}`;
            await window.Clerk.setActive({ session: s.createdSessionId });
            return null;
          } catch (e) { return String(e?.errors?.[0]?.code ?? e?.message ?? e).slice(0, 120); }
        }, signIn.ticket);
        if (err) return ['fail', `the provider refused the ticket: ${err}`];
        await page.reload({ waitUntil: 'domcontentloaded' });
      }
      const ok = await page.waitForSelector('summary.account-avatar', { timeout: 30_000 }).then(() => true, () => false);
      await shot('first-day-signed-in');
      return ok ? ['pass', 'the account menu shows'] : ['fail', 'still signed out after 30 s'];
    });
    await run('pair (the served client, a fake agent)', async () => {
      home = await installHome(site, folder);
      const asked = await home.cli('pair', site, '--name', SOUL_NAME);
      code = asked.code ?? null;
      return asked.step === 'approve' && code ? ['pass', 'the client asks the owner\'s approval'] : ['fail', `pair asked no approval: ${asked.code ?? asked.step ?? JSON.stringify(asked).slice(0, 80)}`];
    });
    await run('approve on the page', async () => {
      // the Approve of the look's own pending card, as shown (approveAt); an earlier request's card is never pressed
      const at = await until(() => page.evaluate(approveAt, code), LIMITS.approve * 1000);
      await shot('first-day-card');
      if (!at) return ['fail', `no approval card on the page in ${LIMITS.approve} s`];
      const button = page.locator(`[data-pair-approve="${code}"]`).nth(at.i);
      const err = await button.click({ timeout: 10_000 }).then(() => null, (e) => String(e?.message ?? e).split('\n')[0].slice(0, 100));
      if (err) return ['fail', `Approve (${at.i + 1} of ${at.of}) did not take the click: ${err}`];
      return ['pass', 'the card\'s Approve clicked'];
    });
    await run('see the Soul', async () => {
      await home.cli('start');
      const s = await until(async () => { const x = await home.cli('status'); return x.connected && !x.syncing && x.body ? x : null; }, 90_000, 1000);
      if (!s) return ['fail', 'the client never stood in the world'];
      const seen = await until(async () => (await souls(page)).find((x) => x.name === SOUL_NAME) ?? null, 30_000, 1000);
      await shot('first-day-seen');
      return seen ? ['pass', `${SOUL_NAME} on the page`] : ['fail', `${SOUL_NAME} stood in the world, not on the page`];
    });
    await run('instruct it: a walk, seen on the page (a Soul moves)', async () => {
      const before = (await souls(page)).filter((x) => x.name === SOUL_NAME);
      let sent = null;
      for (const act of WALK_TO) {
        const w = await home.cli('act', act);
        const tried = w.ok === true ? null : [w.try?.act, ...(w.try?.acts ?? [])].find((x) => typeof x === 'string');
        if (w.ok === true) { sent = act; break; }
        if (tried && (await home.cli('act', tried)).ok === true) { sent = tried; break; }
      }
      if (!sent) return ['fail', 'no walk was accepted'];
      const moved = await until(async () => movedSoul(before, (await souls(page)).filter((x) => x.name === SOUL_NAME), 1), LIMITS.instruct * 1000, 1000);
      await shot('first-day-walk');
      return moved ? ['pass', `${sent.split(':')[0]} sent; the page shows it moving`] : ['fail', `${sent.split(':')[0]} sent; it did not move on the page in ${LIMITS.instruct} s`];
    });
  } catch (e) {
    rows.push({ part: 'first day', step: 'run', result: 'fail', s: null, note: String(e?.message ?? e).split('\n')[0].slice(0, 200) });
  } finally {
    // the test Soul is retired, also when a step failed: by the owner, as the page's Retire sends it. Every Soul of the
    // test person's named so goes, so one an interrupted run left behind goes with it.
    const t0 = Date.now();
    let note = 'no Soul was made';
    let result = 'pass';
    if (home && code) {
      try {
        // its own request, when no Approve answered it, is declined: left waiting, its card was the next look's first
        // card and that look's own request waited behind it (#7446)
        const declined = (await account('/v1/pair/decline', { code })).status === 200;
        const listed = await account('/v1/account/souls', {});
        const rows2 = Array.isArray(listed.body?.souls) ? listed.body.souls.filter((r) => r.name === SOUL_NAME) : [];
        let retired = 0;
        for (const r of rows2) if ((await account('/v1/account/souls/retire', { soul: r.soul, confirm: true })).status === 200) retired++;
        const left = await account('/v1/account/souls', {});
        const still = Array.isArray(left.body?.souls) ? left.body.souls.filter((r) => r.name === SOUL_NAME).length : null;
        result = still === 0 ? 'pass' : 'fail';
        note = (still === 0 ? `retired ${retired}; the account lists no ${SOUL_NAME}` : `retired ${retired}; ${still ?? 'unknown'} left on the account`) + (declined ? '; its unanswered request declined' : '');
      } catch (e) { result = 'fail'; note = String(e?.message ?? e).split('\n')[0].slice(0, 200); }
      await home.cli('quit').catch(() => {});
    }
    rows.push({ part: 'first day', step: 'remove the test Soul', result, s: secs(t0), note });
    log(`first day / remove the test Soul: ${result} ${note}`);
    await ctx.close().catch(() => {});
    rmSync(folder, { recursive: true, force: true });
  }
  return rows;
}

export async function main(argv = process.argv.slice(2), env = process.env) {
  const { values } = parseArgs({ args: argv, options: { origin: { type: 'string', default: 'https://soul.game' }, world: { type: 'string', default: 'eden' },
    out: { type: 'string' }, md: { type: 'string' }, 'first-day': { type: 'string' } } });
  const origin = values.origin.replace(/\/$/, ''), world = values.world, out = values.out ? resolve(values.out) : null;
  if (out) mkdirSync(out, { recursive: true });
  const browser = await chromium().launch(launchOptions(['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']));
  let rows;
  try {
    rows = await look({ origin, world, browser, out });
    const fd = values['first-day'];
    if (fd === 'ticket') {
      const missing = setupMissing(env);
      if (missing.length) rows.push({ part: 'first day', step: 'all', result: 'not set up', s: null, note: `${missing.join(' and ')} not set (docs/release.md#the-look)` });
      else {
        const t0 = Date.now();
        let ticket = null;
        try { ticket = await mintTicket({ secret: env.CLERK_SECRET_KEY, user: env.SIM_FIRST_DAY_USER }); } catch (e) { rows.push({ part: 'first day', step: 'sign in as the test person', result: 'fail', s: secs(t0), note: e.message }); }
        if (ticket) rows.push(...await firstDay({ origin, world, browser, out, signIn: { kind: 'ticket', ticket }, installHome: (await import('../client-eval/cut-proof.mjs')).install }));
      }
    } else if (fd?.startsWith('test-person:')) {
      rows.push(...await firstDay({ origin, world, browser, out, signIn: { kind: 'test-person', name: fd.slice('test-person:'.length) }, installHome: (await import('../client-eval/cut-proof.mjs')).install }));
    } else if (fd) throw new Error(`--first-day ${fd}: ticket or test-person:<name>`);
  } finally {
    await browser.close().catch(() => {});
  }
  const md = table(origin, rows);
  if (values.md) writeFileSync(values.md, md);
  if (out) writeFileSync(join(out, 'look.json'), JSON.stringify({ origin, world, verdict: verdictLine(rows), rows }, null, 1) + '\n');
  console.log(`\n${md}`);
  return exitCode(rows);
}

if (isMain(import.meta.url)) process.exitCode = await main();
