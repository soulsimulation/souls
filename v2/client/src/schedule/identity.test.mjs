import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { addEntry, removeEntry, readSchedule } from './schedule.mjs';
test('removing the last intention never lets a delayed cancellation target its replacement', () => {
  const dir = mkdtempSync(join(tmpdir(), 'schedule-id-')), file = join(dir, 'schedule.md');
  try {
    const first = addEntry(file, { when: 'in 1h', does: 'wake check dinner' }, 1000);
    removeEntry(file, first.id);
    const next = addEntry(file, { when: 'in 2h', does: 'wake visit Ada' }, 2000);
    assert.notEqual(next.id, first.id);
    assert.throws(() => removeEntry(file, first.id), /no entry/);
    assert.equal(readSchedule(file).entries[0].id, next.id);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
