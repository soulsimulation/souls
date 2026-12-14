#!/usr/bin/env node
// Retires every live Soul the marked test person owns (#8080): what a stopped first-day walk, film or day run left
// standing in a world. Then archives the check worlds a walk or post-check left running (#8195), through the page's own
// archive (made-worlds.mjs `archiveLeftovers`): every check's world the account still holds, and each world named in
// `--worlds` asked again (one whose archive is pending is off the account's list). Never the release look's standing
// world, never a world that is not a check's (a film's stays). Archive keeps all data; nothing is deleted.
//
// Signed in by a one-time ticket (test-person.mjs), it reads the account's own list, and for each Soul opens its
// world's page, the account panel there, and presses that Soul's Retire, answering the page's question as a person
// does. What was retired is read from the account's list afterwards, never from the page's words: the page can say
// "Not retired" of a Soul the directory retired (#8081).
//
// A retired Soul cannot come back. It acts on no account but the one signed in, which it first checks is the test
// person's. Every live Soul of that account goes, so run it only when nothing is using one: no release's look, film or
// day run. It runs by hand, where the key is: .github/workflows/first-day.yml, `what: retire-leftovers`.
//
//   node tools/release/retire-leftovers.mjs [--site https://soul.game] [--out <dir>] [--worlds god-walk-1,walk-2]
//
// Exit 0 when the account lists no live Soul and every check world asked is archived at the end (also when there was
// none), 1 when a Soul or a world is left, 2 when it cannot sign in or read the list. Every line it prints is a public
// line: Souls' names, Eden and the checks' own worlds by name (a check's log names them too); another world may be
// unlisted, so it is only "another world", or counted.
import { mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { isMain } from '../lib/is-main.mjs';
import { chromium, launchOptions } from '../world-launcher/deploy/ship/browser.mjs';
import { accountPost, signInByTicket } from './test-person.mjs';
import { publicShot } from '../first-day/page.mjs';
import { archiveLeftovers, allArchived } from './made-worlds.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const firstLine = (e) => String(e?.message ?? e).split('\n')[0].slice(0, 120);

/** The page's id of a listed Soul (apps/web/src/v2-engine/bridge.ts `soulIdOf`). */
export const pageIdOf = (grant) => `s_${grant.replace(/^soul-/, '').replace(/[^0-9a-z_-]/gi, '_')}`;
/** The name the account panel gives a listed Soul (apps/web/src/v2-engine/owner-mailbox.ts `accountSoulsOf`). */
export const pageNameOf = (row) => (typeof row.name === 'string' && row.name.trim() ? row.name.trim().slice(0, 60) : 'Your Soul');
/** A listed Soul as a public line says it. */
export const said = (row) => `${pageNameOf(row).replace(/[\p{C}\p{Z}]+/gu, ' ')} (${row.world === 'eden' ? 'Eden' : row.world ? 'another world' : 'no world'})`;

/** The signed-in account's live Souls: the directory lists no retired one. Throws when there is no list, so an
 *  unreadable account is never taken for an empty one. */
export async function liveSouls(account) {
  const r = await account('/v1/account/souls', {});
  if (r?.status !== 200 || !Array.isArray(r.body?.souls)) throw new Error(`the account's Souls could not be read (${r?.status || 'signed out'})`);
  return r.body.souls.filter((s) => typeof s?.soul === 'string').map(({ soul, name, world }) => ({ soul, name: name ?? null, world: world ?? null }));
}

/** Presses Retire once for each live Soul of the account, then reads the account again until it lists none (at most
 *  `waitMs`). `press(row)` is the page's Retire: it answers what the page said, or null. A press that fails stops
 *  nothing, and what it said is kept only for a Soul still listed. → {retired: [row], left: [{...row, why}]} */
export async function retireLeftovers(account, press, { waitMs = 15_000, everyMs = 1000, log = () => {} } = {}) {
  const before = await liveSouls(account);
  log(before.length ? `${before.length} live: ${before.map(said).join(', ')}` : 'the test person has no live Soul: nothing to retire');
  if (!before.length) return { retired: [], left: [] };
  const why = new Map();
  for (const row of before) why.set(row.soul, await Promise.resolve().then(() => press(row)).catch(firstLine));
  let after = await liveSouls(account);
  for (const end = Date.now() + waitMs; after.length && Date.now() < end;) { await sleep(everyMs); after = await liveSouls(account); }
  const still = new Set(after.map((r) => r.soul));
  return { retired: before.filter((r) => !still.has(r.soul)),
    left: after.map((r) => ({ ...r, why: why.has(r.soul) ? why.get(r.soul) ?? 'the page said nothing' : 'it came during the run' })) };
}

/** The page's own Retire for one listed Soul, on its world's page: the account panel's row for exactly that Soul, and
 *  the page's question, accepted only when it asks about that Soul. → what the page said when the row stayed, or null */
export async function pressRetire(page, site, row, { waitMs = 60_000 } = {}) {
  if (!row.world) return 'it is in no world, so no page shows its Retire';
  const id = pageIdOf(row.soul), name = pageNameOf(row);
  // a Soul's link opens the side panel, and the account's own fragment then turns it to the account
  await page.goto('about:blank');
  await page.goto(`${site}/w/${encodeURIComponent(row.world)}/#soul/${encodeURIComponent(id)}`, { waitUntil: 'domcontentloaded', timeout: 30_000 });
  const panel = page.locator('#account-panel'), item = panel.locator(`[data-account-soul="${id}"]`);
  await page.locator('#soul-panel').waitFor({ state: 'visible', timeout: waitMs });
  await page.evaluate(() => { location.hash = '#my soul'; });
  await item.waitFor({ state: 'visible', timeout: waitMs });
  let asked = null;
  const answer = (d) => { asked = d.message(); return (d.type() === 'confirm' && asked.startsWith(`Retire ${name} for good?`) ? d.accept() : d.dismiss()).catch(() => {}); };
  page.on('dialog', answer);
  try {
    await item.getByRole('button', { name: `Retire ${name}`, exact: true }).click({ timeout: 15_000 });
    for (const end = Date.now() + 20_000; Date.now() < end; await sleep(250)) {
      if (!await item.count()) return null;
      const note = await item.locator('[role=status]').textContent({ timeout: 250 }).catch(() => null);
      if (note) return `the page said "${note.trim().slice(0, 100)}"`;
    }
    return asked === null ? 'the page asked nothing' : 'the page still lists it after 20 s';
  } finally { page.off('dialog', answer); }
}

/** The summary's lines for `archiveLeftovers`' answer: each world asked and its answer, each kept one and why, and only
 *  a count of the account's other worlds. */
export function worldLines({ rows, kept, others }) {
  const running = (r) => !allArchived([r]);   // gone, or not the account's to archive, leaves nothing of a check running
  const out = rows.map((r) => (r.answer === 'archived' ? `archived ${r.world}` : `${running(r) ? 'left' : 'not running'} ${r.world}: ${r.answer}`));
  for (const k of kept) out.push(`kept ${k.world}: ${k.why}`);
  if (others) out.push(`kept ${others} other world${others === 1 ? '' : 's'} (not a check's)`);
  const archived = rows.filter((r) => r.answer === 'archived').length, left = rows.filter(running).length;
  out.push(rows.length ? `archived ${archived} check world${archived === 1 ? '' : 's'}${left ? `; ${left} still running` : ''}` : 'no check world to archive');
  return out;
}

export async function main(argv = process.argv.slice(2), env = process.env) {
  const { values } = parseArgs({ args: argv, options: { site: { type: 'string', default: 'https://soul.game' }, out: { type: 'string' }, worlds: { type: 'string', default: '' } } });
  const site = values.site.replace(/\/$/, ''), out = values.out ? resolve(values.out) : null;
  if (out) mkdirSync(out, { recursive: true });
  const browser = await chromium().launch(launchOptions(['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'], env));
  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'en-US' });
    // the account is read in one page and Retire pressed in another, so a world's page that fails loses no reading
    const page = await context.newPage();
    const why = await signInByTicket(page, `${site}/w/eden/`, { env });
    if (why) { console.error(`retire-leftovers: ${why}`); return 2; }
    const who = await page.waitForFunction(() => window.Clerk?.user?.id, null, { timeout: 30_000 }).then((h) => h.jsonValue(), () => null);
    if (who !== env.SIM_FIRST_DAY_USER) { console.error('retire-leftovers: the page is not signed in as the test person; nothing was retired'); return 2; }
    const world = await context.newPage();
    let done;
    try { done = await retireLeftovers((path, body) => accountPost(page, path, body), (row) => pressRetire(world, site, row), { log: console.log }); } catch (e) {
      console.error(`retire-leftovers: ${firstLine(e)}`); return 2;
    }
    for (const r of done.retired) console.log(`retired ${said(r)}`);
    for (const r of done.left) console.log(`left ${said(r)}: ${r.why}`);
    if (out) { await page.reload({ waitUntil: 'domcontentloaded' }).catch(() => {}); await sleep(8000); await publicShot(page, join(out, 'public', 'eden-after.png')); }
    console.log(`retired ${done.retired.length}; the test person has ${done.left.length || 'no'} live Soul${done.left.length === 1 || !done.left.length ? '' : 's'} left`);
    // the check worlds (#8195), once their Souls are gone
    let worlds;
    try { worlds = await archiveLeftovers(page, { again: values.worlds.split(',').map((w) => w.trim()).filter(Boolean) }); } catch (e) {
      console.error(`retire-leftovers: the worlds: ${firstLine(e)}`); return 2;
    }
    for (const line of worldLines(worlds)) console.log(line);
    return done.left.length || !allArchived(worlds.rows) ? 1 : 0;
  } finally {
    await browser.close().catch(() => {});
  }
}

if (isMain(import.meta.url)) process.exitCode = await main();
