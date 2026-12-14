#!/usr/bin/env node
// The release's look at the real address (#7383): what a release owner used to do by hand after every deploy, run by
// the release itself (release.yml's job `look`). Two parts, each a list of steps with its seconds:
//
//   look       signed out, headless Chromium: the home page draws, the world is up (its public stream reaches now,
//              #8040: a look that starts while the release restarts the worlds waits for it, on its own clock, before
//              it times the draw), a world draws (the pill says Live and the stream advances), a Soul moves on it, and
//              Sign in's first step answers (the provider's form opens). Read-only.
//   first day  signed in as the marked test person: a fake agent (the served client, `BRAIN_MODE=fake`, no model)
//              pairs a new Soul, the page's own Approve button approves it, the Soul is seen on the page, it is told to
//              walk and the page sees it move, and it is retired at the end (also when a step failed).
//   issue checks  in the same signed-in first day, each under its issue number (#7741): the Soul's look is set from
//              words through the served client and the page draws it changed (#7548); the Soul climbs Eden's ladder and
//              the page has it on the holds (#7454); a click on God in a world the test person owns is timed as
//              god-open-time.mjs times it, against #7516's bar. Each runs whatever the others and the walk gave; a
//              failed one is named in the table and the verdict's issue line, and does not fail the look.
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
// walking on its own) and `not set up` do not fail it, and say so. Steps after a failed first-day step are `skipped`;
// an issue check is skipped only when what it needs is missing (no sign-in, or no Soul standing in the world).
// Every row is a public line: no address beyond the origin, no id, no token. Run tools/proof/publication.mjs anyway.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { isMain } from '../lib/is-main.mjs';
import { godOpenOk, godOpenTakes } from '../god-skill/e2e/god-open-time.mjs';
import { STANDING_WORLD } from './made-worlds.mjs';
import { chromium, launchOptions } from '../world-launcher/deploy/ship/browser.mjs';
import { setupMissing, mintTicket, askProvider, useTicket, retireNamed } from './test-person.mjs';

export { setupMissing, mintTicket, askProvider };

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const secs = (t0) => Math.round((Date.now() - t0) / 100) / 10;

/** How long each step may take, in seconds. */
export const LIMITS = { home: 30, start: 180, world: 120, soulMoves: 30, signIn: 20, pair: 60, approve: 60, see: 120, instruct: 90, remove: 30, look: 60, climb: 150, climbDrawn: 30, god: 60 };
/** #8040: how far (s) a world's public stream may lag now and the world still be up: it publishes its pointer every
 *  half second and the address keeps one a second; a world stopped or starting left its last one behind. */
export const STREAM_BEHIND_S = 10;

/** #8040: how far (s) the world's public stream pointer is behind now: the later of the world time its newest part
 *  ends at (field 4) and the world time it says it is still until (field 7, `quiet_until`: a still world's present, an
 *  asleep world's next due change), against the world time now from its anchor (fields 5 and 6, world time against
 *  wall time). `p`: the pointer's numbered fields (replica::stream::Pointer) as a Map; `nowMs`: wall time. Negative is
 *  ahead (asleep until a due change). → seconds, or null when it is not a pointer. */
export function streamBehind(p, nowMs) {
  const n = (k) => (p?.get?.(k) === undefined ? null : Number(p.get(k)));
  const [to, quiet, world, wall] = [n(4), n(7), n(5), n(6)];
  if (!Number.isFinite(world) || !Number.isFinite(wall)) return null;
  const reach = Math.max(...[to, quiet].filter(Number.isFinite));
  if (!Number.isFinite(reach)) return null;
  const now = world + (nowMs - wall) * 1000;
  return Math.round((now - reach) / 1e5) / 10;
}

/** #8040: waits, at most `ms`, for the world `world` to be up from the outside, as the release left it: its bootstrap
 *  (`/w/<world>/v1/bootstrap`) names its public stream, and the stream's pointer, written by the world itself, reaches
 *  now (streamBehind ≤ STREAM_BEHIND_S). Before it, the look timed a world the release was still restarting against
 *  the draw's own limit. `request`: fetch; `decode`: CBOR bytes → value (maps kept as Maps).
 *  → {up: true, behind} | {up: false, why} (the last thing seen) */
export async function worldUp({ origin, world, ms, every = 2000, request = fetch, decode, now = Date.now }) {
  let why = 'not asked';
  const once = async () => {
    const page = `${origin}/w/${world}/`;
    const b = await request(`${page}v1/bootstrap`, { signal: AbortSignal.timeout(10_000) });
    if (b.status !== 200) { why = `its bootstrap answered ${b.status}`; return null; }
    const stream = (await b.json().catch(() => null))?.stream;
    if (typeof stream !== 'string') { why = 'its bootstrap names no stream'; return null; }
    const r = await request(new URL(`${stream.replace(/\/?$/, '/')}pointer`, page).href, { signal: AbortSignal.timeout(10_000), cache: 'no-store' });
    if (r.status !== 200) { why = `its stream's pointer answered ${r.status}`; return null; }
    let behind = null;
    try { behind = streamBehind(decode(new Uint8Array(await r.arrayBuffer()), { useMaps: true }), now()); } catch { /* not a pointer */ }
    if (behind === null) { why = 'its stream\'s pointer is not one'; return null; }
    if (behind > STREAM_BEHIND_S) { why = `its stream stops ${behind} s ago`; return null; }
    return { up: true, behind };
  };
  const got = await until(async () => once().catch((e) => { why = String(e?.cause?.code ?? e?.message ?? e).split('\n')[0].slice(0, 120); return null; }), ms, every);
  return got ?? { up: false, why };
}

/** The page's CBOR reader (apps/web's cborg), for the stream pointer. */
const cbor = () => import(pathToFileURL(join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'apps', 'web', 'node_modules', 'cborg', 'cborg.js')).href).then((m) => m.decode);

/** The test Soul's name: one word, so a page or an agent never reads it as two. */
export const SOUL_NAME = 'Lookout';
/** Where the test Soul is told to walk, in order; a refusal's own `try` is followed once, as an agent would. */
export const WALK_TO = ['walk:fountain', 'walk:windmill'];

/** #7548: an owner's words for a look, and the settings an agent takes from them (the client's `help looks`). */
export const LOOK_WORDS = 'tall, auburn hair in a bob, a beard, round glasses and a jacket';
export const LOOK_FROM_WORDS = { height: 1.9, hair: 'bob', hair1: 'auburn', facialHair: 'beard', glasses: 'round', top: 'jacket' };

/** #7454: Eden's ladder, climbed to its top (its entry's form `climb`). */
export const CLIMB = 'climb:barn-ladder';

/** #7516, #8017: the world the God Mode row opens, from the directory's answer to the test person's own worlds (`mine`:
 *  {status, body}): the standing world kept for the look, by its name. Without it, the look's world when the test person
 *  owns that one (a local world) or the list is not served; never another world of its own, which a check left behind.
 *  Owning neither is a missing fixture, not a release defect. → {at, owned} | {unproved} */
export function godWorld(world, mine) {
  const listed = mine?.status === 200 && Array.isArray(mine.body?.worlds);
  if (!listed) return { at: world, owned: false };
  const own = mine.body.worlds.map((w) => w?.name).filter((n) => typeof n === 'string');
  const at = [STANDING_WORLD, world].find((n) => own.includes(n));
  return at ? { at, owned: true } : { unproved: `the test person owns no world${own.length ? ` named ${STANDING_WORLD}` : ''}` };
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
  const issues = issueLine(rows);
  return [`The look at ${origin}: ${verdictLine(rows)}`, ...(issues ? ['', issues] : []), '',
    '| part | step | result | s | note |', '|---|---|---|---|---|',
    ...rows.map((r) => `| ${r.issue === undefined ? r.part : `#${r.issue}`} | ${r.step} | ${word[r.result] ?? r.result} | ${r.s ?? ''} | ${String(r.note ?? '').replace(/\|/g, '/').replace(/\s+/g, ' ').slice(0, 200)} |`)].join('\n') + '\n';
}

/** Whether a row decides the look: an issue check (#7741) is reported under its issue and never fails the run. */
const gates = (r) => r.issue === undefined;

/** One line: passed, or which steps failed (the issue checks are on their own line, issueLine). */
export function verdictLine(rows) {
  const failed = rows.filter(gates).filter((r) => r.result === 'fail' || r.result === 'skipped');
  return failed.length ? `FAILED at ${failed.filter((r) => r.result === 'fail').map((r) => `${r.part}: ${r.step}`).join(', ')}` : 'passed';
}

/** The run's exit code: 1 when any step failed. */
export const exitCode = (rows) => (rows.filter(gates).some((r) => r.result === 'fail') ? 1 : 0);

/** The issue checks' line: each issue's result, or null when none ran. */
export function issueLine(rows) {
  const checks = rows.filter((r) => !gates(r));
  return checks.length ? `Issue checks (they do not fail the look): ${checks.map((r) => `#${r.issue} ${r.result}`).join(', ')}` : null;
}

/** The page's Souls as it draws them: [{id, name, doing, p}]. */
function souls(page) {
  return page.evaluate(() => {
    const v = window.__soulsV2, e = window.__soulsEntity ?? window.__simEntity;
    let f = null; try { f = e?.transportFrame?.() ?? null; } catch { /* not yet */ }
    const ents = f?.entities ?? {};
    return v?.souls ? [...v.souls.values()].map((s) => ({ id: s.id, name: s.name ?? null, doing: s.doing ?? null, p: ents[s.entityId]?.p ?? null })) : [];
  }).catch(() => []);
}

/** What the page draws of the Soul named `name`, from the takes it plays: its look (the body the newest chunk draws,
 *  JSON), the most contacts of a line of holds it is on in the chunks held (#7453: each hand and foot on the hold the
 *  world names) and the height of that line's first hold (world m; null without one), or null when the page has no
 *  such Soul. */
function drawnSoul(page, name) {
  return page.evaluate((name) => {
    const v = window.__soulsV2, s = v?.souls ? [...v.souls.values()].find((x) => x.name === name) : null;
    if (!s) return null;
    const takes = (v.takes?.chunks ?? []).map((c) => c.take).filter(Boolean);
    const body = takes.at(-1)?.finalState?.entities?.[s.entityId]?.body;
    let holds = 0, firstHold = null;
    for (const t of takes) for (const c of t.changes ?? []) if (c[1] === s.entityId && c[2] === 'holdLine' && Array.isArray(c[3]?.contacts) && c[3].contacts.length >= holds) {
      holds = c[3].contacts.length;
      const y = c[3].line?.[0]?.[1];
      if (typeof y === 'number') firstHold = y;
    }
    return { look: body ? JSON.stringify(body) : null, holds, firstHold, doing: s.doing ?? null };
  }, name).catch(() => null);
}

/** #7454: whether the drawn Soul is seen on a line of holds: its feet (the drawn body's point) at least as high as the
 *  line's first hold. Measured against the line itself, not against where the Soul stood when told to climb, which can
 *  be other ground than the ladder's. */
export const onTheHolds = (y, firstHold) => typeof y === 'number' && typeof firstHold === 'number' && y >= firstHold - HOLD_SLACK;
/** How far below the first hold's point (m) the drawn feet may be and still be on it: the drawing blends between the
 *  world's samples, a tick at a time. */
export const HOLD_SLACK = 0.05;

/** An act sent by the client; a refusal that names the act to send (`try`) is followed once, as an agent would.
 *  → the act sent and accepted, or null with the refusal's code. */
async function actFollowing(home, act) {
  const w = await home.cli('act', act);
  if (w.ok === true) return { sent: act, sequence: w.sequence };
  const tried = [w.try?.act, ...(w.try?.acts ?? [])].find((x) => typeof x === 'string');
  const t = tried ? await home.cli('act', tried) : null;
  if (t?.ok === true) return { sent: tried, sequence: t.sequence };
  return { sent: null, why: w.code ?? w.refused ?? JSON.stringify(w).slice(0, 80) };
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
  return async (part, step, fn, issue) => {
    const t0 = Date.now();
    let result = 'fail', note = '';
    try { [result, note] = await fn(); } catch (e) { note = String(e?.message ?? e).split('\n')[0].slice(0, 200); }
    const row = { part, step, result, s: secs(t0), note, ...(issue === undefined ? {} : { issue }) };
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
    // #8040: the world's start on its own clock (LIMITS.start), before the draw's (LIMITS.world) begins
    await step('look', `the world is up (/w/${world}/)`, async () => {
      const w = await worldUp({ origin, world, ms: LIMITS.start * 1000, decode: await cbor() });
      return w.up ? ['pass', `its public stream reaches now (${Math.max(0, w.behind)} s behind)`] : ['fail', `not up in ${LIMITS.start} s: ${w.why}`];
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

/** The scripted first day, signed in as the test person. `signIn`: {kind: 'ticket', ticket} | {kind: 'test-person', name}.
 *  → rows */
export async function firstDay({ origin, world, browser, signIn, out, log = console.log, installHome }) {
  const rows = [], step = stepper(rows, log);
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'en-US' });
  const page = await ctx.newPage();
  const shot = (name) => (out ? page.screenshot({ path: join(out, `${name}.png`) }).catch(() => {}) : null);
  const site = `${origin}/w/${world}/`;
  const folder = mkdtempSync(join(tmpdir(), 'look-home-'));
  let home = null, code = null, failed = false, signedIn = false, stood = false;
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
  // #7741: the issue checks, each whatever the others and the walk gave; skipped only when what it needs is missing
  const check = async (issue, name, needs, fn) => {
    if (needs) return step('first day', name, fn, issue);
    rows.push({ part: 'first day', step: name, result: 'skipped', s: null, note: signedIn ? 'no Soul stood in the world' : 'not signed in', issue });
    return false;
  };
  try {
    await run('sign in as the test person', async () => {
      await page.goto(site, { waitUntil: 'domcontentloaded', timeout: 30_000 });
      if (signIn.kind === 'test-person') {
        page.once('dialog', (d) => d.accept(signIn.name).catch(() => {}));
        await page.locator('.account-sign-in').first().click({ force: true, timeout: 15_000 });
      } else {
        const why = await useTicket(page, signIn.ticket);
        if (why) return ['fail', why];
      }
      const ok = await page.waitForSelector('summary.account-avatar', { timeout: 30_000 }).then(() => true, () => false);
      signedIn = ok;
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
      // a test person who owns the world (a local dry run) has God Mode open by itself on a first visit, over the card,
      // whenever the world has loaded: it is closed, and the click tried once more
      const godOver = async () => (await page.locator('dialog[data-god-modal][open]').count()) > 0;
      let err = null;
      for (let k = 0; k < 2; k++) {
        if (await godOver()) { await page.keyboard.press('Escape'); await page.waitForTimeout(300); }
        err = await button.click({ timeout: 10_000 }).then(() => null, (e) => String(e?.message ?? e).split('\n')[0].slice(0, 100));
        if (!err || !await godOver()) break;
      }
      if (err) return ['fail', `Approve (${at.i + 1} of ${at.of}) did not take the click: ${err}`];
      return ['pass', 'the card\'s Approve clicked'];
    });
    await run('see the Soul', async () => {
      await home.cli('start');
      const s = await until(async () => { const x = await home.cli('status'); return x.connected && !x.syncing && x.body ? x : null; }, 90_000, 1000);
      if (!s) return ['fail', 'the client never stood in the world'];
      stood = true;
      const seen = await until(async () => (await souls(page)).find((x) => x.name === SOUL_NAME) ?? null, 30_000, 1000);
      await shot('first-day-seen');
      return seen ? ['pass', `${SOUL_NAME} on the page`] : ['fail', `${SOUL_NAME} stood in the world, not on the page`];
    });
    // #7548 while the Soul stands: a look is not changed while its body is in use (a walk)
    await check(7548, 'a look from words, drawn on the page', stood, async () => {
      const before = (await drawnSoul(page, SOUL_NAME))?.look ?? null;
      const file = join(folder, 'look.json');
      writeFileSync(file, JSON.stringify(LOOK_FROM_WORDS));
      // a look is not changed while the body is in use (the walk may still go on): set again until it is free, as an agent would
      const refusal = (r) => (r.ok === true ? null : r.code ?? r.refused ?? JSON.stringify(r).slice(0, 80));
      const set = await until(async () => { const r = await home.cli('look', 'set', file); return refusal(r) === 'body-change-in-use' ? null : r; }, LIMITS.look * 1000, 2000);
      if (!set || refusal(set)) return ['fail', `look set refused: ${set ? refusal(set) : 'body-change-in-use'}`];
      const now = await until(async () => { const d = await drawnSoul(page, SOUL_NAME); return d?.look && d.look !== before ? d : null; }, LIMITS.look * 1000, 1000);
      // the new body's parts load after the look changes: the picture a few seconds on, for an eye to judge
      if (now) await page.waitForTimeout(4000);
      await shot('first-day-look');
      return now ? ['pass', `"${LOOK_WORDS}": set by the client; the page draws ${SOUL_NAME} in the new look`]
        : ['fail', `"${LOOK_WORDS}": set by the client; the page's look of ${SOUL_NAME} did not change in ${LIMITS.look} s`];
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
  }
  try {
    if (!rows.some((r) => r.issue === 7548)) rows.push({ part: 'first day', step: 'a look from words, drawn on the page', result: 'skipped', s: null, note: 'the first day stopped before it', issue: 7548 });
    await check(7454, 'climb Eden\'s ladder, seen on the holds', stood, async () => {
      const drawnY = async () => (await souls(page)).find((x) => x.name === SOUL_NAME)?.p?.[1] ?? null;
      const a = await actFollowing(home, CLIMB);
      if (!a.sent) return ['fail', `the climb was refused: ${a.why}`];
      // the walk to the ladder has its own time (LIMITS.climb); once the takes have the Soul on the holds, the drawing
      // has its own (LIMITS.climbDrawn): with one clock for both, a long walk left the drawing a second or none
      const t0 = Date.now();
      const on = await until(async () => { const d = await drawnSoul(page, SOUL_NAME); return d?.holds ? d : null; }, LIMITS.climb * 1000, 1000);
      const walked = secs(t0);
      // the takes the page holds can run ahead of what it draws: seen means the drawn Soul's feet are at a hold's height
      let best = null;
      const up = on ? await until(async () => {
        const y = await drawnY();
        if (typeof y === 'number') best = best === null ? y : Math.max(best, y);
        return onTheHolds(y, on.firstHold) ? y : null;
      }, LIMITS.climbDrawn * 1000, 250) : null;
      await shot('first-day-ladder');
      const cm = (y) => `${Math.round((y - on.firstHold) * 100)} cm`;
      if (on && up === null) return ['fail', `${a.sent.split(':')[0]} sent; the takes have ${SOUL_NAME} on the ladder's holds (${on.holds} contacts) after ${walked} s, the page never drew it at a hold's height in ${LIMITS.climbDrawn} s${best === null || on.firstHold === null ? ' (no drawn height)' : ` (highest drawn: ${cm(best)} from the first hold)`}`];
      // not on the holds: how the world ended the climb, from its receipt (its last answer and reason)
      const end = on || a.sequence === undefined ? null : await home.cli('receipt', String(a.sequence)).catch(() => null);
      const last = end?.receipt?.answers?.at(-1) ?? end?.answers?.at(-1) ?? null;
      const why = last ? `; its receipt: ${[last.answer, last.reason ?? last.code ?? last.refused].filter(Boolean).join(' ')}` : '';
      return on ? ['pass', `${a.sent.split(':')[0]} sent; the page draws ${SOUL_NAME} on the ladder's holds (${on.holds} contacts) after ${walked} s, its feet at a hold's height`]
        : ['fail', `${a.sent.split(':')[0]} sent; the page never had ${SOUL_NAME} on the holds in ${LIMITS.climb} s${why}`];
    });
    await check(7516, 'God Mode opens: click to usable, timed', signedIn, async () => {
      const pick = godWorld(world, await account('/v1/worlds/mine', {}));
      if (pick.unproved) return ['unproved', pick.unproved];
      const at = pick.at;
      let takes;
      const ms = (v) => (v === null ? 'never' : `${v} ms`);
      const said = (t) => `${t.kind} shown ${ms(t.shownMs)}, usable ${ms(t.usableMs)}`;
      try { takes = await godOpenTakes(ctx, `${origin}/w/${at}/`, { repeats: 2, waitMs: LIMITS.god * 1000 }); } catch (e) {
        const before = e?.takes?.length ? `${e.takes.map(said).join('; ')}; then ` : '';
        if (!String(e?.message).startsWith('god-open.no-button')) return ['fail', `/w/${at}/: ${before}${String(e?.message ?? e).split('\n')[0].slice(0, 120)}`];
        return ['fail', `/w/${at}/: no God button in ${LIMITS.god} s (${pick.owned ? 'a world the test person owns' : 'the directory serves no list of its own worlds'})`];
      }
      const slowest = takes.flatMap((t) => t.requests).sort((a, b) => b.endMs - b.startMs - (a.endMs - a.startMs))[0];
      const note = `/w/${at}/: ${takes.map(said).join('; ')}`
        + (slowest ? `; slowest request ${slowest.path} ${slowest.endMs - slowest.startMs} ms` : '') + ' (bar: shown within 100 ms, warm usable within 2 s)';
      log(`god open: ${JSON.stringify(takes.map(({ kind, shownMs, usableMs, usable, requests }) => ({ kind, shownMs, usableMs, usable, requests })))}`);
      return [godOpenOk(takes) ? 'pass' : 'fail', note];
    });
  } catch (e) {
    rows.push({ part: 'first day', step: 'issue checks', result: 'fail', s: null, note: String(e?.message ?? e).split('\n')[0].slice(0, 200) });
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
        ({ result, note } = await retireNamed(account, SOUL_NAME, { code }));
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
