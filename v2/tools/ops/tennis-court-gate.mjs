#!/usr/bin/env node
// A Soul inside a tennis court walks out through its gate (core-tennis-court@2, #5689). A world imported with
// core-tennis-court@1 (Eden on soul.game) keeps that revision's rows in its tree: a fence with no gap. So this sets,
// once, as the creator's own edit (`god batch`), on each thing named `sports-tennis-1` and `sports-tennis-2`, the
// fields the exporter writes for the same thing from main's Eden template (worlds/templates/eden-2026.json, Eden's
// map): 12, the solids (two net posts and six fence runs), and 2 and 3, the def's ref and its hash, so the page draws
// the gap. It touches only a court whose fields 2, 3 and 12 are exactly @1's (tennis-court-gate.fixture.json: the same
// export of the template before #5689); a court that is neither @1 nor @2 is left alone and named. A second run finds
// none at @1 and sends nothing.
//
// On a live world (Eden on soul.game), from the folder of the client paired as its creator, dry first:
//
//   cd ~/.souls && node <checkout>/v2/tools/ops/tennis-court-gate.mjs --client soul.mjs [--creator <c_id>] [--dry-run]
//
// `node soul.mjs god undo` takes it back; while a Soul stands inside a court the undo is refused `edit.would-cut-off`
// (it would shut the Soul in): walk it out first. `--client` is the person's one client (`~/.souls/soul.mjs`), paired
// as the world's creator (`god pair <world url> --creator <grant>`) in its home (its folder, or SOULS_HOME);
// `--creator` is passed on when the home holds more than one. Prints one JSON line:
// {ok, dryRun, courts, other, missing, edits}: `courts` set (or, dry, to set), `other` courts at neither revision,
// `missing` names the world has no thing for, `edits` the batches sent (one per court when one batch would pass 4,096
// bytes). A `set` on a court a Soul is using is refused `edit.in-use`: the answer says so; nothing is forced. Exits 1 on
// a refusal, an `other` or a `missing`.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { exportFacts } from '../../../tools/playtest/arena/new-engine/world.mjs';

const ROOT = resolve(fileURLToPath(new URL('.', import.meta.url)), '../../..');
const TEMPLATE = 'worlds/templates/eden-2026.json', MAP = 'content/worlds/eden/map.json';
const FIXTURE = fileURLToPath(new URL('./tennis-court-gate.fixture.json', import.meta.url));
export const COURTS = ['sports-tennis-1', 'sports-tennis-2'];
/** import-eden's fields (lib.rs): the def's ref and hash as bytes, the name by its SHA-256, the solids' rows. */
export const F = { DEF: 2, HASH: 3, NAME: 4, SOLIDS: 12 };
/** The most bytes one edit carries on soul.game until #6339 is live (a larger one answers 404 there). */
export const BATCH_MOST = 4096;

const hexOf = (text) => Buffer.from(text).toString('hex');
const nameHash = (name) => createHash('sha256').update(name).digest('hex');
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** Each court's fields 2, 3 and 12 as a world export (`souls-world/1`) holds them, from a template's facts (export.ts):
 *  the thing's def as bytes, its kind's hash as bytes, its solids as they are. */
export function courtRows(facts, names = COURTS) {
  const out = {};
  for (const name of names) {
    const t = facts.things.find((x) => x.name === name);
    if (!t) throw new Error(`the facts have no thing named ${name}`);
    const hash = facts.kinds.find((k) => k.ref === t.ref)?.hash ?? '';
    out[name] = { [F.DEF]: { hex: hexOf(t.def) }, [F.HASH]: { hex: hash }, [F.SOLIDS]: t.solids };
  }
  return out;
}

/** The set operations that bring each court of `world` (an export) from rows `was` to rows `now` (by name, as
 *  `courtRows` gives them); the courts at neither (`other`) and the names no thing has (`missing`). */
export function gateOps(world, was, now) {
  const ops = [], courts = [], other = [], missing = [];
  for (const name of Object.keys(now)) {
    const n = world.nodes.find((x) => x.fields?.[F.NAME]?.hex === nameHash(name));
    if (!n) { missing.push(name); continue; }
    const fields = [F.DEF, F.HASH, F.SOLIDS], at = (rows) => fields.every((f) => same(n.fields[f], rows[f]));
    if (at(now[name])) continue;
    if (!was[name] || !at(was[name])) { other.push(name); continue; }
    courts.push(name);
    for (const f of fields) ops.push({ op: 'set', node: n.id, field: f, value: now[name][f] });
  }
  return { ops, courts, other, missing };
}

/** The operations as edits: one, or one per court when one would carry more than `most` bytes. */
export function batchesOf(ops, most = BATCH_MOST) {
  if (Buffer.byteLength(JSON.stringify(ops)) <= most) return ops.length ? [ops] : [];
  const by = new Map();
  for (const o of ops) by.set(o.node, [...(by.get(o.node) ?? []), o]);
  return [...by.values()];
}

/** `node <client> god <words>`'s last JSON line, also when it exits non-zero on a refusal. */
function god(client, creator, ...words) {
  let out;
  const argv = [client, 'god', ...words, ...(creator ? ['--creator', creator] : [])];
  try { out = execFileSync(process.execPath, argv, { encoding: 'utf8', maxBuffer: 1 << 26, stdio: ['ignore', 'pipe', 'inherit'] }); } catch (e) { out = String(e.stdout ?? ''); }
  try { return JSON.parse(out.trim().split('\n').pop()); } catch { return { ok: false, said: out.trim().slice(-300) }; }
}

function main() {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(k); return i >= 0 ? argv[i + 1] : undefined; };
  const client = opt('--client'), creator = opt('--creator'), dry = argv.includes('--dry-run');
  if (!client) { console.error('usage: tennis-court-gate.mjs --client <soul.mjs> [--creator <c_id>] [--dry-run]'); process.exitCode = 2; return; }
  const tmp = mkdtempSync(join(tmpdir(), 'tennis-court-gate-'));
  try {
    const facts = JSON.parse(readFileSync(exportFacts(TEMPLATE, join(tmp, 'eden.facts.json'), MAP, { checkout: ROOT }), 'utf8'));
    const now = courtRows(facts), was = JSON.parse(readFileSync(FIXTURE, 'utf8')).courts;
    const file = join(tmp, 'world.souls.json'), exported = god(resolve(client), creator, 'export', file);
    if (!exported.ok) { console.log(JSON.stringify({ ok: false, export: exported })); process.exitCode = 1; return; }
    const { ops, courts, other, missing } = gateOps(JSON.parse(readFileSync(file, 'utf8')), was, now);
    const ok = !other.length && !missing.length, said = { courts, other, missing };
    if (dry || !ops.length) { console.log(JSON.stringify({ ok, dryRun: dry, ...said, edits: 0 })); process.exitCode = ok ? 0 : 1; return; }
    let edits = 0;
    for (const batch of batchesOf(ops)) {
      const a = god(resolve(client), creator, 'batch', JSON.stringify(batch));
      if (!a.ok) { console.log(JSON.stringify({ ok: false, ...said, edits, refused: a })); process.exitCode = 1; return; }
      edits++;
    }
    console.log(JSON.stringify({ ok, dryRun: false, ...said, edits }));
    process.exitCode = ok ? 0 : 1;
  } finally { rmSync(tmp, { recursive: true, force: true }); }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
