#!/usr/bin/env node
// A machine starts serving a client release chosen by version and hash, with no restart and no Souls release (K43
// #6099; docs/design/soul-repository.md, section 4, step 2). Every world on a machine answers its client addresses from
// one folder (/usr/local/lib/souls/client), read on each request (serve.mjs), so replacing that folder is the switch:
//
//   1. The pin names the release by version and by the SHA-256 of its file (`soul-client-<x.y.z>.tar`, the served set).
//      A file whose bytes hash to anything else is refused before anything is touched.
//   2. The file is unpacked beside the folder, staged by its hash, and checked: soul-client.json gives the pin's
//      version, and every file it lists has the bytes and hash it states.
//   3. The folder becomes `<folder>.previous` (the one kept before is dropped) and the staged copy takes its place.
//   4. With --check, a world's /v1/config must give the new version and client hash; otherwise the earlier folder is
//      put back. Worlds, gateways, the page and the directory are not touched.
//
// A rollback is the earlier pin, switched again. A release already served is left as it is.
//
//   node v2/client/served/switch.mjs --served <folder> --pin <release.json> --from <file | http(s) address> [--check <world address>]
//     prints one JSON line, {ok: true, version, sha256, clientSha256, from, kept} or {ok: false, code, message}; a
//     refusal exits 1.

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, realpathSync, renameSync, rmSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const X_Y_Z = /^\d+\.\d+\.\d+$/, HEX = /^[0-9a-f]{64}$/, NAME = /^[a-z0-9_][a-z0-9_.-]*$/i;
const sha = (b) => createHash('sha256').update(b).digest('hex');
const readJson = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return null; } };

export class SwitchRefused extends Error {
  constructor(code, message) { super(message); this.code = code; }
}
const refuse = (code, message) => { throw new SwitchRefused(code, message); };

/** The release file's bytes, from a path or an http(s) address. */
async function bytesOf(from, get) {
  if (/^https?:\/\//.test(from)) {
    let r;
    try { r = await get(from); } catch (e) { refuse('switch.unreachable', `${from}: ${e.message}`); }
    if (!r.ok) refuse('switch.unreachable', `${from} answered ${r.status}`);
    return Buffer.from(await r.arrayBuffer());
  }
  try { return readFileSync(from); } catch (e) { return refuse('switch.unreachable', `${from}: ${e.code ?? e.message}`); }
}

/** soul-client.json of an unpacked release, once it names `version` and every file it lists matches. */
function checked(dir, version) {
  const c = readJson(join(dir, 'soul-client.json'));
  if (!c || !Array.isArray(c.files)) refuse('switch.not-a-release', 'the release holds no soul-client.json with its files');
  if (c.version !== version) refuse('switch.version-mismatch', `the release is ${c.version}; the pin names ${version}`);
  if (c.files.find((f) => f.name === 'eden.mjs')?.sha256 !== c.sha256) refuse('switch.file-mismatch', 'soul-client.json gives the client one hash and eden.mjs another');
  for (const f of c.files) {
    if (!NAME.test(f.name ?? '')) refuse('switch.not-a-release', `soul-client.json lists ${JSON.stringify(f.name)}`);
    let b;
    try { b = readFileSync(join(dir, f.name)); } catch { refuse('switch.file-mismatch', `${f.name} is listed but not in the release`); }
    if (b.length !== f.bytes || sha(b) !== f.sha256) refuse('switch.file-mismatch', `${f.name} is not the file soul-client.json describes`);
  }
  return c;
}

/** The world's `soulClient` from <world>/v1/config, or null. */
async function servedAt(world, get) {
  try {
    const r = await get(`${world.replace(/\/+$/, '')}/v1/config`, { redirect: 'manual' });
    return r.ok ? (await r.json()).soulClient ?? null : null;
  } catch { return null; }
}

/**
 * Serves the release `pin` names ({version, sha256 of the release file, bytes?}) from the folder `served`, taking the
 * file from `from`; with `check`, a world address that must then give it. Throws SwitchRefused, with the served
 * folder as it was, when the file, the release or the world's answer is not the one named.
 */
export async function switchRelease({ served, pin, from, check, get = fetch }) {
  served = resolve(served);
  if (!X_Y_Z.test(pin?.version ?? '') || !HEX.test(pin?.sha256 ?? '')) refuse('switch.bad-pin', 'the pin needs {"version": "x.y.z", "sha256": "<64 hex>"}');
  const file = await bytesOf(from, get), hash = sha(file);
  if (hash !== pin.sha256) refuse('switch.hash-mismatch', `${basename(from)} hashes to ${hash}, not the pin's ${pin.sha256}; nothing changed, the served client is as it was`);
  if (pin.bytes !== undefined && pin.bytes !== file.length) refuse('switch.hash-mismatch', `${basename(from)} is ${file.length} bytes, not the pin's ${pin.bytes}; nothing changed`);

  // Staged by its hash beside the folder, so the last step is a rename on one disk.
  const staged = join(dirname(served), `.${basename(served)}.${hash}`), previous = `${served}.previous`;
  rmSync(staged, { recursive: true, force: true });   // this command's own staging of the same release, left by a stop
  mkdirSync(staged, { recursive: true });
  let c;
  try {
    const t = spawnSync('tar', ['-xf', '-', '-C', staged], { input: file });
    if (t.status !== 0) refuse('switch.not-a-release', `the release does not unpack: ${String(t.stderr).trim()}`);
    c = checked(staged, pin.version);
  } catch (e) { rmSync(staged, { recursive: true, force: true }); throw e; }

  const was = readJson(join(served, 'soul-client.json')), before = was ? { version: was.version, sha256: was.sha256 } : null;
  const result = { ok: true, version: c.version, sha256: hash, clientSha256: c.sha256, from: before };
  if (was?.version === c.version && was?.sha256 === c.sha256) {
    rmSync(staged, { recursive: true, force: true });
    return { ...result, unchanged: true };
  }
  rmSync(previous, { recursive: true, force: true });
  const kept = existsSync(served);
  if (kept) renameSync(served, previous);
  renameSync(staged, served);

  if (check) {
    const seen = await servedAt(check, get);
    if (seen?.version !== c.version || seen?.sha256 !== c.sha256) {
      renameSync(served, staged);
      if (kept) renameSync(previous, served);
      rmSync(staged, { recursive: true, force: true });
      refuse('switch.not-served', `${check}/v1/config gives ${seen ? `${seen.version} (${String(seen.sha256).slice(0, 12)})` : 'no client'}, not ${c.version} (${c.sha256.slice(0, 12)}); the earlier client is served again`);
    }
  }
  return { ...result, kept: kept ? previous : null, ...(check ? { checked: check } : {}) };
}

// tools/lib/is-main.mjs, inlined, as in serve.mjs: this file runs where the client folder is, beside no checkout.
const startedAsScript = () => { try { return !!process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url)); } catch { return false; } };
if (startedAsScript()) {
  const args = process.argv.slice(2);
  const opt = (n) => { const k = args.indexOf(n); return k >= 0 ? args[k + 1] : undefined; };
  const [served, pinFile, from] = [opt('--served'), opt('--pin'), opt('--from')];
  let out;
  try {
    if (!served || !pinFile || !from) refuse('switch.usage', 'node switch.mjs --served <folder> --pin <release.json> --from <file | address> [--check <world address>]');
    const pin = readJson(pinFile) ?? refuse('switch.bad-pin', `${pinFile} is not JSON`);
    out = await switchRelease({ served, pin, from, check: opt('--check') });
  } catch (e) {
    out = { ok: false, code: e.code ?? 'switch.failed', message: e.message };
  }
  console.log(JSON.stringify(out));
  process.exitCode = out.ok ? 0 : 1;
}
