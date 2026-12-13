#!/usr/bin/env node
// The client this repository serves is a `soul` release, named by version and hash in one file, `release.json` beside
// this one (K36b #6094; docs/design/soul-repository.md, section 4): `{version, sha256, bytes, kit: {version, protocol},
// minVersion, supported: [{version, sha256, bytes}]}`. `sha256` and `bytes` are those of the release's file,
// `soul-client-<version>.tar` (the served set). The world owns the window (#6398): the pinned release is the client it
// recommends, `supported` the one before it, and `minVersion`, the oldest client it accepts, that one's version. Each
// release in the window is fetched by its hash and tested (`check`, ci.yml `pickup`). An optional `hold: "<reason>"`
// is read by `stale --release`. The served set carries a copy of the pin as `release.json`, with `world: {release, protocol, kit}`;
// a world's /v1/config lays its minVersion and supported over `soulClient` and adds `world` (serve.mjs, cutover.mjs).
//
//   node v2/client/pin.mjs fetch                  the pinned release's file, by hash, into the cache; prints its path
//   node v2/client/pin.mjs served --out <dir> [--release <n>]
//                                                 the served set the pin names, into <dir>, with the pin's copy naming
//                                                 Souls release <n> (release.sh bundle)
//   node v2/client/pin.mjs check                  the pick-up check: the pinned release and each supported one fetched
//                                                 and verified by hash, unpacked and checked file by file, and the
//                                                 kit's protocol the world's
//   node v2/client/pin.mjs pin <x.y.z>            writes release.json for that release, from its release.json (its
//                                                 hash, length and kit); the release pinned before becomes supported[0]
//                                                 and minVersion
//   node v2/client/pin.mjs stale [--site <url>] [--pin <file>] [--release]
//                                                 three comparisons as JSON (#6559): the pin against soul's newest
//                                                 release; what <url>'s /w/eden/v1/config serves against the pin; soul's
//                                                 kit pin against the newest kit here. --release prints the release's
//                                                 line instead: a real run (DRY_RUN=false) stops, exit 1, when the pin
//                                                 is behind and holds no reason; a dry run prints and goes on
//
// A release comes from soulsimulation/soul's GitHub release `v<version>` (`gh release download`, so GH_TOKEN or gh's
// sign-in when that repository is not public), cached by hash in .local/soul-releases/. SOUL_RELEASE_FROM=<file or
// http(s) address> takes the pinned release from there instead (a local build of soul's release workflow); its hash
// must still be the pin's. Nothing here builds the client from this tree.

import { spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from '../../tools/lib/is-main.mjs';
import { switchRelease, SwitchRefused } from './served/switch.mjs';

const here = dirname(fileURLToPath(import.meta.url));
export const PIN = join(here, 'release.json');
export const REPOSITORY = 'soulsimulation/soul';
export const CACHE = resolve(here, '../../.local/soul-releases');
const INTENTS = resolve(here, '../crates/replica/src/intents.rs');
const X_Y_Z = /^\d+\.\d+\.\d+$/, HEX = /^[0-9a-f]{64}$/;
const sha = (b) => createHash('sha256').update(b).digest('hex');
const refuse = (code, message) => { throw new SwitchRefused(code, message); };

/** One release named by the pin: version, the file's sha256 and its length. */
function release(r, where) {
  if (!X_Y_Z.test(r?.version ?? '') || !HEX.test(r?.sha256 ?? '') || !Number.isInteger(r?.bytes) || r.bytes <= 0) {
    refuse('pin.bad', `${where} needs {"version": "x.y.z", "sha256": "<64 hex>", "bytes": <n>}`);
  }
  return { version: r.version, sha256: r.sha256, bytes: r.bytes };
}

/** The pin, checked: its release, its kit, minVersion and the supported releases. */
export function readPin(file = PIN) {
  let p;
  try { p = JSON.parse(readFileSync(file, 'utf8')); } catch (e) { refuse('pin.bad', `${file}: ${e.message}`); }
  const pinned = release(p, 'the pin');
  if (!/^\d+\.\d+$/.test(p.kit?.version ?? '') || !Number.isInteger(p.kit?.protocol)) refuse('pin.bad', 'the pin needs kit: {"version": "<protocol>.<n>", "protocol": <n>}');
  if (!X_Y_Z.test(p.minVersion ?? '')) refuse('pin.bad', 'the pin needs minVersion: "x.y.z"');
  if (!Array.isArray(p.supported)) refuse('pin.bad', 'the pin needs supported: [] (earlier releases kept in the compatibility tests)');
  if (p.hold !== undefined && (typeof p.hold !== 'string' || !p.hold.trim())) refuse('pin.bad', 'a pin\'s hold is "<reason>"');
  return { ...pinned, kit: { version: p.kit.version, protocol: p.kit.protocol }, minVersion: p.minVersion, supported: p.supported.map((r, i) => release(r, `supported[${i}]`)),
    ...(p.hold !== undefined ? { hold: p.hold } : {}) };
}

/** The wire protocol this checkout's worlds speak (`PROTOCOL` in v2/crates/replica/src/intents.rs). */
export function worldProtocol(file = INTENTS) {
  const m = /^pub const PROTOCOL: u64 = (\d+);$/m.exec(readFileSync(file, 'utf8'));
  if (!m) throw new Error(`no PROTOCOL in ${file}`);
  return Number(m[1]);
}

/** A world serves a client only when its kit's first number is the world's protocol (section 3, rule 2). */
export function checkProtocol(pin, protocol = worldProtocol()) {
  if (pin.kit.protocol !== protocol || Number(pin.kit.version.split('.')[0]) !== protocol) {
    refuse('pin.protocol', `the pin's kit ${pin.kit.version} speaks protocol ${pin.kit.protocol}; this repository's worlds speak ${protocol}`);
  }
}

/** How long one `gh release download` may take, and how many tries a fetch gets, before it is refused. */
export const DOWNLOAD_TIMEOUT_MS = 120_000, DOWNLOAD_TRIES = 2;

/**
 * The release file from the `soul` release, by `gh` (GH_TOKEN, when set, authenticates it; without one the anonymous
 * rate limit applies). Each try is bounded by `timeout` ms; a failed or timed-out try is tried once more, then refused
 * `pin.unreachable` with the last try's reason, never left hanging.
 */
export const download = (r, to, { run = spawnSync, timeout = DOWNLOAD_TIMEOUT_MS, tries = DOWNLOAD_TRIES } = {}) => {
  const args = ['release', 'download', `v${r.version}`, '--repo', REPOSITORY, '--pattern', `soul-client-${r.version}.tar`, '--output', to, '--clobber'];
  let why = '';
  for (let i = 1; i <= tries; i++) {
    const g = run('gh', args, { encoding: 'utf8', timeout, killSignal: 'SIGKILL' });
    if (!g.error && g.status === 0) return;
    why = g.error?.code === 'ETIMEDOUT' ? `no answer in ${timeout / 1000} s` : (g.error?.message ?? g.stderr ?? '').trim();
  }
  refuse('pin.unreachable', `gh release download v${r.version} --repo ${REPOSITORY} (${tries} tries${process.env.GH_TOKEN ? '' : ', no GH_TOKEN'}): ${why}`);
};

/**
 * The release file `r` names, as a path in `cache` (by its hash), fetched once: from `from` (a file or an http(s)
 * address) when given, else from the `soul` release. Bytes that are not the pin's are refused and never cached.
 */
export async function fetchRelease(r, { cache = CACHE, from, get = fetch, fetchFile = download } = {}) {
  const file = join(cache, `soul-client-${r.version}-${r.sha256}.tar`);
  if (existsSync(file) && sha(readFileSync(file)) === r.sha256) return file;
  mkdirSync(cache, { recursive: true });
  // each fetch writes its own part file and renames it into place (#7072): two processes fetching into one cache at
  // once (the first-day walk's two stacks) never write over each other's bytes, and the cached file is always whole
  const part = `${file}.${process.pid}-${randomBytes(4).toString('hex')}.part`;
  try {
    if (from && /^https?:\/\//.test(from)) {
      const res = await get(from, { signal: AbortSignal.timeout(120_000) }).catch((e) => refuse('pin.unreachable', `${from}: ${e.message}`));
      if (!res.ok) refuse('pin.unreachable', `${from} answered ${res.status}`);
      writeFileSync(part, Buffer.from(await res.arrayBuffer()));
    } else if (from) {
      if (!existsSync(from)) refuse('pin.unreachable', `${from}: no such file`);
      writeFileSync(part, readFileSync(from));
    } else {
      fetchFile(r, part);
    }
    const b = readFileSync(part), hash = sha(b);
    if (hash !== r.sha256 || b.length !== r.bytes) {
      refuse('pin.hash-mismatch', `soul-client-${r.version}.tar is ${b.length} bytes hashing to ${hash}; the pin names ${r.bytes} bytes, ${r.sha256}`);
    }
    renameSync(part, file);
    return file;
  } finally { rmSync(part, { force: true }); }
}

/** The served set's copy of the pin: the pin, and the world serving it (`release`, the Souls release, or null). */
export const SERVED_PIN = 'release.json';
export const servedPin = (pin, { release = null, protocol }) => ({ ...pin, world: { release, protocol, kit: pin.kit.version } });

/**
 * The served set the pin names, into `out` (replaced): fetched by hash, its kit's protocol the world's, unpacked and
 * checked by K43's switch (served/switch.mjs), the pin's minVersion written into its soul-client.json, and a copy of
 * the pin beside it (SERVED_PIN) naming Souls release `release`. Gives that soul-client.json.
 */
export async function served({ out, pin = readPin(), protocol = worldProtocol(), release = null, ...opts }) {
  checkProtocol(pin, protocol);
  const file = await fetchRelease(pin, opts);
  rmSync(out, { recursive: true, force: true });
  rmSync(`${out}.previous`, { recursive: true, force: true });
  await switchRelease({ served: out, pin, from: file });
  const manifest = join(out, 'soul-client.json'), c = JSON.parse(readFileSync(manifest, 'utf8'));
  if (c.minVersion !== pin.minVersion) writeFileSync(manifest, JSON.stringify({ ...c, minVersion: pin.minVersion }, null, 2) + '\n');
  writeFileSync(join(out, SERVED_PIN), JSON.stringify(servedPin(pin, { release, protocol }), null, 2) + '\n');
  return { ...c, minVersion: pin.minVersion };
}

/** The pick-up check: every release the pin names fetched by hash, unpacked and checked; the kit's protocol the world's. */
export async function check({ pin = readPin(), scratch = join(CACHE, 'check'), ...opts } = {}) {
  checkProtocol(pin, opts.protocol ?? worldProtocol());
  mkdirSync(scratch, { recursive: true });
  const dir = mkdtempSync(join(scratch, 'pick-up-')), out = [];
  try {
    for (const [i, r] of [pin, ...pin.supported].entries()) {
      const c = await served({ ...opts, out: join(dir, r.version), pin: { ...pin, ...r }, from: i === 0 ? opts.from : undefined });
      out.push({ version: c.version, sha256: r.sha256, clientSha256: c.sha256, minVersion: c.minVersion, files: c.files.length, ...(i ? { supported: true } : {}) });
    }
  } finally { rmSync(dir, { recursive: true, force: true }); }
  return { ok: true, kit: pin.kit, protocol: worldProtocol(), releases: out };
}

/**
 * release.json for release `version` from its own release.json (hash, length, kit). The window moves with it: the
 * release pinned before becomes supported[0] and minVersion (the recommended client and the one before it). Pinning
 * the pinned version again keeps the window; a first pin's window is that release alone. A hold is not carried over.
 */
export function pinTo(version, { file = PIN, read = readReleaseJson } = {}) {
  const was = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : {}, r = read(version);
  const moved = X_Y_Z.test(was.version ?? '') && was.version !== version;
  const window = moved ? { minVersion: was.version, supported: [release(was, 'the pin before')] }
    : { minVersion: was.minVersion ?? version, supported: was.supported ?? [] };
  const next = { ...release(r, `release v${version}`), kit: { version: r.kit?.version, protocol: r.kit?.protocol }, ...window };
  if (next.version !== version) refuse('pin.bad', `release v${version}'s release.json names ${next.version}`);
  writeFileSync(file, JSON.stringify(next, null, 2) + '\n');
  return readPin(file);
}

/** A release's own release.json (version, hash, length, kit), from its `soul` GitHub release. */
const readReleaseJson = (v) => {
  const g = spawnSync('gh', ['release', 'download', `v${v}`, '--repo', REPOSITORY, '--pattern', 'release.json', '--output', '-'], { encoding: 'utf8' });
  if (g.error || g.status !== 0) refuse('pin.unreachable', `gh release download v${v} --repo ${REPOSITORY}: ${(g.error?.message ?? g.stderr).trim()}`);
  return JSON.parse(g.stdout);
};

/**
 * The release before the pinned one: soul's newest published release (neither draft nor prerelease) older than
 * `pin.version`, named by its own release.json (version, sha256, bytes), so `fetchRelease` fetches it and checks it by
 * hash as it does the pin's. For a test that needs an earlier real release whatever the pin's `supported` holds (K43's
 * switch). Refused `pin.unreachable` when soul has none.
 */
export function previousRelease(pin = readPin(), { ask = ghLines, read = readReleaseJson } = {}) {
  const older = (ask(`repos/${REPOSITORY}/releases`, '.[] | select((.draft or .prerelease) | not) | .tag_name'))
    .map((t) => /^v(\d+\.\d+\.\d+)$/.exec(t)?.[1]).filter((v) => v && cmp(v, pin.version) < 0);
  const v = newest(older);
  if (!v) refuse('pin.unreachable', `${REPOSITORY} has no release before ${pin.version}`);
  const r = release(read(v), `release v${v}`);
  if (r.version !== v) refuse('pin.bad', `release v${v}'s release.json names ${r.version}`);
  return r;
}

export const SOULS = 'soulsimulation/soulsimulation';
export const SITE_CONFIG = '/w/eden/v1/config';
const cmp = (a, b) => {
  const x = a.split('.').map(Number), y = b.split('.').map(Number);
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return Math.sign((x[i] ?? 0) - (y[i] ?? 0));
  return 0;
};
const newest = (vs) => vs.reduce((m, v) => (m === null || cmp(v, m) > 0 ? v : m), null);
/** `have` against `want`: equal, behind or ahead. */
const order = (have, want) => ['behind', 'equal', 'ahead'][cmp(have, want) + 1];

/** `gh api <path> --paginate --jq <jq>`, as its lines. */
function ghLines(path, jq) {
  const g = spawnSync('gh', ['api', path, '--paginate', '--jq', jq], { encoding: 'utf8' });
  if (g.error || g.status !== 0) throw new Error(`gh api ${path}: ${(g.error?.message ?? g.stderr).trim()}`);
  return g.stdout.split('\n').map((l) => l.trim()).filter(Boolean);
}

/**
 * The three comparisons (#6559), each `{state: equal|behind|ahead|unknown, …}`, with one line each in `lines`:
 * `client`, the pin against soul's newest release (neither draft nor prerelease); `site`, only when `site` is given,
 * the version its /w/eden/v1/config serves against the pin; `kit`, soul's kit pin (kit.pin.json on its main) against
 * the newest kit-<p>.<n> tag here. `equal` is true when every one asked is equal. `ask` is `gh api` (fixture answers
 * in tests), `get` is fetch. A comparison that cannot be made is `unknown`, with why.
 */
export async function stale({ pin = readPin(), site, ask = ghLines, get = fetch } = {}) {
  const one = async (f) => { try { return await f(); } catch (e) { return { state: 'unknown', message: e.message }; } };
  const client = await one(() => {
    const v = newest(ask(`repos/${REPOSITORY}/releases`, '.[] | select((.draft or .prerelease) | not) | .tag_name')
      .map((t) => /^v(\d+\.\d+\.\d+)$/.exec(t)?.[1]).filter(Boolean));
    if (!v) throw new Error(`${REPOSITORY} has no release`);
    return { state: order(pin.version, v), pin: pin.version, newest: v };
  });
  const served = site === undefined ? undefined : await one(async () => {
    const url = new URL(SITE_CONFIG, site).href;
    const res = await get(url, { signal: AbortSignal.timeout(30_000) });
    if (!res.ok) throw new Error(`${url} answered ${res.status}`);
    const v = (await res.json())?.soulClient?.version;
    if (!X_Y_Z.test(v ?? '')) throw new Error(`${url} names no soulClient.version`);
    return { state: order(v, pin.version), site: url, serves: v, pin: pin.version };
  });
  const kit = await one(() => {
    const v = newest(ask(`repos/${SOULS}/git/matching-refs/tags/kit-`, '.[].ref').map((r) => /kit-(\d+\.\d+)$/.exec(r)?.[1]).filter(Boolean));
    if (!v) throw new Error(`${SOULS} has no kit`);
    const k = JSON.parse(Buffer.from(ask(`repos/${REPOSITORY}/contents/kit.pin.json`, '.content').join(''), 'base64').toString('utf8')).version;
    if (!/^\d+\.\d+$/.test(k ?? '')) throw new Error(`${REPOSITORY}'s kit.pin.json names no version`);
    return { state: order(k, v), pin: k, newest: v };
  });
  const why = (c) => (c.state === 'unknown' ? `not compared: ${c.message}` : c.state);
  const lines = [
    `client: the pin is ${client.pin ?? pin.version}, soul's newest release ${client.newest ?? '?'} (${why(client)})`,
    ...(served ? [`site: ${served.site ?? site} serves ${served.serves ?? '?'}, the pin is ${pin.version} (${why(served)})`] : []),
    `kit: soul's kit pin is ${kit.pin ?? '?'}, the newest kit ${kit.newest ?? '?'} (${why(kit)})`,
  ];
  const all = [client, served, kit].filter(Boolean);
  return { ok: true, equal: all.every((c) => c.state === 'equal'), client, ...(served ? { site: served } : {}), kit,
    ...(pin.hold !== undefined ? { hold: pin.hold } : {}), lines };
}

/**
 * The release's line (release-v2.yml preflight): when soul has a newer release than the pin and the pin holds no
 * reason, a real run stops (`stop`) with one line naming both versions and the command that moves the pin; a dry run
 * prints that line and goes on. The other comparisons follow as information.
 */
export function releaseVerdict(s, { dryRun = true } = {}) {
  const c = s.client, rest = s.lines.slice(1);
  if (c.state === 'unknown') return { stop: false, warn: true, lines: [`The client pin was not compared with soul's releases: ${c.message}`, ...rest] };
  if (c.state !== 'behind') return { stop: false, lines: s.lines };
  const behind = `the client pin ${c.pin} is behind soul's newest release ${c.newest}`;
  const fix = `move it with \`node v2/client/pin.mjs pin ${c.newest}\`, or give v2/client/release.json a "hold": "<reason>"`;
  if (s.hold !== undefined) return { stop: false, lines: [`Held: ${behind}; the pin's hold: ${s.hold}`, ...rest] };
  return dryRun
    ? { stop: false, lines: [`A real run would stop here: ${behind}: ${fix}.`, ...rest] }
    : { stop: true, lines: [`Stopped: ${behind}: ${fix}.`, ...rest] };
}

if (isMain(import.meta.url)) {
  const [cmd, ...args] = process.argv.slice(2);
  const opt = (n) => { const k = args.indexOf(n); return k >= 0 ? args[k + 1] : undefined; };
  const from = process.env.SOUL_RELEASE_FROM || undefined;
  try {
    let out;
    if (cmd === 'fetch') out = { ok: true, file: await fetchRelease(readPin(), { from }) };
    else if (cmd === 'served' && opt('--out')) {
      const rel = opt('--release') ?? null;
      if (rel !== null && !/^\d+\.\d+(\.\d+)?$/.test(rel)) refuse('pin.usage', `--release is a Souls release such as 0.158, not ${JSON.stringify(rel)}`);
      const c = await served({ out: resolve(opt('--out')), from, release: rel });
      for (const f of c.files) console.error(`served: ${f.name.padEnd(16)} ${f.version}  ${f.bytes} bytes  ${f.sha256}`);
      out = { ok: true, version: c.version, clientSha256: c.sha256, minVersion: c.minVersion };
    } else if (cmd === 'check') out = await check({ from });
    else if (cmd === 'pin' && X_Y_Z.test(args[0] ?? '')) out = { ok: true, pin: pinTo(args[0]) };
    else if (cmd === 'stale') {
      const s = await stale({ pin: readPin(opt('--pin') ? resolve(opt('--pin')) : PIN), site: opt('--site') });
      if (!args.includes('--release')) out = s;
      else {
        const v = releaseVerdict(s, { dryRun: process.env.DRY_RUN !== 'false' });
        for (const line of v.lines) console.log(line);
        if (v.stop) console.log(`::error title=Client pin behind::${v.lines[0]}`);
        else if (v.warn) console.log(`::warning title=Client pin not compared::${v.lines[0]}`);
        if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, v.lines.join('\n\n') + '\n\n');
        process.exitCode = v.stop ? 1 : 0;
      }
    }
    else refuse('pin.usage', 'node v2/client/pin.mjs fetch | served --out <dir> [--release <n>] | check | pin <x.y.z> | stale [--site <url>] [--pin <file>] [--release]');
    if (out) console.log(JSON.stringify(out));
  } catch (e) {
    console.log(JSON.stringify({ ok: false, code: e.code ?? 'pin.failed', message: e.message }));
    process.exitCode = 1;
  }
}
