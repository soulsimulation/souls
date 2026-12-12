#!/usr/bin/env node
// Answers the served client's addresses from a served set (a `soul` release, pin.mjs `served`; Engine v2 R17,
// #2818), under any world's address: `<world>/<name>` for each name the set's soul-client.json lists in `files` (#6341; `soul.mjs` and
// `eden.mjs` are the same bytes, K37 #6088), `<world>/llms.txt` as its instructions.md, and
// `<world>/v1/config` as `{soulClient, world}` (#6398: the pin's copy beside the set, release.json, lays its minVersion
// and supported over soulClient and names the world: {release, protocol, kit}; a set without it gives soulClient
// alone). Plain 200s with no redirect and no sign-in (docs/architecture/api.md,
// "Soul client upgrade", frozen). Whatever answers a world's address mounts `answer` (R18 #2821); on a machine the
// release puts the folder at /usr/local/lib/souls/client (v2/tools/ops/release/release.sh `move`).
//
//   node v2/client/served/serve.mjs <served dir> [--port <n>] [--upstream <origin>]
//     a local stand-in: anything else is passed to --upstream (a directory, say), else 404. Prints `listening <url>`.

import { readFileSync, realpathSync } from 'node:fs';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

// A served file's type, by its ending (#6341: the names themselves are the release's, in its soul-client.json).
const TYPE_BY_ENDING = { mjs: 'text/javascript; charset=utf-8', js: 'text/javascript; charset=utf-8', md: 'text/markdown; charset=utf-8',
  wasm: 'application/wasm', sha256: 'text/plain; charset=utf-8' };
const typeOf = (name) => TYPE_BY_ENDING[/\.([a-z0-9]+)$/.exec(name)?.[1]] ?? 'application/octet-stream';
// A served name is one plain file name: no slash, no dot segment.
const PLAIN_NAME = /^[A-Za-z0-9_-][A-Za-z0-9_.-]*$/;
/** K37 (#6088): the client's name and its first one are the same bytes; a release that has only one answers for both. */
const OTHER = { 'soul.mjs': 'eden.mjs', 'eden.mjs': 'soul.mjs' };

/** The names `dir`'s soul-client.json lists in `files` (plain file names only); none when it cannot be read. */
export function servedNames(dir) {
  try {
    const c = JSON.parse(readFileSync(join(dir, 'soul-client.json'), 'utf8'));
    return new Set((Array.isArray(c?.files) ? c.files : []).map((f) => f?.name).filter((n) => typeof n === 'string' && PLAIN_NAME.test(n)));
  } catch { return new Set(); }
}

/** Whether `name` is served: listed, or (K37) the other name of a listed client or check line. */
const served = (names, name) => {
  if (names.has(name)) return true;
  const [client, check] = name.split(/(?=\.sha256$)/), other = OTHER[client];
  return !!other && names.has(`${other}${check ?? ''}`);
};

/**
 * `/v1/config`'s body for the set in `dir`: its soul-client.json as `soulClient`, with the world's window over it and
 * the world beside it when the set carries the pin's copy (release.json, pin.mjs `served`).
 */
export function config(dir) {
  const soulClient = JSON.parse(readFileSync(join(dir, 'soul-client.json'), 'utf8'));
  let pin;
  try { pin = JSON.parse(readFileSync(join(dir, 'release.json'), 'utf8')); } catch { return { soulClient }; }
  const window = {
    ...(typeof pin?.minVersion === 'string' ? { minVersion: pin.minVersion } : {}),
    ...(Array.isArray(pin?.supported) ? { supported: pin.supported.map((r) => r?.version).filter((v) => typeof v === 'string') } : {}),
  };
  const w = pin?.world;
  return { soulClient: { ...soulClient, ...window }, ...(w && typeof w === 'object' ? { world: { release: w.release ?? null, protocol: w.protocol ?? null, kit: w.kit ?? null } } : {}) };
}

/** The answer for `path` (no query), or null when it is not one of the served addresses. */
export function answer(dir, path) {
  path = path.replace(/\/llms\.txt$/, '/instructions.md'); // The world's short agent guide is the current instructions.
  const isConfig = /\/v1\/config$/.test(path), name = /\/([^/]+)$/.exec(path)?.[1];
  if (!isConfig && !(name && PLAIN_NAME.test(name) && served(servedNames(dir), name))) return null;
  try {
    if (isConfig) return { status: 200, type: 'application/json', body: Buffer.from(JSON.stringify(config(dir))) };
    return { status: 200, type: typeOf(name), body: fileOf(dir, name) };
  } catch {
    return null;
  }
}

/** A served file's bytes; the client, or its check line, under the other name when the release has only that one. */
function fileOf(dir, name) {
  try { return readFileSync(join(dir, name)); } catch (e) {
    const [client, check] = name.split(/(?=\.sha256$)/), other = OTHER[client];
    if (e.code !== 'ENOENT' || !other) throw e;
    const bytes = readFileSync(join(dir, `${other}${check ?? ''}`));
    // A check line names the file it checks: `<hex>  <name>`, so `shasum -c` checks the file fetched under this name.
    return check ? Buffer.from(bytes.toString('utf8').replace(new RegExp(` ${other.replace('.', '\\.')}$`, 'm'), ` ${client}`)) : bytes;
  }
}

// tools/lib/is-main.mjs, inlined: this file is bundled or copied alone. A start through a symlink still runs main.
const startedAsScript = () => { try { return !!process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url)); } catch { return false; } };
if (startedAsScript()) {
  const args = process.argv.slice(2), dir = args[0];
  const opt = (n) => { const k = args.indexOf(n); return k >= 0 ? args[k + 1] : undefined; };
  const upstream = opt('--upstream');
  const server = createServer(async (req, res) => {
    const url = new URL(req.url, 'http://x');
    const a = req.method === 'GET' || req.method === 'HEAD' ? answer(dir, url.pathname) : null;
    if (a) {
      res.writeHead(a.status, { 'content-type': a.type, 'content-length': a.body.length, 'cache-control': 'no-cache' });
      return res.end(req.method === 'HEAD' ? undefined : a.body);
    }
    if (!upstream) { res.writeHead(404); return res.end(); }
    const chunks = [];
    for await (const c of req) chunks.push(c);
    const r = await fetch(new URL(req.url, upstream), { method: req.method, headers: { 'content-type': req.headers['content-type'] ?? 'text/plain' }, body: chunks.length ? Buffer.concat(chunks) : undefined, redirect: 'manual' });
    res.writeHead(r.status, { 'content-type': r.headers.get('content-type') ?? 'text/plain' });
    res.end(Buffer.from(await r.arrayBuffer()));
  });
  server.listen(Number(opt('--port') ?? 0), '127.0.0.1', () => console.log(`listening http://127.0.0.1:${server.address().port}`));
}
