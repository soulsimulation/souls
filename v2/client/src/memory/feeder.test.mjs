// #6086: the engine writes a run's end as {1: body, 2: how (CBOR bytes), 3: pose, 4: the node it stands on} (worldd
// `note_with`), a walk's as `souls:move-ended`, and names the walk's target only when it starts (`souls:move-started`
// field 6). The feeder keeps one of this Soul's own as an outcome at that place, so memory knows when and where; another's
// is not this Soul's to remember. The log still opens through the shipping line's own validators.
import assert from 'node:assert/strict';
import { mkdtempSync, realpathSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { openMemoryFolder, PROJECTION_BUDGETS } from '../soul/memory-folder.mjs';
import { readLog } from '../soul/digest.mjs';
import { feederFor } from './feeder.mjs';
import { soulDirOf } from './memory.mjs';

const SOUL = 's_k35', hex = (s) => Buffer.from([0x40 + s.length, ...Buffer.from(s)]).toString('hex');   // CBOR bytes, as the daemon's entry JSON gives them

test('the engine\'s own run ends are remembered where they ended; another Soul\'s are not', () => {
  const home = realpathSync(mkdtempSync(join(tmpdir(), 'k35-feed-')));   // memory refuses a path through a symlink
  const feeder = feederFor(home, SOUL, { world: 'dev', realOf: (e) => Date.parse('2026-12-05T15:00:00Z') + e.sequence * 1000 });
  const entry = (sequence, actor, name, fields) => ({ sequence, at: sequence * 1_000_000, actor, events: [{ name, fields }] });
  const ended = (sequence, actor, name, how) => entry(sequence, actor, name, { 1: 'ab-1', 2: hex(how), 3: '831a0001', 4: 'cd-1' });
  feeder.feed([
    entry(5, SOUL, 'souls:move-started', { 1: 'ab-1', 4: 'cd-1', 6: 'cd-71' }),
    ended(7, SOUL, 'souls:move-ended', 'done'),          // got there: at the place it walked to
    ended(8, SOUL, 'souls:act-ended', 'blocked: a wall'), // at the node it stands on
    ended(9, 's_other', 'souls:move-ended', 'done'),
  ]);
  feeder.feed([ended(7, SOUL, 'souls:move-ended', 'done')]);   // again: written once
  const out = readLog(soulDirOf(home, SOUL)).map((r) => r.value).filter((v) => v.type === 'outcome');
  assert.deepEqual(out.map((v) => [v.act, v.phase, v.placeId]), [['walk', 'completed', 'dev:cd-71'], ['act', 'failed', 'dev:cd-1']]);   // memory keys a place by its world
  assert.equal(out[0].at, '2026-12-05T15:00:07.000Z');
  openMemoryFolder(soulDirOf(home, SOUL), { logs: join('memory', 'log'), personFiles: false, budgets: PROJECTION_BUDGETS }).known();
});
