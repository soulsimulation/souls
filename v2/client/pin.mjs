#!/usr/bin/env node
// The client this repository serves is a `soul` release, named by version and hash in one file, `release.json` beside
// this one (K36b #6094; docs/design/soul-repository.md, section 4): `{version, sha256, bytes, kit: {version, protocol},
// minVersion, supported: [{version, sha256, bytes}]}`. `sha256` and `bytes` are those of the release's file,
// `soul-client-<version>.tar` (the served set). The world owns the window (#6398): the pinned release is the client it
// recommends, `supported` the one before it, and `minVersion`, the oldest client it accepts, that one's version. Each
// release in the window is fetched by its hash and tested (`check`, ci.yml `pickup`). An optional `hold: "<reason>"`
// is read by #6399. The served set carries a copy of the pin as `release.json`, with `world: {release, protocol, kit}`;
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
//
// A release comes from soulsimulation/soul's GitHub release `v<version>` (`gh release download`, so GH_TOKEN or gh's
// sign-in when that repository is not public), cached by hash in .local/soul-releases/. SOUL_RELEASE_FROM=<file or
// http(s) address> takes the pinned release from there instead (a local build of soul's release workflow); its hash
// must still be the pin's. Nothing here builds the client from this tree.

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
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

const download = (r, to) => {
  const g = spawnSync('gh', ['release', 'download', `v${r.version}`, '--repo', REPOSITORY, '--pattern', `soul-client-${r.version}.tar`, '--output', to, '--clobber'], { encoding: 'utf8' });
  if (g.error || g.status !== 0) refuse('pin.unreachable', `gh release download v${r.version} --repo ${REPOSITORY}: ${(g.error?.message ?? g.stderr).trim()}`);
};

/**
 * The release file `r` names, as a path in `cache` (by its hash), fetched once: from `from` (a file or an http(s)
 * address) when given, else from the `soul` release. Bytes that are not the pin's are refused and never cached.
 */
export async function fetchRelease(r, { cache = CACHE, from, get = fetch, fetchFile = download } = {}) {
  const file = join(cache, `soul-client-${r.version}-${r.sha256}.tar`);
  if (existsSync(file) && sha(readFileSync(file)) === r.sha256) return file;
  mkdirSync(cache, { recursive: true });
  const part = `${file}.part`;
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
    rmSync(part, { force: true });
    refuse('pin.hash-mismatch', `soul-client-${r.version}.tar is ${b.length} bytes hashing to ${hash}; the pin names ${r.bytes} bytes, ${r.sha256}`);
  }
  renameSync(part, file);
  return file;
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
export function pinTo(version, { file = PIN, read = (v) => {
  const g = spawnSync('gh', ['release', 'download', `v${v}`, '--repo', REPOSITORY, '--pattern', 'release.json', '--output', '-'], { encoding: 'utf8' });
  if (g.error || g.status !== 0) refuse('pin.unreachable', `gh release download v${v} --repo ${REPOSITORY}: ${(g.error?.message ?? g.stderr).trim()}`);
  return JSON.parse(g.stdout);
} } = {}) {
  const was = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : {}, r = read(version);
  const moved = X_Y_Z.test(was.version ?? '') && was.version !== version;
  const window = moved ? { minVersion: was.version, supported: [release(was, 'the pin before')] }
    : { minVersion: was.minVersion ?? version, supported: was.supported ?? [] };
  const next = { ...release(r, `release v${version}`), kit: { version: r.kit?.version, protocol: r.kit?.protocol }, ...window };
  if (next.version !== version) refuse('pin.bad', `release v${version}'s release.json names ${next.version}`);
  writeFileSync(file, JSON.stringify(next, null, 2) + '\n');
  return readPin(file);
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
    else refuse('pin.usage', 'node v2/client/pin.mjs fetch | served --out <dir> [--release <n>] | check | pin <x.y.z>');
    console.log(JSON.stringify(out));
  } catch (e) {
    console.log(JSON.stringify({ ok: false, code: e.code ?? 'pin.failed', message: e.message }));
    process.exitCode = 1;
  }
}
