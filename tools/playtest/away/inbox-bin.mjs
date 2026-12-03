// Candidate-only runtime transport. Native artifacts and their manifest stay
// unchanged; the fixture owns the opt-in wrapper and private inbox directory.
import { createHash } from 'node:crypto';
import { chmodSync, existsSync, lstatSync, mkdirSync, readFileSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { isAbsolute, join, relative, resolve, sep } from 'node:path';
import { outputFolder, ROOT } from './run.mjs';
const BASELINE = '2c4724fa623c66bab1fec3be06980fb4dfb80a7f';
const PROGRAMS = ['worldd', 'gatewayd', 'directoryd', 'testworld', 'assets-check', 'register-world'];
const sha = file => createHash('sha256').update(readFileSync(file)).digest('hex');

function safeOutput(out) {
  const base = join(ROOT, '.local'), rel = relative(base, out);
  if (!rel || rel.startsWith('..') || isAbsolute(rel) || rel.split(sep).some(part => ['public', 'served', 'web', 'native-web', 'product-web'].includes(part))) throw Error('Inbox output containment refused.');
  let path = base;
  for (const part of ['', ...rel.split(sep)]) {
    if (part) path = join(path, part);
    let stat;
    try { stat = lstatSync(path); } catch (error) { if (error.code !== 'ENOENT') throw error; }
    if (stat && (stat.isSymbolicLink() || !stat.isDirectory())) throw Error('Inbox output symlink or directory containment refused.');
  }
}

export function prepareInboxBin({ fixture, out, enabled = false }) {
  if (!enabled) return { bin: fixture.bin, keptInbox: { requested: false, status: 'disabled' } };
  if (fixture.revision === BASELINE) throw Error('The historical baseline cannot opt into kept inbox.');
  if (!/^[a-f0-9]{40}$/.test(fixture.revision ?? '') || !['darwin', 'linux'].includes(process.platform) || typeof process.execve !== 'function' || /\s/.test(process.execPath)) throw Error('Candidate inbox requires a pinned revision and supported native exec.');
  out = resolve(out); safeOutput(out);
  if (existsSync(join(out, 'fixture-ready.json')) || existsSync(join(out, 'runtime-bin')) || existsSync(join(out, 'private'))) throw Error('Inbox runtime requires a fresh fixture output.');
  const native = {};
  for (const name of PROGRAMS) {
    const file = join(fixture.bin, name);
    if (!/^[a-f0-9]{64}$/.test(fixture.hashes?.[name] ?? '') || sha(file) !== fixture.hashes[name]) throw Error('A pinned native artifact differs from the fixture.');
    native[name] = realpathSync(file);
  }
  outputFolder(out);
  const bin = join(out, 'runtime-bin'), privateDir = join(out, 'private'), inbox = join(privateDir, 'gateway-inbox');
  mkdirSync(bin, { mode: 0o700 }); mkdirSync(privateDir, { mode: 0o700 }); mkdirSync(inbox, { mode: 0o700 });
  for (const name of PROGRAMS.filter(name => name !== 'gatewayd')) symlinkSync(native[name], join(bin, name));
  const wrapper = join(bin, 'gatewayd'), journal = join(privateDir, 'gateway-launches.jsonl');
  const source = `#!${process.execPath}
import { createHash } from 'node:crypto';
import { appendFileSync, lstatSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
const native = ${JSON.stringify(native.gatewayd)}, expected = ${JSON.stringify(fixture.hashes.gatewayd)}, inbox = ${JSON.stringify(inbox)};
const args = process.argv.slice(2);
if (args.some(arg => arg === '--inbox-dir' || arg.startsWith('--inbox-dir='))) throw Error('Duplicate inbox option refused.');
for (const path of ${JSON.stringify([out, bin, privateDir, inbox])}) {
  if (lstatSync(path).isSymbolicLink() || realpathSync(path) !== path) throw Error('Inbox runtime containment changed.');
}
for (const path of ${JSON.stringify([privateDir, inbox])}) if ((statSync(path).mode & 0o077) !== 0) throw Error('Inbox directory is not private.');
const sha = file => createHash('sha256').update(readFileSync(file)).digest('hex');
if (lstatSync(native).isSymbolicLink() || !lstatSync(native).isFile() || realpathSync(native) !== native) throw Error('Pinned gateway containment changed.');
if (sha(native) !== expected) throw Error('Pinned gateway artifact changed.');
const journal = ${JSON.stringify(journal)};
let journalStat;
try { journalStat = lstatSync(journal); } catch (error) { if (error.code !== 'ENOENT') throw error; }
if (journalStat && (journalStat.isSymbolicLink() || !journalStat.isFile() || realpathSync(journal) !== journal || (journalStat.mode & 0o077) !== 0)) throw Error('Gateway launch journal containment changed.');
appendFileSync(journal, JSON.stringify({ at: Date.now(), requested: true, nativeGatewayHash: expected, wrapperHash: sha(fileURLToPath(import.meta.url)), addedOption: '--inbox-dir', argvCount: args.length }) + '\\n', { mode: 0o600 });
process.execve(native, [native, ...args, '--inbox-dir', inbox], process.env);
`;
  writeFileSync(wrapper, source, { mode: 0o700, flag: 'wx' }); chmodSync(wrapper, 0o700);
  return { bin, keptInbox: { requested: true, status: 'requested-not-behaviorally-proved', nativeGatewayHash: fixture.hashes.gatewayd,
    wrapperHash: sha(wrapper), store: 'private/gateway-inbox', launchJournal: 'private/gateway-launches.jsonl' } };
}
