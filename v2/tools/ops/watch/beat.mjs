#!/usr/bin/env node
// The watch's beat (#8104; v2/docs/runbook/alerts.md, "The beat"): GitHub drops scheduled runs, so a timer on the world
// machine asks for a run of watch.yml every five minutes, and a second timer tells when no run has succeeded for
// LATE_MIN minutes. Two timers, so stopping or breaking the first is itself told.
//
//   node beat.mjs ask --token-file <file> --repo <owner/name> [--workflow watch.yml] [--ref main]
//       asks GitHub for one run (workflow_dispatch, mode=watch), twice at most; exits 1 when it was not accepted.
//       souls-watch-ask.timer, every five minutes.
//   node beat.mjs hear --last <url> --state <file> --sink <sink> [--late-min 15] [--token-file <file> --repo <owner/name>]
//       reads the watcher's last success (look.mjs, `GET /ops/watch?last`) and sends one message when it is more than
//       --late-min old and one when it is fresh again. The state changes only once a message is delivered, so one that
//       fails is sent again at the next run. souls-watch-hear.timer, every minute.
//   node beat.mjs record --instances <instances.json>
//       the last step of a good watch run (watch.yml): has each instance's look write the success down. Never fails
//       the run: it prints whether it was recorded.
//   node beat.mjs tell --mode <silent|back> --since <ISO time> --sink <sink>
//       the message, sent from watch.yml's `silent` and `back` modes.
// Sinks are watch.mjs's, and one more: `workflow`, which asks GitHub for a run of watch.yml in mode `silent` or `back`, so
// the message goes where the watcher's own go (its channel, or the issue) and this machine holds no channel of its own. It
// needs GitHub to start runs; `discord-webhook` (DISCORD_WEBHOOK_FILE) does not.
//
// The token (fine-grained, "Actions: read and write" on the one repository) is read from --token-file at each use, sent
// only in the Authorization header to the API, and never printed: an error names its status or its code alone.
import { readFileSync, renameSync, writeFileSync } from 'node:fs';
import { isMain } from '../is-main.mjs';
import { sink as watchSink, span, when } from './watch.mjs';

export const LATE_MIN = 15;
const API = 'https://api.github.com', TIMEOUT_MS = 15_000;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const why = (e) => (e?.name === 'TimeoutError' ? 'no answer' : `${e?.cause?.code ?? e?.code ?? e?.name ?? 'error'}`);

/** Asks GitHub for one run of the workflow. → `{ok, said}`, `said` safe to print. A refusal (4xx) is not tried again. */
export async function dispatch({ tokenFile, repo, workflow = 'watch.yml', ref = 'main', inputs, api = API }, { fetchImpl = fetch, sleep = wait } = {}) {
  let token, said = '';
  try { token = readFileSync(tokenFile, 'utf8').trim(); } catch (e) { return { ok: false, said: `the token file cannot be read (${why(e)})` }; }
  if (!/^[A-Za-z0-9_]+$/.test(token)) return { ok: false, said: 'the token file does not hold one token' };
  for (let i = 0; i < 2; i++) {
    if (i) await sleep(5_000);
    try {
      const r = await fetchImpl(`${api}/repos/${repo}/actions/workflows/${workflow}/dispatches`, { method: 'POST', redirect: 'error', signal: AbortSignal.timeout(TIMEOUT_MS),
        headers: { authorization: `Bearer ${token}`, accept: 'application/vnd.github+json', 'content-type': 'application/json', 'user-agent': 'souls-watch-beat' },
        body: JSON.stringify({ ref, inputs }) });
      said = `HTTP ${r.status}`;
      if (r.ok) return { ok: true, said };
      if (r.status < 500) break;
    } catch (e) { said = why(e); }
  }
  return { ok: false, said };
}

/** The two messages. They may be public: they name no world, machine or address. */
export function message(mode, since, now) {
  if (mode === 'back') return `Souls recovered:\n- the watch runs again (no good run since ${when(since)}, ${span(now - since)})`;
  return `Souls alert: the watch has stopped\n- no good run since ${when(since)} (${span(now - since)}; one is due every 5 min), so trouble in a world is not being told`
    + '\n- what to do: v2/docs/runbook/alerts.md, "The beat"';
}

/** One hearing. `last` is the watcher's last success (ms, null when there is none or it cannot be read), `send(text,
 *  {mode, since})` is true when delivered. → the new state `{since, told}`: the last success known (the first hearing
 *  when there was never one), and whether its lateness has been told. */
export async function hear(state, last, send, { now = Date.now, lateMin = LATE_MIN } = {}) {
  const t = now(), known = Number.isFinite(last) ? last : state.since ?? t, late = t - known > lateMin * 60_000;
  if (late && !state.told) return { since: known, told: await send(message('silent', known, t), { mode: 'silent', since: known }) };
  // The state keeps the start of the silence until its end is delivered.
  if (!late && state.told) return (await send(message('back', state.since, t), { mode: 'back', since: state.since })) ? { since: known, told: false } : state;
  return state.told ? state : { since: known, told: false };
}

/** The watcher's last success as the look gives it, or null. */
export async function lastSuccess(url, { fetchImpl = fetch } = {}) {
  try {
    const r = await fetchImpl(url, { signal: AbortSignal.timeout(TIMEOUT_MS) });
    return (r.ok && (await r.json()).last_success_ms) || null;
  } catch { return null; }
}

/** Has each instance's look write down that a run succeeded. → a line per instance, safe to print. */
export async function record(instances, { fetchImpl = fetch, env = process.env, sleep = wait } = {}) {
  const out = [];
  for (const inst of instances) {
    let said = '';
    for (let i = 0; i < 3 && said !== 'yes'; i++) {   // a release restarts the look: a second or two
      if (i) await sleep(3_000);
      try {
        const r = await fetchImpl(inst.url, { method: 'POST', headers: { authorization: `Bearer ${env[inst.token_env] ?? ''}` }, signal: AbortSignal.timeout(TIMEOUT_MS) });
        said = r.ok ? 'yes' : `no (HTTP ${r.status})`;
      } catch (e) { said = `no (${why(e)})`; }
    }
    out.push(`success recorded on ${inst.name}: ${said}`);
  }
  return out;
}

if (isMain(import.meta.url)) {
  const [cmd, ...argv] = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i < 0 ? d : argv[i + 1]; };
  const github = { tokenFile: opt('token-file'), repo: opt('repo'), workflow: opt('workflow', 'watch.yml'), ref: opt('ref', 'main'), api: opt('api', API) };
  const sinkOf = (spec) => (spec === 'workflow'
    ? async (_text, { mode, since }) => {
      const r = await dispatch({ ...github, inputs: { mode, since: new Date(since).toISOString() } });
      if (!r.ok) console.error(`message not delivered: ${r.said}`);
      return r.ok;
    } : watchSink(spec));
  if (cmd === 'ask') {
    const r = await dispatch({ ...github, inputs: { mode: 'watch' } });
    console.log(`${r.ok ? 'asked for a watch run' : 'the watch run was not accepted'}: ${r.said}`);
    process.exitCode = r.ok ? 0 : 1;
  } else if (cmd === 'hear') {
    const file = opt('state');
    let state = {};
    try { state = JSON.parse(readFileSync(file, 'utf8')); } catch { /* the first hearing */ }
    const last = await lastSuccess(opt('last')), next = await hear(state, last, sinkOf(opt('sink')), { lateMin: Number(opt('late-min', LATE_MIN)) });
    writeFileSync(`${file}.tmp`, JSON.stringify(next));
    renameSync(`${file}.tmp`, file);
    console.log(`last good watch run: ${last ? when(last) : 'not known'}${next.told ? '; its silence is told' : ''}`);
  } else if (cmd === 'record') {
    for (const l of await record(JSON.parse(readFileSync(opt('instances'), 'utf8')).instances)) console.log(l);
  } else if (cmd === 'tell') {
    const mode = opt('mode'), since = Date.parse(opt('since'));
    if (!['silent', 'back'].includes(mode) || !Number.isFinite(since)) { console.error('tell --mode <silent|back> --since <ISO time> --sink <sink>'); process.exit(2); }
    process.exitCode = (await sinkOf(opt('sink'))(message(mode, since, Date.now()), { mode, since })) ? 0 : 1;
  } else { console.error('ask | hear | record | tell (see the top of beat.mjs)'); process.exitCode = 2; }
}
