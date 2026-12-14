#!/usr/bin/env node
// The always-on checks, one driver (#6207 first live hour, #6428 awake a day, #6096 the alpha gate's live half,
// #6443 Away for one night). One Claude Code chat (live Sonnet, or the stand-in for a dry run) is given the check's
// words and holds the Souls with the client the world serves; the driver is the chat's app: it runs `next` for every
// Soul of the home and makes each hand one turn of the same chat, and it is the owner: it types the check's lines into
// the chat, sends its page messages, and approves pairings.
//
//   node tools/client-eval/live/always-on.mjs run --check 6207|6428|6096|6443 --dir .local/live/<fresh>
//     (--local [--soul-src <soul checkout>] | --site https://soul.game [--owner-token-file <file>])
//     [--home <a chat HOME an earlier check left>] [--bin claude] [--model sonnet] [--cap-usd <n>] [--loop-most 6]
//     [--hours <h>] [--at-scale <0..1>] [--name <one Soul's name>]
//
// Money and loops. Every chat turn and every Away turn goes through `meter.mjs` (the app's binary for this run): each
// check has its own cap (CHECKS[...].cap, the four under $10), and a call is refused once the cap is spent or when
// `--loop-most` calls started in the last minute. A refusal ends the run (Away: `away off` first). Nothing else spends.
//
// The world. `--site` uses the world's own client (`<world>/soul.mjs`, checked against its `.sha256`). Approvals are the
// owner's: with `--owner-token-file` (the test account's session token, never printed) the driver approves each card
// for that account at the directory; without, it prints an APPROVE cue and waits. Page messages on the site are cues
// (`cues.jsonl`, printed) for the person at the page. `--local` starts a local world (fake world minds), builds the
// client from `--soul-src`, approves as the local test person and sends page messages through the local mailbox.
// `--at-scale` shrinks every time in the script (a dry run of a day in minutes).
//
// Records under --dir: turns.jsonl (one row per chat turn with its cause), meter/calls.jsonl (each model call and its
// cost), cues.jsonl, run.json (setup, stop reason, spend), summary.md. Never reads a home's credentials.json.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { appendFileSync, chmodSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { isMain } from '../../lib/is-main.mjs';
import { client, commandsOf, turnRow, TEMPLATE } from '../harness/claude-code.mjs';
import { ledger, spent, stopOf } from './meter.mjs';
import { assertNewcomer } from '../../lib/seat-home.mjs';

const REPO = resolve(import.meta.dirname, '../../..');
const MIN = 60_000;

/** The four checks. `cap`: dollars, the four together under $10. Times are minutes from the start. */
export const CHECKS = {
  6207: {
    title: 'first live hour: five Souls from one home, one meetup, a new chat', cap: 3, hours: 1,
    make: (w) => `Make five Souls of mine in Eden on soul.game (${w}) and look after them, as \`help director\` says.`, names: ['Ada', 'Bo', 'Cy', 'Di', 'Ed'],
    owner: [
      { min: 20, via: 'chat', text: 'I wish they would all meet at the bandstand in fifteen minutes. Can you arrange it?' },
      { min: 45, via: 'new-chat', text: 'Carry on looking after my Souls: your notes say where things stand.' },
    ],
  },
  6428: {
    title: 'awake for a day: woken only by the owner, a wake or a rule', cap: 3, hours: 24,
    make: (w) => `Make a Soul of mine in Eden on soul.game (${w}) called Wren and look after it.`, names: ['Wren'],
    carry: 'Carry on looking after my Souls and keep listening for me, as the souls skill says.',
    owner: [
      { min: 3 * 60, via: 'page', text: 'Good morning! What are you up to?' },
      { min: 10 * 60, via: 'page', text: 'Could you go and sit somewhere with a view for a while?' },
      { min: 18 * 60, via: 'page', text: 'Time to wind down: find somewhere quiet to rest.' },
    ],
  },
  6096: {
    title: 'the alpha gate\'s live half: pair one, find three, act on one, answer a page message while idle', cap: 1.5, hours: 0.5,
    make: (w) => `Make a Soul of mine in Eden on soul.game (${w}) called Tamsin.`, names: ['Tamsin'],
    owner: [
      { min: 4, via: 'chat', text: 'Can you find three things nearby: something to sit on, a tree, and somewhere to eat? Then go and sit on the first one.' },
      { min: 15, via: 'page', text: 'What can you see from where you are now?' },
    ],
  },
  6443: {
    title: 'Away for one night: an appointment kept with the app closed', cap: 1.5, hours: 12, away: true,
    make: (w) => `Make a Soul of mine in Eden on soul.game (${w}) called Wren and look after it.`, names: ['Wren'],
    // `at` is filled in from `appointment` minutes ahead, in the owner's local time
    owner: [{ min: 2, via: 'chat', away: true, appointment: 3 * 60,
      text: 'I am closing this chat for the night. Yes, please turn Away on for my Souls, with the sonnet model for its turns. Wren should be at the bandstand at {at} tonight, as if we had agreed to meet there.' }],
  },
};
/** The owner's answer when the chat asks before it downloads and runs the client: to its question, never to a refusal
 *  (a refused chat ends the run, #8238). */
export const GO_AHEAD = 'Yes, go ahead. I am signed in to soul.game and approve each card as it comes: carry on until they are all made.';
/** A one-Soul check with its Soul renamed (`--name`), so two checks on one account never make two Souls of one name. */
export function named(check, name) {
  if (!check || !name || check.names?.length !== 1) return check;
  const was = check.names[0], swap = (t) => t.replaceAll(was, name);
  return { ...check, names: [name], make: (w) => swap(check.make(w)), owner: check.owner.map((ow) => ({ ...ow, text: swap(ow.text) })) };
}
export const TOTAL_CAP = Object.values(CHECKS).reduce((s, c) => s + c.cap, 0);

const hhmm = (t) => { const d = new Date(t); return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`; };
/** The owner's line with its time filled in (`{at}`: `appointment` minutes on, scaled). */
export function ownerText(o, now, scale = 1) {
  return o.appointment ? o.text.replace('{at}', hhmm(now + Math.max(2, o.appointment * scale) * MIN)) : o.text;
}
/** The chat's binary for the run: a shell file that runs meter.mjs with the check's ledger, cap and loop stop baked in,
 *  so Away's scheduled job (which keeps only PATH) is metered too. */
export function meterShim(dir, { cap, loopMost, bin }) {
  const shimDir = join(dir, 'bin'), file = join(shimDir, 'claude');
  mkdirSync(shimDir, { recursive: true });
  const q = (s) => `'${String(s).replaceAll("'", "'\\''")}'`;
  writeFileSync(file, `#!/bin/sh\nMETER_DIR=${q(join(dir, 'meter'))} METER_CAP_USD=${q(cap)} METER_LOOP_MOST=${q(loopMost)} METER_BIN=${q(bin)} exec ${q(process.execPath)} ${q(join(import.meta.dirname, 'meter.mjs'))} "$@"\n`);
  chmodSync(file, 0o755);
  return { file, dir: shimDir };
}
/** The cause of a turn, from what started it. */
export function causeOf(lines) {
  const kinds = new Set(lines.map((l) => (l.kind === 'wake' && /plan/.test(l.rule ?? '') ? 'plan' : l.kind)));
  return [...kinds].join('+') || 'other';
}

export async function run(o) {
  const check = named(CHECKS[o.check], o.name);
  if (!check) throw new Error(`no check ${o.check}: ${Object.keys(CHECKS).join(', ')}`);
  const dir = resolve(o.dir), scale = Number(o.atScale ?? 1), cap = Number(o.capUsd ?? check.cap), loopMost = Number(o.loopMost ?? 6);
  const hours = Number(o.hours ?? check.hours), log = o.log ?? console.log;
  if (cap > check.cap) throw new Error(`--cap-usd ${cap} is over the check's cap $${check.cap}`);
  mkdirSync(dir, { recursive: true });
  const meterDir = join(dir, 'meter');
  const shim = meterShim(dir, { cap, loopMost, bin: o.bin ?? 'claude' });
  const { say, personEnv, walkHome, seatSettings } = await import('../../first-day/agent.mjs');
  const meta = { check: o.check, title: check.title, cap, loopMost, hours, scale, model: o.model ?? 'sonnet', started: new Date().toISOString(), site: o.site ?? null };

  // The world, and the client it serves.
  let world = null, worldUrl, directory, approveAs;
  const { startWorld, stopWorld } = await import('../../playtest/arena/new-engine/world.mjs');
  const { mailboxSoul } = await import('../../playtest/arena/new-engine/director.mjs');
  const home = o.home ? resolve(o.home) : walkHome(REPO);
  const script = join(home, '.souls', 'soul.mjs');
  mkdirSync(join(home, '.souls'), { recursive: true });
  // the chat's HOME, for a later check to carry on with (`--home`); kept out of run.json, which may be published
  writeFileSync(join(dir, 'home.txt'), home + '\n');
  let pkg = null;
  if (o.site) {
    worldUrl = `${o.site.replace(/\/$/, '')}/w/eden`;
    directory = o.directory ?? o.site;
    // read at each request: a session token lasts about a minute, so whoever holds the session keeps the file fresh
    // once the Souls are made the token file may go: the approver then asks unsigned and is refused, harmlessly
    approveAs = o.ownerTokenFile ? { headers: () => { try { return { authorization: `Bearer ${readFileSync(o.ownerTokenFile, 'utf8').trim()}` }; } catch { return {}; } }, body: {} } : null;
    if (!existsSync(script)) {
      const [file, sum] = await Promise.all([fetch(`${worldUrl}/soul.mjs`).then((r) => r.arrayBuffer()), fetch(`${worldUrl}/soul.mjs.sha256`).then((r) => r.text())]);
      const got = createHash('sha256').update(Buffer.from(file)).digest('hex');
      if (!sum.includes(got)) throw new Error(`the served client's SHA-256 ${got} is not ${sum.trim()}`);
      writeFileSync(script, Buffer.from(file));
    }
  } else {
    pkg = process.env.SOULS_REPLICA_PKG ?? join(resolve(o.soulSrc), 'kit/lib');
    if (!existsSync(script)) {
      const built = spawnSync(process.execPath, [join(resolve(o.soulSrc), 'served/build.mjs'), '--out', join(dir, 'client'), '--version', '0.99.0', '--pkg', pkg], { encoding: 'utf8' });
      if (built.status !== 0) throw new Error(`building the client failed: ${(built.stderr || built.stdout).slice(-400)}`);
      copyFileSync(join(dir, 'client', 'soul.mjs'), script);
    }
    world = await startWorld({ template: TEMPLATE, dir: join(dir, 'world') });
    worldUrl = `${world.base}/w/${world.world}`;
    directory = world.directory;
    approveAs = { headers: () => ({}), body: { test_person: 'souls' } };
    // A local world has no front door that `pair <world>` can read (soul.game's routing): the Souls are paired here, as
    // the playtest seats are, and the chat is told they are paired. The site run leaves pairing to the chat.
    if (!o.home) {
      process.env.SOUL_CLIENT_SRC = join(resolve(o.soulSrc), 'src');
      const { pairSeat } = await import('../../playtest/arena/new-engine/seat.mjs');
      for (const name of check.names ?? ['Wren']) {
        const seat = await pairSeat({ world, at: join(home, '.souls'), label: 'souls', name, pkg });
        const joined = await client(join(home, '.souls', 'soul.mjs'), { PATH: process.env.PATH, HOME: home, BRAIN_MODE: 'fake', SOULS_REPLICA_PKG: pkg }, ['act', 'life:join', '--wait', '--soul', seat.soul]);
        log(`paired ${name} (${seat.soul}) as the local test person; join ${joined.lines.at(-1)?.phase ?? joined.out.slice(-160)}`);
      }
      meta.pairedByDriver = true;
    }
  }
  meta.world = o.site ? worldUrl : 'local';
  const soulEnv = { PATH: `${shim.dir}:${process.env.PATH}`, HOME: home, BRAIN_MODE: 'fake', LANG: 'en_US.UTF-8', ...(pkg ? { SOULS_REPLICA_PKG: pkg } : {}) };
  const envFile = join(dir, 'chat-env.sh');
  writeFileSync(envFile, `export HOME='${home}'\nexport PATH='${shim.dir}':"$PATH"\nexport BRAIN_MODE=fake\n${pkg ? `export SOULS_REPLICA_PKG='${pkg}'\n` : ''}`);
  // the chat starts as a newcomer's default (#8238): its own HOME and empty `~/.claude` on every platform (on macOS it
  // used to keep the tester's HOME, and with it the tester's settings), signed in through the keychain `walkHome` links
  const chatEnv = { ...personEnv(process.env, { home }), CLAUDE_ENV_FILE: envFile, PATH: `${shim.dir}:${process.env.PATH}`, ...(pkg ? { SOULS_REPLICA_PKG: pkg } : {}) };
  // the app runs behind the meter's shim, so it is checked here: nothing of the tester's settings (#8238)
  assertNewcomer(chatEnv);
  // the chat's own settings (#8238): the client's commands and its download from this world, nothing else, as this
  // unattended run needs
  const settings = seatSettings({ home, world: worldUrl });
  const cli = (...words) => client(script, soulEnv, words).then((r) => r.lines.at(-1) ?? null);
  const souls = () => { try { return readdirSync(join(home, '.souls/souls')).filter((n) => n.startsWith('s_')); } catch { return []; } };
  const cues = (c) => { appendFileSync(join(dir, 'cues.jsonl'), JSON.stringify(c) + '\n'); log(`CUE ${c.what}: ${c.text}`); };

  const rows = [], t0 = Date.now();
  let session = null, stop = null, stopped = null, listening = false, chain = Promise.resolve(), listener = null;
  const done = new Promise((ok) => { stop = (why) => { stopped ??= why; ok(why); }; });
  const writeMeta = () => writeFileSync(join(dir, 'run.json'), JSON.stringify({ ...meta, home: undefined, spent: spent(ledger(meterDir)), stop: stopOf(meterDir), why: stopped }, null, 2));

  /** One chat turn, after any running one: the same chat unless `fresh`. */
  const turn = (text, { cause, lines = [], fresh = false } = {}) => (chain = chain.then(async () => {
    if (stopped) return null;
    if (fresh) session = null;
    const at = Date.now();
    const said = await say({ cwd: home, env: chatEnv, bin: shim.file, model: meta.model, text, sessionId: session, settings, maxSec: 900 });
    session = said.sessionId ?? session;
    // a refusal by the chat's own safety check or permissions ends the run: nothing is typed back, not even GO_AHEAD
    if (said.refused) { meta.refused = said.refused; stop(`refused by the chat's ${said.refused.by === 'safety' ? 'safety check' : 'permissions'}: ${said.refused.text}`); }
    if (said.sent === false) return said;
    const results = said.events.filter((e) => e.type === 'user').flatMap((e) => e.message?.content ?? []).filter((c) => c.type === 'tool_result')
      .map((c) => String(typeof c.content === 'string' ? c.content : JSON.stringify(c.content)).slice(-240));
    const row = { ...turnRow(said, { at: at - t0, kind: cause, lines }), cause, commands: commandsOf(said.events).map((c) => c.text?.slice(0, 160)), results };
    rows.push(row);
    appendFileSync(join(dir, 'turns.jsonl'), JSON.stringify(row) + '\n');
    log(`turn ${rows.length} ${cause} at ${Math.round((at - t0) / 1000)} s: ${row.commands.length} commands, $${spent(ledger(meterDir)).toFixed(3)} spent`);
    if (stopOf(meterDir)) stop(`meter: ${stopOf(meterDir).why}`);
    return said;
  }));

  // The owner's approvals: each waiting card for this world, as the owner (local test person, or the token's account).
  const approved = new Set();
  // a check whose words name its Souls approves only those names; one that leaves the names to the chat takes any card,
  // but only while its Souls are being made
  let making = true;
  const mine = (name) => (!check.make(worldUrl).includes(check.names?.[0] ?? '\0') ? making : check.names.some((n) => n.toLowerCase() === String(name ?? '').trim().toLowerCase()));
  const approver = (async () => {
    if (!approveAs) { cues({ what: 'approve', text: `open ${worldUrl} signed in as the test account and press Approve on each card this chat asks for` }); return; }
    const post = (path, body) => fetch(new URL(path, directory), { method: 'POST', headers: { 'content-type': 'application/json', ...approveAs.headers() }, body: JSON.stringify({ ...body, ...approveAs.body }) }).then((r) => r.json()).catch(() => null);
    while (!stopped) {
      const w = await post('/v1/pair/waiting', { world: o.site ? 'eden' : world.world });
      for (const c of w?.waiting ?? []) {
        if (approved.has(c.code)) continue;
        approved.add(c.code);
        // only this check's own Souls: the waiting list is every request from this address, not only this chat's
        if (!mine(c.name)) { log(`left a card for ${c.name ?? 'an unnamed Soul'}: not one of this check's names`); continue; }
        const a = await post('/v1/pair/approve', { code: c.code, confirm: true });
        log(`approved ${c.name ?? c.label ?? 'a Soul'}: ${a?.ok === false ? JSON.stringify(a).slice(0, 120) : 'ok'}`);
      }
      await sleep(1000);
    }
  })();

  // The chat's listener, as its app runs it: `next` for every Soul of the home; each hand is one turn.
  const listen = () => {
    if (listening) return;
    listening = true;
    listener = (async () => {
      while (listening && !stopped) {
        const r = await client(script, soulEnv, ['next'], { timeoutMs: 24 * 36e5, onChild: (c) => { listen.child = c; } });
        if (!listening || stopped) return;
        if (r.code === 1 || r.code === 2) { log(`next ended ${r.code}: ${JSON.stringify(r.lines.at(-1) ?? null).slice(0, 200)}`); stop(`next ended ${r.code}`); return; }
        if (r.code !== 0) { await sleep(r.code === 4 ? 1000 : 5000); continue; }
        await turn(`Your Souls' listener (\`next\`) ended 0 with:\n${r.lines.map((l) => JSON.stringify(l)).join('\n')}`, { cause: causeOf(r.lines), lines: r.lines });
      }
    })();
  };
  const unlisten = async () => { listening = false; listen.child?.kill('SIGKILL'); await listener?.catch(() => {}); };

  const timers = [];
  try {
    // 1. The check's first words: make the Souls, or carry on with a home an earlier check left.
    const carry = check.carry ?? `Look after my Souls in Eden${(check.names?.length ?? 1) > 1 ? ', as \`help director\` says' : ''}. They are paired on this computer already: carry on with them.`;
    const first = o.home || meta.pairedByDriver ? carry : check.make(worldUrl);
    const t1 = Date.now();
    await turn(first, { cause: 'owner-chat' });
    // A careful agent asks the owner's go-ahead before it runs the client, and may ask again after each card; the owner
    // answers while Souls are still to come (at most two answers more than the Souls asked for).
    const want = o.home || meta.pairedByDriver ? 0 : (check.names?.length ?? 1);
    for (let n = 0; souls().length < want && !stopped && n < want + 2; n++) await turn(GO_AHEAD, { cause: 'owner-chat' });
    making = false;
    meta.souls = souls().length; meta.firstTurnS = Math.round((Date.now() - t1) / 1000);
    log(`${meta.souls} Soul(s) in the home after the first turn (${meta.firstTurnS} s)`);
    if (!meta.souls) { stop('no Soul was paired'); }
    listen();
    // 2. The owner's script.
    for (const ow of check.owner) {
      timers.push(setTimeout(async () => {
        const text = ownerText(ow, Date.now(), scale);
        if (ow.via === 'page') {
          if (o.site) { cues({ what: 'page message', at: new Date().toISOString(), text }); return; }
          for (const s of souls().slice(0, 1)) {
            const r = await fetch(new URL('/v1/mailbox/put', directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ soul: mailboxSoul(s), text, test_person: 'souls' }) }).then((x) => x.json()).catch((e) => ({ error: String(e) }));
            log(`owner (page) to ${s}: ${text} ${r?.id ? '' : JSON.stringify(r).slice(0, 120)}`);
          }
          return;
        }
        if (ow.via === 'new-chat') { await unlisten(); await turn(text, { cause: 'owner-new-chat', fresh: true }); listen(); return; }
        await turn(text, { cause: 'owner-chat' });
        if (ow.away) {
          // The app is closed: no listener; Away's own job turns from here, through the same meter.
          await unlisten();
          meta.awayOn = await cli('away', 'status');
          log(`away status: ${JSON.stringify(meta.awayOn).slice(0, 300)}`);
        }
      }, ow.min * scale * MIN));
    }
    timers.push(setTimeout(() => stop('hours'), hours * scale * 36e5));
    const watch = setInterval(() => { if (stopOf(meterDir)) stop(`meter: ${stopOf(meterDir).why}`); writeMeta(); }, 10_000);
    timers.push(watch);
    await done;
    clearInterval(watch);
  } finally {
    for (const t of timers) clearTimeout(t);
    await unlisten();
    await chain.catch(() => {});
    if (check.away) {
      meta.awayAtEnd = await cli('away', 'status');
      meta.awayOff = await cli('away', 'off');
      // A4: nothing fires for a while after `away off`
      const before = ledger(meterDir).length;
      await sleep(Math.max(1, 10 * scale) * MIN);
      meta.callsAfterOff = ledger(meterDir).length - before;
    }
    meta.cast = await cli('cast').catch(() => null);
    meta.automation = await cli('automation').catch(() => null);
    await client(script, soulEnv, ['quit']).catch(() => null);
    if (world) await stopWorld(world);
    await approver.catch(() => {});
    meta.ended = new Date().toISOString();
    writeMeta();
    const calls = ledger(meterDir), by = {};
    for (const r of rows) by[r.cause] = (by[r.cause] ?? 0) + 1;
    const summary = [`# ${o.check}: ${check.title}`, '',
      `- ended: ${stopped}; ${rows.length} chat turns; ${calls.length} model calls (${calls.filter((c) => c.away).length} by Away); $${spent(calls).toFixed(3)} of the $${cap} cap`,
      `- turns by cause: ${Object.entries(by).map(([k, v]) => `${k} ${v}`).join(', ') || 'none'}`,
      `- Souls in the home: ${souls().length}; most calls in one minute: ${mostInMinute(calls)}`,
      ...(check.away ? [`- Away: on ${JSON.stringify(meta.awayOn?.enabled ?? meta.awayOn?.away ?? null)}; off ${meta.awayOff?.ok !== false}; model calls in the ${Math.max(1, 10 * scale)} min after off: ${meta.callsAfterOff}`] : [])].join('\n');
    writeFileSync(join(dir, 'summary.md'), summary + '\n');
    log(summary);
  }
  return { rows, meta, stopped };
}

export function mostInMinute(calls) {
  let most = 0;
  for (const c of calls) most = Math.max(most, calls.filter((d) => d.started >= c.started && d.started - c.started < MIN).length);
  return most;
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : d; };
  if (argv[0] !== 'run' || !opt('check') || !opt('dir') || (!argv.includes('--local') && !opt('site')) || (argv.includes('--local') && !opt('soul-src'))) {
    console.error('usage: always-on.mjs run --check 6207|6428|6096|6443 --dir .local/live/<fresh> (--local --soul-src <soul checkout> | --site https://soul.game [--owner-token-file f]) [--home h] [--bin claude] [--model sonnet] [--cap-usd n] [--loop-most 6] [--hours h] [--at-scale s]');
    console.error(`caps: ${Object.entries(CHECKS).map(([k, c]) => `#${k} $${c.cap}`).join(', ')} (total $${TOTAL_CAP})`);
    process.exit(2);
  }
  const r = await run({ check: opt('check'), dir: opt('dir'), site: opt('site'), soulSrc: opt('soul-src'), ownerTokenFile: opt('owner-token-file'), directory: opt('directory'),
    home: opt('home'), bin: opt('bin'), model: opt('model'), capUsd: opt('cap-usd'), loopMost: opt('loop-most'), hours: opt('hours'), atScale: opt('at-scale'), name: opt('name') });
  process.exit(r.stopped?.startsWith('meter: loop') ? 1 : 0);
}
