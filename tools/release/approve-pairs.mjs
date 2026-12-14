#!/usr/bin/env node
// The owner's hand at pairing for a run whose Souls belong to the marked test person (#6428's day run, a cast on the
// real site): signed in by a one-time ticket (test-person.mjs, as the release look is), on the world's page, it presses
// Approve on each pending Soul card whose name was asked for, until every name is approved or the time is up. A card
// for any other name is left as it is. A creator, or exact requests by code: stage-world.mjs. It runs where the key is: .github/workflows/first-day.yml, `what: approve`.
//
//   node tools/release/approve-pairs.mjs --names "Ada,Bram" [--site https://soul.game] [--world eden] [--minutes 30] [--out <dir>]
//
// Exit 0 when every name was approved, 1 when not, 2 when it cannot sign in. Every line it prints is a public line: the
// names it was given and what it did, no code, id or token.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { isMain } from '../lib/is-main.mjs';
import { chromium, launchOptions } from '../world-launcher/deploy/ship/browser.mjs';
import { signInByTicket } from './test-person.mjs';
import { publicShot } from '../first-day/page.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** The names to approve, lower case, from a comma-separated list. */
export const namesOf = (list) => [...new Set(String(list ?? '').split(',').map((n) => n.trim().toLowerCase()).filter(Boolean))];

/** Run in the page: the pending Soul cards shown, as [{code, name}]. */
export function pendingCards(doc = document) {
  return [...doc.querySelectorAll('[data-pair-request][data-pair-state="pending"]')]
    .filter((c) => c.getClientRects().length && c.dataset.pairScope === 'soul')
    .map((c) => ({ code: c.dataset.pairRequest, name: c.querySelector('.ap-name')?.textContent?.trim() ?? null }));
}

/** Which of `cards` to press: those whose name is wanted and not yet approved. */
export const toApprove = (cards, wanted, approved) => cards.filter((c) => wanted.includes(String(c.name ?? '').trim().toLowerCase()) && !approved.has(String(c.name).trim().toLowerCase()));

export async function main(argv = process.argv.slice(2), env = process.env) {
  const { values } = parseArgs({ args: argv, options: { names: { type: 'string' }, site: { type: 'string', default: 'https://soul.game' }, world: { type: 'string', default: 'eden' },
    minutes: { type: 'string', default: '30' }, out: { type: 'string' } } });
  const wanted = namesOf(values.names);
  if (!wanted.length) { console.error('approve-pairs: --names "<Name>,<Name>"'); return 2; }
  const site = values.site.replace(/\/$/, ''), out = values.out ? resolve(values.out) : null;
  if (out) mkdirSync(out, { recursive: true });
  const browser = await chromium().launch(launchOptions(['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'], env));
  const approved = new Set();
  try {
    const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'en-US' })).newPage();
    // only stills that show no signed-in account leave the job (#8027): the account menu masked
    const shot = (name) => (out ? publicShot(page, join(out, 'public', `${name}.png`)) : null);
    const why = await signInByTicket(page, `${site}/w/${values.world}/`, { env });
    if (why) { console.error(`approve-pairs: ${why}`); return 2; }
    await shot('approve-start');
    console.log(`signed in as the test person; waiting for ${wanted.join(', ')}`);
    for (const end = Date.now() + Number(values.minutes) * 60_000; approved.size < wanted.length && Date.now() < end; await sleep(1500)) {
      const cards = await page.evaluate(pendingCards).catch(() => []);
      for (const card of toApprove(cards, wanted, approved)) {
        const err = await page.locator(`[data-pair-approve="${card.code}"]`).first().click({ timeout: 5000 }).then(() => null, (e) => String(e?.message ?? e).split('\n')[0].slice(0, 100));
        if (err) { console.log(`Approve for ${card.name} did not take the click: ${err}`); continue; }
        approved.add(card.name.trim().toLowerCase());
        console.log(`${new Date().toISOString()} approved ${card.name}`);
        await sleep(1500);
        await shot(`approved-${approved.size}`);
      }
    }
    await shot('approve-end');
  } finally {
    await browser.close().catch(() => {});
  }
  const missing = wanted.filter((n) => !approved.has(n));
  const line = `approved ${approved.size} of ${wanted.length}${missing.length ? `; no card came for ${missing.join(', ')}` : ''}`;
  console.log(line);
  if (out) writeFileSync(join(out, 'approve.json'), JSON.stringify({ wanted, approved: [...approved], missing }, null, 1) + '\n');
  return missing.length ? 1 : 0;
}

if (isMain(import.meta.url)) process.exitCode = await main();
