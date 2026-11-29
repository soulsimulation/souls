#!/usr/bin/env node
// The worlds running on the machine, before a release and after its post-check (memory M1, #5481): one world more
// after the post-check than before is one a check made and left running, about 1.9 GB held for ever, and fails the
// post-check by name. docs/release.md, "Post-checks".
//
// On the machine (as root, so the placement registry's names can be read), from a checkout or piped:
//   node running-worlds.mjs list > before.json          (or: <the machine's shell> 'node - list' < running-worlds.mjs)
// Anywhere:
//   node running-worlds.mjs compare before.json after.json
//     exit 0: no world more; exit 1: `release.extra-world: <name> (<unit instance>)` for each one more
//
// A world is a running `worldd@<instance>.service` (v2/tools/ops/units/worldd@.service); its name is the placement
// registry's (`/etc/souls/placement-data/authority.json`, `worlds[<name>].instance`), else the instance alone.
// `SOULS_SYSTEMCTL_SCOPE=user` lists the user manager's units instead (a rehearsal on a machine with no install).
import { execFileSync } from 'node:child_process';
import { readFileSync, realpathSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

export const AUTHORITY = '/etc/souls/placement-data/authority.json';

/** Unit instances from `systemctl list-units 'worldd@*' --plain --no-legend` output (one unit per line). */
export function parseUnits(text) {
  const out = [];
  for (const line of String(text).split('\n')) {
    const m = /^\s*worldd@([^\s.]+)\.service\s/.exec(line + ' ');
    if (m) out.push(m[1]);
  }
  return [...new Set(out)].sort();
}

/** instance → world name, from the placement registry (souls/world-authority/1). */
export function namesOf(registry) {
  const names = new Map();
  for (const [name, row] of Object.entries(registry?.worlds ?? {})) if (typeof row?.instance === 'string') names.set(row.instance, name);
  return names;
}

/** The running worlds: [{instance, name}] (name null when the registry does not name it). */
export function running({ systemctl = (args) => execFileSync('systemctl', args, { encoding: 'utf8' }), registry = readRegistry() } = {}) {
  const scope = process.env.SOULS_SYSTEMCTL_SCOPE === 'user' ? ['--user'] : [];
  const units = parseUnits(systemctl([...scope, 'list-units', 'worldd@*', '--type=service', '--state=active', '--plain', '--no-legend', '--no-pager']));
  const names = namesOf(registry);
  return units.map((instance) => ({ instance, name: names.get(instance) ?? null }));
}

function readRegistry() {
  try { return JSON.parse(readFileSync(AUTHORITY, 'utf8')); } catch { return null; }
}

/** The worlds in `after` that were not running in `before` (by unit instance). */
export function extra(before, after) {
  const had = new Set(before.worlds.map((w) => w.instance));
  return after.worlds.filter((w) => !had.has(w.instance));
}

export const line = (w) => `release.extra-world: ${w.name ?? w.instance} (${w.instance})`;

// piped (`node - list`) or started as a file, also through a symlink (as tools/lib/is-main.mjs; inline, so a piped copy needs no other file)
const started = process.argv[1];
const main = !started || started === '-' || (() => { try { return realpathSync(started) === realpathSync(fileURLToPath(import.meta.url)); } catch { return false; } })();
if (main && process.argv[2]) {
  const [cmd, a, b] = process.argv.slice(2);
  if (cmd === 'list') console.log(JSON.stringify({ format: 'souls/running-worlds/1', at: new Date().toISOString(), worlds: running() }));
  else if (cmd === 'compare' && a && b) {
    const before = JSON.parse(readFileSync(a, 'utf8')), after = JSON.parse(readFileSync(b, 'utf8'));
    const more = extra(before, after);
    for (const w of more) console.error(line(w));
    console.log(JSON.stringify({ before: before.worlds.length, after: after.worlds.length, extra: more.map((w) => w.name ?? w.instance) }));
    process.exitCode = more.length ? 1 : 0;
  } else { console.error('usage: running-worlds.mjs list | compare <before.json> <after.json>'); process.exitCode = 2; }
}
