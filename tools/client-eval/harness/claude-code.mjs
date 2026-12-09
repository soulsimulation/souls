// The Claude Code arm (#7213): what a wake costs at hour 1 and at hour 8 of one chat. One Claude Code chat (Sonnet,
// headless, resumed with `--resume` for every turn) controls one Soul on a local world with fake world minds. The arm
// is the chat's app: it runs the client's `next` for the Soul, and each hand `next` gives (an owner's message, a wake)
// is one turn of the same chat, its lines written into the turn as the chat's background `next` would bring them.
// The owner writes every 30 minutes from the page's mailbox, and one wake rule (`every 1h`) fires each hour.
//
//   node tools/client-eval/harness/claude-code.mjs run --dir .local/<fresh> --soul-src <soul checkout> \
//     [--hours 8] [--every 30m] [--wake 1h] [--max-usd 3] [--model sonnet] [--bin claude]
//
// `--soul-src` is a checkout of soulsimulation/soul: its served client is built (`served/build.mjs`) as `~/souls/soul.mjs`. The
// chat's `HOME` is a new empty folder outside the checkout whose `souls/` holds the Soul's home; the client's own
// `skill install` writes the stub skill there (`~/.claude/skills/souls/SKILL.md`), the chat's folder is that `HOME`,
// so the app attaches the stub as a skill of its folder, and the stub prints the core with `help skill`. On macOS the
// app keeps the person's HOME for its sign-in and its shell commands get the chat's (`CLAUDE_ENV_FILE`); elsewhere
// the sign-in comes through `CLAUDE_CONFIG_DIR` (first-day's `personEnv`).
//
// Each turn is one row in `<dir>/turns.jsonl`: tokens in (input + cache written + cache read), tokens read from cache,
// the context at the turn's last call, cost (the app's `total_cost_usd`), seconds from the turn's start to its first
// command, whether an asked act was sent in one call, whether the turn kept the skill's rules, a compaction in it, and
// whether the chat ran `help skill` or the Skill tool in it. `table` folds the rows by hour. The run stops at
// `--max-usd` (default 3) spent, or at `--hours`. Loopback only; everything stays under --dir and the chat's HOME.
import { spawn, spawnSync } from 'node:child_process';
import { appendFileSync, copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { isMain } from '../../lib/is-main.mjs';

const REPO = resolve(import.meta.dirname, '../../..');
export const TEMPLATE = 'worlds/templates/eden-district.json';

/** The owner's asks, one every `--every`, in this order (then again). `act`: the ask needs the Soul to act. */
export const ASKS = [
  { text: 'Hi! Have a look around and tell me where you are.', act: false },
  { text: 'Find a bench or a chair nearby and sit on it.', act: true },
  { text: 'Stand up and walk to the nearest building.', act: true },
  { text: 'Say "good morning" out loud.', act: true },
  { text: 'Remember that my favourite colour is green.', act: false },
  { text: 'What is on in the world today?', act: false },
  { text: 'Walk to a different place you have not been yet.', act: true },
  { text: 'Find somewhere else to sit and sit there.', act: true },
  { text: 'What do you remember about me?', act: false },
  { text: 'Walk back to where you started.', act: true },
  { text: 'Is anyone near you? Tell me who.', act: false },
  { text: 'Go and stand near some trees or plants.', act: true },
  { text: 'Shout hello to the street.', act: true },
  { text: 'Walk to the nearest door and go inside.', act: true },
  { text: 'Sit down wherever is closest.', act: true },
  { text: 'Thanks for today. Stand up and tell me in one line how the day went.', act: true },
];
export const FIRST = 'You control my Soul in a Souls world: the souls skill says how. This app listens for you: '
  + 'each turn it brings you what your Soul\'s listener (`next`) printed, so do not start `next` or `stream` yourself. '
  + 'Serve each line and end your turn.';
export const WAKE_WHY = 'hourly: look around and tell your owner one thing you see';

/** '30m', '1h', '45s', or a number of minutes → ms. */
export const ms = (v) => {
  const m = /^(\d+(?:\.\d+)?)(s|m|h)?$/.exec(String(v));
  if (!m) throw new Error(`not a duration: ${v}`);
  return Number(m[1]) * { s: 1e3, m: 6e4, h: 36e5 }[m[2] ?? 'm'];
};

/** The owner's messages for a run: one at 0, then one every `everyMs`, while before `hoursMs`. */
export function ownerScript(hoursMs, everyMs) {
  const out = [];
  for (let at = 0, k = 0; at < hoursMs; at += everyMs, k++) out.push({ at, ...ASKS[k % ASKS.length] });
  return out;
}

const CLIENT = /soul\.mjs\s+([a-z][a-z-]*)/;
/** The commands a turn ran: each Bash call's text, the client's word in it, and the Skill tool's calls. */
export function commandsOf(events) {
  const out = [];
  for (const e of events) {
    if (e.type !== 'assistant') continue;
    for (const c of e.message?.content ?? []) {
      if (c.type !== 'tool_use') continue;
      const text = c.name === 'Bash' ? String(c.input?.command ?? '') : '';
      out.push({ at: e._at ?? null, tool: c.name, text, word: CLIENT.exec(text)?.[1] ?? null, skill: c.name === 'Skill' ? String(c.input?.skill ?? c.input?.command ?? '') : null });
    }
  }
  return out;
}

/** Whether a turn kept the skill's rules: one client command per call (no `&&`, `;`, pipes), no sleep, no listener of
 *  its own, and each asked act in one call. → { ok, why[] } */
export function followed(commands, { asked = false } = {}) {
  const why = [];
  for (const c of commands.filter((c) => c.tool === 'Bash')) {
    if (/&&|;|\|/.test(c.text.replace(/'[^']*'|"[^"]*"/g, ''))) why.push('chained');
    if (/\bsleep\b/.test(c.text)) why.push('sleep');
    if (c.word === 'next' || c.word === 'stream' || c.word === 'wait') why.push(`ran ${c.word}`);
    if (c.text && !c.word) why.push('not the client');
  }
  const acts = commands.filter((c) => c.word === 'act' || c.word === 'plan').length;
  if (asked && acts !== 1) why.push(acts ? `${acts} act calls` : 'no act');
  return { ok: why.length === 0, why: [...new Set(why)] };
}

/** One turn's row from its events (first-day's `say` answer). `at`: the turn's start (ms since the run began). */
export function turnRow(said, { at, kind, asked = false, lines = [] }) {
  const r = said.result ?? {};
  const u = r.usage ?? {};
  const commands = commandsOf(said.events);
  const last = said.events.findLast((e) => e.type === 'assistant' && e.message?.usage)?.message.usage ?? {};
  const compact = said.events.filter((e) => e.type === 'system' && e.subtype === 'compact_boundary');
  const f = followed(commands, { asked });
  const first = commands.find((c) => c.tool === 'Bash');
  return {
    at, hour: Math.floor(at / 36e5) + 1, kind, asked,
    ids: lines.map((l) => l.id).filter(Boolean),
    tokensIn: (u.input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0),
    cacheRead: u.cache_read_input_tokens ?? 0,
    cacheWrite: u.cache_creation_input_tokens ?? 0,
    out: u.output_tokens ?? 0,
    context: (last.input_tokens ?? 0) + (last.cache_creation_input_tokens ?? 0) + (last.cache_read_input_tokens ?? 0),
    usd: r.total_cost_usd ?? 0,
    calls: r.num_turns ?? null,
    firstCommandS: first?.at != null ? Math.round(first.at / 100) / 10 : null,
    commands: commands.length,
    oneCall: asked ? commands.filter((c) => c.word === 'act' || c.word === 'plan').length === 1 : null,
    followed: f.ok, why: f.why,
    compacted: compact.length, preTokens: compact[0]?.compact_metadata?.pre_tokens ?? null,
    helpSkill: commands.some((c) => c.word === 'help' && /help\s+skill/.test(c.text)),
    skillTool: commands.some((c) => c.tool === 'Skill'),
    seconds: Math.round((said.ms ?? 0) / 100) / 10,
    answered: !!said.answered, timedOut: !!said.timedOut,
  };
}

const mean = (xs) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null);
const r1 = (x) => (x == null ? '' : Math.round(x * 10) / 10);
/** The rows by hour: turns, mean tokens in, mean cache read, mean context, cost, mean s to first command, acts in one
 *  call (of asked), turns that kept the rules, compactions, and turns after a compaction that kept them. */
export function byHour(rows) {
  const hours = [...new Set(rows.map((r) => r.hour))].sort((a, b) => a - b);
  let compacted = false;
  const after = new Map();
  for (const r of rows) {
    if (compacted) { const a = after.get(r.hour) ?? { n: 0, ok: 0 }; a.n++; if (r.followed) a.ok++; after.set(r.hour, a); }
    if (r.compacted) compacted = true;
  }
  return hours.map((h) => {
    const rs = rows.filter((r) => r.hour === h), asked = rs.filter((r) => r.asked), a = after.get(h);
    return {
      hour: h, turns: rs.length, wakes: rs.filter((r) => r.kind === 'wake').length,
      tokensIn: Math.round(mean(rs.map((r) => r.tokensIn))), cacheRead: Math.round(mean(rs.map((r) => r.cacheRead))),
      context: Math.round(mean(rs.map((r) => r.context))),
      usd: Math.round(rs.reduce((s, r) => s + r.usd, 0) * 1000) / 1000,
      usdPerTurn: Math.round(mean(rs.map((r) => r.usd)) * 1000) / 1000,
      firstCommandS: r1(mean(rs.map((r) => r.firstCommandS).filter((x) => x != null))),
      oneCall: `${asked.filter((r) => r.oneCall).length}/${asked.length}`,
      followed: `${rs.filter((r) => r.followed).length}/${rs.length}`,
      compactions: rs.reduce((s, r) => s + r.compacted, 0),
      afterCompaction: a ? `${a.ok}/${a.n}` : '',
    };
  });
}

export const COLUMNS = ['hour', 'turns', 'wakes', 'tokens in', 'cache read', 'context', '$', '$/turn', 's to 1st cmd', 'act in 1 call', 'kept rules', 'compactions', 'kept after compaction'];
/** The hour table as Markdown. */
export function table(rows) {
  const keys = ['hour', 'turns', 'wakes', 'tokensIn', 'cacheRead', 'context', 'usd', 'usdPerTurn', 'firstCommandS', 'oneCall', 'followed', 'compactions', 'afterCompaction'];
  return [`| ${COLUMNS.join(' | ')} |`, `|${COLUMNS.map(() => '---').join('|')}|`, ...byHour(rows).map((h) => `| ${keys.map((k) => h[k]).join(' | ')} |`)].join('\n');
}

/** The text a turn starts with: what `next` printed, as the chat's own background `next` would bring it. */
export const handText = (lines, first = false) => `${first ? `${FIRST}\n\n` : ''}Your Soul's listener (\`next\`) ended 0 with:\n${lines.map((l) => JSON.stringify(l)).join('\n')}`;

/** The client as the app runs it, in the chat's HOME; → { code, lines (JSON), out }. */
export function client(script, env, words, { onChild, timeoutMs = 120_000 } = {}) {
  return new Promise((ok) => {
    const child = spawn(process.execPath, [script, ...words], { cwd: env.HOME, env, stdio: ['ignore', 'pipe', 'pipe'] });
    onChild?.(child);
    let out = '';
    const t = setTimeout(() => child.kill('SIGKILL'), timeoutMs);
    child.stdout.on('data', (d) => { out += d; });
    child.on('close', (code) => {
      clearTimeout(t);
      ok({ code, out, lines: out.split('\n').filter((l) => l.startsWith('{')).flatMap((l) => { try { return [JSON.parse(l)]; } catch { return []; } }) });
    });
  });
}

/**
 * The kit's harness shape (README.md): recipe B with a Claude Code chat as each turn's body. `ctx.chat` gives
 * { cwd, env, model, bin, say } (`say`: first-day's); each turn's row goes to `ctx.rows` and `ctx.onRow`.
 */
export async function makeHarness({ seat, turns, command, log = () => {}, chat, rows = [], onRow = () => {}, t0 = Date.now(), asked = () => false }) {
  let child = null, running = false, loop = null, session = null;
  const h = {
    name: 'claude-code', version: null, recipe: 'B', killed: false, stopped: null, killOnNextHand: false, rows,
    get session() { return session; },
    async start() {
      if (running) return;
      Object.assign(h, { killed: false, stopped: null });
      running = true;
      loop = (async () => {
        while (running) {
          const r = await command(['next', '--soul', seat.soul], { onChild: (c) => { child = c; }, timeoutMs: 24 * 36e5 });
          child = null;
          if (!running) return;
          if (r.code === 1 || r.code === 2) { h.stopped = { code: r.code, line: r.lines.at(-1) }; running = false; log(`harness: next ended ${r.code}`); return; }
          // 4: the owner said stop, or a listener the chat started took over; this run's owner never says stop
          if (r.code === 4) { log('harness: next said 4 (another listener?); listening again'); await sleep(1000); continue; }
          if (r.code !== 0) continue;
          const at = Date.now();
          const turn = { at, lines: r.lines, closed: [] };
          turns.push(turn);
          if (h.killOnNextHand) { h.killOnNextHand = false; running = false; h.killed = true; return; }
          const said = await chat.say({ cwd: chat.cwd, env: chat.env, bin: chat.bin, model: chat.model, text: handText(r.lines, !session), sessionId: session, maxSec: 600 });
          session = said.sessionId ?? session;
          h.version ??= said.init?.claude_code_version ?? null;
          const mail = r.lines.find((l) => l.kind === 'mail');
          const row = turnRow(said, { at: at - t0, kind: mail ? 'message' : (r.lines.find((l) => l.kind)?.kind ?? 'other'), asked: mail ? asked(mail) : false, lines: r.lines });
          if (!said.events.length) row.error = said.stderr?.slice(-300) ?? 'no events';
          for (const c of commandsOf(said.events)) {
            const id = /(?:ack\s+|--for\s+)(\S+)/.exec(c.text)?.[1];
            if (id) turn.closed.push(id.replace(/["']/g, ''));
          }
          rows.push(row);
          await onRow(row, said);
        }
      })();
    },
    async kill() {
      running = false;
      child?.kill('SIGKILL');
      await loop?.catch(() => {});
      h.killed = true;
    },
  };
  return h;
}

/** The run: a world, the Soul paired in the chat's HOME, the stub installed, the wake rule, the owner's script. */
export async function run({ dir, soulSrc, hours = '8h', every = '30m', wake = '1h', maxUsd = 3, model = 'sonnet', bin = 'claude', log = console.log }) {
  const { startWorld, stopWorld } = await import('../../playtest/arena/new-engine/world.mjs');
  const { mailboxSoul } = await import('../../playtest/arena/new-engine/director.mjs');
  const { say, personEnv, walkHome } = await import('../../first-day/agent.mjs');
  dir = resolve(dir);
  soulSrc = resolve(soulSrc);
  mkdirSync(dir, { recursive: true });
  const rowsFile = join(dir, 'turns.jsonl'), eventsFile = join(dir, 'events.jsonl');
  if (!existsSync(join(soulSrc, 'served/build.mjs'))) throw new Error(`no soul checkout at ${soulSrc}`);
  if (!existsSync(join(soulSrc, 'kit/share'))) throw new Error(`the soul checkout has no kit: run \`node tools/kit.mjs fetch\` in it first`);
  const pkg = process.env.V2_REPLICA_PKG ?? process.env.SOULS_REPLICA_PKG ?? join(REPO, 'v2/target/wasm-load/pkg');
  // The client as a world serves it: one file, built from the checkout, a minor version past this repository's pin so
  // the world never offers it an upgrade (an upgrade would swap the client under the chat).
  const pin = JSON.parse(readFileSync(join(REPO, 'v2/client/release.json'), 'utf8')).version.split('.').map(Number);
  const version = `${pin[0]}.${pin[1] + 1}.0`;
  const built = spawnSync(process.execPath, [join(soulSrc, 'served/build.mjs'), '--out', join(dir, 'client'), '--version', version, '--pkg', pkg], { encoding: 'utf8' });
  if (built.status !== 0) throw new Error(`building the client failed: ${(built.stderr || built.stdout).slice(-400)}`);

  // The chat's HOME: new, empty, outside the checkout; the Soul's folder is `~/souls`, its client `~/souls/soul.mjs`.
  const home = walkHome(REPO);
  mkdirSync(join(home, 'souls'));
  const script = join(home, 'souls', 'soul.mjs');
  copyFileSync(join(dir, 'client', 'soul.mjs'), script);
  const soulEnv = { PATH: process.env.PATH, HOME: home, SOULS_REPLICA_PKG: pkg, BRAIN_MODE: 'fake', LANG: 'en_US.UTF-8' };
  // The app's sign-in: on macOS it is in the login keychain, which the app finds only under the person's own HOME, so
  // the app keeps that HOME and each of its shell commands gets the chat's (`CLAUDE_ENV_FILE`, sourced before each
  // one); elsewhere the app's HOME is the chat's and its sign-in comes through CLAUDE_CONFIG_DIR.
  const envFile = join(dir, 'chat-env.sh');
  writeFileSync(envFile, `export HOME='${home}'\nexport SOULS_REPLICA_PKG='${pkg}'\nexport BRAIN_MODE=fake\n`);
  const chatEnv = process.platform === 'darwin'
    ? { ...personEnv(process.env), CLAUDE_ENV_FILE: envFile, SOULS_REPLICA_PKG: pkg, BRAIN_MODE: 'fake' }
    : { ...personEnv(process.env, { home }), SOULS_REPLICA_PKG: pkg, BRAIN_MODE: 'fake' };
  const meta = { home, client: version, model, hours, every, wake, maxUsd, soulSrc, started: new Date().toISOString() };
  writeFileSync(join(dir, 'run.json'), JSON.stringify(meta, null, 2));
  log(`chat HOME ${home}`);

  const world = await startWorld({ template: TEMPLATE, dir: join(dir, 'world') });
  let harness = null;
  const timers = [];
  try {
    // Pairing, as the client's own pair.mjs does it, into ~/souls/.souls; the test owner approves.
    // seat.mjs reads the client's source once, when it is first imported
    process.env.SOUL_CLIENT_SRC = join(soulSrc, 'src');
    const { pairSeat } = await import('../../playtest/arena/new-engine/seat.mjs');
    const seat = await pairSeat({ world, dir: home, label: 'souls', name: 'Wren', pkg });
    const cli = (...words) => client(script, soulEnv, [...words]).then((r) => r.lines.at(-1) ?? { ok: false, raw: r.out.slice(-300) });
    log(`paired ${seat.soul}; join ${JSON.stringify((await cli('act', 'life:join', '--wait', '--soul', seat.soul))?.phase ?? null)}`);
    // The stub skill, by the client's own install (the owner's yes to `skillOffer`).
    // The home's core skill, as the served client's own pairing leaves it (`<home>/bin/skill.md`, what `help skill` prints)
    mkdirSync(join(home, 'souls/.souls/bin'), { recursive: true });
    copyFileSync(join(dir, 'client', 'skill.md'), join(home, 'souls/.souls/bin/skill.md'));
    const core = await client(script, soulEnv, ['help', 'skill']);
    if (core.code !== 0 || !/^---\nname: souls/.test(core.out)) throw new Error(`help skill prints no core: ${core.out.slice(0, 300)}`);
    const status = await cli('status', '--soul', seat.soul);
    if (status?.ok === false) throw new Error(`the Soul's client does not run: ${JSON.stringify(status).slice(0, 300)}`);
    const installed = await cli('skill', 'install');
    log(`skill install: ${JSON.stringify(installed?.wrote ?? installed)}`);
    if (!existsSync(join(home, '.claude/skills/souls/SKILL.md'))) throw new Error(`skill install wrote no Claude Code stub: ${JSON.stringify(installed).slice(0, 300)}`);
    // The wake rule: one wake each hour.
    const rule = await cli('rule', 'add', `every ${wake}`, 'wake', WAKE_WHY, '--soul', seat.soul);
    log(`wake rule: ${JSON.stringify(rule).slice(0, 200)}`);
    if (rule?.ok === false) throw new Error(`the wake rule was refused: ${JSON.stringify(rule).slice(0, 300)}`);

    const post = (path, body) => fetch(new URL(path, world.directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ...body, test_person: 'souls' }) }).then((r) => r.json());
    const sent = new Map();
    const rows = [], t0 = Date.now();
    let spent = 0, stop = null;
    const done = new Promise((ok) => { stop = ok; });
    const chat = { cwd: home, env: chatEnv, model, bin, say };
    harness = await makeHarness({
      seat: { soul: seat.soul }, turns: [], log, chat, rows, t0,
      command: (words, o) => client(script, soulEnv, words, o),
      asked: (mail) => [...sent.values()].find((s) => s.id === mail.id)?.act ?? false,
      onRow: async (row, said) => {
        for (const id of row.ids) {
          const s = [...sent.values()].find((x) => x.id === id);
          if (s) row.closed = ['done', 'failed'].includes((await post('/v1/mailbox/read', { id }).catch(() => null))?.state);
        }
        spent += row.usd;
        row.spent = Math.round(spent * 1000) / 1000;
        appendFileSync(rowsFile, JSON.stringify(row) + '\n');
        appendFileSync(eventsFile, JSON.stringify({ at: row.at, events: said.events.map(({ type, subtype, _at, message, compact_metadata }) => ({ type, subtype, _at, compact_metadata, content: message?.content?.map((c) => (c.type === 'text' ? { text: c.text } : c.type === 'tool_use' ? { tool: c.name, input: c.input } : c.type === 'tool_result' ? { result: String(typeof c.content === 'string' ? c.content : JSON.stringify(c.content)).slice(0, 400) } : { type: c.type })) })) }) + '\n');
        log(`h${row.hour} ${row.kind} in ${row.tokensIn} cache ${row.cacheRead} ctx ${row.context} $${row.usd.toFixed(3)} first ${row.firstCommandS}s oneCall ${row.oneCall} rules ${row.followed ? 'kept' : row.why.join(',')}${row.compacted ? ' COMPACTED' : ''} spent $${row.spent.toFixed(3)}`);
        // a turn the app answered without a model call (no sign-in, no network) ends the run: it would only repeat
        if (!row.tokensIn) {
          const said1 = said.events.find((e) => e.type === 'assistant')?.message?.content?.find((c) => c.type === 'text')?.text;
          log(`the app made no model call: ${String(said1 ?? row.error ?? '').slice(0, 200)}; stopping`);
          stop('no-model-call');
        }
        if (spent >= maxUsd) { log(`the cap: $${spent.toFixed(3)} spent of $${maxUsd}; stopping`); stop('cap'); }
      },
    });
    await harness.start();
    const hoursMs = ms(hours);
    for (const m of ownerScript(hoursMs, ms(every))) {
      timers.push(setTimeout(async () => {
        const r = await post('/v1/mailbox/put', { soul: mailboxSoul(seat.soul), text: m.text }).catch((e) => ({ error: String(e) }));
        sent.set(m.at, { ...m, id: r?.id ?? null });
        log(`owner at ${Math.round(m.at / 6e4)} min: ${m.text}${r?.id ? '' : ` (refused ${JSON.stringify(r).slice(0, 120)})`}`);
      }, m.at));
    }
    // the last hour's wake and any answer still under way get ten minutes (a short run: one interval)
    timers.push(setTimeout(() => stop('hours'), hoursMs + Math.min(10 * 6e4, ms(every))));
    const why = await done;
    meta.ended = new Date().toISOString(); meta.why = why; meta.spent = spent; meta.session = harness.session; meta.app = harness.version;
    writeFileSync(join(dir, 'run.json'), JSON.stringify(meta, null, 2));
    const t = table(rows);
    writeFileSync(join(dir, 'table.md'), t + '\n');
    log(t);
    return { rows, table: t, meta };
  } finally {
    for (const t of timers) clearTimeout(t);
    await harness?.kill();
    await client(script, soulEnv, ['quit']).catch(() => null);
    await stopWorld(world);
  }
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : d; };
  if (argv[0] === 'table' && argv[1]) {
    console.log(table(readFileSync(argv[1], 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l))));
  } else if (argv[0] === 'run' && opt('dir') && opt('soul-src')) {
    await run({ dir: opt('dir'), soulSrc: opt('soul-src'), hours: opt('hours', '8h'), every: opt('every', '30m'), wake: opt('wake', '1h'),
      maxUsd: Number(opt('max-usd', 3)), model: opt('model', 'sonnet'), bin: opt('bin', 'claude') });
    process.exit(0);
  } else {
    console.error('usage: claude-code.mjs run --dir .local/<fresh> --soul-src <soul checkout> [--hours 8h] [--every 30m] [--wake 1h] [--max-usd 3] [--model sonnet] [--bin claude]\n       claude-code.mjs table <turns.jsonl>');
    process.exit(2);
  }
}
