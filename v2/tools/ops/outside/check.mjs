// The outside check (#8112; v2/docs/runbook/alerts.md, "The outside check"). Every check the watcher has runs on the
// world machine (#8104's timers included), so a machine that is down or hung tells nobody. This one runs at the CDN
// provider, as a scheduled worker (worker.mjs, wrangler.toml), every five minutes. It looks at what anyone outside
// sees:
//   - the home page answers 200;
//   - one listed world's public stream pointer (its bootstrap names the stream) is under STREAM_BEHIND_S behind now;
//   - the watcher's last success (#8104, `GET /ops/watch?last`) is under WATCH_LATE_MIN old.
// Two failed looks in a row send one alert; the first good look after an alert sends one recovery. The state changes
// only once a message is delivered, so one that fails is sent again at the next run. No imports beyond
// tools/ops/stream-pointer.mjs (outside v2/, so the release's look may share it, K14): the same file runs in Node
// (check.test.mjs) and in the worker.
import { decodeCbor, streamBehind } from '../../../../tools/ops/stream-pointer.mjs';

/** #8112: how far (s) a listed world's stream pointer may be behind now. */
export const STREAM_BEHIND_S = 60;
/** The beat's own limit for the watcher's last success (#8104, beat.mjs LATE_MIN). */
export const WATCH_LATE_MIN = 15;
/** Failed looks in a row before the alert. */
export const FAILS_TO_TELL = 2;
const TIMEOUT_MS = 15_000;

const why = (e) => (e?.name === 'TimeoutError' ? 'no answer within 15 s' : `no answer (${e?.cause?.code ?? e?.name ?? 'error'})`);
const minutes = (ms) => `${Math.round(ms / 60_000)} min`;

/** One look from outside. `origin`: the site (https://soul.game); `world`: a listed world's name. → `{ok, problems}`,
 *  each problem one line that names no machine or address beyond the public site. */
export async function look({ origin, world }, { fetchImpl = fetch, now = Date.now } = {}) {
  const problems = [];
  const get = (path, init = {}) => fetchImpl(new URL(path, origin).href, { redirect: 'follow', cache: 'no-store', signal: AbortSignal.timeout(TIMEOUT_MS), ...init });
  try {
    const r = await get('/');
    if (r.status !== 200) problems.push(`the home page answered ${r.status}`);
    await r.arrayBuffer();
  } catch (e) { problems.push(`the home page: ${why(e)}`); }
  try {
    const b = await get(`/w/${world}/v1/bootstrap`);
    const stream = b.status === 200 ? (await b.json())?.stream : null;
    if (b.status !== 200) problems.push(`${world}'s bootstrap answered ${b.status}`);
    else if (typeof stream !== 'string') problems.push(`${world}'s bootstrap names no stream`);
    else {
      const p = await get(new URL(`${stream.replace(/\/?$/, '/')}pointer`, new URL(`/w/${world}/`, origin)).href);
      if (p.status !== 200) problems.push(`${world}'s stream pointer answered ${p.status}`);
      else {
        let behind = null;
        try { behind = streamBehind(decodeCbor(new Uint8Array(await p.arrayBuffer())), now()); } catch { /* not a pointer */ }
        if (behind === null) problems.push(`${world}'s stream pointer is not one`);
        else if (behind >= STREAM_BEHIND_S) problems.push(`${world}'s stream pointer is ${Math.round(behind)} s behind (the limit is ${STREAM_BEHIND_S} s)`);
      }
    }
  } catch (e) { problems.push(`${world}'s stream: ${why(e)}`); }
  try {
    const w = await get('/ops/watch?last');
    const last = w.status === 200 ? (await w.json())?.last_success_ms : undefined;
    if (w.status !== 200) problems.push(`the watcher's last success answered ${w.status}`);
    else if (!Number.isFinite(last)) problems.push('the watcher has no last success');
    else if (now() - last > WATCH_LATE_MIN * 60_000) problems.push(`the watcher's last success was ${minutes(now() - last)} ago (one is due every 5 min)`);
  } catch (e) { problems.push(`the watcher's last success: ${why(e)}`); }
  return { ok: problems.length === 0, problems };
}

/** The two messages. Public: they name the site and the world, never a machine or an address. */
export function message(mode, { since, problems = [] }, now) {
  const at = new Date(since).toISOString().slice(0, 16).replace('T', ' ') + ' UTC';
  if (mode === 'back') return `Souls recovered (outside check):\n- soul.game answers again from outside (failing since ${at}, ${minutes(now - since)})`;
  return `Souls alert (outside check): soul.game does not answer from outside\n${problems.map((p) => `- ${p}`).join('\n')}`
    + `\n- failing since ${at}, ${FAILS_TO_TELL} looks in a row, five minutes apart`
    + '\n- what to do: v2/docs/runbook/alerts.md, "The outside check"';
}

/** One run: the look's result against the state `{fails, since, told}`. `send(text)` is true when delivered. → the new
 *  state. Two failed looks in a row and not told: one alert. A good look after an alert: one recovery. */
export async function step(state, result, send, { now = Date.now } = {}) {
  const t = now(), s = { fails: 0, since: null, told: false, ...state };
  if (!result.ok) {
    const next = { ...s, fails: s.fails + 1, since: s.since ?? t };
    if (next.fails >= FAILS_TO_TELL && !next.told) next.told = await send(message('alert', { since: next.since, problems: result.problems }, t));
    return next;
  }
  if (s.told) return (await send(message('back', { since: s.since }, t))) ? { fails: 0, since: null, told: false } : s;
  return { fails: 0, since: null, told: false };
}

/** Where the messages go: the watcher's own channel (watch.yml): its Discord channel when a webhook is given, else a
 *  comment on this repository's open issue `Souls watcher`. `env`: DISCORD_WEBHOOK, or GITHUB_TOKEN (fine-grained,
 *  Issues read and write on the one repository) and GITHUB_REPOSITORY. Secrets are sent only in their own request and
 *  never printed: a failure names its status alone. */
export function sink(env, { fetchImpl = fetch, log = console.log } = {}) {
  if (env.SINK === 'dry') return async (text) => { log(`dry run, would send:\n${text}`); return true; };
  if (env.DISCORD_WEBHOOK) {
    return async (text) => {
      try {
        if (!/^https:\/\/(?:[a-z]+\.)?discord(?:app)?\.com\/api\/webhooks\//.test(env.DISCORD_WEBHOOK)) throw new Error('not a Discord webhook');
        const r = await fetchImpl(env.DISCORD_WEBHOOK, { method: 'POST', headers: { 'content-type': 'application/json' }, signal: AbortSignal.timeout(TIMEOUT_MS),
          body: JSON.stringify({ username: 'Souls watcher', content: text.slice(0, 1900), allowed_mentions: { parse: [] } }) });
        if (!r.ok) throw new Error(`HTTP ${r.status}`);
        return true;
      } catch (e) { log(`message not delivered: ${e.message}`); return false; }
    };
  }
  const api = env.GITHUB_API_URL || 'https://api.github.com', repo = env.GITHUB_REPOSITORY;
  const call = async (path, payload) => {
    const r = await fetchImpl(`${api}${path}`, { method: payload ? 'POST' : 'GET', signal: AbortSignal.timeout(TIMEOUT_MS),
      headers: { authorization: `Bearer ${env.GITHUB_TOKEN}`, accept: 'application/vnd.github+json', 'content-type': 'application/json', 'user-agent': 'souls-outside-check' },
      ...(payload ? { body: JSON.stringify(payload) } : {}) });
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    return r.json();
  };
  return async (text) => {
    try {
      if (!env.GITHUB_TOKEN || !repo) throw new Error('no GITHUB_TOKEN or GITHUB_REPOSITORY');
      const q = encodeURIComponent(`repo:${repo} is:issue is:open in:title "Souls watcher"`);
      const number = (await call(`/search/issues?q=${q}&per_page=20`)).items?.find((i) => i.title === 'Souls watcher')?.number;
      if (number) await call(`/repos/${repo}/issues/${number}/comments`, { body: text });
      else await call(`/repos/${repo}/issues`, { title: 'Souls watcher', body: text });
      return true;
    } catch (e) { log(`message not delivered: ${e.message}`); return false; }
  };
}

/** One scheduled run: look, step, keep the state. `store`: `get(key)` and `put(key, text)` (the worker's KV). */
export async function run(env, store, { fetchImpl = fetch, now = Date.now, log = console.log } = {}) {
  let state = {};
  try { state = JSON.parse((await store.get('state')) ?? '{}'); } catch { /* the first run */ }
  const result = await look({ origin: env.ORIGIN, world: env.WORLD }, { fetchImpl, now });
  const next = await step(state, result, sink(env, { fetchImpl, log }), { now });
  await store.put('state', JSON.stringify(next));
  log(`outside check: ${result.ok ? 'ok' : result.problems.join('; ')}${next.told ? ' (told)' : ''}`);
  return { result, state: next };
}
