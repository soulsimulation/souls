// #5950: `feedback "<text>" [--kind bug|suggestion|confusion|praise] [--about <command>]`, `feedback list`,
// `feedback delete <id>` (client design note §2.2). A short note from the agent to the Souls developers, sent to the
// directory the Soul was paired with (`/v1/agent/feedback`, #5949), with the Soul's own token in the body: it works with the
// daemon down and needs no account login. The note's text is checked first: at most 2000 characters, and any hit of the
// tidy list (`./tidy.mjs`, this home's own secrets among them) refuses it as `feedback-private`, naming what was found;
// nothing is sent. It carries no words but the note's own: the client's version, build, harness and OS, and the last
// 20 command names and answer codes from this Soul's local trace (`../stats/trace.mjs`), none of their words.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { seatOf } from '../account/account.mjs';
import { detectHarness } from '../away/install.mjs';
import { CREDENTIALS, Refused, runtimeOf } from '../home/home.mjs';
import { openTrace } from '../stats/trace.mjs';
import { foundWords, secretsIn, tidy } from './tidy.mjs';

export const TEXT_MOST = 2000;
export const RECENT_MOST = 20;
export const FEEDBACK_KINDS = Object.freeze(['bug', 'suggestion', 'confusion', 'praise']);
export const USAGE = 'feedback "<text>" [--kind bug|suggestion|confusion|praise] [--about <command>] | feedback list | feedback delete <id>';
const fail = (code, detail) => { throw new Refused(code, detail); };

/** This home's own secrets by value (every token, key and pending code in credentials.json), never printed. */
export function homeSecrets(home) {
  try { return secretsIn(JSON.parse(readFileSync(join(home, CREDENTIALS), 'utf8'))); } catch { return []; }
}

/** The client running: the served bundle's version and build (its folder, `bin/client/<version>-<digest>/`), or a
 *  checkout's. */
export function clientOf(file = fileURLToPath(import.meta.url), { env = process.env, platform = process.platform, arch = process.arch } = {}) {
  const m = /[/\\]bin[/\\]client[/\\](\d+\.\d+\.\d+)-([0-9a-f]{8,})[/\\]/.exec(file);
  return { version: m?.[1] ?? 'source', build: m ? m[2].slice(0, 12) : 'checkout', harness: detectHarness(env, undefined, { unknown: true }), os: `${platform}-${arch}` };
}

/** The last RECENT_MOST commands and act answers of this Soul's trace, as `{op, code}`: names and codes, no words. */
export function recentOf(home, soul, read = () => openTrace(runtimeOf(home, soul)).read()) {
  let records; try { records = read(); } catch { records = []; }
  return records.filter((r) => r?.k === 'cmd' || r?.k === 'answer').slice(-RECENT_MOST)
    .map((r) => (r.k === 'cmd' ? { op: String(r.op).slice(0, 40), code: typeof r.code === 'string' ? r.code.slice(0, 60) : 'ok' } : { op: 'act', code: String(r.cause).slice(0, 60) }));
}

async function post(directory, path, body, send) {
  let r, b;
  try {
    r = await send(new URL(path, directory), { method: 'POST', redirect: 'error', credentials: 'omit', cache: 'no-store', signal: AbortSignal.timeout(10_000),
      headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
    b = await r.json().catch(() => ({}));
  } catch { fail('feedback-unavailable', 'the directory could not be reached; nothing was sent'); }
  if (r.status === 404 && !b.refused) fail('feedback-not-served', 'this world\'s directory does not take feedback yet; nothing was sent');
  if (!r.ok || b.refused) fail(b.refused ?? 'feedback-refused', b.detail ?? `the directory refused it (${r.status})`);
  return b;
}

const flag = (args, name) => { const k = args.indexOf(name); return k < 0 ? undefined : args[k + 1]; };

/** The note's body as it is sent, or a refusal; nothing is sent here (`send` does). */
export function noteOf(home, soul, args, { client = clientOf(), recent = recentOf(home, soul), secrets = homeSecrets(home) } = {}) {
  const words = [], taken = new Set();
  for (const f of ['--kind', '--about']) { const k = args.indexOf(f); if (k >= 0) taken.add(k).add(k + 1); }
  args.forEach((a, k) => { if (!taken.has(k)) words.push(a); });
  const text = words.join(' ').trim(), kind = flag(args, '--kind') ?? 'bug', about = flag(args, '--about');
  if (!text) fail('feedback-usage', USAGE);
  if (!FEEDBACK_KINDS.includes(kind)) fail('feedback-kind', `--kind is one of ${FEEDBACK_KINDS.join(', ')}`);
  if (about !== undefined && !/^[a-z][a-z0-9-]{0,31}$/.test(about)) fail('feedback-about', '--about names one command, as `help` lists it');
  if ([...text].length > TEXT_MOST) fail('feedback-too-long', `a note is at most ${TEXT_MOST} characters; this one is ${[...text].length}`);
  const { found } = tidy(text, { secrets });
  if (Object.keys(found).length) fail('feedback-private', `the note holds ${foundWords(found)}; take it out and send it again. Nothing was sent`);
  return { text, kind, ...(about ? { about } : {}), client, recent };
}

/** `feedback ...` for Soul `soul` of home `home`. */
export async function feedbackCommand(home, soul, args = [], { send = fetch, ...made } = {}) {
  const seat = seatOf(home, soul);
  if (!seat) fail('not-paired', 'this Soul has no token here; adopt it first');
  if (args[0] === 'list') {
    if (args.length > 1) fail('feedback-usage', USAGE);
    const b = await post(seat.address.directory, '/v1/agent/feedback/list', { token: seat.token }, send);
    return { ok: true, soul, feedback: b.feedback ?? [] };
  }
  if (args[0] === 'delete') {
    const id = args[1];
    if (!id || args.length > 2) fail('feedback-usage', USAGE);
    await post(seat.address.directory, '/v1/agent/feedback/delete', { token: seat.token, id }, send);
    return { ok: true, soul, deleted: id };
  }
  const note = noteOf(home, soul, args, made);
  const b = await post(seat.address.directory, '/v1/agent/feedback', { token: seat.token, ...note }, send);
  return { ok: true, soul, id: b.id ?? null, sent: { kind: note.kind, ...(note.about ? { about: note.about } : {}), chars: [...note.text].length, client: note.client, recent: note.recent.length },
    then: 'feedback list shows what this account sent; feedback delete <id> removes one' };
}
