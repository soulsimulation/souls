#!/usr/bin/env node
// A world for a live sitting on the real site, owned by the marked test person (#6499, #8291): made from the Empty
// plain, off the public list, its one creator and its named Souls approved by exact request. The creator and the Souls
// run on an operator's machine, which never holds the test person's sign-in; what needs that sign-in runs here, where
// the ticket's key is (.github/workflows/first-day.yml). Nothing here drives a Soul or starts a build. The operator's
// runbook: docs/release.md, "A world for a live sitting".
//
//   in GitHub (what: stage-world, approve with `pairs`, stage-archive):
//     stage-world.mjs make    --world "<Name>" --key <the operator's public key> --out <dir> [--site https://soul.game]
//     stage-world.mjs approve --world <address> [--site …]        the requests in PAIRS: creator=<code>,Ada=<code>
//     stage-world.mjs archive --world <address> [--pending] [--site …]   --pending: ask again an archive that answered pending
//   on the operator's machine:
//     stage-world.mjs key  --dir <folder>                         makes <folder>/key.pem, prints the public key
//     stage-world.mjs open --dir <folder> --file <stage.json>     prints one line: the world's url, its address, its creator grant
//
// The log, the summary and the artifact of a run are public, so:
// - A pairing code is a key while its request waits: any signed-in account that has a new Soul's code can approve it
//   as its own, or decline any request. Codes come in PAIRS (the workflow masks them first) and are never printed.
// - A creator grant names the test person in every world they make. It is not a token (a pairing with it still needs
//   the test person's approval), and older public walk reports hold it; no new line or file adds to them.
// - The world is unlisted, and an address that strangers know lets them walk Souls into the set.
// So the grant and the address leave only sealed to the operator's public key (RSA-OAEP), in stage.json, and every line
// printed names only the Souls and the answer: "the sitting's world" is all it says of the world (`quiet` sees to it).
//
// The world's address is masked in GitHub's log (`::add-mask::` on stderr) as soon as the site names it.
// Approve reads every card before the first approval: one wrong card and none is approved. If an approval itself then
// fails, those before it stay approved (the summary says which are missing).
//
// Exit 0 when everything asked was done, 1 when not (the last line says what is missing).
import { constants, createPrivateKey, createPublicKey, generateKeyPairSync, privateDecrypt, publicEncrypt } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { isMain } from '../lib/is-main.mjs';
import { creatorGrantOf, newWorld, ticketOwner } from '../playtest/rack-bay/staged.mjs';
import { STANDING_WORLD, archiveWorld, isCheckWorld } from './made-worlds.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** The Empty plain: flat grass, entry at the middle. */
export const TEMPLATE = 'empty';
/** The word that stands for the world's creator in PAIRS; every other name there is a Soul's. */
export const CREATOR = 'creator';

/** What a public line calls the world. */
const IT = 'the sitting\'s world';
/** `say`, with every one of `names` (a label, an address; its words, however they are joined) said as "the sitting's world": the last hand on each public
 *  line, for a message made elsewhere. `names` may grow while it runs. */
export const quiet = (say, names) => (line) => say([...names].map((n) => String(n ?? '').split(/[^a-z0-9]+/i).filter(Boolean).join('[^a-z0-9]+')).filter(Boolean)
  .sort((a, b) => b.length - a.length).reduce((l, n) => l.replace(new RegExp(`(?<![a-z0-9])${n}(?![a-z0-9])`, 'gi'), IT), String(line)));

/** A refusal's own name, when the answer carries one that is safe to print. */
const reasonOf = ({ status, body }) => [body?.refused, body?.code].find((x) => /^[a-z][a-z0-9.-]{0,60}$/.test(x ?? '')) ?? `http ${status}`;

// ------------------------------------------------------------------------------------------------ the world

/** The name a new world is given, as the site keeps it. A check's world, the standing world and Eden are never made
 *  here: the first are archived by the checks' clean-up, the others are not a sitting's. */
export function worldName(text) {
  const name = String(text ?? '').trim().replace(/\s+/g, ' '), slug = name.toLowerCase().replace(/ /g, '-');
  if (!/^[a-z0-9][a-z0-9 -]{0,39}$/i.test(name)) throw new Error('the world\'s name is 1 to 40 letters, digits, spaces or dashes');
  if (slug === 'eden' || slug === STANDING_WORLD || isCheckWorld(slug)) throw new Error('that is another world\'s name: give this sitting\'s own');
  return name;
}

/** The rows of the worlds the owner made and still holds, unlisted ones too (the directory's `/v1/worlds/mine`). */
async function ownRows(owner) {
  const r = await owner.post('/v1/worlds/mine');
  if (r.status !== 200 || !Array.isArray(r.body?.worlds)) throw new Error(`the owner's worlds could not be read (${reasonOf(r)})`);
  return r.body.worlds;
}

/** The owner's own world at `world`, which must be a sitting's: from `template`, and off the list. */
export async function stagedRow(owner, world, template = TEMPLATE) {
  const row = world === STANDING_WORLD ? null : (await ownRows(owner)).find((r) => r.name === world);
  if (!row) throw new Error('the test person holds no world for a sitting at that address');
  if (row.template !== template) throw new Error(`that is not a world for a sitting: it was not made from ${template}`);
  if (row.unlisted !== true) throw new Error(`${IT} is on the public list: run stage-world again, which takes it off`);
  return row;
}

/** Whether the public sees `world` listed: the site's list, and its one-world answer. */
async function listed(site, world, request) {
  const get = async (path) => { const r = await request(new URL(path, site), { cache: 'no-store' }); if (!r.ok) throw new Error(`http ${r.status}`); return r.json(); };
  const all = await get('/__sim/worlds.json'), one = await get(`/__sim/worlds/${encodeURIComponent(world)}`);
  if (!Array.isArray(all?.worlds)) throw new Error('no list');
  return all.worlds.some((w) => w.slug === world) || one?.world?.unlisted !== true;
}

/** Makes the world named `name`, or takes the one the owner already made under that name (a run asked again, or one
 *  stopped half way), takes it off the public list and reads that list to see it gone. Fails while it is listed.
 *  → {world: its address, made: whether this call asked for it} */
export async function makeWorld(owner, { site, name, template = TEMPLATE, request = fetch, log = () => {}, known = () => {}, waitMs = 600_000, everyMs = 3000 }) {
  const label = worldName(name), end = Date.now() + waitMs;
  const mine = async () => {
    const same = (await ownRows(owner)).filter((r) => r.label === label);
    if (same.length > 1) throw new Error(`the test person holds ${same.length} worlds of that name: archive one first`);
    return same[0] ?? null;
  };
  let row = await mine(), world = row?.name;
  if (row && row.template !== template) throw new Error(`a world of that name exists and was not made from ${template}: give another name`);
  const made = !row;
  if (made) {
    log(`${IT} is being made`);
    // the site's own words for a refusal may hold the name: only its code is said
    world = await newWorld(owner, { name: label, template, waitMs }).catch((e) => { throw new Error(`${IT} was not made (${/refused (\d+ [a-z0-9.-]*)/.exec(e.message)?.[1].trim() ?? 'it did not start'}): run this again with the same name`); });
  }
  else {
    log(`${IT} exists: no second one is made`);
    // a run that stopped while its world was being placed: the directory goes on placing it, or ends it
    while (row?.ready === false && Date.now() < end) { await sleep(everyMs); row = await mine(); }
    if (!row || row.ready === false) throw new Error(`${IT} was begun earlier and did not start: run this again`);
  }
  known(world);
  let said = null;
  for (let k = 0; k < 5; k++) {
    if (k) await sleep(everyMs);
    const r = await owner.post(`/__sim/worlds/${world}/unlisted`, { unlisted: true });
    said = r.status === 200 && r.body.ok === true && r.body.unlisted === true ? null : reasonOf(r);
    if (said) continue;
    said = await listed(site, world, request).then((on) => (on ? 'the public list still shows it' : null), (e) => `the public list could not be read (${e.message})`);
    if (!said) return { world, made };
  }
  throw new Error(`${IT} was made and is NOT off the public list (${said}): run this again with the same name`);
}

// ------------------------------------------------------------------------------------------------ the approvals

/** PAIRS: `creator=ABCD-EFGH,Ada=JKLM-NPQR` → [{name, code}]. A refusal names the place in the list, never a code. */
export function pairsOf(text) {
  const out = String(text ?? '').split(',').map((s) => s.trim()).filter(Boolean).map((part, i) => {
    const m = /^([\p{L}\p{N}][\p{L}\p{N} '._-]{0,39}?)\s*=\s*([B-DF-HJ-NP-TV-XZ]{4})-?([B-DF-HJ-NP-TV-XZ]{4})$/iu.exec(part);
    if (!m) throw new Error(`request ${i + 1} is not <name>=<code>: ${CREATOR}=ABCD-EFGH for the creator, the Soul's name for a Soul`);
    return { name: m[1].toLowerCase() === CREATOR ? CREATOR : m[1], code: `${m[2]}-${m[3]}`.toUpperCase() };
  });
  if (!out.length) throw new Error(`no request was given: ${CREATOR}=<code>,<Soul>=<code>`);
  for (const k of ['name', 'code']) if (new Set(out.map((p) => p[k].toLowerCase())).size !== out.length) throw new Error(`two requests have the same ${k}`);
  return out;
}

/** Why the request behind a code is not the one wanted, or null. `card` is the directory's own account of it
 *  (`/v1/pair/show`), fixed when it was asked; `grant` is the owner's creator grant. */
export function wrongCard(card, { name }, { world, grant }) {
  const scope = name === CREATOR ? 'creator' : 'soul';
  if (card.scope !== scope) return `it asks for a ${card.scope === 'creator' ? 'creator' : 'Soul'}, not a ${scope === 'soul' ? 'Soul' : scope}`;
  if (card.world !== world) return 'it asks for another world';
  if (scope === 'creator') return grant && card.soul === grant ? null : 'it asks for another person\'s creator';
  if (card.soul || card.former) return 'it asks for a Soul that exists, not a new one';
  return card.name === name ? null : 'it asks for a Soul of another name';
}

/** Approves exactly the requests in `pairs`, each by its own code, for the owner's world `world`. Every card is read and
 *  checked before the first approval: one that is not what was asked for and nothing is approved. → [{name}] */
export async function approvePairs(owner, { world, pairs, template = TEMPLATE, log = () => {} }) {
  await stagedRow(owner, world, template);
  const souls = async () => {
    const r = await owner.post('/v1/account/souls');
    if (r.status !== 200 || !Array.isArray(r.body?.souls)) throw new Error(`the owner's Souls could not be read (${reasonOf(r)})`);
    return r.body.souls.filter((s) => s.world === world);
  };
  const grant = pairs.some((p) => p.name === CREATOR) ? creatorGrantOf(await owner.owned()) : null;
  const here = (await souls()).map((s) => String(s.name).toLowerCase()), wrong = [];
  for (const p of pairs) {
    if (here.includes(p.name.toLowerCase())) { wrong.push(`${p.name}: ${IT} already has this person's Soul of that name`); continue; }
    const r = await owner.post('/v1/pair/show', { code: p.code });
    const why = r.status === 200 ? wrongCard(r.body, p, { world, grant }) : `its request cannot be approved (${reasonOf(r)})`;
    if (why) wrong.push(`${p.name}: ${why}`);
  }
  if (wrong.length) throw new Error(`nothing was approved. ${wrong.join('; ')}`);
  const failed = [], done = [];
  for (const p of pairs) {
    const r = await owner.post('/v1/pair/approve', { code: p.code, confirm: true });
    if (r.status !== 200 || r.body.approved !== true || typeof r.body.soul !== 'string') { failed.push(`${p.name} (${reasonOf(r)})`); continue; }
    done.push({ name: p.name, grant: r.body.soul });
    log(`approved ${p.name === CREATOR ? 'the creator' : p.name} in ${IT}`);
  }
  // the directory's own list, not the answers above, says which Souls the test person now holds here
  const held = await souls();
  for (const d of done) if (d.name !== CREATOR && !held.some((s) => s.soul === d.grant && s.name === d.name)) failed.push(`${d.name} (its approval was answered, but the owner's list does not show that Soul under that name)`);
  if (failed.length) throw new Error(`not approved: ${failed.join(', ')}`);
  return done.map(({ name }) => ({ name }));
}

// ------------------------------------------------------------------------------------------------ the end of it

/** After the sitting: the test person's Souls in `world` are retired, for good, then the world is archived (all data
 *  kept, restorable by an operator). Only the test person's own world for a sitting is asked for: from `template`,
 *  unlisted, never Eden, the standing world or a check's. One whose archive answered `pending` is off the owner's list;
 *  it is asked again only when `pending` says that is what this is (the directory still refuses another's world). */
export async function endWorld(owner, { world, pending = false, template = TEMPLATE, archive = archiveWorld, log = () => {} }) {
  worldName(world);
  if (!(await ownRows(owner)).some((r) => r.name === world)) {
    if (!pending) throw new Error('the test person holds no world for a sitting at that address, so nothing was sent; if an earlier stage-archive of it answered pending, dispatch it again with args=--pending');
  } else {
    await stagedRow(owner, world, template);
    const r = await owner.post('/v1/account/souls');
    if (r.status !== 200 || !Array.isArray(r.body?.souls)) throw new Error(`the owner's Souls could not be read (${reasonOf(r)})`);
    for (const s of r.body.souls.filter((x) => x.world === world)) {
      const gone = await owner.post('/v1/account/souls/retire', { soul: s.soul, confirm: true });
      if (gone.status !== 200) throw new Error(`a Soul in ${IT} was not retired (${reasonOf(gone)}); the world is still there`);
      log(`retired ${s.name ?? 'an unnamed Soul'}`);
    }
  }
  const answer = await archive(owner.page, world, { waitMs: 240_000, everyMs: 5000 });
  if (answer !== 'archived') throw new Error(`${IT} is not archived yet (${answer})${answer === 'pending' ? ': run this again' : ''}`);
  log(`archived ${IT}`);
}

// ------------------------------------------------------------------------------------------------ the delivery to the operator

const oaep = (key) => ({ key, padding: constants.RSA_PKCS1_OAEP_PADDING, oaepHash: 'sha256' });

/** The operator's public key as `key` printed it. */
export function publicKeyOf(text) {
  let key = null;
  try { key = createPublicKey({ key: Buffer.from(String(text ?? ''), 'base64'), format: 'der', type: 'spki' }); } catch { /* said below, never quoted */ }
  if (key?.asymmetricKeyType !== 'rsa' || key.asymmetricKeyDetails.modulusLength < 3072) throw new Error('--key is not a public key made by `stage-world.mjs key`');
  return key;
}
export const seal = (text, key) => publicEncrypt(oaep(key), Buffer.from(text)).toString('base64');
export const unseal = (sealed, pem) => privateDecrypt(oaep(createPrivateKey(pem)), Buffer.from(sealed, 'base64')).toString();

// ------------------------------------------------------------------------------------------------ the commands

export async function main(argv = process.argv.slice(2), env = process.env, { signIn = ticketOwner, say = console.log, request = fetch, template = TEMPLATE,
  mask = (w) => process.stderr.write(`::add-mask::${w}\n`) } = {}) {
  let owner = null;
  const named = argv.indexOf('--world'), names = new Set(named < 0 ? [] : [argv[named + 1]]), tell = quiet(say, names);
  try {
    const { values: v, positionals: [verb] } = parseArgs({ args: argv, allowPositionals: true, options: { site: { type: 'string', default: 'https://soul.game' }, world: { type: 'string' },
      key: { type: 'string' }, out: { type: 'string' }, dir: { type: 'string' }, file: { type: 'string' }, pending: { type: 'boolean', default: false } } });
    const site = v.site.replace(/\/$/, ''), need = (...ks) => { for (const k of ks) if (!v[k]) throw new Error(`${verb} needs --${k}`); };
    if (verb === 'key') {
      need('dir');
      mkdirSync(v.dir, { recursive: true, mode: 0o700 });
      const { publicKey, privateKey } = generateKeyPairSync('rsa', { modulusLength: 3072 });
      // never over a key that a sealed grant may still need
      writeFileSync(join(v.dir, 'key.pem'), privateKey.export({ type: 'pkcs8', format: 'pem' }), { mode: 0o600, flag: 'wx' });
      say(publicKey.export({ type: 'spki', format: 'der' }).toString('base64'));
      return 0;
    }
    if (verb === 'open') {
      need('dir', 'file');
      const { url, grant } = JSON.parse(unseal(JSON.parse(readFileSync(v.file, 'utf8')).sealed, readFileSync(join(v.dir, 'key.pem'))));
      // the line goes into a shell: anyone can seal to a public key, so only an address and a grant are printed
      const world = /^https?:\/\/[a-z0-9.:-]+\/w\/([a-z0-9-]+)\/$/.exec(url)?.[1];
      if (!world || !/^creator-[0-9a-f]+-\d+$/.test(grant)) throw new Error('what is sealed there is not a world and its creator');
      say(`${url} ${world} ${grant}`);
      return 0;
    }
    if (!['make', 'approve', 'archive'].includes(verb)) throw new Error('usage: stage-world.mjs make | approve | archive | key | open (see its header)');
    // what was asked is checked before anyone signs in
    need('world', ...(verb === 'make' ? ['key', 'out'] : []));
    const key = verb === 'make' ? publicKeyOf(v.key) : null, pairs = verb === 'approve' ? pairsOf(env.PAIRS) : null;
    worldName(v.world);
    owner = await signIn(site, tell, env);
    if (verb === 'make') {
      const { world, made } = await makeWorld(owner, { site, name: v.world, template, request, log: tell, known: (w) => { mask(w); names.add(w); } });
      mkdirSync(resolve(v.out), { recursive: true });
      writeFileSync(join(v.out, 'stage.json'), JSON.stringify({ template, unlisted: true, made, sealed: seal(JSON.stringify({ url: `${site}/w/${world}/`, grant: creatorGrantOf(await owner.owned()) }), key) }, null, 1) + '\n');
      tell(`${made ? 'made' : 'kept'} ${IT}, from the Empty plain; it is off the public list; its address and its creator grant are sealed in stage.json`);
    } else if (verb === 'approve') {
      const done = await approvePairs(owner, { world: v.world, pairs, template, log: tell });
      tell(`approved ${done.length} of ${pairs.length} in ${IT}: ${done.map((d) => d.name).join(', ')}`);
    } else await endWorld(owner, { world: v.world, pending: v.pending, template, log: tell });
    return 0;
  } catch (e) {
    tell(`FAILED: ${String(e?.message ?? e).split('\n')[0]}`);
    return 1;
  } finally { await owner?.close?.().catch(() => {}); }
}

if (isMain(import.meta.url)) process.exitCode = await main();
