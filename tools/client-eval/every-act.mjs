#!/usr/bin/env node
// Every act a world's things offer, tried once from the client (#7172). On a local world of a template (fake minds),
// Souls paired through the pinned client (`v2/client/release.json`, served as a world serves it: `/v1/config`,
// `soul.mjs`) try each act every kind of thing offers, by the words an agent would use: `catalog` lists the kinds and
// their offers, `find <kind words>` names the nearest one, `find <its name>` must name it again, the Soul walks there
// (`walk:<id> gait=run`), then `act <offer>:<id> --wait`, a text argument filled with a word and a part with the
// thing's first part, each read to its end from its receipt (`finish`). An act refused while another of the same thing's acts is
// still to come is tried once more after them (`lie` before `get_up`, `take` before `eat`). Between kinds the Soul is
// put back to standing, empty-handed.
//
// Each row is one of:
//   done      the world took it and ended it, or took it and it goes on (`ongoing`: a nap), then stopped
//   refused   refused by a rule the world states: a code in RULES, with its reason and a way out (`wayOut`, #8123)
//   defect    refused with no usable reason or no way out, a code not in RULES, an act offered to nobody, an argument the offer
//             cannot be given (`argDefect`), a hang, a walk that never arrives, a thing `find` cannot name, a kind
//             with things but none the catalog can point to
//
//   node tools/client-eval/every-act.mjs run --dir .local/<fresh> [--template worlds/templates/eden-2026.json]
//     [--seats 6] [--kinds eden:bed,eden:sofa] [--out <table.json>] [--md <table.md>]
//   node tools/client-eval/every-act.mjs table <table.json> --dir <its run dir> [--out <t.json>] [--md <t.md>]
//     (judge a finished run again from its seats' command logs, after RULES changed)
//   --add <addition.json>: the world's creator first adds those kinds and things (library-growth/addition.mjs, #8645)
//   --requests <requests.json>: in place of the sweep, scripted Souls make those requests (library-growth/requests.mjs)
//   SOUL_CLIENT_RELEASE=<dist>/release.json serves a client built from soulsimulation/soul (`node tools/release.mjs
//     build --version <v> --out <dist>`) in place of the pinned one (#7282)
//
// The engine comes from the shared build (v2/tools/dev/engine-build.mjs); everything is on loopback under --dir.
// `--out` keeps no addresses or ids beyond the world's own thing ids; run tools/proof/publication.mjs on it before it
// leaves the machine.
import { spawn, execFileSync } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { connect } from 'node:net';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';

export const TEMPLATE = 'worlds/templates/eden-2026.json';
const NAMES = ['Wren', 'Otto', 'Ada', 'Bea', 'Cal', 'Dot', 'Eli', 'Fay', 'Gus', 'Hal'];
/** Offers that are not acts at the thing: `walk` is how the Soul gets there. */
const NOT_ACTS = new Set(['walk']);
/** The longest one command may take before it counts as a hang. */
const COMMAND_MS = 150_000;

/** Refusal codes that state a rule of the world: the reason is the world's, and a Soul can act on it. Anything
 *  refused with a code not here is a defect until someone decides it states a rule. Keep each with its why. */
export const RULES = {
  'not-permitted': 'who may do it, as the kind says ("who may: whoever holds it"), with a `try` that makes it so',
  field_differs: 'the thing is not in the state the act needs (a lamp at full brightness, a closed chest), with a fix',
  not_held: 'the act needs the thing in hand (a book to read), with a `try` to pick it up',
  not_holding_kind: 'the act needs another thing in hand (a watering can to water)',
  'thing.none-selected': 'the act needs a held thing of a sort (a bowl to serve into, a letter to post)',
  no_free_hand: 'the hands are full',
  hand_not_empty: 'the act needs empty hands (knot work, a coffee grinder), with `next: put down what you hold`',
  'out-of-reach': 'the part the act touches is out of reach from where the Soul stands, with how far',
  'boarding-frame-away': 'a ride is away from its stop, with when it is back',
  'resource-held': 'the body is busy (aboard a boat, seated), with how to free it',
  already_linked: 'the thing already has who the act would add (someone in the bed)',
  not_linked: 'the act needs someone in a part first (a player for white)',
  slot_taken: 'the place the act needs is taken',
  'round-blocked': 'going round a held point, something is in the way: the nearest thing, with its id and distance, or the edge of the ground, with where the Soul stopped (#7569)',
  'no-place-to-stand': 'the world found at its start that no body can stand where the act walks to (a boat moored out on open water), so it is refused before any walk',
  'arg-missing': 'the act needs an argument its offer\'s usage names (`thing=<id>`), and the sweep had none to give',
  'held-by-another': 'the thing is in another Soul\'s hand, with who and what to ask (`next: ask <them> to give it`)',
  not_enough: 'an amount the act takes is not there (a drill press out of cutter uses), with what it has, what the act takes, and the world\'s own next step: the act that refills it, else another thing like it (#8531)',
  no_room: 'an amount the act puts in has no room (a creel already holding its fish), with the room, the amount, and the world\'s own next step: the act that empties it, else another thing like it (#8531)',
  'thing-missing': 'the thing is not in the world (gone since it was seen, a loaf cut up, or never was), with the world\'s own next step: find one like it (#8531)',
  'thing-reserved': 'another Soul\'s act holds the thing for now, with who holds it and the next step (`next: wait until it is free, then ask again`, #8722)',
};

/** Codes whose stated reason is itself what to do (go round the thing named, board elsewhere): no `try` is needed. */
const SAID_ENOUGH = new Set(['round-blocked', 'no-place-to-stand']);
/** #8531: codes that state a rule only by the next step in the world's own words. The client's `try` is no way for
 *  them: before the world said one, it named another cell of the same spent press, refused the same way. */
const NEXT_IN_WORDS = new Set(['not_enough', 'no_room', 'thing-missing']);
/** A refusal's `try` as words: the client gives a string (`plan 'wait 9s' 'act board:<id>'`) or {act} / {command}. */
export const tryOf = (a) => { const t = a?.try ?? a?.receipt?.try; return t == null ? null : typeof t === 'string' ? t : t.act ?? t.command ?? null; };
const formOf = (t) => (t ? String(t).replace(/^plan '/, '').split(/[: ']/)[0] : null);
const IN_HAND = /^(take|pick_up|get|find)$/;
/** #8123: a refusal is by a stated rule only when it says what is wrong AND names a way an agent can take: a `fix`, a
 *  `try` that addresses what it refused (a thing to take for a hand rule, a wait for a ride away), or the next step in
 *  its words. → null, or the defect's why */
export function wayOut(code, said, { fix = null, tried = null, final = false, shown = null } = {}) {
  const words = typeof said === 'string' ? said : '', form = formOf(tried);
  // words no agent reads (`need 0 (unlinked) {...}`, a body's short id `a2:0`) count only when a way is named anyway
  const raw = /^need \d+ \(/.test(words) || /(^|[\s,])[0-9a-f]{2}:\d+\b/.test(words);
  if (SAID_ENOUGH.has(code) || /\bnext: |ends it|try again/.test(words)) return null;
  // (`shown`: the words of an act the client stopped itself, whose `said` is R2's facts)
  if (NEXT_IN_WORDS.has(code)) return /\bnext: /.test(String(shown ?? '')) ? null : 'no-way-named';
  if (code === 'boarding-frame-away') return /wait/.test(String(tried ?? '')) ? null : 'no-way-named';
  // a state the world itself brings in time names waiting as the way out (`changes.met_in_s`, #8184); one it will not
  // bring names the field that will be lacking and what it must be (`changes.stops`), the world's rule: as data, or in
  // the world's words (#8188)
  const stops = said?.changes?.stops;
  if (code === 'field_differs' && (Number.isSafeInteger(said?.changes?.met_in_s) || /"met_in_s":\d/.test(words) ||
    (typeof stops?.field === 'string' && stops?.wanted && typeof stops.wanted === 'object') || /"stops":\{[^{}]*"field":"[^"]+"[^{}]*"wanted":\{/.test(words) ||
    /will be refused: its .+ must be /.test(words))) return null;
  if (code === 'not_held' || code === 'not_holding_kind' || code === 'thing.none-selected' || (code === 'not-permitted' && /whoever holds it/.test(words))) return IN_HAND.test(form ?? '') ? null : 'hand-try-elsewhere';
  if (code === 'out-of-reach') return /stand at/.test(words) ? null : 'reach-no-way';
  // a state the act needs: a form that sets it (`fix`, or a `try` other than a take, which sets no state), or the word
  // that what the act does already holds, so no act is needed (`already`, #8183), or that no act of any kind makes it so,
  // so this one cannot be done on this thing (`final`, #8532: a carved blank is not blank again)
  if (code === 'field_differs') return fix || (form && !IN_HAND.test(form)) || said?.already === true || final ? null : raw ? 'raw-words' : 'state-no-way';
  return (fix || form) && !raw ? null : raw ? 'raw-words' : 'no-way-named';
}

/** The kind's words, as an agent would say them: `eden:floor_lamp` → `floor lamp`. */
export const kindWords = (kind) => String(kind).split(':').at(-1).replace(/[_-]+/g, ' ').trim();

/** The verdict for one try's answer (`a`: the client's JSON answer to `act … --wait`, or a stand-in for a hang). */
export function judge(a, rules = RULES, { actor = null } = {}) {
  if (!a || a.hang) return { result: 'defect', why: 'hang', reason: `no answer in ${COMMAND_MS / 1000} s` };
  if (a.phase === 'done' || (a.phase === 'running' && !a.stillRunning)) return { result: 'done', phase: a.phase };
  if (a.stillRunning) return { result: 'defect', why: 'unfinished', reason: 'still running when the sweep stopped waiting' };
  // stopped on the Soul's machine (nothing sent): the world's rule the client checked, in `dropped`, and its fix
  const local = a.code === 'stopped-locally' ? a.dropped?.[0] : null;
  const refusal = a.receipt?.answers?.find((x) => x.answer === 'refused');
  const code = local?.reason ?? a.code ?? refusal?.reason ?? a.refused ?? null;
  // soulsimulation/soulsimulation#8435: a client from soul#346 on says a dropped act's detail in words and keeps R2's
  // object as `facts`; an earlier one gave the object as `detail`. The rules read the object, the reason the words.
  const said = local ? local.facts ?? local.detail : a.detail ?? a.why ?? refusal?.detail ?? null;
  const shown = local && typeof local.detail === 'string' ? local.detail : said;
  const detail = shown == null || shown === '' ? null : typeof shown === 'string' ? shown : JSON.stringify(shown);
  const tried = tryOf(a);
  const fix = local?.fix?.form ? `fix: ${local.fix.form}` : tried ? `try: ${tried.replace(/[0-9a-f]{32}-\d+/g, '<id>')}` : null;
  const reason = [detail, fix].filter(Boolean).join('; ').slice(0, 200);
  if (!code) return { result: 'defect', why: 'no-reason', reason: JSON.stringify(a).slice(0, 160) };
  // a detail of one bare word is the name of what is missing (`into`, `thing`), not a reason (#8123)
  if (!detail || (typeof said === 'string' && !/\s/.test(said.trim()))) return { result: 'defect', why: 'no-usable-reason', code, reason };
  // refused for being what the act would make it (its own sleeper, say): the act should be taken or be a no-op
  if (actor && code === 'already_linked' && detail.startsWith(`${actor} (`)) return { result: 'defect', why: 'already-its-own', code, reason };
  // offered, but no Soul may ever do it (`who: nobody`, it happens on its own): an offer an agent cannot take
  if (/^who may: nobody/.test(detail)) return { result: 'defect', why: 'offered-to-nobody', code, reason };
  if (!Object.hasOwn(rules, code)) return { result: 'defect', why: 'unruled-refusal', code, reason };
  const no = wayOut(code, said, { fix: local?.fix?.form ?? null, tried, final: local?.final === true, shown: detail });
  return no ? { result: 'defect', why: no, code, reason } : { result: 'refused', code, reason };
}

/** The last JSON line of a command's output, or null. */
function lastJson(text) {
  for (const line of String(text).trim().split('\n').reverse()) { try { return JSON.parse(line); } catch { /* a link line */ } }
  return null;
}

function runNode(args, { env, cwd, timeoutMs = COMMAND_MS }) {
  return new Promise((ok) => {
    const p = spawn(process.execPath, args, { cwd, env, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = '', hung = false;
    const t = setTimeout(() => { hung = true; p.kill('SIGKILL'); }, timeoutMs);
    p.stdout.on('data', (d) => { out += d; });
    p.stderr.on('data', (d) => { err += d; });
    p.on('close', (code) => { clearTimeout(t); ok({ code, out, err, hung }); });
  });
}

/** The world's address as a world serves its agents: the pinned client's set (`/v1/config`, `soul.mjs`, …) from
 *  `served` (a folder, or a function giving it, so a run can switch the served release), everything else (the
 *  gateway's socket included) passed to `upstream`. → {url, close} */
export async function front(served, upstream) {
  const { answer } = await import(pathToFileURL(join(REPO_ROOT, 'v2/client/served/serve.mjs')).href);
  const up = new URL(upstream);
  const server = createServer(async (req, res) => {
    const a = req.method === 'GET' || req.method === 'HEAD' ? answer(typeof served === 'function' ? served() : served, new URL(req.url, 'http://x').pathname) : null;
    if (a) { res.writeHead(a.status, { 'content-type': a.type }); return res.end(a.body); }
    const chunks = [];
    for await (const c of req) chunks.push(c);
    try {
      const r = await fetch(new URL(req.url, up), { method: req.method, redirect: 'manual', body: chunks.length ? Buffer.concat(chunks) : undefined,
        headers: Object.fromEntries(['content-type', 'authorization', 'accept'].filter((h) => req.headers[h]).map((h) => [h, req.headers[h]])) });
      res.writeHead(r.status, { 'content-type': r.headers.get('content-type') ?? 'text/plain' });
      res.end(Buffer.from(await r.arrayBuffer()));
    } catch { res.writeHead(502); res.end(); }
  });
  server.on('upgrade', (req, sock, head) => {
    const to = connect(Number(up.port), up.hostname, () => {
      to.write([`${req.method} ${req.url} HTTP/1.1`, ...Object.entries(req.headers).map(([k, v]) => `${k}: ${k === 'host' ? up.host : v}`), '', ''].join('\r\n'));
      if (head?.length) to.write(head);
      sock.pipe(to).pipe(sock);
    });
    to.on('error', () => sock.destroy()); sock.on('error', () => to.destroy());
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  return { url: `http://127.0.0.1:${server.address().port}`, close: () => { server.closeAllConnections?.(); server.close(); } };
}

/** One Soul paired the ordinary way through the pinned client at `site` (the world's page), approved by its own test
 *  owner on the directory, started, standing in the world. → {name, cli(...words), log} */
export async function pairSeat({ client, site, directory, dir, name, waitMs = 90_000 }) {
  const folder = join(dir, 'seats', name.toLowerCase());
  mkdirSync(folder, { recursive: true });
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: join(folder, '.souls'), BRAIN_MODE: 'fake' };
  const log = join(folder, 'commands.jsonl');
  const cli = async (...words) => {
    const t = Date.now();
    const r = await runNode([client, ...words], { cwd: folder, env });
    const answer = r.hung ? { hang: true } : lastJson(r.out) ?? { ok: false, raw: (r.out + r.err).slice(-300) };
    appendFileSync(log, JSON.stringify({ at: t, ms: Date.now() - t, words, answer }) + '\n');
    return answer;
  };
  const asked = await cli('pair', site, '--name', name);
  if (asked.step !== 'approve') throw new Error(`${name}: pairing asked no approval: ${JSON.stringify(asked).slice(0, 300)}`);
  const ok = await fetch(new URL('/v1/pair/approve', directory), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: asked.code, confirm: true, test_person: `every-act-${name.toLowerCase()}` }) });
  if (ok.status !== 200) throw new Error(`${name}: the owner's approval answered ${ok.status}`);
  await cli('start');
  for (const until = Date.now() + waitMs; Date.now() < until; await new Promise((r) => setTimeout(r, 500))) {
    const s = await cli('status');
    if (s.connected && !s.syncing && s.body) return { name, cli, folder };
  }
  throw new Error(`${name}: the paired Soul did not arrive in ${waitMs / 1000} s`);
}

/** Every kind the catalog lists, all pages: [{kind, count, nearest, offers}] */
export async function catalog(seat) {
  const kinds = [];
  for (let cursor = null, n = 0; n < 50; n++) {
    const page = await seat.cli('catalog', ...(cursor != null ? ['--cursor', String(cursor)] : []));
    kinds.push(...(page.kinds ?? []));
    const next = /--cursor (\d+)/.exec(String(page.next ?? ''))?.[1];
    if (!next) break;
    cursor = next;
  }
  return kinds;
}

/** Back to standing, empty-handed, in nothing. */
async function settle(seat) {
  await seat.cli('stop');
  const look = await seat.cli('look');
  if (!/^standing/.test(String(look.doing ?? 'standing'))) await seat.cli('act', 'rise', '--wait');
  for (const line of look.in ?? []) {
    const id = /leave ([0-9a-f]{32}-\d+)/.exec(String(line))?.[1];
    if (id) await seat.cli('leave', id);
  }
  for (const held of heldIds(look.holding)) await seat.cli('set-down', held, 'here');
}

/** The ids of what `look` says the Soul holds (`nothing`, or [{id, name, kind}]). */
export const heldIds = (holding) => (Array.isArray(holding) ? holding.map((h) => h?.id).filter(Boolean) : []);

/** The names of the arguments an offer's usage gives as optional: `[bike=<id>]`. */
export const optionalArgs = (usage) => [...String(usage ?? '').matchAll(/\[(\w+)=/g)].map((m) => m[1]);

/** An argument refusal that is the offer's fault, not a rule: an argument its usage gives as optional refused as
 *  missing (`[stand=<slot>]`), or a part (`room=<part>`) whose names no read lists (the part ids `inspect` gives are
 *  refused `arg-type`). → {result, why} or {} */
export function argDefect(code, detail, usage) {
  if (code !== 'arg-missing' && code !== 'arg-type') return {};
  const arg = String(detail ?? '');
  if (code === 'arg-missing' && optionalArgs(usage).includes(arg)) return { result: 'defect', why: 'optional-arg-required' };
  if (arg && String(usage ?? '').includes(`${arg}=<part>`)) return { result: 'defect', why: 'part-names-unlisted' };
  return {};
}

/** The arguments an agent would fill from the offer alone (its `params` and usage): a text with a word, a part with the
 *  thing's first part (`inspect`'s `related.parts`). Ids and slots of other things are left to the world to ask for. */
export function argsFor(offer, parts = []) {
  const optional = optionalArgs(offer?.usage), out = [];
  for (const [name, p] of Object.entries(offer?.params ?? {})) {
    if (optional.includes(name)) continue;
    if (p?.type === 'text') out.push(`${name}=hello`);
    // A part takes one of the names its offer lists (`params.<name>.of`, soul#158); an older client lists none, and
    // the thing's first part id is sent (refused arg-type: #7195).
    else if (p?.type === 'part' && p.of?.length) out.push(`${name}=${p.of[0]}`);
    else if (p?.type === 'part' && parts[0]?.id) out.push(`${name}=${parts[0].id}`);
  }
  return out;
}

/** A thing an argument's selector wants in hand (`select.in: held`, #6217), fetched as an agent would from the facts:
 *  of its `kind`, the nearest `find` names; with no kind, the nearest thing beside `near` (inspect's `related.near`)
 *  that offers `take`. The Soul takes it and walks back to `near`. → the taken thing's id, or null */
export async function fetchHeld(seat, select, near) {
  let id = null;
  if (select?.kind) {
    const kinds = [select.kind].flat();
    for (const k of kinds) { id = ((await seat.cli('find', kindWords(k))).found ?? []).find((r) => r.kind === k && r.id)?.id ?? null; if (id) break; }
  } else {
    // what lies on the things nearby (a table's parts) before those things themselves; never a holder (a thing with
    // places or parts of its own, as a shelf whose `take` takes from it)
    const nearby = ((await seat.cli('inspect', near)).related?.near ?? []).slice(0, 8), on = [];
    for (const r of nearby) on.push(...((await seat.cli('inspect', r.id)).related?.parts?.rows ?? []));
    for (const r of [...on, ...nearby].slice(0, 16)) {
      const l = await seat.cli('inspect', r.id);
      if ((l.offers ?? []).some((o) => o.name === 'take') && !l.slots?.length && !l.related?.parts?.rows?.length) { id = r.id; break; }
    }
  }
  if (!id) return null;
  const took = judge(await finish(seat, await seat.cli('act', `take:${id}`, '--wait')));
  await finish(seat, await seat.cli('act', `walk:${near}`, 'gait=run', '--wait'));
  return took.result === 'done' ? id : null;
}

/** The longest a Soul waits on one act after the client's own wait (`stillRunning` after 60 s): a long walk first. */
const FINISH_MS = 240_000;

/** An act's answer as it ends: the client's `--wait` answers `stillRunning` after 60 s, so its receipt is read until
 *  the world ends it (`receipt`: done; `refused`, with its reason). Still going at FINISH_MS: `ongoing`, done when the
 *  world accepted it (an act that lasts: a nap, stargazing), a hang when it never did. */
export async function finish(seat, a, { ms = FINISH_MS, every = 3000 } = {}) {
  if (!a?.stillRunning || !Number.isInteger(a.sequence)) return a;
  for (const until = Date.now() + ms; ;) {
    const r = await seat.cli('receipt', String(a.sequence));
    const end = finalAnswer(a, r);
    if (end) return end;
    if (Date.now() >= until) return (r.receipt?.answers ?? []).some((x) => x.answer === 'accepted') ? { ...a, stillRunning: undefined, phase: 'running', ongoing: true } : { hang: true };
    await new Promise((ok) => setTimeout(ok, every));
  }
}

/** The ended answer of a running act from its receipt (`receipt <sequence>`'s answer), or null while it goes on. */
export function finalAnswer(a, r) {
  const answers = r?.receipt?.answers ?? [];
  const refused = answers.find((x) => x.answer === 'refused');
  if (refused) return { ...a, stillRunning: undefined, phase: 'refused', code: refused.reason, detail: refused.detail ?? null, try: r.receipt.try ?? a.try };
  if (answers.some((x) => x.answer === 'receipt')) return { ...a, stillRunning: undefined, phase: 'done' };
  return null;
}

/** The world's entries as a Soul's client keeps them (the `kinds/` folder of its home, under `folder`): the published
 *  facts an agent reads (`help <thing>`). → Map kind → entry */
export function entriesIn(folder) {
  const out = new Map();
  const walk = (d, depth) => {
    let names = [];
    try { names = readdirSync(d); } catch { return; }
    for (const n of names) {
      const p = join(d, n);
      let dir = false;
      try { dir = statSync(p).isDirectory(); } catch { continue; }
      if (dir && n === 'kinds') {
        for (const f of readdirSync(p).filter((x) => x.endsWith('.json'))) {
          try { const e = JSON.parse(readFileSync(join(p, f), 'utf8')); if (e?.format === 'souls-entry/1' && typeof e.kind === 'string') out.set(e.kind, e); } catch { /* not an entry */ }
        }
      } else if (dir && depth < 4) walk(p, depth + 1);
    }
  };
  walk(folder, 0);
  return out;
}

/** How many Souls a kind's acts need, from its entry: one for each role it requires (chess: white and black). */
export const soulsNeeded = (entry) => Math.max(1, Object.values(entry?.roles ?? {}).filter((r) => r?.need === 'required').length);

/** The links a form makes for its actor (`{"change": "link", "from": "actor"}`). */
const linksMade = (form) => (form?.effects ?? []).filter((e) => e?.change === 'link' && e.from === 'actor').map((e) => e.link);

/** The links a form ends for its actor (`{"change": "unlink", "from": "actor"}`): leaving a side, getting up. */
const endsOwnLink = (form) => (form?.effects ?? []).some((e) => e?.change === 'unlink' && e.from === 'actor');

/** The order a kind's acts are tried in, each with the Soul that does it and its step's values, from the entry alone:
 *  its how-tos' steps first, then each other offer (`offers`, when given). A form that makes a link no Soul holds yet
 *  is done by the next Soul holding none here (one Soul takes one part, up to `souls`), a form whose `who` is a link by
 *  the Soul holding it, any other by the first Soul. A form that ends its actor's own link (leave, get up) comes after
 *  the rest, so what that link allows is tried first. → {plan: [{form, soul, args}], holder: Map link → Soul} */
export function planOf(entry, { offers = null, souls = Infinity } = {}) {
  const forms = entry?.forms ?? {}, holder = new Map(), plan = [];
  const add = (form, args) => {
    const f = forms[form];
    if (!f || plan.some((p) => p.form === form) || (offers && !offers.includes(form))) return;
    let soul = soulOf(f, holder);
    const made = linksMade(f);
    if (made.length && !holder.has(made[0])) {
      let next = 0;
      while ([...holder.values()].includes(next)) next++;
      soul = next < souls ? next : 0;
      for (const l of made) holder.set(l, soul);
    }
    plan.push({ form, soul, args: args ?? {} });
  };
  for (const h of Object.values(entry?.howtos ?? {})) for (const step of h?.steps ?? []) add(step?.form, step?.args);
  for (const form of offers ?? []) if (forms[form]) add(form, null); else if (!plan.some((p) => p.form === form)) plan.push({ form, soul: 0, args: {} });
  return { plan: [...plan.filter((p) => !endsOwnLink(forms[p.form])), ...plan.filter((p) => endsOwnLink(forms[p.form]))], holder };
}

/** The Soul a form needs by its `who` (a link): the one holding it, else the first. */
const soulOf = (form, holder) => (form?.who?.link && holder.has(form.who.link) ? holder.get(form.who.link) : 0);

/** The arguments of form `name` an agent fills from published facts: a how-to step's own values (`given`, else any
 *  how-to step of the form), a choice's first value, a text a word, a part its first listed name. A count no how-to
 *  step gives, or a thing or slot the entry neither selects nor names, is the missing fact. Arguments the world chooses (`select`) and optional ones are left out.
 *  → {args: ['name=value'], missing: string | null} */
export function argsFromFacts(entry, name, offer, parts = [], given = null) {
  const form = entry?.forms?.[name], optional = optionalArgs(offer?.usage);
  const stepArgs = given && Object.keys(given).length ? given
    : Object.values(entry?.howtos ?? {}).flatMap((h) => h?.steps ?? []).find((s) => s?.form === name && s.args)?.args ?? {};
  const out = argsFor(offer, parts), filled = new Set(out.map((a) => a.split('=')[0]));
  for (const [k, t] of Object.entries(form?.takes ?? {})) {
    if (filled.has(k) || t?.select || optional.includes(k)) continue;
    if (Object.hasOwn(stepArgs, k)) out.push(`${k}=${stepArgs[k]}`);
    else if (Array.isArray(t?.of) && t.of.length) out.push(`${k}=${t.of[0]}`);
    else if (t?.type === 'text' || t?.type === 'part') continue;
    else if (t?.type === 'thing' || t?.type === 'slot') return { args: out, missing: `${name}'s ${k}: a ${t.type} its entry neither selects (\`select\`) nor names the kind of` };
    else return { args: out, missing: `no how-to step gives ${name}'s ${k} (${t?.type ?? 'a value'})` };
  }
  return { args: out, missing: null };
}

/** An activity the world serves that is played at `kind` (`together kinds`: its `where` names the kind), offered by
 *  `seat` to `other` (#6217: a harvest for two at its basket) and joined by `other` through the command its `look` lists
 *  under `to_join`, as an agent would. → {word, roles: [seat's, other's] as each one's `look` says them (null: unsaid)}
 *  once joined, or null */
export async function offerTogether(seat, other, kind, thingId, { tries = 20, pause = 1000 } = {}) {
  const act = ((await seat.cli('together', 'kinds')).activities ?? []).find((a) => a?.word && String(a.where ?? '').includes(`(${kind})`));
  if (!act) return null;
  const o = await seat.cli('together', 'offer', act.word, other.name);
  if (o?.ok === false || o?.refused) return null;
  // `to_join` lists what is open near: the other comes to the thing first
  await finish(other, await other.cli('act', `walk:${thingId}`, 'gait=run', '--wait'));
  for (let i = 0; i < tries; i++) {
    const line = ((await other.cli('look')).to_join ?? []).map(String).find((l) => l.includes(act.word) || l.includes(thingId));
    const cmds = [...String(line ?? '').matchAll(/`(join [^`]+)`/g)].map((m) => m[1]);
    if (cmds.length) {
      // the line's last command is its plain join (the strangers' policy runs it too)
      const j = await finish(other, await other.cli(...cmds.at(-1).split(/\s+/), '--wait'));
      if (j?.ok === false || j?.refused) return null;
      const roleOf = async (who) => new RegExp(`you are the (\\S+) at the [^(]*\\(${thingId}`).exec(((await who.cli('look')).to_join ?? []).join('\n'))?.[1] ?? null;
      return { word: act.word, roles: [await roleOf(seat), await roleOf(other)] };
    }
    await new Promise((r) => setTimeout(r, pause));
  }
  return null;
}

/** Tries every offer of one kind with `seat` (and `team`'s other Souls, when its entry asks for more), in its how-to's
 *  order first; → rows */
export async function tryKind(seat, k, catalogNearest, { entry = null, team = [seat], prefer = [] } = {}) {
  const offers = (k.offers ?? []).filter((o) => !NOT_ACTS.has(o));
  const base = { kind: k.kind, count: k.count ?? null };
  if (!offers.length) return [];
  // the nearest one, by the kind's words; else the catalog's nearest (the words did not name the kind)
  const words = kindWords(k.kind);
  const found = (await seat.cli('find', words)).found ?? [];
  const ofKind = found.filter((r) => r.kind === k.kind && r.id);
  let thing = ofKind[0] ?? null;
  const byWords = !!thing;
  // `prefer`: names of the things to try first (a plan's own, #6217), each by `find <its name>`
  // (a plan's name is the thing's alias: the first of the kind found by it whose reasons name an alias)
  let preferred = false;
  for (const name of prefer) {
    const hit = ((await seat.cli('find', name)).found ?? []).find((r) => r.kind === k.kind && r.id && (r.why ?? []).some((w) => /^alias: /.test(w)));
    if (hit) { thing = hit; preferred = true; break; }
  }
  thing ??= catalogNearest?.id ? { id: catalogNearest.id, name: catalogNearest.name } : null;
  if (!thing) return offers.map((act) => ({ ...base, thing: null, act, result: 'defect', why: 'no-thing-named', reason: `the catalog lists ${k.count ?? '?'} but points to none, and find "${words}" names none` }));
  let looked = await seat.cli('inspect', thing.id);
  // #7681: a thing that does not offer every act of its kind (the world's no-reach fact leaves out a boat's `board`
  // when it lies out on open water) gives way to the nearest one `find` names that does, as an agent would choose:
  // Eden's six sailboats out on the sea are nearer some Souls than the marina's.
  const offersAll = (l) => offers.every((o) => (l.offers ?? []).some((x) => x.name === o));
  for (const next of prefer.length ? [] : ofKind.slice(1)) {
    if (offersAll(looked)) break;
    const l = await seat.cli('inspect', next.id);
    if (offersAll(l)) { thing = next; looked = l; }
  }
  // `find <its name>` names it again (an agent told the name finds the thing)
  const again = (await seat.cli('find', thing.name ?? words)).found ?? [];
  const named = again.some((r) => r.id === thing.id);
  const offered = new Map((looked.offers ?? []).map((o) => [o.name, o]));
  const parts = looked.related?.parts?.rows ?? [];
  const walk = await finish(seat, await seat.cli('act', `walk:${thing.id}`, 'gait=run', '--wait'));
  // a walk still going when the wait ends never arrived; one the world took and ended arrived
  const walked = walk?.ongoing ? { result: 'defect', why: 'walk-not-arrived' } : judge(walk);
  const rows = [];
  // The how-to's order and Souls first, then every other offer; each act by the Soul its `who` names.
  const { plan: steps } = planOf(entry, { offers, souls: team.length });
  // An activity offered at this kind (`together kinds`, #6217): the first Soul offers it to the next at the thing, the
  // next joins by its `to_join` line, and each role's forms go to the Soul holding it.
  const offered1 = team.length > 1 ? await offerTogether(seat, team[1], k.kind, thing.id) : null;
  if (offered1) for (const p of steps) {
    const at = offered1.roles.indexOf(entry?.forms?.[p.form]?.who?.link ?? null);
    if (at >= 0) p.soul = at;
  }
  const pending = steps.map((p) => p.form);
  const stepOf = new Map(steps.map((p) => [p.form, p]));
  const arrived = new Set([seat.name, ...(offered1 ? [team[1].name] : [])]);
  const second = [];
  const tried = async (act, retry) => {
    const t = Date.now();
    const step = stepOf.get(act);
    let who = team[step.soul];
    if (!who) return { ...base, seat: seat.name, thing: thing.name ?? null, id: thing.id, act, result: 'not-set-up', why: `a Soul for ${act}: the sweep has ${team.length}` };
    const { args, missing } = entry ? argsFromFacts(entry, act, offered.get(act), parts, step.args) : { args: argsFor(offered.get(act), parts), missing: null };
    if (missing) return { ...base, seat: who.name, thing: thing.name ?? null, id: thing.id, act, result: 'not-set-up', why: missing };
    if (!arrived.has(who.name)) { arrived.add(who.name); await finish(who, await who.cli('act', `walk:${thing.id}`, 'gait=run', '--wait')); }
    let a = await finish(who, await who.cli('act', `${act}:${thing.id}`, ...args, '--wait'));
    let v = judge(a, RULES, { actor: who.name });
    // a held thing the form's selector wants (#6217): fetched, then the act once more
    const held = Object.values(entry?.forms?.[act]?.takes ?? {}).find((t) => t?.select?.in === 'held')?.select;
    let fetched = null;
    if (v.code === 'thing.none-selected' && held && (fetched = await fetchHeld(who, held, thing.id))) {
      a = await finish(who, await who.cli('act', `${act}:${thing.id}`, ...args, '--wait'));
      v = judge(a, RULES, { actor: who.name });
    }
    // joined together and its roles unsaid: a form not permitted to one member is the other's (its `who`)
    if (offered1 && v.code === 'not-permitted' && !offered1.roles.includes(entry?.forms?.[act]?.who?.link)) {
      const next = team[step.soul === 0 ? 1 : 0];
      const b = await finish(next, await next.cli('act', `${act}:${thing.id}`, ...args, '--wait'));
      const w = judge(b, RULES, { actor: next.name });
      if (w.result === 'done') { a = b; v = w; who = next; step.soul = team.indexOf(next); }
    }
    // an argument the offer's usage gives as optional (`[stand=<slot>]`), refused as missing
    v = { ...v, ...argDefect(v.code, a?.detail, offered.get(act)?.usage) };
    if (a?.phase === 'running' || a?.stillRunning) await who.cli('stop');
    return { ...base, seat: who.name, thing: thing.name ?? null, id: thing.id, act, ...(args.length ? { args } : {}), ...(fetched ? { fetched } : {}), ...v, ...(a?.ongoing ? { ongoing: true } : {}), ...(retry ? { retried: true } : {}), ms: Date.now() - t };
  };
  // first pass; a refused act is tried once more after the rest (`lie` then `get_up`; `leave` once `attend` is done)
  for (let i = 0; i < pending.length; i++) {
    const row = await tried(pending[i], false);
    if (row.result !== 'done' && row.result !== 'not-set-up') second.push({ act: pending[i], first: row });
    else rows.push(row);
  }
  for (const { act, first } of second) {
    const row = await tried(act, true);
    rows.push(row.result === 'done' ? row : { ...row, firstCode: first.code ?? first.why });
  }
  for (const other of team.slice(1)) if (arrived.has(other.name)) await settle(other);
  await settle(seat);
  const notes = [...(!byWords ? [`find "${words}" names no ${k.kind}`] : []), ...(!named ? [`find "${thing.name}" does not name it`] : [])];
  for (const r of rows) {
    if (walked.result !== 'done') r.walk = walked.why === 'hang' ? 'hang' : walked.code ?? walked.why;
    if (!named) r.notNamed = true;
    if (preferred) r.preferred = true;
    if (notes.length) r.notes = notes;
    if (r.result !== 'done') r.usage = offered.get(r.act)?.usage ?? null;
  }
  return rows;
}

/** A refusal for setup the sweep did not do: a part no Soul holds (`not_linked`; `who may: its white, and it has none
 *  now`) or an argument it did not give (`arg-missing`). Counted against main to show what the facts now set up. */
export const missingSetup = (r) => r.result === 'refused' && (r.code === 'not_linked' || r.code === 'arg-missing'
  || (r.code === 'not-permitted' && /and it has none now/.test(String(r.reason ?? ''))));

/** Share of each result, and the defect causes by count. */
export function summary(rows) {
  const n = rows.length, by = (r) => rows.filter((x) => x.result === r).length;
  const pct = (k) => (n ? Math.round((k / n) * 1000) / 10 : 0);
  const causes = {};
  for (const r of rows) {
    if (r.result !== 'defect') continue;
    const c = r.why === 'unruled-refusal' ? r.code : r.why;
    causes[c] = (causes[c] ?? 0) + 1;
  }
  const notNamed = rows.filter((r) => r.notNamed).length, walkFailed = rows.filter((r) => r.walk).length;
  return { tries: n, kinds: new Set(rows.map((r) => r.kind)).size, done: by('done'), refused: by('refused'), defect: by('defect'),
    notSetUp: by('not-set-up'), setupRefused: rows.filter(missingSetup).length,
    share: { done: pct(by('done')), refused: pct(by('refused')), defect: pct(by('defect')) },
    defectCauses: Object.fromEntries(Object.entries(causes).sort((a, b) => b[1] - a[1])),
    notNamedByFind: notNamed, walkNotArrived: walkFailed };
}

/** The table as Markdown: kind, thing, act, result, reason. A run's own ids (things', bodies') are left out. */
export function markdown(rows, s = summary(rows)) {
  const esc = (t) => String(t ?? '').replace(/\s*\(?[0-9a-f]{32}-\d+\)?/g, '').replace(/\|/g, '\\|').replace(/\n/g, ' ');
  const rules = {};
  for (const r of rows) if (r.result === 'refused') rules[r.code] = (rules[r.code] ?? 0) + 1;
  const list = (o) => Object.entries(o).sort((a, b) => b[1] - a[1]).map(([c, k]) => `${c} ${k}`).join(', ') || 'none';
  return [`Tries ${s.tries} over ${s.kinds} kinds: done ${s.done} (${s.share.done}%), refused by a stated rule ${s.refused} (${s.share.refused}%), defect ${s.defect} (${s.share.defect}%), not set up ${s.notSetUp ?? 0}.`,
    '', `Refusals for missing setup (a part no Soul holds, an argument not given): ${s.setupRefused ?? 0}.`, '', `Defect causes: ${list(s.defectCauses)}.`, '', `Refused by rule, by code: ${list(rules)}.`, '',
    '| kind | thing | act | result | reason |', '|---|---|---|---|---|',
    ...rows.map((r) => `| ${esc(r.kind)} | ${esc(r.thing)} | ${esc(r.act)}${r.args?.length ? ` ${esc(r.args.map((a) => a.replace(/=.*-\d+$/, '=<part>')).join(' '))}` : ''} | ${r.result === 'not-set-up' ? 'not set up' : r.result}${r.retried ? ' (2nd try)' : ''} | ${esc([r.code, r.why && r.why !== 'unruled-refusal' ? r.why : null, r.reason, r.walk ? `walk: ${r.walk}` : null, ...(r.notes ?? [])].filter(Boolean).join('; '))} |`)].join('\n') + '\n';
}

/** The sweep on a fresh world in `dir`; → {rows, summary, ms} */
/** `setup({world, dir, log, env})` runs once the world is up, before any Soul pairs (a creator applying plans, #6217;
 *  `env`: the engine build's `V2_BIN` and `V2_REPLICA_PKG`, empty when V2_BIN is given); a setup that throws stops the
 *  sweep with its reason (#8722). `prefer` maps a kind to the names of its things to try first. */
export async function run({ dir, template = TEMPLATE, seats: nSeats = 6, kinds: only = null, log = console.log, progress = null, setup = null, prefer = null, instead = null }) {
  const { startWorld, stopWorld } = await import('../playtest/arena/new-engine/world.mjs');
  const { served } = await import(pathToFileURL(join(REPO_ROOT, 'v2/client/pin.mjs')).href);
  dir = resolve(dir);
  mkdirSync(dir, { recursive: true });
  const t0 = Date.now();
  const clientDir = join(dir, 'client');
  // A client built from soul main (#7282): SOUL_CLIENT_RELEASE names its release.json, the tar beside it.
  const rel = process.env.SOUL_CLIENT_RELEASE ? JSON.parse(readFileSync(process.env.SOUL_CLIENT_RELEASE, 'utf8')) : null;
  if (rel) {
    const pin = { ...JSON.parse(readFileSync(join(REPO_ROOT, 'v2/client/release.json'), 'utf8')), version: rel.version, sha256: rel.sha256, bytes: rel.bytes };
    await served({ out: clientDir, pin, from: join(process.env.SOUL_CLIENT_RELEASE, '..', `soul-client-${rel.version}.tar`) });
  } else await served({ out: clientDir });
  const env = {};
  if (!process.env.V2_BIN) {
    for (const line of execFileSync(process.execPath, [join(REPO_ROOT, 'v2/tools/dev/engine-build.mjs'), '--env'], { encoding: 'utf8' }).split('\n')) {
      const m = /^(V2_BIN|V2_REPLICA_PKG)=(.*)$/.exec(line.trim());
      if (m) env[m[1]] = m[2];
    }
  }
  const world = await startWorld({ template, dir: join(dir, 'world'), env });
  log(`world up in ${Math.round(world.bootMs / 1000)} s`);
  let door = null, set = null;
  const seats = [];
  try {
    set = await setup?.({ world, dir, log, env }) ?? null;
    door = await front(clientDir, world.base);
    const site = `${door.url}/w/${world.world}/`;
    for (let i = 0; i < nSeats; i++) seats.push(await pairSeat({ client: join(clientDir, 'soul.mjs'), site, directory: world.directory, dir, name: NAMES[i] }));
    log(`${seats.length} Souls paired through the pinned client`);
    if (instead) return { ...await instead({ seats, log }), ms: Date.now() - t0, set };
    const all = await catalog(seats[0]);
    const nearest = new Map(all.map((k) => [k.kind, k.nearest ?? null]));
    const queue = all.filter((k) => (k.offers ?? []).some((o) => !NOT_ACTS.has(o)) && (!only || only.includes(k.kind)))
      .sort((a, b) => (a.nearest?.metres ?? 1e9) - (b.nearest?.metres ?? 1e9));
    log(`${all.length} kinds, ${queue.length} offer acts: ${queue.reduce((n, k) => n + k.offers.filter((o) => !NOT_ACTS.has(o)).length, 0)} tries`);
    // The facts each act is set up from: the entries the world served the first Soul's client (#7615).
    const entries = entriesIn(seats[0].folder);
    log(`${entries.size} entries in the Soul's copy`);
    const rows = [];
    const one = async (team, k) => {
      let got;
      try { got = await tryKind(team[0], k, nearest.get(k.kind), { entry: entries.get(k.kind) ?? null, team, prefer: prefer?.get(k.kind) ?? [] }); } catch (e) {
        got = (k.offers ?? []).filter((o) => !NOT_ACTS.has(o)).map((act) => ({ kind: k.kind, thing: null, act, result: 'defect', why: 'sweep-error', reason: String(e?.message ?? e).slice(0, 160) }));
      }
      rows.push(...got);
      for (const r of got) progress?.(r);
      log(`${team.map((t) => t.name).join('+')}: ${k.kind}: ${got.map((r) => `${r.act} ${r.result}${r.code ? ` ${r.code}` : r.why ? ` ${r.why}` : ''}`).join(', ')}`);
    };
    // Kinds one Soul can set up, each Soul taking the next; then those whose entry asks for more, a team at a time.
    const needs = (k) => soulsNeeded(entries.get(k.kind));
    const many = queue.filter((k) => needs(k) > 1), single = queue.filter((k) => needs(k) === 1);
    await Promise.all(seats.map(async (seat) => { for (let k; (k = single.shift());) await one([seat], k); }));
    const size = Math.min(seats.length, Math.max(1, ...many.map(needs)));
    const teams = Array.from({ length: Math.floor(seats.length / size) }, (_, i) => seats.slice(i * size, (i + 1) * size));
    await Promise.all(teams.map(async (team) => { for (let k; (k = many.shift());) await one(team, k); }));
    rows.sort((a, b) => a.kind.localeCompare(b.kind) || a.act.localeCompare(b.act));
    return { rows, summary: summary(rows), ms: Date.now() - t0, catalog: all, set };
  } finally {
    for (const s of seats) await s.cli('quit').catch(() => null);
    await set?.stop?.().catch?.(() => null);
    door?.close();
    await stopWorld(world);
  }
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  const write = (rows, s, extra = {}) => {
    if (opt('out')) writeFileSync(opt('out'), JSON.stringify({ schema: 'souls-every-act/1', ...extra, summary: s, rows }, null, 2) + '\n');
    if (opt('md')) writeFileSync(opt('md'), markdown(rows, s));
  };
  if (argv[0] === 'table' && argv[1]) {
    const t = JSON.parse(readFileSync(argv[1], 'utf8'));
    const rows = opt('dir') ? rejudgeFromLogs(resolve(opt('dir')), t.rows) : t.rows;
    const s = summary(rows);
    console.log(JSON.stringify(s, null, 2));
    write(rows, s, { commit: t.commit, date: t.date, template: t.template, client: t.client, ran_s: t.ran_s });
  } else if (argv[0] === 'run' && opt('dir')) {
    const dir = resolve(opt('dir'));
    if (existsSync(join(dir, 'world'))) { console.error('--dir: use a fresh folder'); process.exit(2); }
    mkdirSync(dir, { recursive: true });
    const rowsFile = join(dir, 'rows.jsonl');
    const setup = opt('add') ? (await import('./library-growth/addition.mjs')).adding(resolve(opt('add'))) : null;
    if (opt('requests')) {
      const { requesting, startsOf } = await import('./library-growth/requests.mjs'), asked = JSON.parse(readFileSync(opt('requests'), 'utf8'));
      const r = await run({ dir, template: opt('template') ?? TEMPLATE, seats: startsOf(asked).length, setup, instead: requesting(asked, { added: !!opt('add'), sweep: { finish, judge, heldIds, catalog } }) });
      writeFileSync(opt('out') ?? join(dir, 'requests.json'), JSON.stringify({ schema: 'souls-library-requests/1', added: !!opt('add'), ran_s: Math.round(r.ms / 1000), catalog: r.catalog, rows: r.rows }, null, 1) + '\n');
      process.exit(0);
    }
    const { rows, summary: s, ms } = await run({ dir, template: opt('template') ?? TEMPLATE, seats: Number(opt('seats') ?? 6), kinds: opt('kinds')?.split(','), setup,
      progress: (r) => appendFileSync(rowsFile, JSON.stringify(r) + '\n') });
    console.log(JSON.stringify(s, null, 2));
    console.log(`ran in ${Math.round(ms / 1000)} s`);
    const commit = execFileSync('git', ['rev-parse', '--short=12', 'HEAD'], { encoding: 'utf8' }).trim();
    const client = JSON.parse(readFileSync(process.env.SOUL_CLIENT_RELEASE ?? join(REPO_ROOT, 'v2/client/release.json'), 'utf8')).version;
    write(rows, s, { commit, date: new Date().toISOString().slice(0, 10), template: opt('template') ?? TEMPLATE, client, ran_s: Math.round(ms / 1000) });
  } else {
    console.error('usage: every-act.mjs run --dir .local/<fresh> [--template <t>] [--seats n] [--kinds a,b] [--add a.json] [--requests r.json] [--out t.json] [--md t.md] | table <t.json> [--dir <run dir>] [--out t.json] [--md t.md]');
    process.exit(2);
  }
}

/** Each row judged again (by RULES and `judge` as they are now) from the answer its seat's command log recorded for
 *  its last try: `act <act>:<id> --wait`. Rows whose answer is not found are kept as they were. */
export function rejudgeFromLogs(dir, rows) {
  const last = new Map();
  for (const name of NAMES) {
    const f = join(dir, 'seats', name.toLowerCase(), 'commands.jsonl');
    if (!existsSync(f)) continue;
    for (const line of readFileSync(f, 'utf8').split('\n')) {
      if (!line) continue;
      let c; try { c = JSON.parse(line); } catch { continue; }
      if (c.words?.[0] === 'act' && c.words.at(-1) === '--wait' && !String(c.words[1]).startsWith('walk:')) last.set(c.words[1], { answer: c.answer, actor: name });
      // a running act's end, read from its receipt (`finish`)
      if (c.words?.[0] === 'receipt') {
        for (const [k, v] of last) {
          if (v.actor !== name || v.answer?.sequence !== Number(c.words[1]) || !v.answer.stillRunning) continue;
          const end = finalAnswer(v.answer, c.answer);
          if (end) last.set(k, { ...v, answer: end });
          else if ((c.answer?.receipt?.answers ?? []).some((x) => x.answer === 'accepted')) last.set(k, { ...v, answer: { ...v.answer, accepted: true } });
        }
      }
    }
  }
  return rows.map((r) => {
    const got = r.id ? last.get(`${r.act}:${r.id}`) : null;
    if (!got || r.why === 'sweep-error' || r.why === 'no-thing-named') return r;
    // still running after every receipt read: the world took it and it goes on (`finish`'s `ongoing`)
    const answer = got.answer?.stillRunning && got.answer.accepted ? { ...got.answer, stillRunning: undefined, phase: 'running' } : got.answer;
    let { result, why, code, reason } = judge(answer, RULES, { actor: got.actor });
    ({ result, why } = { result, why, ...argDefect(code, got.answer?.detail, r.usage) });
    const { why: _w, code: _c, reason: _r, phase: _p, ...rest } = r;
    return { ...rest, result, ...(why ? { why } : {}), ...(code ? { code } : {}), ...(reason ? { reason } : {}) };
  });
}
