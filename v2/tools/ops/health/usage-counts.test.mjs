// REC6 (#5784): the daily counts file, from fake roll-up stores and a fake directory, never production data.
import { appendFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';
import assert from 'node:assert/strict';
import { rollupDay as v2Rollup } from './usage.mjs';
import { rollupDay as launcherRollup } from '../../../../tools/world-launcher/usage.mjs';
import { counts, perWorld, writeCounts } from './usage-counts.mjs';

const DAY = '2026-12-01';
const at = (day, h = 12) => Date.parse(`${day}T${String(h).padStart(2, '0')}:00:00Z`);
// directoryd's own table, as v2/crates/directoryd/src/pairing/mod.rs creates it
const PAIR_SCHEMA = `CREATE TABLE IF NOT EXISTS pair_requests_v1(code TEXT PRIMARY KEY, secret_hash TEXT NOT NULL UNIQUE,
  device TEXT NOT NULL, label TEXT NOT NULL, soul TEXT, scope TEXT NOT NULL, force INTEGER NOT NULL,
  created_at INTEGER NOT NULL, state TEXT NOT NULL, account TEXT, grant_text TEXT, refusal TEXT, refusal_device TEXT);`;

/** A fake site: v2 receipts and their roll-up, one launcher world and its roll-up, a directory. Returns the sources. */
async function fakeSite(base) {
  const root = join(base, 'worlds-root'), v2Store = join(base, 'v2-usage.sqlite');
  const line = (world, day, x) => {
    const dir = join(root, 'worlds', world, 'receipts');
    mkdirSync(dir, { recursive: true });
    appendFileSync(join(dir, `${day}.jsonl`), `${JSON.stringify(x)}\n`);
  };
  const acts = (world, day, soul, account, n, outcome = 'receipt') => { for (let i = 0; i < n; i++) line(world, day, { t: at(day) + i, soul, account, outcome, client: 'souls/1.0' }); };
  // w-big: six agents on the day (acct-a ×2, acct-b ×2, acct-f, acct-g), two acts each
  for (const [soul, account] of [['soul-1', 'acct-a'], ['soul-2', 'acct-a'], ['soul-3', 'acct-b'], ['soul-4', 'acct-b'], ['soul-5', 'acct-f'], ['soul-6', 'acct-g']]) acts('w-big', DAY, soul, account, 2);
  // w-small: two agents with three acts between them, and acct-c's agent refused only
  acts('w-small', DAY, 'soul-7', 'acct-a', 2); acts('w-small', DAY, 'soul-8', 'acct-f', 1); acts('w-small', DAY, 'soul-9', 'acct-c', 1, 'refusal');
  acts('w-big', '2026-11-28', 'soul-1', 'acct-a', 1);         // acct-a, paired 20 Nov, acted again 8 days later
  mkdirSync(join(root, 'worlds', 'w-dark'));                  // no receipts folder: skipped, never zero
  for (const d of ['2026-11-28', DAY]) v2Rollup(v2Store, root, d);

  // one apps/server world through the launcher's roll-up: acct-h's Soul acted seven times
  const sim = join(base, 'town-sim.db'), launcherStore = join(base, 'usage.sqlite');
  const w = new DatabaseSync(sim);
  w.exec('CREATE TABLE edge_receipts_v1 (soul_id TEXT, created_at INTEGER); CREATE TABLE souls (id TEXT, owner TEXT);');
  for (let i = 0; i < 7; i++) w.prepare('INSERT INTO edge_receipts_v1 VALUES (?, ?)').run('soul-10', at(DAY) + i);
  w.prepare('INSERT INTO souls VALUES (?, ?)').run('soul-10', 'acct-h');
  w.close();
  await launcherRollup(launcherStore, [{ slug: 'town', file: sim }], DAY, { tries: 1 });

  // the directory: a, b and c paired (20 Nov, 30 Nov, the day); d pending, e refused, z paired after the day
  const directory = join(base, 'directory.sqlite'), dir = new DatabaseSync(directory);
  dir.exec(PAIR_SCHEMA);
  const pair = dir.prepare("INSERT INTO pair_requests_v1 (code, secret_hash, device, label, scope, force, created_at, state, account) VALUES (?, ?, 'dev', 'agent', 'soul', 0, ?, ?, ?)");
  let n = 0;
  for (const [day, state, account] of [['2026-11-20', 'delivered', 'acct-a'], ['2026-11-25', 'approved', 'acct-a'], ['2026-11-30', 'delivered', 'acct-b'], [DAY, 'delivered', 'acct-c'],
    [DAY, 'pending', null], [DAY, 'refused', null], ['2026-12-02', 'delivered', 'acct-z']]) { n++; pair.run(`code-${n}`, `hash-${n}`, Math.floor(at(day) / 1000), state, account); }
  dir.close();
  return { v2Store, launcherStore, directory };
}

const IDS = ['acct-a', 'acct-b', 'acct-c', 'acct-f', 'acct-g', 'acct-h', 'acct-z', 'soul-', 'code-', 'hash-', 'dev', 'souls/1.0'];

test('the day\'s counts: humans, agents, acts per world with <5, the funnel, and no id anywhere', async () => {
  const base = mkdtempSync(join(tmpdir(), 'rec6-'));
  try {
    const sources = await fakeSite(base);
    const file = writeCounts(join(base, 'data'), DAY, sources);
    assert.equal(file, join(base, 'data', 'usage-counts', `${DAY}.json`));
    const text = readFileSync(file, 'utf8'), c = JSON.parse(text);
    assert.deepEqual(c, {
      day: DAY,
      humans_with_running_agent: 6,          // a, b, c (refused only, still running), f, g, h
      agents_active: 10,
      acts: 12 + 3 + 7,
      funnel: { paired: 3, first_act: 2, active_after_1_day: 2, active_after_7_days: 1 },
      worlds: [
        { engine: 'launcher', world: 'town', acts: 7, agents_active: '<5' },
        { engine: 'v2', world: 'w-big', acts: 12, agents_active: 6 },
        { engine: 'v2', world: 'w-small', acts: '<5', agents_active: '<5' },
      ],
      worlds_skipped: 1,
      sources_missing: [],
    });
    for (const id of IDS) assert.ok(!text.includes(id), `the file holds ${id}`);
  } finally { rmSync(base, { recursive: true }); }
});

test('<5: every per-world count under five, zero included, is written "<5"; five and over as numbers', () => {
  assert.deepEqual([0, 1, 4, 5, 6].map(perWorld), ['<5', '<5', '<5', 5, 6]);
});

test('a missing source is named, never counted as zero people', () => {
  const base = mkdtempSync(join(tmpdir(), 'rec6-'));
  try {
    const c = counts(DAY, { v2Store: join(base, 'none.sqlite') });
    assert.deepEqual(c.sources_missing, ['v2', 'launcher', 'directory']);
    assert.equal(c.funnel, null);
    assert.equal(c.humans_with_running_agent, 0);
  } finally { rmSync(base, { recursive: true }); }
});
