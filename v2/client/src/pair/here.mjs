// Pairing in two plain steps (N13, Gene's decision of 28 Nov, split as the coordinator asked): `pair` asks the world
// for a Soul, prints the link and the short code, keeps the request and ends at once; nothing is left running. The
// agent shows its person the link and the code and tells them what `start` will do. `start` (`startWait`) waits in the
// foreground for the person's answer, bounded: approved, it keeps the token, and the caller starts the Soul's client
// in the background (exit 0); refused or declined, nothing joined (exit 1); past its bound, still waiting (exit 2: run
// start again). Nothing runs in the background before the approval.
//
// The request waiting is kept in `<home>/pairing.json` (mode 0600: its secret fetches the token once, and is never
// printed), with the pid of the `start` waiting on it. Each outcome is a line in `<home>/pairing.log`, as before.
// - A `pair` or `start` while a `start` waits on the request is refused `pairing-busy`; a `start` with no request
//   waiting and no Soul paired, `pairing-none`.
// - A world creator's agent pairs in the same two steps (`god pair`, `god start`: `creator/souls-god.mjs`), with its
//   grant kept in the request and its own words (CREATOR_WORDS).
// - `pair <world>` again for the same world within ten minutes gives the same request (the same code: the card the
//   person may already have open); after that it asks afresh, so the card shows on the world page again (the page
//   lists requests of the last ten minutes). #6304: a request asked afresh supersedes the one this folder waited on
//   (the directory refuses the old one `superseded`, and its card says so). A world creator's requests are kept per
//   world (`pairing-god-<world>.json`, #6304 G4): godmode asked in two worlds keeps both waiting, and `god start` waits
//   for all of them. A Soul's `pair` for another world while this folder's Soul request is younger than ten minutes is
//   refused `pairing-other-world`, never a silent overwrite.

import { appendFileSync, chmodSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { hostname } from 'node:os';
import { join } from 'node:path';
import { pairAddress } from './address.mjs';
import { pair } from './pair.mjs';
import { Refused, runtimeOf } from '../home/home.mjs';
import { request } from '../daemon/client.mjs';

/** How long `start` waits for the answer by default: under the two minutes a harness gives a command by default. */
export const PAIR_WITHIN_S = 90;
/** A waiting request this young is waited for again by a new `pair` for the same world (the page lists ten minutes). */
const RESUME_WITHIN_MS = 10 * 60_000;
const FILE = 'pairing.json', LOG = 'pairing.log';

/** What `start` does, in plain words: what the agent tells its person before running it, and what start says after. */
export function startNote(name) {
  const who = name || 'the Soul';
  return `\`node eden.mjs start\` waits for their answer; once they approve, it starts ${who}'s client in the background on ` +
    `this computer. The client keeps ${who} connected to the world and carries your \`node eden.mjs\` commands to it; it ` +
    'writes only in this folder\'s `.souls`; it runs until `node eden.mjs quit`, or until your user presses Disconnect on ' +
    `${who}'s card on the world page.`;
}

/** #6304 G4: a world creator's request is kept per world (`pairing-god-<world>.json`), so one home holds a pending
 *  request for each world it asks godmode in; a Soul's stays `pairing.json`. */
export const godFile = (world) => `pairing-god-${String(world).replace(/[^a-z0-9-]/gi, '_')}.json`;

/** Every world creator's request this home is waiting on: the per-world files, and an older client's `pairing.json`
 *  when it holds a creator's request. `[{file, held}]`. */
export function godWaiting(home) {
  let names = [];
  try { names = readdirSync(home).filter((n) => /^pairing-god-[\w-]+\.json$/.test(n)); } catch { /* no home yet */ }
  const out = names.map((file) => ({ file, held: waitingIn(home, file) })).filter((w) => w.held?.secret);
  const legacy = waitingIn(home);
  if (legacy?.secret && legacy.creator) out.push({ file: FILE, held: legacy });
  return out;
}

/** The request this home is waiting on (`pairing.json`, or `file`), or null. */
export function waitingIn(home, file = FILE) {
  try { return JSON.parse(readFileSync(join(home, file), 'utf8')); } catch { return null; }
}

function keep(home, held, file = FILE) {
  mkdirSync(home, { recursive: true, mode: 0o700 });
  const f = join(home, file);
  writeFileSync(`${f}.tmp`, JSON.stringify(held) + '\n', { mode: 0o600 });
  chmodSync(`${f}.tmp`, 0o600);
  renameSync(`${f}.tmp`, f);
}

const log = (home, line) => appendFileSync(join(home, LOG), JSON.stringify(line) + '\n', { mode: 0o600 });

const alive = (pid) => { if (!pid || pid === process.pid) return false; try { process.kill(pid, 0); return true; } catch (e) { return e.code === 'EPERM'; } };

/** The request `start` would wait on, as `pair` printed it: `{link, code, world}`, or null. */
export function askedIn(home) {
  const held = waitingIn(home);
  return held?.secret ? { link: held.link, code: held.code, world: held.world, name: held.name ?? null } : null;
}

const busy = (held) => { if (held && alive(held.pid)) throw new Refused('pairing-busy', `a start in this folder is already waiting for this request's answer (pid ${held.pid}); let it finish, or stop it first`); };

/** What the two steps say to a Soul's agent (the default) and to a world creator's (`god pair`, `god start`). */
export const SOUL_WORDS = {
  asked: (name) => `Waiting for your user's approval on the page; nothing is running. Give them the link and the code: they open the link signed in, ` +
    `check the code, and approve or decline. Tell them what comes next: ${startNote(name)} End your turn; when they say they ` +
    'have answered, run `node eden.mjs start`.',
  none: 'no request is waiting in this folder: `node eden.mjs pair <world> --name "<Name>"` asks for one',
  declined: 'Your user declined this request on the page: nothing joined the world and nothing is running. Do not ask again unless they tell you to.',
  refused: (code) => `Not approved (${code}): nothing joined the world and nothing is running. \`node eden.mjs pair <world> --name "<Name>"\` asks again with a new code.`,
  waiting: (bound) => `No answer yet after ${bound} s; nothing is running. Once your user says they have answered, run \`node eden.mjs start\` again: it waits for this same request.`,
};
export const CREATOR_WORDS = {
  asked: () => 'Waiting for the world owner\'s approval on the page; nothing is running. Give them the link and the code. When they say they have answered, run `node eden.mjs god start`.',
  none: 'no request is waiting in this folder: `node eden.mjs god pair <world> --creator <grant>` asks for one',
  declined: 'The world\'s owner declined this request on the page: nothing joined the world and nothing is running. Do not ask again unless they tell you to.',
  refused: (code) => `Not approved (${code}): nothing joined the world and nothing is running. \`node eden.mjs god pair <world> --creator <grant>\` asks again with a new code.`,
  waiting: (bound) => `No answer yet after ${bound} s; nothing is running. Run \`node eden.mjs god start\` again: it waits for this same request.`,
  approved: 'Approved: this computer\'s agent is this world\'s creator. `node eden.mjs god status` next.',
};

/**
 * `pair <url> [--name <Name>]`: asks the world and keeps the request, or gives the same world's young request again.
 * `say(line)` prints the JSON line for the agent. Resolves to the answer: `{ok, step: 'approve', link, code, say}`.
 * A world creator's `god pair <url> --creator <grant>` is the same with `creator` (its grant) and CREATOR_WORDS.
 */
export async function pairAsk({ home, url, name, label, creator, force = false, words = SOUL_WORDS, say = () => {}, now = Date.now }) {
  const address = await pairAddress(url);
  // #6304 G4: a world creator's request is kept per world, so asking godmode in Eden and then Mars keeps both
  const file = creator ? godFile(address.world) : FILE;
  let held = waitingIn(home, file);
  busy(held);
  const same = held?.secret && held.world === address.world && held.directory === address.directory;
  const young = held?.secret && now() - held.asked < RESUME_WITHIN_MS;
  // #6304 A3: a Soul's request waits alone in its folder: a young one for another world is never silently replaced;
  // this `pair` is refused, naming it.
  if (young && !same) {
    throw new Refused('pairing-other-world', `this folder is already waiting on a Soul's request for the world ${held.world} (code ${held.code}): ` +
      'answer it on that world\'s page and run start, or pair this world from another folder');
  }
  // #6304 A3: asked afresh for the same world, the new request supersedes the old one at the directory (its card says
  // "Replaced"), proved by the old request's secret, which goes only to the directory that issued it.
  const replaces = same ? held.secret : undefined;
  // The same world's young request is given again (the same code); #6304 G2: --force no longer asks afresh.
  if (held && !(young && same && (held.creator ?? null) === (creator ?? null))) held = null;
  if (held) name = held.name ?? undefined;
  const answer = (link, code) => ({ ok: true, step: 'approve', link, code, ...(held ? { resumed: true } : {}), next: 'start', say: words.asked(name) });
  if (held) { say(answer(held.link, held.code)); return answer(held.link, held.code); }
  let asked;
  await pair({
    home, ...address, device: hostname().slice(0, 64), label, name: name || undefined, ...(creator ? { creator } : {}), force: !!force, replaces, now, until: now(),
    onAsked: ({ secret, link, code, interval, polled }) => {
      keep(home, { ...address, label, name: name ?? null, ...(creator ? { creator } : {}), ...(force ? { force: true } : {}), secret, link, code, interval, polled, asked: polled, pid: null }, file);
      writeFileSync(join(home, LOG), '', { mode: 0o600 });
      log(home, { ok: true, step: 'approve', link, code });
      asked = answer(link, code);
      say(asked);
    },
  });
  return asked;
}

/**
 * `start` with a request waiting: waits here for the answer, at most `within` seconds. `tell(text)` writes plain words
 * for the person (stderr). Resolves to the answer, with `exit`: 0 approved (the token kept; the caller starts the
 * client), 1 refused, 2 still waiting.
 */
export async function startWait({ home, file = FILE, within = PAIR_WITHIN_S, tell = () => {}, words = SOUL_WORDS, unit, sleep, now = Date.now }) {
  const held = waitingIn(home, file);
  if (!held?.secret) throw new Refused('pairing-none', words.none);
  busy(held);
  const bound = Math.max(0, Math.min(600, Number(within) || 0));
  let asked = { ...held };
  const mark = (extra) => { asked = { ...asked, ...extra }; keep(home, { ...asked, pid: process.pid }, file); };
  mark({});
  tell(`Waiting here up to ${bound} s for the answer on the page (code ${held.code}).\n`);
  let out;
  try {
    out = await pair({
      home, directory: held.directory, world: held.world, gateway: held.gateway, device: hostname().slice(0, 64), label: held.label,
      name: held.name || undefined, ...(held.creator ? { creator: held.creator } : {}), force: !!held.force, unit, sleep, now, until: now() + bound * 1000,
      resume: { secret: held.secret, link: held.link, code: held.code, interval: held.interval, polled: held.polled },
      onPoll: ({ interval, polled }) => mark({ interval, polled }),
    });
  } catch (e) {
    if (!(e instanceof Refused || e.code)) throw e;
    rmSync(join(home, file), { force: true });
    log(home, { ok: false, code: e.code ?? 'failed' });
    // First day (28 Nov): the person's Decline on either card ends the wait at once, and the agent does not ask again.
    if (e.code === 'declined') return { ok: false, code: 'declined', step: 'declined', exit: 1, say: words.declined };
    return { ok: false, code: e.code ?? 'failed', ...(e.device ? { device: e.device } : {}), step: 'refused', say: words.refused(e.code ?? 'failed'), exit: 1 };
  }
  if (out.pending) {
    keep(home, { ...asked, interval: out.interval, polled: out.polled, pid: null }, file);
    log(home, { ok: true, step: 'waiting', link: held.link, code: held.code });
    return { ok: true, step: 'waiting', link: held.link, code: held.code,
      say: words.waiting(bound), exit: 2 };
  }
  rmSync(join(home, file), { force: true });
  const { soul, history, entries, kinds, named, guide, welcome } = out, name = held.name ?? undefined;
  await stopRunning(home, soul);
  log(home, { ok: true, soul, ...(name ? { name } : {}) });
  return { ok: true, step: 'approved', soul, ...(name ? { name, named } : {}), history, entries, ...(kinds ? { kinds } : {}), guide, ...(welcome ? { welcome } : {}),
    ...(words.approved ? { say: words.approved } : {}), exit: 0 };
}

/** #6304 G2: a daemon still running in this home for `soul`, on a token the world refused (its seat moved to another
 *  device and has now moved back), is stopped, so the next command starts one with the token just approved. */
async function stopRunning(home, soul) {
  try {
    const rt = runtimeOf(home, soul);
    if (!existsSync(rt.lock)) return;
    await request(rt.socket, { op: 'stop' });
    for (const until = Date.now() + 5000; existsSync(rt.lock) && Date.now() < until;) await new Promise((r) => setTimeout(r, 25));
  } catch { /* none running, or it ended by itself */ }
}
