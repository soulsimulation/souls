// #5892: calendar-linked (`item <calendar id>`) and weekly (`every <weekday> HH:MM`) schedule entries. Both are resolved
// by the client from what the world publishes (its calendar items and its calendar); the engine keeps no "when". No
// world, no daemon: the daemon's loop calls worldDue with its persisted targets and marks, as these tests do.
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { scheduleAddArgs } from '../cli/souls.mjs';
import { addEntry, listed, parseLine, readSchedule, shown } from './schedule.mjs';
import { itemStarts, markKey, nextWeekly, worldDue } from './world.mjs';

const H = 3_600_000_000, DAY = 24 * H;
// A calendar whose local time is world time (real-length days, no offset): world day 0 is Thursday 1970-01-01.
const cal = { day: 86_400n, origin: 0n, offsets: [[0n, 0n]] };
const clock = { world: 0, real: 0, rate: [1, 1] }; // world µs = real ms x 1000
const ITEM = `${'ab'.repeat(16)}-7`;

test('the lines: item and every parse, are written plainly by schedule add, and are refused by name when wrong', () => {
  const dir = mkdtempSync(join(tmpdir(), 'souls-5892-')), file = join(dir, 'schedule.md');
  try {
    const weekly = addEntry(file, { when: 'every Monday 9:00', does: 'wake walk to the market' }, 0);
    assert.deepEqual(weekly.every, { day: 1, time: '09:00' });
    assert.match(readFileSync(file, 'utf8'), /^- s1 · every mon 09:00 · wake walk to the market · set /m);
    const [when, ...does] = scheduleAddArgs(['--item', ITEM, 'sit:bench']);
    const linked = addEntry(file, { when, does: `act ${does.join(' ')}` }, 0);
    assert.equal(linked.item, ITEM);
    assert.deepEqual(shown(linked).item, ITEM);
    assert.equal(shown(weekly).every, 'mon 09:00');
    assert.equal(readSchedule(file).entries.length, 2);
    for (const bad of ['every xyz 9:00', 'every mon 25:00', 'item nothex']) assert.throws(() => addEntry(file, { when: bad, does: 'wake x' }, 0), { code: 'when-not-a-time' });
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('every <weekday> HH:MM is the next such moment on the published calendar, after the one taken', () => {
  const mon9 = { day: 1, time: '09:00' };
  assert.equal(nextWeekly(mon9, cal, 0), 4 * DAY + 9 * H, 'Thursday 1 January: the Monday after');
  assert.equal(nextWeekly(mon9, cal, 4 * DAY + 9 * H), 4 * DAY + 9 * H, 'at the moment itself');
  assert.equal(nextWeekly(mon9, cal, 0, 4 * DAY + 9 * H), 11 * DAY + 9 * H, 'after the one taken: a week on');
  assert.equal(nextWeekly({ day: 4, time: '00:00' }, cal, 1), 7 * DAY, 'Thursday midnight, just passed: next week');
  assert.equal(nextWeekly(mon9, null, 0), null, 'no calendar, no invented time');
});

test('a weekly entry fires once per week, keeps its occurrence across a restart and never fires one twice', () => {
  const [e] = [parseLine('- s1 · every mon 09:00 · act wave')], marks = {}, targets = {};
  const at = (us) => us / 1000; // the real ms of a world µs on this clock
  const first = 4 * DAY + 9 * H;
  assert.equal(worldDue([e], marks, targets, clock, cal, 0).next, at(first));
  const hit = worldDue([e], marks, targets, clock, cal, at(first));
  assert.deepEqual(hit.fire.map((f) => f.e.key), [`${e.key}#${first}`]);
  marks[hit.fire[0].e.key] = { at: at(first), sequence: 1 }; // the daemon marks it before it sends
  // a restart: the same persisted targets and marks, read again a moment later
  const again = worldDue([e], marks, structuredClone(targets), clock, cal, at(first) + 1000);
  assert.equal(again.fire.length, 0, 'the marked occurrence never fires again');
  assert.equal(again.next, at(first + 7 * DAY), 'the next one is a week on');
  const second = worldDue([e], marks, targets, clock, cal, at(first + 7 * DAY));
  assert.deepEqual(second.fire.map((f) => f.e.key), [`${e.key}#${first + 7 * DAY}`]);
  assert.equal(markKey(e, targets[e.key]), `${e.key}#${first + 7 * DAY}`);
  assert.equal(marks[e.key], undefined, 'the entry itself is never marked done');
});

test('a weekly occurrence missed while the daemon was off follows its missed rule, then the entry goes on', () => {
  const e = parseLine('- s1 · every mon 09:00 · act wave · missed drop'), marks = {}, targets = {};
  const first = 4 * DAY + 9 * H, off = [0, first / 1000 + 3_600_000];
  worldDue([e], marks, targets, clock, cal, 0);
  const late = worldDue([e], marks, targets, clock, cal, off[1], off);
  assert.deepEqual(late.missed.map((m) => [m.e.key, m.told]), [[`${e.key}#${first}`, false]]);
  marks[late.missed[0].e.key] = { at: off[1], missed: true };
  assert.equal(worldDue([e], marks, targets, clock, cal, off[1]).next, (first + 7 * DAY) / 1000);
});

test('an item entry follows its calendar item when it moves and is dropped, never fired, when it is cancelled', () => {
  const e = parseLine(`- s1 · item ${ITEM} · act sit:bench`), marks = {}, targets = {};
  const item = (start, extra = {}) => ({ id: ITEM, start, end: start + H, words: 'Supper', links: { poster: ['p'] }, ...extra });
  assert.equal(worldDue([e], marks, targets, clock, cal, 0, null, null).next, null, 'items not read: it waits');
  assert.equal(worldDue([e], marks, targets, clock, cal, 0, null, new Map()).cancelled.length, 0, 'an item not yet seen waits');
  assert.equal(worldDue([e], marks, targets, clock, cal, 0, null, itemStarts([item(5 * H)])).next, 5 * H / 1000);
  const moved = worldDue([e], marks, targets, clock, cal, 0, null, itemStarts([item(8 * H)]));
  assert.equal(moved.next, 8 * H / 1000, 'it moves with the item');
  assert.equal(worldDue([e], marks, targets, clock, cal, 5 * H / 1000, null, itemStarts([item(8 * H)])).fire.length, 0, 'not at the old time');
  const hit = worldDue([e], marks, targets, clock, cal, 8 * H / 1000, null, itemStarts([item(8 * H)]));
  assert.deepEqual(hit.fire.map((f) => f.e.key), [e.key]);
  // cancelled: an item seen before and gone from the copy, or no longer posted
  for (const items of [[], [item(8 * H, { words: null, links: { poster: [] } })]]) {
    const t = { [e.key]: { worldUs: 8 * H, realMs: 8 * H / 1000 } };
    const c = worldDue([e], {}, t, clock, cal, 0, null, itemStarts(items));
    assert.deepEqual([c.cancelled.map((x) => x.id), c.fire.length, c.next], [['s1'], 0, null]);
  }
  const list = listed({ entries: [e], bad: [] }, { [e.key]: { at: 1, cancelled: true } }, 2);
  assert.equal(list.entries[0].status, 'cancelled');
});
