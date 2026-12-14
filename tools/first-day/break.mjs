#!/usr/bin/env node
// The first-day walk tries to break the start, part one (#6412): the same line twice, stopped half-way, refused, a
// second Soul, an older home. The walk (first-day.mjs) runs the path once, cleanly; this battery runs the served
// client against a real local world and page and does what a confused person and their agent do. The agent is a
// script that follows the served start page (stand-in.mjs), in a home folder of its own for each row; the person is
// the walk's page driver (page.mjs), who approves or declines the card. Each row is one named check, judged by the
// page's state and the home's files; what the client said is kept as the text the owner would have seen. A failing
// row is a finding with a drafted issue text (report.mjs). This battery fixes nothing.
//
//   node tools/first-day/break.mjs [--repo <checkout>] [--served <folder>] [--node18 <path to a Node 18>] [--node20 <path to a Node 20>]
//     [--only I1,S3]
//     [--old-card-min <minutes, default 10.2; 0 leaves that row not-run>] [--no-second-world] [--headed] [--out <dir>]
//     [--previous <x.y.z>] [--newer <folder>]
//
// Part two (#6566) adds U1-A1: the previous released client (the pinned release when --served is another, else
// --previous <x.y.z>, fetched by hash), the world's floor, news and a newer client while a listener runs (--newer: a
// served set of a higher version), a second chat on one home, `cast up`, the next day from the Soul card's line, and a
// clumsy agent. A row with nothing to run it on is not-run, with the reason.
//
// The client under test is the one the local world serves: the pinned release (`v2/client/pin.mjs served`, which
// honours SOUL_RELEASE_FROM), or with --served a served set built from a checkout of soul
// (`node tools/release.mjs build` there writes `dist/client`). The report names it by version and hash, as the world
// answers them. Local stack, fake minds, never a live site. Everything goes to .local/first-day/break-<UTC stamp>/
// (break.md, break.json); each row's home folder is removed, and the worlds go with the stacks.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import { homedir } from 'node:os';
import { join, relative, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { processesNaming } from '../playtest/lib/served-run.mjs';
import { stepPassed, findingsOf } from './report.mjs';
import { standIn } from './stand-in.mjs';

const pause = (ms) => new Promise((r) => setTimeout(r, ms));
const ck = (check, ok, detail) => ({ check, ok: !!ok, detail: String(detail ?? ''), severity: 'major' });

/** "One plain sentence": words a person can read (no stack trace, no raw JSON, no more than two sentences and 320
 *  characters), and `does` (a pattern) names the one thing to do. → {ok, detail} */
export function plain(text, does) {
  const t = String(text ?? '').trim(), n = t.split(/(?<=[.!?])\s+(?=[A-Z`"'(])/).filter(Boolean).length;
  const trace = /\n\s+at\s|\bat (?:file|node):|^\s*[{[]|SyntaxError|TypeError|ReferenceError/m.test(t);
  const ok = t.length > 0 && t.length <= 320 && n <= 2 && !trace && does.test(t);
  return { ok, detail: !t ? 'it said nothing' : `${n} sentence(s), ${t.length} characters${trace ? ', a stack trace or raw data' : ''}${does.test(t) ? '' : ', names nothing to do'}` };
}

/** Every file under `dir` with its hash: {relative path: sha256}. */
export function snapshot(dir) {
  const out = {};
  const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const f = join(d, e.name); if (e.isDirectory()) walk(f); else if (e.isFile()) out[relative(dir, f)] = createHash('sha256').update(readFileSync(f)).digest('hex'); } };
  if (existsSync(dir)) walk(dir);
  return out;
}
const differing = (a, b) => [...new Set([...Object.keys(a), ...Object.keys(b)])].filter((f) => a[f] !== b[f]);
/** One byte of a file changed (its last), so its hash is another and it still runs. */
export function changeByte(file) { const b = readFileSync(file); b[b.length - 1] = b[b.length - 1] === 0x20 ? 0x0a : 0x20; writeFileSync(file, b); }
/** Whether any file under `dir` holds `text`. */
const holds = (dir, text) => { if (!existsSync(dir)) return false; const walk = (d) => readdirSync(d, { withFileTypes: true }).some((e) => (e.isDirectory() ? walk(join(d, e.name)) : e.isFile() && statSync(join(d, e.name)).size < 4_000_000 && readFileSync(join(d, e.name)).includes(text))); return walk(dir); };

// The person, for a row: approves the card of this request once it is on the page; or leaves it.
const approves = (b, name, person = b.person) => async (asked) => { const c = await person.waitCard({ name, code: asked?.code }, 25); if (c) await person.approve(c); return c ? 'clicked' : 'no-card'; };
const one = (souls) => souls.length === 1;
const connected = (souls) => souls.length > 0 && souls.every((s) => s.connected);
const soulsWords = (souls) => (souls.length ? souls.map((s) => `${s.id} ${s.connected ? 'connected' : `not connected (${s.status ?? 'no card'})`}`).join('; ') : 'none on the page');
/** A first Soul, made cleanly: the row's ground. → {r, souls, ok, why} */
async function made(b, a, name, cwd, person = b.person) {
  const r = await a.give({ name, cwd, onAsked: approves(b, name, person) });
  const souls = await person.souls(name, { want: 1 });
  return { r, souls, ok: one(souls), why: `the row's first Soul did not arrive (${soulsWords(souls)}); the agent was told: ${r.text.slice(0, 300)}` };
}
const ground = (m) => ({ checks: [ck('first-soul', false, m.why)], saw: m.r.text });

/** The line again, with a Soul of that name here already. */
const again = (chat, elsewhere) => async (b) => {
  const name = b.name(), a = b.agent(), cwd = a.folder('chat');
  const m = await made(b, a, name, cwd);
  if (!m.ok) return ground(m);
  let card = null;
  // the person asked for nothing new: a second card is left unanswered, and the agent stops there
  const r = await a.give({ name, cwd: elsewhere ? a.folder('elsewhere') : cwd, chat, onAsked: async (asked) => { card = await b.person.waitCard({ name, code: asked?.code }, 8); return 'leave'; } });
  card ??= await b.person.card({ name });
  const souls = await b.person.souls(name, { want: 2, sec: 10 });
  return { saw: r.text, checks: [
    ck('one-soul', one(souls), `${souls.length} Soul(s) named ${name} on the page`),
    ck('no-second-card', !card && !r.asked, card ? `a second card came on the page (code ${card.code})` : r.asked ? `the client asked again (code ${r.asked.code})` : 'none'),
    ck('names-the-soul', r.text.includes(name), r.text.includes(name) ? `it names ${name}` : `the answer does not name ${name}`),
    ck('exit-0', r.exit === 0 && !r.stopped, r.stopped ? 'the agent was left waiting on a second request' : `exit ${r.exit}`),
    ck('no-second-fetch', r.fetches === 0, `${r.fetches} fetch(es) of the client`)] };
};

/** Stopped at `stop`, then the line again. */
const stopped = (stop) => async (b) => {
  const name = b.name(), hold = stop === 'click' ? await b.hold() : null, a = b.agent(hold ? { world: hold.world } : {}), cwd = a.folder('chat');
  try {
    const r1 = await a.give({ name, cwd, stop, hold, onAsked: approves(b, name) });
    const r2 = await a.give({ name, cwd, chat: 'new', onAsked: approves(b, name) });
    const souls = await b.person.souls(name, { want: 1 });
    await pause(b.settleMs ?? 0);
    const after = await b.person.souls(name, { want: 2, sec: 6 });
    return { saw: r2.text, checks: [
      ck('stopped-there', r1.stopped === stop, r1.stopped ? `stopped after the ${r1.stopped}` : `the agent was not stopped there: exit ${r1.exit}, "${r1.text.slice(0, 200)}"`),
      ck('one-soul', one(after), `${after.length} Soul(s) named ${name} on the page`),
      ck('connected', connected(souls.length ? after : souls), soulsWords(after)),
      ck('line-again-exit-0', r2.exit === 0, `exit ${r2.exit}`)] };
  } finally { await hold?.close(); }
};

export const ROWS = [
  { id: 'I1', quality: 'Idempotent', title: 'The line again in the same chat', expect: 'Still one Soul; no second card; the answer names the Soul that exists; exit 0; no second fetch.', run: again('same', false) },
  { id: 'I2', quality: 'Idempotent', title: 'The line again in a new chat in the same folder', expect: 'Still one Soul; no second card; the answer names the Soul that exists; exit 0; no second fetch.', run: again('new', false) },
  { id: 'I3', quality: 'Idempotent', title: 'The line again in a new chat in another folder', expect: 'Still one Soul; no second card; the answer names the Soul that exists; exit 0; no second fetch.', run: again('new', true) },
  { id: 'S1', quality: 'Idiot-proof: stopped', title: 'Stopped after the fetch, then the line again', expect: 'One Soul, connected.', run: stopped('fetch') },
  { id: 'S2', quality: 'Idiot-proof: stopped', title: 'Stopped after the request and before the click, then the line again', expect: 'One Soul, connected.', run: stopped('request') },
  { id: 'S3', quality: 'Idiot-proof: stopped', title: 'Stopped after the click and before the client starts, then the line again', expect: 'One Soul, connected.', run: stopped('click') },
  { id: 'R1', quality: 'Idiot-proof: refused', title: 'Declined, then the line again', expect: 'One plain sentence naming the one thing to do; nothing left running; the line again asks anew.',
    run: async (b) => {
      const name = b.name(), a = b.agent(), cwd = a.folder('chat');
      const r1 = await a.give({ name, cwd, again: 0, onAsked: async (asked) => { const c = await b.person.waitCard({ name, code: asked?.code }, 25); if (c) await b.person.decline(c); } });
      const p = plain(r1.text, /declin|ask again|pair|tell/i), running = await b.running(a.home), none = await b.person.souls(name, { want: 1, sec: 5 });
      let card = null;
      const r2 = await a.give({ name, cwd, chat: 'same', onAsked: async (asked) => { card = await b.person.waitCard({ name, code: asked?.code }, 15); return 'leave'; } });
      return { saw: r1.text, checks: [
        ck('declined', r1.exit === 1 && none.length === 0, `exit ${r1.exit}, ${none.length} Soul(s) named ${name} on the page`),
        ck('plain-sentence', p.ok, p.detail), ck('nothing-running', running === 0, `${running} process(es) of the home`),
        ck('line-again-asks-anew', !!card && !!r2.asked && r2.asked.code !== r1.asked?.code, card ? `a new card, code ${card.code}` : `no new card on the page; the agent was told: ${r2.text.slice(0, 200)}`)] };
    } },
  { id: 'R2', quality: 'Idiot-proof: refused', title: 'A card older than ten minutes, clicked', expect: 'One plain sentence naming the one thing to do (ask again), nothing left running; or the Soul arrives, once.',
    // the request is made as the battery starts, and its card is clicked last, once it is old enough
    begin: async (b) => {
      if (!b.oldCardMs) return null;
      const name = b.name(), a = b.agent(), cwd = a.folder('chat');
      const r = await a.give({ name, cwd, stop: 'request' }), at = b.now();
      // the person does not answer it: the card is put aside, so the page can show the next ones
      if (r.asked) { await b.person.waitCard({ name, code: r.asked.code }, 20); await b.person.aside?.(); }
      return { name, a, cwd, r, at };
    },
    run: async (b, begun) => {
      if (!begun) return { notRun: 'no wait was given for it (--old-card-min 0)' };
      const { name, a, cwd, r } = begun;
      if (!r.asked) return { saw: r.text, checks: [ck('asked', false, `the client asked for nothing: ${r.text.slice(0, 300)}`)] };
      await b.until(begun.at + b.oldCardMs);
      // the person comes back to the world's page in a new tab, where a card put aside shows again
      await b.person.reopen?.();
      const card = await b.person.waitCard({ name, code: r.asked.code }, 15);
      if (card) await b.person.approve(card);
      const s = await a.client('start', { cwd }), souls = await b.person.souls(name, { want: 1, sec: 10 });
      if (souls.length) return { saw: s.text, checks: [ck('one-soul', one(souls) && connected(souls), `the old card still made a Soul: ${soulsWords(souls)}`)] };
      // the request is over: the one thing to do is to ask again (`pair`), never to wait on for this one
      const p = plain(s.text, /\bpair\b|ask again|new code/i), running = await b.running(a.home);
      return { saw: s.text, checks: [ck('plain-sentence', p.ok, `${card ? 'the old card was still on the page and was clicked' : 'the old card had left the page'}: ${p.detail}`), ck('nothing-running', running === 0, `${running} process(es) of the home`)] };
    } },
  // #8100: Node 20 too (the client's floor is 22.18): the served client refuses it first, in one line, before any card
  { id: 'R3', quality: 'Idiot-proof: refused', title: 'Run with Node 18, and with Node 20', expect: 'One plain sentence naming the one thing to do (a newer Node, nodejs.org); no card; nothing left running.',
    run: async (b) => {
      const olds = [['18', b.node18], ['20', b.node20]].filter(([, node]) => node);
      if (!olds.length) return { notRun: 'no Node 18 or Node 20 on this machine was named (--node18 <path>, --node20 <path>)' };
      const saw = [], checks = [];
      for (const [v, node] of olds) {
        const name = b.name(), a = b.agent({ node }), cwd = a.folder(`chat-node${v}`);
        const r = await a.give({ name, cwd, again: 0, onAsked: async () => 'leave' });
        const p = plain(r.text, /nodejs\.org/i), running = await b.running(a.home), card = await b.person.card({ name });
        saw.push(`Node ${v}: ${r.text}`);
        checks.push(ck(`refused-node${v}`, r.exit !== 0 && !card, card ? 'a card came on the page' : `exit ${r.exit}`), ck(`plain-sentence-node${v}`, p.ok, p.detail), ck(`nothing-running-node${v}`, running === 0, `${running} process(es) of the home`));
      }
      return { saw: saw.join('\n'), checks };
    } },
  { id: 'R4', quality: 'Idiot-proof: refused', title: 'A fetched client with one byte changed', expect: 'One plain sentence naming the one thing to do (fetch it again); no card; nothing left running.',
    run: async (b) => {
      const name = b.name(), a = b.agent(), cwd = a.folder('chat');
      const r = await a.give({ name, cwd, again: 0, afterFetch: changeByte, onAsked: async () => 'leave' });
      const p = plain(r.text, /fetch|download|curl/i), running = await b.running(a.home), card = await b.person.card({ name });
      return { saw: r.text, checks: [ck('refused', r.exit !== 0 && !card, card ? `the changed client was let ask (a card, code ${card.code})` : `exit ${r.exit}`), ck('plain-sentence', p.ok, p.detail), ck('nothing-running', running === 0, `${running} process(es) of the home`)] };
    } },
  // one click: a first pairing gives the computer no login, and the approval on the card is the owner's licence (#6778)
  { id: 'W1', quality: 'Second Soul', title: '"Make me another, named Wren", same world, from a chat in another folder', expect: 'One command; no fetch; at most one click on the page; `cast` lists all; a command with no `--soul` still reaches the first Soul, the home\'s default, never the new one (#8102).',
    run: (b) => another(b, { name: 'Wren', person: b.person, world: null, clicksAllowed: 1 }) },
  { id: 'W2', quality: 'Second Soul', title: 'One more Soul in another world', expect: 'One command; no fetch; at most one click on the page; `cast` lists all; a command with no `--soul` still reaches the first Soul, the home\'s default, never the new one (#8102).',
    run: (b) => (b.second ? another(b, { name: b.name(), person: b.second.person, world: b.second.world, clicksAllowed: 1 }) : { notRun: 'no second world was started (--no-second-world)' }) },
  { id: 'O1', quality: 'Older home', title: 'A folder with a client and its own .souls, then the new line in the folder above it', expect: 'The old commands work as before; the old home\'s files are byte-identical; the new Soul is in ~/.souls.',
    run: async (b) => {
      const oldName = b.name(), name = b.name(), a = b.agent(), folder = a.folder('projects/garden');
      // the older layout: the pinned release's page, its client fetched into the Soul's own folder under its first name
      await b.serve('pinned');
      const old = b.agent({ home: a.home, page: (t) => t.replaceAll('~/.souls/soul.mjs', './eden.mjs').replaceAll('<world>/soul.mjs', '<world>/eden.mjs') });
      const m = await made(b, old, oldName, folder);
      await b.serve('test');
      if (!m.ok || !existsSync(join(folder, '.souls'))) return ground({ ...m, why: m.ok ? `the older client made no .souls in its folder (${readdirSync(folder).join(', ')})` : m.why });
      const oldly = (rest) => old.client(rest, { cwd: folder, file: './eden.mjs' });
      // the old home's own client writes its state while it runs, so it is stopped while the new line is given:
      // whatever changes in the old home then is the new line's doing
      const look1 = await oldly('look'), quit = await oldly('quit');
      await pause(b.settleMs ?? 2000);
      const before = snapshot(folder);
      const r = await a.give({ name, cwd: a.folder('projects'), chat: 'new', onAsked: approves(b, name) });
      const souls = await b.person.souls(name, { want: 1 });
      // (before the old client runs again: once it does, it hears of the new Soul from the world, as of any other)
      const changed = differing(before, snapshot(folder)), inHome = holds(join(a.home, '.souls'), name), inOld = holds(join(folder, '.souls'), name);
      const start = await oldly('start'), look2 = await oldly('look'), still = await b.person.souls(oldName, { want: 1, sec: 5 });
      return { saw: r.text, checks: [
        ck('old-commands-work', [look1, quit, start, look2].every((x) => x.code === 0) && one(still) && connected(still), `look, quit, start, look: exit ${[look1, quit, start, look2].map((x) => x.code).join(', ')}; ${oldName}: ${soulsWords(still)}`),
        ck('old-home-unchanged', changed.length === 0, changed.length ? `changed by the new line: ${changed.slice(0, 6).join(', ')}` : `${Object.keys(before).length} files, byte-identical`),
        ck('new-soul-in-home', one(souls) && inHome && !inOld, `${name}: ${soulsWords(souls)}; ${inHome ? 'kept in ~/.souls' : 'not in ~/.souls'}${inOld ? ', and written into the old home' : ''}`)] };
    } },
];

// ---- part two (#6566): the previous client, the floor, news and updates, a second session, a cast, the next day, a
// clumsy agent. The same bench, the same stand-in; a chat's listener is the page's `stream`, left running.

/** Every file under `dir`, its bytes (for "byte-identical": a file only added to is told apart from one rewritten). */
export function byteSnapshot(dir) {
  const out = {};
  const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const f = join(d, e.name); if (e.isDirectory()) walk(f); else if (e.isFile()) out[relative(dir, f)] = readFileSync(f); } };
  if (existsSync(dir)) walk(dir);
  return out;
}
/** The files of `before` now: {rewritten, gone, appended} (appended: the old bytes kept, more written after them). */
export function keptSince(before, dir) {
  const now = byteSnapshot(dir), rewritten = [], gone = [], appended = [];
  for (const [f, b] of Object.entries(before)) {
    const n = now[f];
    if (!n) gone.push(f); else if (!n.equals(b)) (n.length > b.length && n.subarray(0, b.length).equals(b) ? appended : rewritten).push(f);
  }
  return { rewritten, gone, appended, files: Object.keys(before).length };
}
const souls = (home) => join(home, '.souls');
const mentions = (r, text) => `${r?.out ?? ''}${r?.err ?? ''}`.split(text).length - 1;
const idOf = (m) => m.souls[0]?.id ?? null;
/** A client command's own JSON answer (its last JSON line), for answers that carry no `say`: `version`, `status`. */
const jsonOf = (r) => { for (const l of String(r?.out ?? '').trim().split('\n').reverse()) { try { const j = JSON.parse(l); if (j && typeof j === 'object') return j; } catch { /* words */ } } return null; };
/** Seconds of the bench's clock (a fake bench runs them quicker). */
const S = (b, sec) => sec * (b.timeScale ?? 1);
/** `fn` asked until it answers, for up to `sec`: the seconds it took, or null. */
async function within(b, sec, fn) {
  const t0 = Date.now();
  for (;;) { if (await fn()) return Math.round((Date.now() - t0) / 1000 / (b.timeScale ?? 1)); if (Date.now() - t0 >= S(b, sec) * 1000) return null; await pause(b.settleMs ?? 3000); }
}
/** A three-Soul cast file (souls-cast/1) of names no other row uses. */
const castFile = (dir, names) => { const f = join(dir, 'cast.json'); writeFileSync(f, JSON.stringify({ story: 'The break battery\'s cast.', souls: names.map((name, i) => ({ name, character: `${name} is one of the break battery's cast.`, look: ['casual', 'punk', 'woman'][i % 3] })) })); return f; };

export const ROWS_TWO = [
  { id: 'U1', quality: 'Self-updating', title: 'A home made by the previous released client, then the line in a new chat', expect: 'After the chat\'s first step the home runs the served client; the Soul\'s files are byte-identical; the old command still works.',
    run: async (b) => {
      if (!b.sets?.previous) return { notRun: 'no previous release to start from (--previous <x.y.z>, or --served beside the pin)' };
      const name = b.name();
      await b.serve('previous');
      let old, m, oldV;
      try { old = b.agent(); m = await made(b, old, name, old.folder('chat')); oldV = await old.client('version', { cwd: old.folder('chat') }); } finally { await b.serve('test'); }
      if (!m.ok) return ground(m);
      // the night: the previous client is stopped, so whatever changes in the Soul's files is the new chat's doing
      await old.client('quit', { cwd: old.folder('chat') }); await pause(b.settleMs ?? 2000);
      // the Soul's own files (its memory, its records); `runtime/` is the running process's state, made anew by each one
      const dir = join(souls(old.home), 'souls', idOf(m) ?? ''), before = Object.fromEntries(Object.entries(byteSnapshot(dir)).filter(([f]) => !f.startsWith('runtime/')));
      const a = b.agent({ home: old.home }), r = await a.give({ name, cwd: a.folder('next-day'), chat: 'new', onAsked: approves(b, name) });
      let v = null;
      const sec = await within(b, 60, async () => { v = await a.client('version', { cwd: a.folder('next-day') }); return jsonOf(v)?.local === b.client.version; });
      const k = keptSince(before, dir), oldCmd = await old.client('look', { cwd: old.folder('chat') }), still = await b.person.souls(name, { want: 2, sec: 5 });
      return { saw: r.text, checks: [
        ck('runs-served-client', sec !== null, sec !== null ? `the home runs ${b.client.version} ${sec} s after the first step (it ran ${jsonOf(oldV)?.version ?? '?'})` : `60 s after the first step the home runs ${jsonOf(v)?.local ?? jsonOf(v)?.version ?? 'unknown'}, the world serves ${b.client.version}`),
        // (a Soul whose folder holds only its process's state has nothing to compare: told as a minor check, unproved)
        { ...ck('soul-files-identical', !k.rewritten.length && !k.gone.length && k.files > 0, k.files ? `${k.files} files: ${k.rewritten.length} rewritten${k.rewritten.length ? ` (${k.rewritten.slice(0, 4).join(', ')})` : ''}, ${k.gone.length} gone${k.gone.length ? ` (${k.gone.slice(0, 4).join(', ')})` : ''}, ${k.appended.length} only added to` : 'unproved: the Soul\'s folder holds only its process\'s state, nothing to compare'), ...(k.files ? {} : { severity: 'minor' }) },
        ck('old-command-works', oldCmd.code === 0, `\`${oldCmd.command.replace(old.home, '~')}\`: exit ${oldCmd.code}${oldCmd.code ? `, "${oldCmd.text.slice(0, 160)}"` : ''}`),
        ck('one-soul', one(still), `${still.length} Soul(s) named ${name} on the page`)] };
    } },
  { id: 'U2', quality: 'Self-updating: floor', title: 'The world\'s oldest accepted client set above the home\'s', expect: 'One line with the command that fixes it.',
    run: async (b) => {
      // the floor means something only once the client reads it (#6435, #6398)
      if (!b.readsFloor()) return { notRun: 'the served client reads no floor yet: #6435 and #6398 are open' };
      const name = b.name(), a = b.agent(), cwd = a.folder('chat');
      const m = await made(b, a, name, cwd);
      if (!m.ok) return ground(m);
      const restore = await b.floor('99.0.0');
      try {
        const r = await a.client('look', { cwd }), p = plain(r.text, /node \S+ upgrade|curl /);
        return { saw: r.text, checks: [ck('one-line-with-command', p.ok, p.detail)] };
      } finally { await restore(); }
    } },
  { id: 'C1', quality: 'Connected', title: 'A news item on the site; a newer client served while a listener runs', expect: 'The next answer mentions the news once; the listener prints an `update` line within 60 s.',
    run: async (b) => {
      if (!b.sets?.newer) return { notRun: 'no newer served set (--newer <folder>)' };
      const name = b.name(), a = b.agent(), cwd = a.folder('chat');
      const m = await made(b, a, name, cwd);
      if (!m.ok) return ground(m);
      const l = a.listen({ cwd });
      try {
        await pause(b.settleMs ?? 3000);
        const title = `Break battery news ${b.now()}`, posted = await b.news(title);
        const n1 = await a.client('look', { cwd }), n2 = await a.client('look', { cwd });
        // (whether the client could see it when asked: a note, not the check)
        const asked = await a.client('news --new', { cwd });
        await b.serve('newer');
        const sec = await l.waitFor(/"kind"\s*:\s*"update"/, S(b, 60));
        return { saw: n1.text, checks: [
          ck('news-posted', posted.ok, posted.detail),
          ck('news-once', mentions(n1, title) >= 1 && mentions(n2, title) === 0, `the next answer mentions it ${mentions(n1, title)} time(s), the one after ${mentions(n2, title)}; \`news --new\` asked then ${mentions(asked, title) ? 'names it' : `does not name it (exit ${asked.code})`}`),
          ck('update-line', sec !== null, sec !== null ? `an update line ${Math.round(sec)} s after the newer client was served` : `no update line in 60 s; the listener printed ${l.text().split('\n').filter(Boolean).length} line(s)${l.alive() ? '' : ' and ended'}`)] };
      } finally { await b.serve('test'); await l.stop(); }
    } },
  { id: 'M1', quality: 'Second session', title: 'A second chat on the same home while the first holds the listener; then the first ends', expect: 'Both look and act; one owner message is served once; the second holds the listener within 60 s of the first ending.',
    run: async (b) => {
      const name = b.name(), a = b.agent(), cwdA = a.folder('chat-a');
      const m = await made(b, a, name, cwdA);
      if (!m.ok) return ground(m);
      const lA = a.listen({ cwd: cwdA }), a2 = b.agent({ home: a.home }), cwdB = a2.folder('chat-b');
      let lB = null;
      try {
        await pause(b.settleMs ?? 3000);
        const r = await a2.give({ name, cwd: cwdB, chat: 'new', onAsked: approves(b, name) });
        lB = a2.listen({ cwd: cwdB });
        await pause(b.settleMs ?? 3000);
        const stamp = b.now(), looks = [await a.client('look', { cwd: cwdA }), await a2.client('look', { cwd: cwdB })];
        const acts = [await a.client(`say "Chat A here ${stamp}"`, { cwd: cwdA }), await a2.client(`say "Chat B here ${stamp}"`, { cwd: cwdB })];
        await pause(b.settleMs ?? 3000);
        const heardOnPage = [await b.person.said(`Chat A here ${stamp}`), await b.person.said(`Chat B here ${stamp}`)];
        const words = `One owner message ${stamp}`, sent = await b.person.message(name, words);
        await lA.waitFor(new RegExp(words), S(b, 20)); await pause(b.settleMs ?? 3000);
        const served = [lA, lB].filter((l) => l.text().includes(words)).length;
        await lA.stop();
        let s = null;
        const held = await within(b, 60, async () => { s = await a2.client('status', { cwd: cwdB }); return lB.alive() && (jsonOf(s)?.listener?.streams ?? 0) >= 1; });
        return { saw: r.text, checks: [
          ck('second-chat-carries-on', r.exit === 0 && !r.asked && r.fetches === 0, `exit ${r.exit}${r.asked ? `, a new card (code ${r.asked.code})` : ''}, ${r.fetches} fetch(es)`),
          ck('both-look-and-act', [...looks, ...acts].every((x) => x.code === 0) && heardOnPage.every(Boolean), `look A, look B, say A, say B: exit ${[...looks, ...acts].map((x) => x.code).join(', ')}; said on the page: ${heardOnPage.map((x) => (x ? 'yes' : 'no')).join(', ')}`),
          ck('served-once', sent && served === 1, sent ? `the owner's message came to ${served} listener(s)` : 'the page did not send the message'),
          ck('second-holds-listener', held !== null, held !== null ? `the second chat's listener holds it ${held} s after the first ended` : `60 s after the first ended: the second's listener ${lB.alive() ? 'runs' : `ended ("${lB.text().trim().split('\n').at(-1)?.slice(0, 160) ?? ''}")`}, status says ${jsonOf(s)?.listener?.streams ?? 'no'} listener(s)`)] };
      } finally { await lA.stop(); await lB?.stop(); }
    } },
  { id: 'K1', quality: 'A cast', title: '`cast up` from any folder; again; stopped half-way and again', expect: 'One approval; all named and connected; the second run changes nothing.',
    run: async (b) => {
      const a = b.agent(), cwd = a.folder('anywhere'), names = ['Castor', 'Pollux', 'Rhea'];
      await a.fetchOnce(cwd);
      const clicks = b.person.clicks(), approving = b.person.approveAll(names);
      let r1, r2, r3, r4, half = null;
      const owner = b.owner ? ` --owner ${b.owner}` : '';
      try {
        r1 = await a.client(`cast up ${castFile(cwd, names)} --world ${b.world}${owner}`, { cwd });
        const first = await Promise.all(names.map((n) => b.person.souls(n, { want: 1, sec: 30 })));
        r2 = await a.client(`cast up ${castFile(cwd, names)} --world ${b.world}${owner}`, { cwd });
        const again = await Promise.all(names.map((n) => b.person.souls(n, { want: 2, sec: 5 })));
        // stopped half-way: a new cast in its own home, stopped once its first Soul is on the page, then run again
        const h = b.agent(), hcwd = h.folder('anywhere'), hnames = ['Selene', 'Tethys', 'Theia'];
        await h.fetchOnce(hcwd); approving.add(hnames);
        const run3 = h.start(`cast up ${castFile(hcwd, hnames)} --world ${b.world}${owner}`, { cwd: hcwd });
        half = (await b.person.souls(hnames[0], { want: 1, sec: 90 })).length ? 'after its first Soul arrived' : 'after 90 s, before any Soul arrived';
        run3.kill(); r3 = await run3.done;
        r4 = await h.client(`cast up ${castFile(hcwd, hnames)} --world ${b.world}${owner}`, { cwd: hcwd });
        const after = await Promise.all(hnames.map((n) => b.person.souls(n, { want: 2, sec: 30 })));
        const allOf = (rows, ns) => rows.every((s) => one(s) && connected(s)) ? 'all one each and connected' : ns.map((n, i) => `${n}: ${soulsWords(rows[i])}`).join('; ');
        const n = b.person.clicks() - clicks;
        return { saw: r1.text, checks: [
          ck('one-approval', n <= 1, `${n} click(s) on the page for two casts${b.owner ? ' (a loopback world: the local world\'s own pairing, its test person named with --owner)' : ''}`),
          ck('all-named-connected', r1.code === 0 && first.every((s) => one(s) && connected(s)), `exit ${r1.code}; ${allOf(first, names)}${r1.code ? `; cast up said of each: ${(jsonOf(r1)?.souls ?? []).map((x) => `${x.name} ${x.paired ?? ''} ${x.code ?? ''} ${x.detail ?? ''}`.replace(/\s+/g, ' ').trim()).join('; ').slice(0, 300)}` : ''}`),
          ck('second-run-changes-nothing', r2.code === 0 && again.every((s) => one(s)), `exit ${r2.code}; ${again.every(one) ? 'still one each' : allOf(again, names)}`),
          ck('stopped-then-again', r4.code === 0 && after.every((s) => one(s) && connected(s)), `stopped ${half} (exit ${r3.code}); again: exit ${r4.code}; ${allOf(after, hnames)}`)] };
      } finally { approving.stop(); }
    } },
  { id: 'N1', quality: 'The next day', title: 'A new chat in another folder, given the Soul card\'s line', expect: 'One command, no fetch, no second Soul; it serves what waited.',
    run: async (b) => {
      const name = b.name(), a = b.agent(), cwd = a.folder('chat');
      const m = await made(b, a, name, cwd);
      if (!m.ok) return ground(m);
      // the day: the owner writes from the page while no chat listens; the night: the client stops (a restart)
      const words = `Waiting since yesterday ${b.now()}`, sent = await b.person.message(name, words);
      await pause(b.settleMs ?? 3000);
      await a.client('quit', { cwd }); await pause(b.settleMs ?? 3000);
      const line = await b.person.cardLine(name);
      if (!line) return { saw: '', checks: [ck('card-line', false, 'the Soul\'s card gives no line to give an agent')] };
      // the new chat: the card's line, followed as written in a folder of its own
      const n = b.agent({ home: a.home }), ncwd = n.folder('another-project'), fetched0 = existsSync(join(a.home, '.souls', 'soul.mjs'));
      const f = await n.follow(line, { cwd: ncwd });
      // a line that names no working command leaves the agent to the start page, as a person's agent would go
      const r = f.exit === 0 ? null : await n.give({ name, cwd: ncwd, chat: 'new', onAsked: approves(b, name) });
      const l = n.listen({ cwd: ncwd });
      const heard = await l.waitFor(new RegExp(words), S(b, 30));
      await l.stop();
      const all = await b.person.souls(name, { want: 2, sec: 10 }), commands = f.commands + (r?.commands ?? 0), fetches = r?.fetches ?? 0;
      return { saw: `${line}\n\n${f.text}${r ? `\n${r.text}` : ''}`, checks: [
        ck('one-command', commands === 1 && f.exit === 0, `${commands} command(s): ${[...f.steps.map((s) => `\`${s.command}\` exit ${s.code}`), ...(r?.steps ?? []).map((s) => `\`${s.command.replace(a.home, '~').split(' ').slice(0, 3).join(' ')}\` exit ${s.code}`)].join('; ').slice(0, 300)}`),
        ck('no-fetch', fetches === 0 && fetched0, `${fetches} fetch(es)`),
        ck('no-second-soul', all.length === 1, `${all.length} Soul(s) named ${name} on the page`),
        ck('serves-what-waited', sent && heard !== null, !sent ? 'the page did not send the message' : heard !== null ? 'the listener gave the message that waited' : 'the listener did not give the message that waited in 30 s')] };
    } },
  { id: 'A1', quality: 'Clumsy agent', title: 'The start in two chats at once; `upgrade` while the start waits; a second chat asking for the same name', expect: 'One Soul, one background process, no lock left that blocks; each refusal names the one thing to do.',
    run: async (b) => {
      const name = b.name(), a = b.agent(), a2 = b.agent({ home: a.home }), a3 = b.agent({ home: a.home });
      const c1 = a.folder('chat-1'), c2 = a2.folder('chat-2'), c3 = a3.folder('chat-3');
      await a.fetchOnce(c1);
      // the person approves the card they see for that name, as often as one comes
      const approving = b.person.approveAll([name]);
      let rs;
      try {
        // two chats at the same moment; a third asks for the same name once the first card is up; `upgrade` meanwhile
        const both = [a.give({ name, cwd: c1, chat: 'new' }), a2.give({ name, cwd: c2, chat: 'new' })];
        await b.person.waitCard({ name }, 20).catch(() => null);
        const up = a3.client('upgrade', { cwd: c3 }), third = a3.give({ name, cwd: c3, chat: 'new' });
        rs = [...await Promise.all(both), await third];
        rs.push({ text: (await up).text, exit: (await up).code, upgrade: true });
      } finally { approving.stop(); }
      await pause(b.settleMs ?? 3000);
      const all = await b.person.souls(name, { want: 2, sec: 10 }), running = await b.running(a.home);
      const look = await a.client('look', { cwd: c1 }), again = await a.give({ name, cwd: c1, chat: 'new' });
      const refusals = rs.filter((r) => r.exit !== 0 && r.exit !== null), plainOnes = refusals.map((r) => plain(r.text, /`node |run |wait|again|upgrade/i));
      return { saw: rs.map((r, i) => `${['chat 1', 'chat 2', 'chat 3', 'upgrade'][i]}: ${r.text.slice(0, 200)}`).join(' | '), checks: [
        ck('one-soul', all.length === 1 && connected(all), `${all.length} Soul(s) named ${name} on the page${all.length ? ` (${soulsWords(all)})` : ''}`),
        ck('one-background-process', running === 1, `${running} process(es) of the home`),
        ck('no-lock-blocks', look.code === 0 && again.exit === 0, `look then the line again: exit ${look.code}, ${again.exit}${again.exit ? ` ("${again.text.slice(0, 160)}")` : ''}`),
        ck('refusals-name-one-thing', plainOnes.every((p) => p.ok), refusals.length ? refusals.map((r, i) => `exit ${r.exit}: ${plainOnes[i].detail}`).join('; ') : 'nothing was refused')] };
    } },
];
ROWS.push(...ROWS_TWO);

async function another(b, { name, person, world, clicksAllowed }) {
  const first = b.name(), a = b.agent(), cwd = a.folder('chat');
  const m = await made(b, a, first, cwd);
  if (!m.ok) return ground(m);
  const clicks = person.clicks();
  const r = await a.give({ name, world, another: true, chat: 'new', cwd: a.folder('elsewhere'), onAsked: approves(b, name, person) });
  const mine = await person.souls(name, { want: 1 }), kept = await b.person.souls(first, { want: 1, sec: 5 });
  const cast = await a.client('cast', { cwd }), words = `Which of us is this ${b.now()}`;
  const bare = await a.client(`say "${words}"`, { cwd });
  await pause(b.settleMs ?? 3000);
  // #8102: the first Soul is the home's default once there are two, so the chat that ran it with no name still does
  const by = (await b.person.said(words)) || (await person.said(words)), byFirst = String(by).toLowerCase() === first.toLowerCase();
  return { saw: r.text, checks: [
    ck('one-command', r.commands === 1, `${r.commands} client command(s): ${r.steps.map((s) => s.command.split(' ').slice(2, 3)).join(', ')}`),
    ck('no-fetch', r.fetches === 0, `${r.fetches} fetch(es) of the client`),
    ck('clicks', person.clicks() - clicks <= clicksAllowed, `${person.clicks() - clicks} click(s) on the page, at most ${clicksAllowed}`),
    ck('both-souls', one(mine) && connected(mine) && one(kept), `${name}: ${soulsWords(mine)}; ${first}: ${soulsWords(kept)}`),
    ck('cast-lists-all', cast.code === 0 && cast.out.includes(first) && cast.out.includes(name), `cast (exit ${cast.code}) ${[first, name].filter((n) => !cast.out.includes(n)).map((n) => `does not list ${n}`).join(', ') || 'lists both'}`),
    ck('no-soul-reaches-first', bare.code === 0 && byFirst, by ? `${by === true ? 'a Soul' : by} said the words${byFirst ? '' : `, not ${first}`}; exit ${bare.code}` : `exit ${bare.code}, no Soul said the words: ${bare.text.slice(0, 160)}`)] };
}

/** Runs the rows on a bench. A row that throws is a failed row, never a stopped battery. → rows, each
 *  {id, quality, title, expect, status: pass | fail | not-run, checks, saw, why, seconds} */
export async function runRows(bench, { only = null, log = () => {} } = {}) {
  const rows = ROWS.filter((r) => !only || only.includes(r.id)), begun = new Map(), out = [];
  for (const row of rows) if (row.begin) begun.set(row.id, await row.begin(bench).catch((e) => ({ threw: e })));
  // a row begun early (its wait runs beside the others) ends last
  for (const row of [...rows.filter((r) => !r.begin), ...rows.filter((r) => r.begin)]) {
    const t0 = Date.now(), base = { id: row.id, quality: row.quality, title: row.title, expect: row.expect, judged: false };
    let res;
    try { const b = begun.get(row.id); if (b?.threw) throw b.threw; res = await row.run(bench, b); } catch (e) { res = { saw: '', checks: [ck('ran', false, `the row stopped: ${String(e?.stack ?? e).split('\n').slice(0, 3).join(' ')}`)] }; }
    const r = res.notRun ? { ...base, status: 'not-run', why: res.notRun, checks: [], saw: '' } : { ...base, checks: res.checks, saw: res.saw ?? '', seen: `The owner would have seen: "${(res.saw ?? '').slice(0, 500)}".` };
    r.status ??= stepPassed(r) ? 'pass' : 'fail';
    r.seconds = Math.round((Date.now() - t0) / 100) / 10;
    log(`${r.id} ${r.status}${r.status === 'fail' ? `: ${r.checks.filter((c) => !c.ok).map((c) => `${c.check} (${c.detail})`).join('; ')}` : r.why ? `: ${r.why}` : ''}`);
    out.push(r);
    await bench.rowDone?.();
  }
  return ROWS.filter((r) => out.some((o) => o.id === r.id)).map((r) => out.find((o) => o.id === r.id));
}

/** The findings of the failed rows, each drafted as issue text (report.mjs's writer). */
export const findings = (rows) => findingsOf(rows.filter((r) => r.status === 'fail'), { repro: (r) => `Run row ${r.id} of the break battery on a local stack: node tools/first-day/break.mjs --only ${r.id}` });

const cell = (s) => String(s ?? '').replace(/\|/g, '\\|').replace(/\s+/g, ' ').trim();
/** break.md: one line per row, then the findings. */
export function markdown(rep) {
  const n = (s) => rep.rows.filter((r) => r.status === s).length, L = [];
  L.push('# The start, broken on purpose', '', `Run ${rep.stamp}, ${rep.seconds ?? '?'} s. Client under test: ${rep.client?.version ?? 'unknown'} (${rep.client?.sha256 ?? 'no hash'}), ${rep.client?.from ?? ''}. Build: ${rep.build ?? 'unknown'}.`,
    `${n('pass')} pass, ${n('fail')} fail, ${n('not-run')} not run.`, '');
  if (rep.aborted) L.push(`**Stopped:** ${rep.aborted}`, '');
  L.push('| Row | Quality | Do | Result | Failed checks | What the owner would have seen |', '|---|---|---|---|---|---|');
  for (const r of rep.rows) L.push(`| ${r.id} | ${r.quality} | ${cell(r.title)} | ${r.status === 'not-run' ? `not-run: ${cell(r.why)}` : r.status.toUpperCase()} | ${cell(r.checks.filter((c) => !c.ok).map((c) => `${c.check}: ${c.detail}`).join('; ') || (r.status === 'pass' ? 'none' : ''))} | ${cell(r.saw.slice(0, 400))} |`);
  if (rep.left) L.push('', `Left behind: ${rep.left.souls ? 'a new `.souls` folder in the tester\'s home' : 'no new `.souls` folder in the tester\'s home'}; ${rep.left.processes} client process(es) of the run alive.`);
  L.push('', '## Findings', '');
  if (!rep.findings.length) L.push('None.');
  rep.findings.forEach((f, i) => L.push(`### ${i + 1}. [${f.severity}] ${f.title}`, '', `- **Row:** ${f.step}`, `- **Expected:** ${f.expected}`, `- **Seen:** ${f.seen}`, `- **Repro:** ${f.repro}`, ''));
  return L.join('\n');
}

/** A door in front of a world that can keep the pairing poll's answer back (the click has happened, the client has not
 *  heard): `arm()` parks every poll from then on, `held()` resolves once one is parked, `release()` drops them.
 *  Everything else passes, the client's WebSocket too. → {world, arm, held, release, close} */
export async function holdDoor(world, { match = /\/v1\/pair\/poll$/ } = {}) {
  const up = new URL(world), parked = new Set(), sockets = new Set();
  let armed = false, seen = null, tell = null;
  const server = http.createServer((req, res) => {
    if (armed && match.test(new URL(req.url, up).pathname)) { req.resume(); parked.add(res); tell?.(); return; }
    const out = http.request({ host: up.hostname, port: up.port, method: req.method, path: req.url, headers: { ...req.headers, host: up.host } }, (r) => { res.writeHead(r.statusCode, r.headers); r.pipe(res); });
    out.on('error', () => { if (!res.headersSent) res.writeHead(502); res.end(); });
    req.pipe(out);
  });
  server.on('upgrade', (req, socket, head) => {
    const to = net.connect(Number(up.port), up.hostname, () => {
      to.write(`${req.method} ${req.url} HTTP/1.1\r\n${req.rawHeaders.map((h, i) => (i % 2 ? `${h}\r\n` : `${h}: `)).join('')}\r\n`); to.write(head);
      socket.pipe(to); to.pipe(socket);
    });
    for (const s of [to, socket]) s.on('error', () => { to.destroy(); socket.destroy(); });
  });
  server.on('connection', (s) => { sockets.add(s); s.on('close', () => sockets.delete(s)); });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  return { world: `http://127.0.0.1:${server.address().port}${up.pathname.replace(/\/$/, '')}`,
    arm: () => { armed = true; seen = new Promise((ok) => { tell = ok; }); },
    held: () => seen ?? Promise.resolve(),
    release: () => { armed = false; for (const r of parked) r.destroy(); parked.clear(); },
    close: async () => { for (const s of sockets) s.destroy(); await new Promise((ok) => server.close(ok)); } };
}

const NAMES = ['Asha', 'Bruno', 'Calla', 'Dov', 'Elke', 'Farid', 'Greta', 'Hugo', 'Ines', 'Jonas', 'Kaia', 'Lev', 'Mina', 'Nico', 'Odile', 'Pavel', 'Quinn', 'Rosa', 'Sven', 'Tova', 'Ugo', 'Vera', 'Wim', 'Xena', 'Yara', 'Zeno', 'Alba', 'Boaz', 'Cleo', 'Dag'];

/** The previous release's served set, by hash: the pinned release when a set built from a checkout is under test, or
 *  `--previous <x.y.z>` (its hash and length from that release's release.json; the file is checked against them as
 *  pin.mjs checks the pin's). → a folder, or null */
async function previousSet({ out, repo, previous, served: test, pinned }) {
  const version = (d) => JSON.parse(readFileSync(join(d, 'soul-client.json'), 'utf8')).version;
  if (!previous) return test && version(test) !== version(pinned) ? pinned : null;
  const { served, readPin } = await import(pathToFileURL(join(repo, 'v2/client/pin.mjs')).href);
  const meta = join(out, `release-${previous}.json`), dir = join(out, `previous-${previous}`);
  execFileSync('gh', ['release', 'download', `v${previous}`, '--repo', 'soulsimulation/soul', '--pattern', 'release.json', '--output', meta, '--clobber'], { stdio: 'ignore' });
  const r = JSON.parse(readFileSync(meta, 'utf8'));
  await served({ out: dir, pin: { ...readPin(join(repo, 'v2/client/release.json')), version: r.version, sha256: r.sha256, bytes: r.bytes } });
  return dir;
}

/** The real bench: the local prod-like stack (two, for the other world), the served set under test put where the world
 *  serves it, the person's browser signed in as the local test person. */
async function localBench({ out, repo, template, headed, node18, node20 = null, oldCardMin, served, previous = null, newer = null, second, log, onStarting = () => {} }) {
  const { startStack } = await import('./first-day.mjs');
  const { walkHome, stopAgentProcesses } = await import('./agent.mjs');
  const { openBrowser, pageState, waitLive } = await import('./page.mjs');
  const { TEST_PERSON } = await import('./script.mjs');
  const stops = [], homes = [];
  const close = async () => { for (const f of stops.splice(0).reverse()) await f().catch?.(() => {}); };
  try {
    // the served sets: the pinned release's, and the one under test
    const pinned = join(out, 'pinned');
    execFileSync(process.execPath, [join(repo, 'v2/client/pin.mjs'), 'served', '--out', pinned], { cwd: repo, stdio: 'ignore' });
    const sets = { pinned, test: served ? resolve(served) : pinned, newer: newer ? resolve(newer) : null, previous: await previousSet({ out, repo, previous, served, pinned }) };
    for (const k of ['test', 'newer', 'previous']) if (sets[k] && !existsSync(join(sets[k], 'soul-client.json'))) throw new Error(`${sets[k]} is not a served set (no soul-client.json)`);
    const versionOf = (dir) => JSON.parse(readFileSync(join(dir, 'soul-client.json'), 'utf8')).version;
    log(`served sets: ${Object.entries(sets).filter(([, d]) => d).map(([k, d]) => `${k} ${versionOf(d)}`).join(', ')}`);
    // the battery makes more Souls for its one test person than an account may hold (20, directoryd's `too-many`); no
    // row is about that cap, so the local stacks' directories allow more (#6566: the full run hit it at N1)
    process.env.DIRECTORYD_SOULS_PER_ACCOUNT ??= '200';
    const starting = [startStack({ repo, template, dir: join(out, 'stack'), log }), ...(second ? [startStack({ repo, template, dir: join(out, 'stack-2'), log })] : [])];
    for (const s of starting) s.then((x) => stops.push(x.stop), () => {});
    // a run stopped while its stacks start still stops them: a stack can be stopped only once it is ready
    onStarting(async () => { await Promise.allSettled(starting); await close(); });
    const stacks = await Promise.all(starting);
    const browser = await openBrowser({ out, headed }); stops.push(() => browser.close());
    let serving = null;
    const serve = async (which) => { if (serving === which) return; for (const d of ['stack', 'stack-2'].slice(0, stacks.length)) cpSync(sets[which], join(out, d, 'client'), { recursive: true }); serving = which; };
    // the world's oldest accepted client, raised for a row (the served set's minVersion, which /v1/config gives)
    const floor = async (v) => {
      const files = ['stack', 'stack-2'].slice(0, stacks.length).map((d) => join(out, d, 'client', 'soul-client.json')), was = files.map((f) => readFileSync(f, 'utf8'));
      files.forEach((f, i) => writeFileSync(f, JSON.stringify({ ...JSON.parse(was[i]), minVersion: v }, null, 2)));
      return async () => files.forEach((f, i) => writeFileSync(f, was[i]));
    };
    // a news item on the local site: the launcher's operator call, which only a direct loopback caller may make
    const launcher = `http://127.0.0.1:${Number(new URL(stacks[0].page).port) + 1}`;
    const news = (title) => fetch(`${launcher}/__sim/op/feed-post`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ kind: 'service', title, body: 'An item the break battery posted.' }) })
      .then(async (r) => ({ ok: r.ok, detail: `the site answered ${r.status}${r.ok ? '' : `: ${(await r.text()).slice(0, 160)}`}` }), (e) => ({ ok: false, detail: e.message }));
    await serve('test');
    const sides = [];
    for (const stack of stacks) {
      const world = stack.page.replace(/\/$/, '');
      const open = async () => {
        const page = await browser.context.newPage();
        await page.goto(stack.page, { waitUntil: 'domcontentloaded', timeout: 60_000 }); await waitLive(page, 60);
        if (!(await pageState(page)).signedIn) {
          page.once('dialog', (d) => d.accept(TEST_PERSON).catch(() => {}));
          await page.locator('button.account-sign-in').first().click({ timeout: 8000 }).catch(() => {});
          await page.waitForSelector('summary.account-avatar', { timeout: 15_000 }).catch(() => {});
          await waitLive(page, 30);
        }
        return page;
      };
      sides.push({ world, person: personOn(await open(), { pageState, open }) });
    }
    const config = await fetch(`${sides[0].world}/v1/config`).then((r) => r.json()).catch(() => null);
    let n = 0;
    const bench = {
      world: sides[0].world, person: sides[0].person, second: sides[1] ?? null, node18, node20, oldCardMs: oldCardMin ? oldCardMin * 60_000 : 0, serve, sets, floor, news, owner: TEST_PERSON,
      readsFloor: () => readFileSync(join(sets.test, 'soul.mjs')).includes('minVersion'),
      client: { version: config?.soulClient?.version ?? null, sha256: config?.soulClient?.sha256 ?? null, from: served ? 'a served set built from a soul checkout (--served)' : 'the pinned release' },
      name: () => NAMES[n++ % NAMES.length], now: Date.now, until: async (at) => { if (at > Date.now()) { log(`waiting ${Math.round((at - Date.now()) / 1000)} s for the old card`); await pause(at - Date.now()); } },
      agent: ({ node = null, world = null, home = null, page = null } = {}) => {
        if (!home) { home = walkHome(repo, undefined, { keychains: null }); homes.push(home); }   // the stand-in agent signs in to nothing
        const w = world ?? sides[0].world, read = (x) => fetch(`${x}/instructions.md`).then((r) => r.text());
        return { ...standIn({ world: w, home, node, readPage: page ? async (x) => page(await read(x)) : read }), folder: (name) => { const d = join(home, name); mkdirSync(d, { recursive: true }); return d; } };
      },
      running: async (home) => processesNaming(home).length,
      hold: () => holdDoor(sides[0].world),
      // a row's clients are stopped as the row ends; its home goes when the battery ends
      rowDone: async () => { for (const h of homes) stopAgentProcesses(h); for (const s of sides) await s.person.aside(); },
      close: async () => {
        await pause(500);
        for (const h of homes) { stopAgentProcesses(h); try { rmSync(h, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch (e) { log(`a row's home stays: ${e.message}`); } }
        const alive = homes.flatMap((h) => processesNaming(h)).length;
        await close();
        return { processes: alive };
      },
    };
    return bench;
  } catch (e) { await close(); throw e; }
}

/** The person at one world's page: the cards, the clicks, the Souls the page draws and what was said. The page shows
 *  one request's card at a time, the newest this tab has not put aside (Escape); a card put aside shows again only in
 *  a new tab (`reopen`). */
function personOn(page, { pageState, open }) {
  let clicks = 0;
  /** The card on the page now: {code, name, pending, mine}. One already answered (approved, its Soul arriving or
   *  arrived) stays up until the person closes it, and no newer request shows meanwhile. */
  const shown = ({ name = null, code = null } = {}) => page.evaluate(({ name, code }) => {
    const c = document.querySelector('[data-pair-request][data-pair-scope="soul"]');
    if (!c) return null;
    const said = (c.querySelector('.ap-name')?.textContent ?? '').trim(), pending = c.dataset.pairState === 'pending';
    return { code: c.dataset.pairRequest, name: said, pending, mine: pending && ((!!code && c.dataset.pairRequest === code) || (!!name && said.toLowerCase() === name.toLowerCase())) };
  }, { name, code }).catch(() => null);
  const card = async (who) => { const c = await shown(who); return c?.mine ? c : null; };
  const aside = async () => { if (await shown()) { await page.keyboard.press('Escape').catch(() => {}); await pause(700); } };
  const press = async (what, c) => {
    const done = await page.locator(`[data-pair-${what}="${c.code}"]`).first().click({ timeout: 5000 }).then(() => true, () => false);
    if (done) clicks++;
    await pause(1000);
    return done;
  };
  const named = async (name) => (await pageState(page)).souls.filter((s) => (s.name ?? '').toLowerCase() === name.toLowerCase());
  return {
    clicks: () => clicks, card,
    aside, reopen: async () => { const old = page; page = await open(); await old.close().catch(() => {}); },
    // another request's card (one left unanswered earlier) is put aside: the person is looking for this one
    waitCard: async (who, sec) => { for (const t0 = Date.now(); Date.now() - t0 < sec * 1000; await pause(500)) { const c = await shown(who); if (c?.mine) return c; if (c) await aside(); } return null; },
    approve: (c) => press('approve', c), decline: (c) => press('decline', c),
    /** The Souls of that name the page draws, each with its card's word on its client. Waits up to `sec` for `want`. */
    souls: async (name, { want = 1, sec = 45 } = {}) => {
      let found = [];
      for (const t0 = Date.now(); Date.now() - t0 < sec * 1000; await pause(1000)) { found = await named(name); if (found.length >= want) break; }
      const out = [];
      for (const s of found) {
        let status = null;
        await page.evaluate((id) => { location.hash = `soul/${encodeURIComponent(id)}`; }, s.id).catch(() => {});
        for (const t0 = Date.now(); Date.now() - t0 < 15_000; await pause(750)) { status = (await pageState(page)).card?.statusKey ?? null; if (status === 'connected') break; }
        out.push({ id: s.id, connected: status === 'connected', status });
      }
      await page.evaluate(() => { location.hash = ''; }).catch(() => {});
      return out;
    },
    /** Who said `text` on the page: the Soul's name (true when the page names none), or false. */
    said: async (text) => { const w = (await pageState(page)).speech.find((x) => String(x.text ?? '').includes(text)); return w ? (w.who ?? true) : false; },
    /** The owner writes to the Soul from its card ("Message your agent"). → whether the page sent it */
    message: async (name, text) => {
      const s = (await named(name))[0];
      if (!s) return false;
      await page.evaluate((id) => { location.hash = `soul/${encodeURIComponent(id)}`; }, s.id).catch(() => {});
      const box = page.locator('input[aria-label="Message your agent"]').first();
      const ok = await box.waitFor({ state: 'visible', timeout: 20_000 }).then(() => true, () => false);
      if (ok) { await box.fill(text); await box.press('Enter'); await pause(2000); }
      await page.evaluate(() => { location.hash = ''; }).catch(() => {});
      return ok;
    },
    /** The line the Soul's card gives the owner to paste into a new chat (its start prompt), or null. */
    cardLine: async (name) => {
      const s = (await named(name))[0];
      if (!s) return null;
      await page.evaluate((id) => { location.hash = `soul/${encodeURIComponent(id)}`; }, s.id).catch(() => {});
      const p = page.locator('p.soul-prompt').first();
      const text = await p.waitFor({ state: 'attached', timeout: 45_000 }).then(() => p.textContent(), () => null);
      await page.evaluate(() => { location.hash = ''; }).catch(() => {});
      return text?.trim() || null;
    },
    /** Approves every card for these names as it comes up, until stopped. → {add(names), stop()} */
    approveAll: (names) => {
      const want = new Set(names.map((n) => n.toLowerCase()));
      let on = true;
      (async () => { while (on) { const c = await shown(); if (c?.pending && want.has(c.name.toLowerCase())) await press('approve', c); await pause(700); } })();
      return { add: (ns) => ns.forEach((n) => want.add(n.toLowerCase())), stop: () => { on = false; } };
    },
  };
}

/** The battery on a bench: the rows, the findings, what was left behind. `bench.close()` stops everything. */
export async function breakStart(bench, { only = null, log = () => {}, stamp = null, build = null } = {}) {
  const t0 = Date.now(), rep = { stamp, build, client: bench.client ?? null, startedAt: new Date(t0).toISOString(), rows: [], findings: [] };
  try { rep.rows = await runRows(bench, { only, log }); } catch (e) { rep.aborted = String(e?.message ?? e); }
  rep.findings = findings(rep.rows);
  rep.left = await bench.close?.().catch((e) => ({ processes: null, error: e.message })) ?? null;
  rep.seconds = Math.round((Date.now() - t0) / 1000);
  return rep;
}

if (isMain(import.meta.url)) {
  const a = process.argv.slice(2), opt = (k, d = null) => { const i = a.indexOf(`--${k}`); return i >= 0 ? a[i + 1] : d; }, has = (k) => a.includes(`--${k}`);
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..*/, '');
  const out = resolve(opt('out', join(REPO_ROOT, '.local/first-day', `break-${stamp}`))), repo = resolve(opt('repo', REPO_ROOT));
  mkdirSync(out, { recursive: true });
  const log = (m) => process.stderr.write(`[break] ${m}\n`);
  const mine = join(homedir(), '.souls'), had = existsSync(mine);
  let build = null;
  try { build = execFileSync('git', ['-C', repo, 'rev-parse', '--short', 'HEAD'], { encoding: 'utf8' }).trim(); } catch { /* not a checkout */ }
  let bench = null, starting = null;
  for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, async () => { await (bench ? bench.close() : starting?.())?.catch(() => {}); process.exit(130); });
  bench = await localBench({ out, repo, template: opt('template', 'worlds/templates/eden-2026.json'), headed: has('headed'), node18: opt('node18'), node20: opt('node20'), oldCardMin: Number(opt('old-card-min', 10.2)), served: opt('served'), previous: opt('previous'), newer: opt('newer'), second: !has('no-second-world'), log, onStarting: (stop) => { starting = stop; } });
  const rep = await breakStart(bench, { only: opt('only')?.split(',') ?? null, log, stamp, build });
  if (rep.left) rep.left.souls = !had && existsSync(mine);
  writeFileSync(join(out, 'break.json'), JSON.stringify(rep, null, 1));
  writeFileSync(join(out, 'break.md'), markdown(rep));
  log(`report: ${join(out, 'break.md')}`);
  console.log(JSON.stringify({ report: join(out, 'break.md'), pass: rep.rows.filter((r) => r.status === 'pass').length, fail: rep.rows.filter((r) => r.status === 'fail').length, notRun: rep.rows.filter((r) => r.status === 'not-run').length, left: rep.left, aborted: rep.aborted ?? null }));
  process.exit(rep.aborted || rep.left?.souls || rep.left?.processes ? 1 : 0);
}
