// #5951: a session report to the Souls developers, sent only on the owner's yes to its exact text (client design note
// §2.2–2.3, decisions D3–D6), to the directory's `/v1/agent/reports` (#5949) with the Soul's own token.
//
//   report draft --excerpt <file under .souls/reports/> --analysis "<text>" [--title "<t>"] [--full]
//     reads only that file (the agent wrote the Souls part of the chat there; the client never reads a harness's
//     transcript, D6), tidies it with `./tidy.mjs`, marks a world's `heard` line untrusted, and writes
//     `.souls/reports/<draftId>.json` (0600). It prints the exact text to show (`show`), the consent words, the masked
//     counts and when the draft expires (15 minutes). `--full` says the file holds the whole chat: its own draft, its own
//     words and its own yes.
//   report send <draftId>
//     sends that draft once, with `consent: {hash: sha256(consent words + show), at}`. Refused under an away turn's
//     authority (`report-owner-only`), when the draft was changed (`report-edited`: the hash, and a seal keyed by the
//     Soul's token, no longer match), past 15 minutes (`report-stale`), or sent already (`report-sent`).
//   report list [<id>] | report delete <id>
//
// The client cannot know that a human said yes; it makes each send a fresh, hash-bound, single-use step that only the
// agent's own command takes, never an unattended turn and never a world.
import { createHash, createHmac, randomBytes } from 'node:crypto';
import { existsSync, lstatSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { join, sep } from 'node:path';
import { seatOf } from '../account/account.mjs';
import { Refused } from '../home/home.mjs';
import { clientOf, homeSecrets } from './feedback.mjs';
import { tidy } from './tidy.mjs';

export const EXCERPT_MOST = 64 * 1024;
export const ANALYSIS_MOST = 4 * 1024;
export const TITLE_MOST = 200;
export const DRAFT_MS = 15 * 60 * 1000;
export const USAGE = 'report draft --excerpt <file under .souls/reports/> --analysis "<text>" [--title "<t>"] [--full] | report send <draftId> | report list [<id>] | report delete <id>';
const fail = (code, detail) => { throw new Refused(code, detail); };
const flag = (args, name) => { const k = args.indexOf(name); return k < 0 ? undefined : args[k + 1]; };
const sha256 = (s) => createHash('sha256').update(s).digest('hex');

/** The consent words (§2.3), with what the report holds. */
export function consentWords(summary) {
  return `May I send this report to the Souls developers? It has ${summary}; the exact text is below. The people who build Souls, and the coding agents they use, read it to find and fix bugs. It is kept for 90 days, then deleted. You can see or delete it any time (\`report list\`, \`report delete <id>\`; I can run them for you). Nothing is sent unless you choose Send.`;
}

/** A line the world wrote (a `heard` line: another Soul's words) stays marked untrusted, whatever the tidy-up did. */
export function markHeard(text) {
  return text.split('\n').map((l) => (/\bheard\b/i.test(l) && !/untrusted/i.test(l) ? `[untrusted world words] ${l}` : l)).join('\n');
}

/** The exact text the owner is shown, and the hash binds. */
export const showOf = ({ title, excerpt, analysis }) => `Title: ${title}\n\nExcerpt:\n${excerpt}\n\nAnalysis:\n${analysis}`;

const sealOf = (token, d) => createHmac('sha256', token).update(`${d.draftId}\n${d.createdAt}\n${d.full}\n${d.hash}`).digest('hex');

/** The reports folder's file `name`, refused if it resolves anywhere else. */
function inReports(home, name) {
  const dir = join(home, 'reports');
  if (!existsSync(dir)) fail('report-excerpt', 'write the Souls part of this chat to a file in .souls/reports/ first');
  const file = name.includes('/') || name.includes(sep) ? name : join(dir, name);
  let real; try { real = realpathSync(file); } catch { fail('report-excerpt', 'no such file in .souls/reports/'); }
  if (!real.startsWith(realpathSync(dir) + sep) || !lstatSync(real).isFile()) fail('report-excerpt', 'the excerpt must be a file in .souls/reports/');
  return real;
}

/** `report draft ...`: the tidied draft, written beside the excerpt; nothing is sent. */
export function draftReport(home, soul, args, { now = Date.now(), secrets = homeSecrets(home), client = clientOf(), id = randomBytes(4).toString('hex') } = {}) {
  const seat = seatOf(home, soul);
  if (!seat) fail('not-paired', 'this Soul has no token here; adopt it first');
  const name = flag(args, '--excerpt'), rawAnalysis = flag(args, '--analysis'), full = args.includes('--full');
  if (!name || !rawAnalysis?.trim()) fail('report-usage', USAGE);
  const file = inReports(home, name), raw = readFileSync(file, 'utf8');
  if (!raw.trim()) fail('report-empty', 'the excerpt file is empty');
  const masked = {};
  const clean = (s) => { const t = tidy(s, { secrets }); for (const [k, n] of Object.entries(t.found)) masked[k] = (masked[k] ?? 0) + n; return t.text; };
  const excerpt = markHeard(clean(raw)), analysis = clean(rawAnalysis.trim());
  const title = clean((flag(args, '--title') ?? analysis.split('\n')[0]).trim()).slice(0, TITLE_MOST);
  if (Buffer.byteLength(excerpt) > EXCERPT_MOST) fail('report-too-long', `the excerpt is at most ${EXCERPT_MOST} bytes; trim the file to the part about Souls`);
  if (Buffer.byteLength(analysis) > ANALYSIS_MOST) fail('report-too-long', `the analysis is at most ${ANALYSIS_MOST} bytes`);
  const lines = excerpt.split('\n').length, n = Object.values(masked).reduce((a, b) => a + b, 0);
  const summary = `${full ? 'the whole of this chat' : 'the Souls part of this chat'} (${lines} lines), my analysis${n ? ` and ${n} private details masked` : ''}`;
  const consent = consentWords(summary), show = showOf({ title, excerpt, analysis });
  const draftId = `d_${id}`, createdAt = now;
  const d = { draftId, createdAt, full, world: seat.world, title, excerpt, analysis, client, consent, hash: sha256(`${consent}\n${show}`), masked };
  d.seal = sealOf(seat.token, d);
  writeFileSync(join(home, 'reports', `${draftId}.json`), `${JSON.stringify(d, null, 2)}\n`, { mode: 0o600 });
  return { ok: true, soul, draftId, show, consent, masked, expiresAt: new Date(now + DRAFT_MS).toISOString(),
    then: `show both and ask, "Don't send" an equal choice; only on that yes: report send ${draftId}` };
}

async function post(directory, path, body, send) {
  let r, b;
  try {
    r = await send(new URL(path, directory), { method: 'POST', redirect: 'error', credentials: 'omit', cache: 'no-store', signal: AbortSignal.timeout(10_000),
      headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
    b = await r.json().catch(() => ({}));
  } catch { fail('report-unavailable', 'the directory could not be reached; nothing was sent'); }
  if (r.status === 404 && !b.refused) fail('report-not-served', 'this world\'s directory does not take reports yet; nothing was sent');
  if (!r.ok || b.refused) fail(b.refused ?? 'report-refused', b.detail ?? `the directory refused it (${r.status})`);
  return b;
}

/** `report send <draftId>`: the draft, once, if it is unchanged, fresh and the owner's. */
export async function sendReport(home, soul, draftId, { send = fetch, now = Date.now(), env = process.env } = {}) {
  if (env.SOULS_AWAY_TURN_ID || env.SOULS_AWAY_GENERATION) fail('report-owner-only', 'only your owner, in a chat, says yes to a report; an away turn cannot send one');
  if (!/^d_[0-9a-f]{8}$/.test(draftId ?? '')) fail('report-no-draft', 'send a draft by its id: report draft first');
  const seat = seatOf(home, soul);
  if (!seat) fail('not-paired', 'this Soul has no token here; adopt it first');
  const file = join(home, 'reports', `${draftId}.json`);
  let d; try { d = JSON.parse(readFileSync(file, 'utf8')); } catch { fail('report-no-draft', 'no such draft: report draft first'); }
  if (d.sentAt) fail('report-sent', `this draft was sent already (${d.sentId ?? 'its id is in report list'}); a new report needs a new draft and a new yes`);
  const hash = sha256(`${d.consent}\n${showOf(d)}`);
  if (hash !== d.hash || sealOf(seat.token, d) !== d.seal) fail('report-edited', 'the draft changed after it was made; make a new draft and ask again');
  if (!(now - d.createdAt >= 0 && now - d.createdAt <= DRAFT_MS)) fail('report-stale', 'the draft is older than 15 minutes; make a new draft and ask again');
  // Marked sent before the request goes: a draft is never sent twice, even if the answer is lost.
  writeFileSync(file, `${JSON.stringify({ ...d, sentAt: now }, null, 2)}\n`, { mode: 0o600 });
  const b = await post(seat.address.directory, '/v1/agent/reports', { token: seat.token, title: d.title, excerpt: d.excerpt, analysis: d.analysis,
    client: d.client, world: String(d.world).slice(0, 64), consent: { hash: d.hash, at: Math.floor(now / 1000) } }, send);
  writeFileSync(file, `${JSON.stringify({ ...d, sentAt: now, sentId: b.id ?? null }, null, 2)}\n`, { mode: 0o600 });
  return { ok: true, soul, id: b.id ?? null, keptUntil: b.keptUntil ?? null, then: 'report list shows it; report delete <id> removes it at once' };
}

/** `report ...` for Soul `soul` of home `home`. */
export async function reportCommand(home, soul, args = [], { send = fetch, ...made } = {}) {
  const [verb, ...rest] = args;
  if (verb === 'draft') return draftReport(home, soul, rest, made);
  if (verb === 'send') { if (rest.length !== 1) fail('report-usage', USAGE); return sendReport(home, soul, rest[0], { send, ...made }); }
  const seat = seatOf(home, soul);
  if (!seat) fail('not-paired', 'this Soul has no token here; adopt it first');
  if (verb === 'list' && rest.length <= 1) {
    const b = await post(seat.address.directory, '/v1/agent/reports/list', { token: seat.token, ...(rest[0] ? { id: rest[0] } : {}) }, send);
    return { ok: true, soul, reports: b.reports ?? [] };
  }
  if (verb === 'delete' && rest.length === 1) {
    await post(seat.address.directory, '/v1/agent/reports/delete', { token: seat.token, id: rest[0] }, send);
    return { ok: true, soul, deleted: rest[0] };
  }
  fail('report-usage', USAGE);
}
