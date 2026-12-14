#!/usr/bin/env node
// #8151: the owner types a sentence in God Mode and sees it built. How long each of our steps takes, from one recording:
//
//   1. send to seen: the box's send to the agent's `listen` answering with the message (the ticket's delivery and the
//      agent's wake);
//   2. seen to first edit: the agent's answer to its first edit reaching the world. A live agent's model turns are in
//      here; this tool's agent is a stand-in with none (the fixed commands an agent runs for the sentence, each one a
//      fresh process of the creator client, as an agent's shell runs them), so what it records here is ours alone;
//   3. edit to drawn: the first edit reaching the world to the last new thing landed. One edit's things drop in one
//      after another (#6519: starts spread over up to 2 s, 2.5 s each), so a thing in the page's entity layer is not yet
//      one the owner sees standing. And edit to shown: drawn and the camera at rest on it (a fresh build flies the
//      camera there, fresh-build.ts; #8254: God Mode stays open over it, with the command's ticket at Done).
//
//   node tools/god-skill/e2e/god-sentence-time.mjs <world page url> --home <creator's souls home> [--dev-name ada]
//        [--storage <playwright storage state>] [--pair --directory <url> --gateway <ws url> [--approver Ada]]
//        [--sentence "a cafe corner by the fountain"] [--repeats 3] [--most-ms 5000] [--out <file.json>]
//
// Signed in as the world's owner: locally the page's dev sign-in (`--dev-name ada` on old-page.mjs's world); on
// soul.game a storage state saved from a signed-in owner (`--storage`). `--home` is the creator's paired home (the
// client's SOULS_HOME); `--pair` pairs it first, as a creator (the grant God Mode's connect line names), approved by the
// directory's dev sign-in (a local world only). The client is the one the worlds serve (`seatClient`: the pinned
// release, or SOUL_CLIENT_SRC). Every time is this machine's clock: the page's frames and the agent's processes are read
// on one machine. The page's view socket says when the box's message was taken (`sent`), given to the agent's socket
// (`picked`) and read, and each intent the agent sent with its phase (`doing`); they are kept as the recording.
// Exit 0 when every take's send to shown (1 + 2 + edit to shown) is at most --most-ms (A2's 5 s), 1 otherwise.
import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from '../../lib/is-main.mjs';
import { browsersPath, launchArgs } from '../../playtest/lib/platform.mjs';
import { REPLICA_PKG, lastJson, seatClient } from '../../playtest/arena/new-engine/seat.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
export const SENTENCE = 'a cafe corner by the fountain';
/** The stand-in agent's commands for the sentence (the god battery's `cafe`, soulsimulation/soul
 *  tools/creator-eval/scripted.json): each `run` is one creator command; `keep` names values from its JSON answer
 *  (a dotted path) for the next ones' `{name}` or `{name+n}`. The last one is the edit. */
export const CAFE = [
  { run: 'search fountain', keep: { fountain: 'found.0.id' } },
  { run: 'where {fountain}', keep: { fx: 'at.0', fz: 'at.1' } },
  { run: 'free 9x7.5 --near {fx},{fz+9}', keep: { x: 'at.0', z: 'at.1' } },
  { run: 'scene place cafe-corner --at {x},{z}', edit: true },
];

/** A dotted path's value in `v` (`found.0.id`), or undefined. */
export const pick = (v, path) => path.split('.').reduce((o, k) => (o == null ? undefined : o[k]), v);
/** A command's words with `{name}` and `{name+n}` / `{name-n}` filled from `kept`; a name not kept throws. */
export function fill(run, kept) {
  return run.replace(/\{(\w+)([+-][\d.]+)?\}/g, (_, k, d) => {
    if (kept[k] === undefined) throw new Error(`god-sentence.unknown: {${k}} was not kept`);
    return d ? String(Math.round((Number(kept[k]) + Number(d)) * 1000) / 1000) : String(kept[k]);
  });
}
/** Words as a shell splits a simple line (no quotes needed by these commands). */
const words = (line) => line.trim().split(/\s+/);

/** The first owner's message in a `listen` answer: `{id, text}` (the daemon's `wait`: `events` of kind `mail`). */
export function mailOf(answer) {
  const all = [...(answer?.events ?? []), ...(answer?.mail ?? [])];
  return all.find((e) => e && (e.kind === 'mail' || !e.kind) && typeof e.id === 'string' && typeof e.text === 'string') ?? null;
}

/** The three times of one take, from its marks (epoch ms on this machine) and the view socket's frames
 *  `[{at, frame}]`. Null where a mark is missing. Our part is all three with a stand-in agent. */
export function takeTimes({ send, seen, commands = [], drawn = null, shown = null, frames = [] }) {
  const ms = (a, b) => (a == null || b == null ? null : Math.round(b - a));
  const first = (f) => frames.find((x) => f(x.frame))?.at ?? null;
  const edit = commands.find((c) => c.edit) ?? null;
  // the first edit reaches the world: the gateway's `doing … sent` for it, else its command's start
  const editSent = first((f) => f.doing?.phase === 'sent' && f.doing?.verb !== 'wait') ?? edit?.start ?? null;
  const sendToSeen = ms(send, seen), seenToEdit = ms(seen, editSent), editToDrawn = ms(editSent, drawn), editToShown = ms(editSent, shown);
  return {
    sendToSeenMs: sendToSeen, seenToEditMs: seenToEdit, editToDrawnMs: editToDrawn, editToShownMs: editToShown,
    ourMs: [sendToSeen, seenToEdit, editToShown].some((v) => v == null) ? null : sendToSeen + seenToEdit + editToShown,
    split: {
      boxTookMs: ms(send, first((f) => f.sent?.id)),
      givenToAgentMs: ms(send, first((f) => f.mail?.state === 'picked')),
      agentReadMs: ms(send, first((f) => f.mail?.state === 'read')),
      commands: commands.map((c) => ({ run: c.run, ms: ms(c.start, c.end), startAfterSeenMs: ms(seen, c.start) })),
      editAnsweredMs: ms(editSent, first((f) => f.doing && ['receipt', 'accepted', 'resolved', 'refused'].includes(f.doing.phase))),
      editCommandEndMs: ms(editSent, edit?.end ?? null),
    },
  };
}

/** In the page: the entity layer's ids now, and a watch, each frame, for ids not among them (inLayer: the layer has the
 *  first; drawn: every one has landed from its drop-in); then for what the owner is shown: a fresh build flies the camera
 *  to it (fresh-build.ts), so the build is shown once it is drawn and the camera has stopped (cameraAt). God Mode stays
 *  open (#8254): godClosed is when it closed, if anything closed it. Epoch ms. */
function watchDrawn() {
  const w = /** @type {any} */ (window), ids = () => [...(w.__soulsEntity?.layer?.model?.entities?.keys?.() ?? [])];
  const before = new Set(ids()), now = () => performance.timeOrigin + performance.now(), start = performance.now();
  const seen = w.__sentenceDrawn = { id: null, kind: null, things: 0, inLayer: null, drawn: null, godClosed: null, cameraAt: null, shown: null };
  let last = null, peak = 0, firstAt = 0;
  const frame = () => {
    const fresh = ids().filter((id) => !before.has(id));
    if (seen.inLayer === null) {
      if (fresh.length) { const e = w.__soulsEntity.layer.model.entities.get(fresh[0]); Object.assign(seen, { id: fresh[0], kind: e?.def ?? e?.kind ?? null, inLayer: now() }); firstAt = performance.now(); }
    } else if (seen.drawn === null) {
      const landed = (id) => { const d = w.__soulsEntity.layer.drawn?.get?.(id); return !!d && performance.now() >= d.t0 + d.dur * 1000; };
      if (fresh.length && fresh.every(landed)) { seen.drawn = now(); seen.things = fresh.length; }
    }
    if (seen.godClosed === null && !document.querySelector('dialog[data-god-modal][open]')) seen.godClosed = now();
    // the flight (camera.ts flyTo, eased in and out): its speed rises to a peak and falls back near zero as it arrives;
    // an idle camera's drift is far slower than that peak
    const p = w.__soulsEntity?.camera?.position, at = p ? [p.x, p.y, p.z] : null;
    const speed = at && last ? Math.hypot(at[0] - last[0], at[1] - last[1], at[2] - last[2]) : 0;
    if (seen.inLayer !== null && seen.cameraAt === null) {
      peak = Math.max(peak, speed);
      const arrived = peak > 0.05 ? speed < peak * 0.02 : performance.now() - firstAt > 1200;   // no flight: it was in view
      if (arrived) seen.cameraAt = now();
    }
    if (seen.shown === null && seen.cameraAt !== null && seen.drawn !== null) seen.shown = now();
    last = at;
    if (seen.shown === null && performance.now() - start < 60_000) requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
  return before.size;
}

function runGod(god, words, { home, pkg, timeoutMs = 120_000 }) {
  return new Promise((ok) => {
    const start = Date.now();
    const p = spawn(process.execPath, [god, ...words], { env: { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: home, SOULS_REPLICA_PKG: pkg }, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = '';
    const t = setTimeout(() => p.kill('SIGKILL'), timeoutMs);
    p.stdout.on('data', (d) => { out += d; });
    p.stderr.on('data', (d) => { err += d; });
    p.on('close', (code) => { clearTimeout(t); ok({ code, start, end: Date.now(), answer: lastJson(out), err: err.slice(-400) }); });
  });
}

/** Pairs `home` as the world's creator: the grant the open God Mode's connect line names, `pair.mjs --creator`, approved
 *  by the test person `approver` through the directory's dev sign-in. A local world only. */
async function pairCreator(tab, { home, directory, gateway, approver, pkg }) {
  const grant = await tab.locator('[data-creator-grant]').first().getAttribute('data-creator-grant', { timeout: 60_000 });
  const { pair } = await seatClient();
  const world = new URL(tab.url()).pathname.split('/')[2];
  const p = spawn(process.execPath, [pair, '--directory', directory, '--world', world, '--gateway', gateway, '--device', 'sentence timer', '--label', 'sentence timer', '--creator', grant],
    { env: { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: home, SOULS_REPLICA_PKG: pkg }, stdio: ['ignore', 'pipe', 'pipe'] });
  let out = '', approved = false;
  p.stdout.on('data', async (d) => {
    out += d;
    const asked = out.split('\n').map((l) => { try { return JSON.parse(l); } catch { return null; } }).find((j) => j?.step === 'approve');
    if (asked && !approved) {
      approved = true;
      const r = await fetch(new URL('/v1/pair/approve', directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code: asked.code, confirm: true, test_person: approver }) });
      if (r.status !== 200) console.error(`god-sentence: the approval answered ${r.status}`);
    }
  });
  const code = await new Promise((ok) => p.on('close', ok));
  const said = lastJson(out);
  if (code !== 0 || !said?.ok) throw new Error(`god-sentence.pair: ${out.slice(-300)}`);
  return grant;
}

/** Takes on `url` in a context signed in as the world's owner, with `home` the creator's paired home. → takes */
export async function sentenceTakes(ctx, url, { home, sentence = SENTENCE, script = CAFE, repeats = 3, pairWith = null, pkg = REPLICA_PKG, drawnMs = 30_000, shots = null, log = () => {} } = {}) {
  const { god } = await seatClient();
  const frames = [];
  const tab = await ctx.newPage();
  tab.on('websocket', (ws) => ws.on('framereceived', ({ payload }) => {
    if (typeof payload !== 'string' || payload[0] !== '{') return;
    try { const frame = JSON.parse(payload); if (frame.sent || frame.mail || frame.doing || frame.close || frame.agent) frames.push({ at: Date.now(), frame }); } catch { /* not the box's */ }
  }));
  const takes = [], heardIds = new Set();
  let pose = null;
  try {
    await tab.goto(url, { waitUntil: 'domcontentloaded', timeout: 120_000 });
    await tab.locator('[data-god-open="owner"]').waitFor({ state: 'visible', timeout: 120_000 });
    if (!await tab.locator('dialog[data-god-modal][open]').count()) await tab.locator('[data-god-open="owner"]').click();
    if (pairWith) { const grant = await pairCreator(tab, { home, pkg, ...pairWith }); log(`paired ${home} as ${grant}`); }
    // the box shows once the agent's client is connected: any command starts its daemon, which stays signed in
    await runGod(god, ['status'], { home, pkg });
    const box = tab.locator('dialog[data-god-modal][open] [data-god-console] textarea');
    await box.waitFor({ state: 'visible', timeout: 60_000 });
    // the layer has the world before the first take
    await tab.waitForFunction(() => (/** @type {any} */ (window).__soulsEntity?.layer?.model?.entities?.size ?? 0) > 0, null, { timeout: 120_000 });
    for (let k = 0; k < repeats; k++) {
      // the agent waits in `listen`, as an agent does between the owner's messages; the page says when it listens
      if (!await tab.locator('dialog[data-god-modal][open]').count()) await tab.locator('[data-god-open="owner"]').click();
      let sentAt = null;
      // a `listen` that wakes for something else (an edit's answer) is asked again, as an agent asks again
      const listening = (async () => {
        for (const until = Date.now() + 120_000; Date.now() < until;) {
          const r = await runGod(god, ['listen', '60'], { home, pkg, timeoutMs: 90_000 }), m = mailOf(r.answer);
          if (m && !heardIds.has(m.id) && sentAt !== null) { heardIds.add(m.id); return r; }
          // a message open from before this take's send (an earlier run's): closed, and asked again
          if (m && sentAt === null) { heardIds.add(m.id); await runGod(god, ['ack', m.id, 'An earlier timing run.', '--close', 'failed'], { home, pkg }); }
          if (r.code !== 0 || r.answer?.ok === false) return r;
        }
        return { answer: null, err: 'no message in 120 s' };
      })();
      await tab.locator('[data-agent-pill="connected"]').waitFor({ timeout: 30_000 }).catch(() => log('the page never said the agent is connected'));
      await tab.waitForTimeout(1500);
      // every take starts from the first take's view, so each one's build is flown to as the first was
      pose = await tab.evaluate((was) => {
        const s = /** @type {any} */ (window).__soulsEntity; if (!s?.camera || !s.controls) return null;
        if (was) { s.camera.position.set(...was.p); s.controls.target.set(...was.t); s.camera.lookAt(s.controls.target); s.controls.update?.(); return was; }
        return { p: s.camera.position.toArray(), t: s.controls.target.toArray() };
      }, pose);
      const had = await tab.evaluate(watchDrawn), from = frames.length;
      await box.fill(sentence);
      const send = Date.now(); sentAt = send;
      await box.press('Enter');
      const heard = await listening, seen = heard.end, mail = mailOf(heard.answer);
      if (!mail) { takes.push({ take: k + 1, error: `listen gave no message: ${JSON.stringify(heard.answer).slice(0, 200)} ${heard.err}` }); continue; }
      const commands = [], kept = {};
      for (const step of script) {
        const run = fill(step.run, kept), r = await runGod(god, words(run), { home, pkg });
        commands.push({ run, start: r.start, end: r.end, ok: r.answer?.ok !== false, ...(step.edit ? { edit: true } : {}) });
        if (r.answer?.ok === false || r.code !== 0) { commands.at(-1).said = JSON.stringify(r.answer ?? r.err).slice(0, 300); break; }
        for (const [name, path] of Object.entries(step.keep ?? {})) kept[name] = pick(r.answer, path);
      }
      await runGod(god, ['ack', mail.id, 'Built a cafe corner by the fountain.', '--close', 'done'], { home, pkg });
      const drawn = await tab.waitForFunction(() => /** @type {any} */ (window).__sentenceDrawn?.shown, null, { timeout: drawnMs })
        .then(() => tab.evaluate(() => /** @type {any} */ (window).__sentenceDrawn), async () => tab.evaluate(() => /** @type {any} */ (window).__sentenceDrawn));
      // the still: God Mode open over the build, the command's ticket at Done (#8254), once the page has polled it
      if (shots) {
        await tab.locator(`dialog[data-god-modal][open] [data-ticket="${mail.id}"][data-status="done"]`).waitFor({ timeout: 15_000 }).catch(() => log('the ticket did not show Done in 15 s'));
        await tab.screenshot({ path: `${shots}-take${k + 1}.png` }).catch(() => {});
      }
      // the world as it was before the take, so each take builds on the same ground
      // (a build left standing would be in the next take's picture, and would pass for its own)
      let restored = true;
      if (commands.at(-1)?.edit && commands.at(-1).ok) {
        await runGod(god, ['undo'], { home, pkg });
        restored = await tab.waitForFunction((n) => /** @type {any} */ (window).__soulsEntity.layer.model.entities.size === n, had, { timeout: 10_000 }).then(() => true, () => false);
      }
      const mine = frames.slice(from).map((f) => ({ ms: f.at - send, frame: f.frame }));
      const t = takeTimes({ send, seen, commands, drawn: drawn?.drawn ?? null, shown: drawn?.shown ?? null, frames: frames.slice(from) });
      const closed = frames.slice(from).find((f) => f.frame.close?.id === mail.id)?.at ?? null;
      takes.push({ take: k + 1, entitiesBefore: had, restored, closedAfterSendMs: closed == null ? null : closed - send, drawnThing: drawn?.id ? { kind: drawn.kind, things: drawn.things, ...Object.fromEntries(['inLayer', 'drawn', 'godClosed', 'cameraAt', 'shown'].map((k) => [`${k}AfterSendMs`, drawn[k] == null ? null : Math.round(drawn[k] - send)])) } : null, ...t,
        commands: commands.map((c) => ({ run: c.run, ok: c.ok, ...(c.said ? { said: c.said } : {}) })), frames: mine });
      log(`take ${k + 1}: send→seen ${t.sendToSeenMs} ms, seen→edit ${t.seenToEditMs} ms, edit→drawn ${t.editToDrawnMs} ms, →shown ${t.editToShownMs} ms; ours ${t.ourMs} ms`);
      await tab.waitForTimeout(1000);
    }
  } finally { await tab.close().catch(() => {}); }
  return takes;
}

/** A2's bar: every take's send to shown (its three times, the third to shown) is there and at most `most` ms. */
export const sentenceOk = (takes, most = 5000) => takes.length > 0 && takes.every((t) => t.ourMs != null && t.ourMs <= most && t.restored !== false);

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), url = argv.find((a, i) => !a.startsWith('--') && !argv[i - 1]?.startsWith('--'));
  const opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : d; };
  if (!url || !opt('home')) { console.error('usage: god-sentence-time.mjs <world page url> --home <creator home> [--dev-name ada | --storage <state>] [--pair --directory <url> --gateway <ws>] [--repeats n] [--out <file>]'); process.exit(2); }
  const home = resolve(opt('home')), most = Number(opt('most-ms', 5000));
  mkdirSync(home, { recursive: true });
  const { chromium } = createRequire(resolve(root, 'apps/web/package.json'))('@playwright/test');
  browsersPath();
  const browser = await chromium.launch({ args: launchArgs().args });
  let takes;
  try {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, serviceWorkers: 'block', ...(opt('storage') ? { storageState: opt('storage') } : {}) });
    if (opt('dev-name')) await ctx.addInitScript((n) => { try { localStorage.setItem('sim.dev', n); } catch { /* storage off */ } }, opt('dev-name'));
    const pairWith = argv.includes('--pair') ? { directory: opt('directory'), gateway: opt('gateway'), approver: opt('approver', 'Ada') } : null;
    takes = await sentenceTakes(ctx, url, { home, sentence: opt('sentence', SENTENCE), repeats: Number(opt('repeats', 3)), pairWith, shots: opt('out') ? opt('out').replace(/\.json$/, '') : null, log: (s) => console.error(`god-sentence: ${s}`) });
    await ctx.close();
  } finally { await browser.close(); }
  const ok = sentenceOk(takes, most);
  if (opt('out')) writeFileSync(opt('out'), JSON.stringify({ page: new URL(url).pathname, sentence: opt('sentence', SENTENCE), mostMs: most, ok, takes }, null, 1));
  for (const t of takes) {
    if (t.error) { console.log(`take ${t.take}: ${t.error}`); continue; }
    console.log(`take ${t.take}: send→seen ${t.sendToSeenMs} ms | seen→first edit ${t.seenToEditMs} ms | edit→drawn ${t.editToDrawnMs} ms, →shown ${t.editToShownMs} ms | ours (send→shown) ${t.ourMs} ms`);
    console.log(`  box took ${t.split.boxTookMs} ms, given to the agent ${t.split.givenToAgentMs} ms, read ${t.split.agentReadMs} ms after send; edit answered ${t.split.editAnsweredMs} ms, its command ended ${t.split.editCommandEndMs} ms after it reached the world`);
    console.log(`  after send: the agent closed it ${t.closedAfterSendMs} ms; the first thing in the layer ${t.drawnThing?.inLayerAfterSendMs} ms, God Mode closed ${t.drawnThing?.godClosedAfterSendMs} ms, the camera at rest ${t.drawnThing?.cameraAtAfterSendMs} ms, all ${t.drawnThing?.things} things landed ${t.drawnThing?.drawnAfterSendMs} ms; ${t.entitiesBefore} things before, ${t.restored ? 'restored' : 'NOT RESTORED'}`);
    for (const c of t.split.commands) console.log(`  ${String(c.ms).padStart(6)} ms  (started ${c.startAfterSeenMs} ms after seen)  ${c.run}`);
  }
  console.log(ok ? 'ok' : 'over');
  process.exit(ok ? 0 : 1);
}
