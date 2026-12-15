// The stand-in agent of the break battery (#6412, break.mjs): a script that follows the start page a world serves,
// as a person's agent does, in a home folder of its own. It reads `<world>/instructions.md`, takes the page's own
// commands from its fenced blocks (the `curl` line, the client's calls), fills `<world>` and `<Name>`, and runs them one
// at a time with the row's `HOME`, so `~/.souls` is the row's. It follows the page's rule for each answer:
//   - the client is not there (the file is missing, or node cannot find it): fetch it, then the same call again;
//   - exit 2 (no answer yet): the same call again;
//   - `started` or `here`: the Soul is here, nothing more to run;
//   - `soul-here` when its person asked for one more Soul: the command that answer gives for one more, once;
//   - any other refusal: it stops and says the answer to its person.
// It knows both pages: today's (`pair` returns with a link and a code, the person answers, then `start`) and a page
// whose one call waits for the click (`pair ... --wait`: the link and the code come while the call still runs).
// It can be stopped where a person's agent can be: after the fetch, after the request and before the click, after the
// click and before the client starts (`stop`). Nothing here knows a browser or a world: `exec` runs a command line,
// `readPage` reads the start page, `onAsked` is the person, `hold` keeps the poll's answer back.
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { join, resolve } from 'node:path';

/** A command line as its words: double and single quotes, and `~/` as `home`. No shell: one program, its arguments. */
export function words(line, home) {
  const out = [];
  for (const m of line.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)) {
    const w = m[1] ?? m[2] ?? m[3];
    out.push(m[3] !== undefined && w.startsWith('~/') ? join(home, w.slice(2)) : w);
  }
  return out;
}

/** The page's commands, from its fenced blocks: the fetch (`curl`, with the file it writes; fenced or inline), the call that asks for a
 *  Soul (`pair`), the call after the person's answer (`start`; none on a one-call page), the call for one more Soul
 *  (`--another`, when the page has one). `oneCall`: the page's `pair` waits for the click itself. */
export function pageCommands(text) {
  const lines = [...String(text).matchAll(/```(?:sh|bash|shell)?\n([\s\S]*?)```/g)].flatMap((m) => m[1].split('\n').map((l) => l.trim()).filter(Boolean));
  const client = (verb, more = () => true) => lines.find((l) => new RegExp(`^node \\S+ ${verb}\\b`).test(l) && more(l)) ?? null;
  // A page that runs the client first names the fetch inline, for when Node cannot find the file (client 0.6.29, #8102).
  const inline = [...String(text).matchAll(/`(curl\b[^`\n]*)`/g)].map((m) => m[1].trim());
  const fetch = [...lines, ...inline].find((l) => /^curl\b/.test(l) && /\.mjs\b/.test(l)) ?? null;
  const pair = client('pair', (l) => !/--another\b/.test(l)) ?? client('pair');
  const oneCall = !!pair && /--wait\b/.test(pair);
  return { fetch, file: fetch ? /(?:-o|--output)\s+(\S+)/.exec(fetch)?.[1] ?? null : null, pair, start: oneCall ? null : client('start'), another: client('pair', (l) => /--another\b/.test(l)), oneCall,
    client: pair ? pair.split(' ').slice(0, 2).join(' ') : null };
}

/** A command with the page's two blanks filled. */
export const fill = (line, { world, name }) => line.replaceAll('<world>', world.replace(/\/$/, '')).replaceAll('<Name>', name);

/** The client's answer in a command's output: its last JSON line with a `step`, a `code` or a `say`. */
export function answerIn(text) {
  for (const line of String(text).split('\n').reverse()) {
    const at = line.indexOf('{');
    if (at < 0) continue;
    try { const j = JSON.parse(line.slice(at)); if (j && typeof j === 'object' && (j.step || j.code || j.say || j.refused || j.error)) return j; } catch { /* not JSON */ }
  }
  return null;
}

/** The request the person answers, in what the client has printed so far: `{code, link}`, or null. */
export function askedIn(text) {
  const code = /"code"\s*:\s*"([A-Z0-9]{4}-[A-Z0-9]{4})"/.exec(text)?.[1] ?? /\bcode\b[^A-Z0-9\n]{0,12}([A-Z0-9]{4}-[A-Z0-9]{4})\b/i.exec(text)?.[1] ?? null;
  return code ? { code, link: /(https?:\/\/[^\s"]+pair\?[^\s"]+)/.exec(text)?.[1] ?? null } : null;
}

/** A command's answer: the one it printed (stdout), else the one among its notes (stderr). */
export const answerOf = (r) => answerIn(r.out) ?? answerIn(r.err);

/** What the person would have been told: the answer's own words (`say`), else what the command printed. */
export function saidOf(r) {
  const a = answerOf(r);
  const text = a?.say ?? a?.message ?? a?.detail ?? (r.err.trim() || r.out.trim());
  return String(text).trim().slice(0, 1200);
}

const missing = (r) => r.code !== 0 && /Cannot find module|MODULE_NOT_FOUND|No such file or directory/i.test(r.err);

/** Runs one command line as a person's agent's shell does, with the row's home. `node` names another Node (a Node 18).
 *  → {done: Promise of {code, signal, out, err}, kill()} */
export function execIn(line, { home, cwd, node = null, onText = () => {}, maxSec = 150 }) {
  const [program, ...args] = words(line, home);
  const p = spawn(program === 'node' ? node ?? process.execPath : program, args, { cwd, stdio: ['ignore', 'pipe', 'pipe'],
    env: { PATH: process.env.PATH, HOME: home, USER: process.env.USER ?? 'person', LANG: process.env.LANG ?? 'en_US.UTF-8', TMPDIR: process.env.TMPDIR ?? '/tmp', TERM: 'dumb' } });
  let out = '', err = '';
  p.stdout.on('data', (d) => { out += d; onText(String(d)); });
  p.stderr.on('data', (d) => { err += d; onText(String(d)); });
  const timer = setTimeout(() => p.kill('SIGKILL'), maxSec * 1000);
  const done = new Promise((ok) => {
    p.on('error', (e) => { clearTimeout(timer); ok({ code: 127, signal: null, out, err: `${err}${e.message}` }); });
    p.on('close', (code, signal) => { clearTimeout(timer); ok({ code: code ?? (signal ? 143 : 1), signal, out, err }); });
  });
  return { done, kill: () => p.kill('SIGTERM') };
}

/**
 * One agent, in one home. `give` is the person giving it the line: "make me a Soul named <name> in <world>".
 * @param o.world     the world's address (the page's `<world>`)
 * @param o.home      the row's home folder (`HOME`)
 * @param o.exec      (line, {home, cwd, node, onText}) → {done, kill}  (`execIn`)
 * @param o.readPage  (world) → Promise of the start page's text
 * @param o.node      another Node to run the client with (the Node 18 row)
 */
export function standIn({ world, home, exec = execIn, readPage = (w) => fetch(`${w.replace(/\/$/, '')}/instructions.md`).then((r) => r.text()), node = null }) {
  let page = null;
  /**
   * @param g.name     the Soul's name
   * @param g.cwd      the chat's folder
   * @param g.chat     'new' reads the page again; 'same' remembers it (and what it fetched)
   * @param g.world    another world's address (the Soul is asked for there)
   * @param g.another  the person asked for one more Soul: the page's `--another` call when it has one
   * @param g.stop     null, or where the agent is stopped: 'fetch' | 'request' | 'click'
   * @param g.onAsked  ({code, link}) → Promise: the person's answer on the page (a click, or none); 'leave' when the
   *                   person answers nothing and the agent is left there (`stopped: 'unanswered'`)
   * @param g.hold     {arm(), held(): Promise, release()}: keeps the poll's answer back (stop 'click')
   * @param g.afterFetch  (file) a hand on the fetched file before the client first runs (the changed-byte row)
   * → {steps: [{command, code, out, err}], commands, fetches, pageReads, asked, answer, exit, text, stopped}
   */
  async function give({ name, cwd, chat = 'new', world: other = null, another = false, stop = null, onAsked = async () => {}, hold = null, afterFetch = null, again = 3 }) {
    const out = { steps: [], commands: 0, fetches: 0, pageReads: 0, asked: null, answer: null, exit: null, text: '', stopped: null };
    if (chat === 'new' || !page) { page = pageCommands(await readPage(world)); out.pageReads++; }
    if (!page.pair) { out.exit = 1; out.text = 'the start page gives no command that asks for a Soul'; return out; }
    const blanks = { world: other ?? world, name };
    const end = (r, line) => { out.steps.push({ command: line, code: r.code, out: r.out, err: r.err }); out.exit = r.code; out.answer = answerOf(r); out.text = saidOf(r); return r; };
    const run = async (line, opts = {}) => { if (!/^curl\b/.test(line)) out.commands++; const h = exec(line, { home, cwd, node, ...opts }); opts.started?.(h); return end(await h.done, line); };
    const file = page.file ? resolve(cwd, words(page.file, home)[0]) : null;   // a page may name a file in the chat's folder
    const fetchClient = async () => { out.fetches++; const r = await run(fill(page.fetch, blanks)); if (r.code === 0) await afterFetch?.(file); return r; };

    // the fetch: once on this computer ("Already there from an earlier Soul: skip it")
    if (page.fetch && file && !existsSync(file) && (await fetchClient()).code !== 0) return out;
    if (stop === 'fetch') { out.stopped = 'fetch'; return out; }

    // the call that asks for the Soul; on a one-call page it also waits for the click
    let ask = fill(another && page.another ? page.another : page.pair, blanks), r = null, fetched = false, told = false;
    const waits = () => /--wait\b/.test(ask);
    for (let i = 0; i <= again; i++) {
      let seen = '', gotAsked = null, running = null, said = false;
      const asked = new Promise((ok) => { gotAsked = ok; });
      // (a call run again says its link and code again: the person looks at the page again)
      const call = run(ask, { started: (h) => { running = h; }, onText: (t) => { seen += t; if (!said && askedIn(seen)) { said = true; out.asked = askedIn(seen); gotAsked(out.asked); } } });
      if (waits() && await Promise.race([asked.then(() => true), call.then(() => false)])) {
        // the link and the code came while the call still runs: the person answers on the page
        if (stop === 'request') { running.kill(); await call; out.stopped = 'request'; return out; }
        if (stop === 'click') { hold.arm(); await onAsked(out.asked); await hold.held(); running.kill(); await call; hold.release(); out.stopped = 'click'; return out; }
        if (await onAsked(out.asked) === 'leave') { running.kill(); await call; out.stopped = 'unanswered'; return out; }
      }
      r = await call;
      if (missing(r) && page.fetch && !fetched) { fetched = true; if ((await fetchClient()).code !== 0) return out; continue; }
      if (r.code === 2 && i < again) continue;
      // `soul-here`: a Soul lives here and this name was not asked for. The person did ask for one more, so the agent
      // runs the command the answer gives for that, once
      const more = another && !told && /soul-here|already lives here/.test(`${out.answer?.step ?? ''} ${out.answer?.code ?? ''} ${out.text}`) ? /`(node [^`]*--another[^`]*)`/.exec(out.text)?.[1] : null;
      if (more) { told = true; ask = more; i = -1; continue; }
      break;
    }
    const step = out.answer?.step;
    if (r.code !== 0 || step === 'here' || step === 'started' || !page.start || waits()) return out;
    out.asked ??= askedIn(`${r.out}\n${r.err}`);
    if (!out.asked) return out;
    if (stop === 'request') { out.stopped = 'request'; return out; }

    // today's page: the person answers, then `start` waits for that answer and starts the client
    if (stop === 'click') hold.arm();
    // a person who answers nothing: the agent has given them the link and the code, and its turn has ended
    if (await onAsked(out.asked) === 'leave') { out.stopped = 'unanswered'; return out; }
    const start = fill(page.start, blanks);
    for (let i = 0; i <= again; i++) {
      let running = null;
      const call = run(start, { started: (h) => { running = h; } });
      if (stop === 'click') { await Promise.race([hold.held(), call]); running.kill(); await call; hold.release(); out.stopped = 'click'; return out; }
      r = await call;
      if (r.code !== 2) break;
    }
    return out;
  }
  /** One client command, as the page writes the client (`node ~/.souls/soul.mjs <rest>`). */
  async function client(rest, { cwd, file = null }) {
    page ??= pageCommands(await readPage(world));
    const line = `${file ? `node ${file}` : page.client} ${rest}`;
    const r = await exec(line, { home, cwd, node }).done;
    return { command: line, code: r.code, out: r.out, err: r.err, answer: answerOf(r), text: saidOf(r) };
  }
  /** The listener the page names (`stream`), left running as a chat's background watcher (part two, #6566): what it
   *  has printed, whether it still runs, `waitFor(pattern, sec)` for a line, `stop()` (the chat ends). */
  function listen({ cwd, rest = 'stream' }) {
    let text = '', alive = true, kill = null;
    const run = (async () => { page ??= pageCommands(await readPage(world)); const h = exec(`${page.client} ${rest}`, { home, cwd, node, maxSec: 3600, onText: (t) => { text += t; } }); kill = h.kill; return h.done; })();
    const stop = async () => { kill?.(); await Promise.race([run, new Promise((r) => setTimeout(r, 5000))]); };
    run.then(() => { alive = false; }, () => { alive = false; });
    return { text: () => text, alive: () => alive, stop, done: run,
      waitFor: async (pattern, sec) => { for (const t0 = Date.now(); ; await new Promise((r) => setTimeout(r, Math.min(500, sec * 250)))) { if (pattern.test(text)) return (Date.now() - t0) / 1000; if (Date.now() - t0 >= sec * 1000) return null; } } };
  }
  /** The client fetched as the page says, once on this computer; nothing else. → number of fetches */
  async function fetchOnce(cwd) {
    page ??= pageCommands(await readPage(world));
    const file = page.file ? resolve(cwd, words(page.file, home)[0]) : null;
    if (!page.fetch || !file || existsSync(file)) return 0;
    await exec(fill(page.fetch, { world, name: '' }), { home, cwd, node }).done;
    return 1;
  }
  /** A line a person pastes (a Soul card's): the commands it names, run as written, one at a time. A command it names
   *  as `node <file> ...` runs only while that file is there; one that is not is told, as the agent would see it. */
  async function follow(line, { cwd }) {
    const out = { commands: 0, steps: [], text: '' };
    for (const m of String(line).matchAll(/(?:`|\brun\s+)(node\s+[^`;(\n]+?)(?:`|\s*\(|;|\.\s|$)/g)) {
      out.commands++;
      const r = await exec(m[1].trim(), { home, cwd, node }).done;
      out.steps.push({ command: m[1].trim(), code: r.code, out: r.out, err: r.err }); out.text = saidOf(r); out.exit = r.code;
    }
    return out;
  }
  /** One client command left running, to be stopped half-way: {done: Promise of its result, kill()}. */
  function start(rest, { cwd }) {
    let h = null;
    const done = (async () => { page ??= pageCommands(await readPage(world)); h = exec(`${page.client} ${rest}`, { home, cwd, node, maxSec: 900 }); const r = await h.done; return { code: r.code, out: r.out, err: r.err, answer: answerOf(r), text: saidOf(r) }; })();
    return { done, kill: () => h?.kill() };
  }
  return { give, client, listen, fetchOnce, follow, start, home, world, commands: async () => (page ??= pageCommands(await readPage(world))) };
}
