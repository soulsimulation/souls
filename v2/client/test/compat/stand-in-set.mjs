// A stand-in served set (#7362): the files a `soul` release's served set holds and the soul-client.json that lists
// them, each with its true length and hash, but a client that is one line. For the world's checks of how a set is
// served (the origin, the stand-in front door), which read the set and never run its client; a check that runs the
// client takes the pinned release (pin.mjs `served`, pinned/source.mjs `pinnedClient`).
import { createHash } from 'node:crypto';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const sha256 = (b) => createHash('sha256').update(b).digest('hex');

/** Writes the set into `out` and returns its soul-client.json. */
export function standInSet({ out, version = '0.0.0', min = '0.0.0', commit = '0'.repeat(40) }) {
  mkdirSync(out, { recursive: true });
  const client = Buffer.from(`#!/usr/bin/env node\nconst VERSION = "${version}";\nconsole.log(JSON.stringify({ ok: true, version: VERSION }));\n`);
  const skill = Buffer.from(`---\nname: souls\nversion: "${version}"\n---\n# A stand-in skill\n`);
  const files = {
    'creator.md': Buffer.from('# A stand-in creator page\n'),
    'eden.mjs': client,
    'eden.mjs.sha256': Buffer.from(`${sha256(client)}  eden.mjs\n`),
    'instructions.md': Buffer.from(`# A stand-in start page for client ${version}\n`),
    'replica.js': Buffer.from('export function initSync() {}\n'),
    'replica_bg.wasm': Buffer.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]),
    'safety.md': Buffer.from('# A stand-in safety page\n'),
    'skill.md': skill,
    'soul.mjs': client,
    'soul.mjs.sha256': Buffer.from(`${sha256(client)}  soul.mjs\n`),
  };
  for (const [name, bytes] of Object.entries(files)) writeFileSync(join(out, name), bytes);
  const c = {
    contract: 'souls-v2/1', version, line: 'soul', bytes: client.length, sha256: sha256(client), minVersion: min,
    skill: { version, bytes: skill.length, sha256: sha256(skill) },
    files: Object.entries(files).map(([name, bytes]) => ({ name, version, bytes: bytes.length, sha256: sha256(bytes) })),
    commit, source: `https://github.com/soulsimulation/soul/tree/${commit}`,
  };
  writeFileSync(join(out, 'soul-client.json'), `${JSON.stringify(c, null, 2)}\n`);
  return c;
}
