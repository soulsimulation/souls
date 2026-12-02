// Fast fake-clock checks of the existing production parts, never a dispatcher substitute.
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { addEntry, due, readSchedule, removeEntry } from '../../../v2/client/src/schedule/schedule.mjs';
import { Wakes } from '../../../v2/client/src/wake/wake.mjs';

export function mechanics(scratch) {
  mkdirSync(scratch, { recursive: true });
  const dir = mkdtempSync(join(scratch, 'parts-'));
  const rows = [], base = Date.parse('2026-12-02T12:00:00Z');
  const check = (name, pass, detail) => rows.push({ name, status: pass ? 'PASS' : 'FAIL', detail });
  try {
    const file = join(dir, 'schedule.md');
    addEntry(file, { when: 'in 1m', does: 'wake first appointment' }, base);
    addEntry(file, { when: 'in 5m', does: 'wake second appointment' }, base);
    const entries = readSchedule(file).entries, marks = {};
    check('not early', due(entries, marks, base + 59_999).fire.length === 0, 'Production schedule at 59.999 seconds.');
    for (const minute of [1, 5]) {
      const got = due(entries, marks, base + minute * 60_000);
      check(`wake at ${minute} minute`, got.fire.length === 1 && !!got.fire[0].e.wake, 'Production schedule at its exact due time.');
      for (const { e } of got.fire) marks[e.key] = { at: base + minute * 60_000 };
    }
    check('once each', due(entries, marks, base + 300_001).fire.length === 0, 'Persisted occurrence marks suppress a repeat.');
    const late = due(entries, {}, base + 720_000, [base + 120_000, base + 720_000]);
    check('missed appointment told', late.missed.length === 2 && late.missed.every(m => m.told), 'Production missed rules identify both old appointments.');
    const idle = new Wakes('a');
    let starts = 0;
    for (let s = 0; s <= 3600; s++) if (idle.due(base + s * 1000)) { starts++; idle.deliver(base + s * 1000); }
    check('idle hour parts', starts === 0, '3601 fake-clock polls of Wakes: zero deliveries; no agent was run.');
    const a = new Wakes('a'), b = new Wakes('b');
    a.op({ do: 'budget', hour: 2, day: 2 }, base);
    for (let i = 0; i < 4; i++) { a.merge([{ rule: `w${i}`, why: 'owner asked', count: 1, at: base + i }]); if (a.due(base + i)) { a.deliver(base + i); a.confirm(); } }
    check('wake budget', a.delivered.length === 2 && !a.due(base + 10), 'Two deliveries; later wakes stay queued.');
    check('right Soul queue', b.queue.length === 0 && b.delivered.length === 0, 'An independently owned Wakes instance receives no other Soul wake.');
    removeEntry(file, entries[0].id);
    check('schedule remove', !readSchedule(file).entries.some(e => e.id === entries[0].id), 'Production schedule removal.');
    // These require an actual installed dispatcher, an isolated scheduler and daemon.
    for (const name of ['dispatcher idle hour', 'right Soul world act', 'off and platform uninstall', 'three start failures stop quietly']) rows.push({ name, status: 'UNKNOWN', detail: 'Requires the real dispatcher and scheduler integration; parts checks do not prove it.' });
    return { layer: 'fake-clock-parts', rows };
  } finally { rmSync(dir, { recursive: true, force: true }); }
}
