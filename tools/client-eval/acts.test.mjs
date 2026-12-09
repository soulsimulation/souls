// The act scorecard (K13, #6063) from a client trace: the battery itself runs on a local world (acts.mjs run).
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pinnedClient } from '../../v2/client/test/compat/pinned/source.mjs';
import { ERRANDS, scorecard, printable, readTrace, CAUSES, UNREACHABLE } from './acts.mjs';

const T = Date.parse('2026-12-05T10:00:00Z');
// Four errands: a walk taken at once, a sit refused by the world then sent again, a read the client stopped, and a
// ranked probe. Records 0..: a cmd, then per errand its sends and answers.
const records = [
  { t: T, k: 'cmd', op: 'find', bytes: 400 },
  { t: T + 1, k: 'send', seq: 1, ranked: 1 }, { t: T + 2, k: 'cmd', op: 'act', bytes: 200 },
  { t: T + 3, k: 'answer', seq: 1, cause: 'accepted-first', achieved: false }, { t: T + 4, k: 'answer', seq: 1, cause: 'accepted-first', achieved: true },
  { t: T + 5, k: 'send', seq: 2, ranked: 1 }, { t: T + 6, k: 'answer', seq: 2, cause: 'refused-never', achieved: false },
  { t: T + 7, k: 'send', seq: 3, ranked: 1 }, { t: T + 8, k: 'answer', seq: 3, cause: 'accepted-first', achieved: true },
  { t: T + 9, k: 'send', seq: 'local-1', ranked: 1, cause: 'stopped-locally' },
  { t: T + 10, k: 'send', seq: 4, ranked: 2 }, { t: T + 11, k: 'answer', seq: 4, cause: 'accepted-rank-unstated', achieved: true },
];
const windows = [
  { id: 'walk', does: 'walk', from: 0, to: 5 },
  { id: 'sit', does: 'sit', from: 5, to: 9, answer: { ok: true, rose: { from: 'chair' } } },
  { id: 'read', does: 'read', from: 9, to: 10 },
  { id: 'probe-ranked', does: 'sit', probe: 'accepted-rank-unstated', from: 10, to: 12 },
  { id: 'say', does: 'speak', from: 12, to: 12, answer: { ok: false, code: 'battery-error' } },
];

test('first-try acceptance counts each ordinary errand by its first intent\'s first answer', () => {
  const card = scorecard(records, windows, { commands: [{ bytes: 100 }, { bytes: 300 }, { bytes: 200 }] });
  assert.deepEqual(card.list.map((e) => [e.id, e.cause, e.sends, e.achieved]), [
    ['walk', 'accepted-first', 1, true], ['sit', 'refused-never', 2, true], ['read', 'stopped-locally', 1, false],
    ['probe-ranked', 'accepted-rank-unstated', 1, true], ['say', 'not-sent', 0, false],
  ]);
  assert.equal(card.ordinary.errands, 4);
  assert.equal(card.ordinary.acceptedFirstTry, 1);
  assert.equal(card.ordinary.firstTry, 25);
  assert.equal(card.list.at(-1).code, 'battery-error');
  assert.equal(card.list[1].rose, true);
  assert.deepEqual(card.probes.reached, { 'accepted-rank-unstated': true });
});

test('refusals by cause count every intent sent; per achieved act both the seat\'s and the client\'s view', () => {
  const stats = { achieved: 3, perIntent: { commands: 9.5, bytes: 4000 }, firstSend: { 'accepted-first': 2 } };
  const card = scorecard(records, windows, { stats, commands: [{ bytes: 100 }, { bytes: 300 }, { bytes: 200 }] });
  assert.deepEqual(card.refusalsByCause, { 'refused-never': 1, 'stopped-locally': 1 });
  assert.equal(card.achievedActs, 3);
  assert.deepEqual(card.perAchievedAct.seat, { commands: 1, bytes: 200 });
  assert.deepEqual(card.perAchievedAct.stats, { commands: 9.5, bytes: 4000, achieved: 3, firstSend: { 'accepted-first': 2 } });
  assert.match(card.measures, /client and the world, not an agent/);
  assert.match(printable(card), /first-try acceptance: 1\/4 ordinary errands \(25%\)/);
});

test('the battery: about 40 errands of every family asked, a probe for each reachable cause', () => {
  assert.ok(ERRANDS.length >= 36 && ERRANDS.length <= 50, `${ERRANDS.length} errands`);
  assert.equal(ERRANDS.filter((e) => !e.probe && !e.wrong).length, 36, 'the 36 ordinary errands, unchanged');
  assert.ok(ERRANDS.filter((e) => e.wrong).length >= 5, 'K49: the wrong forms');
  assert.equal(new Set(ERRANDS.map((e) => e.id)).size, ERRANDS.length);
  for (const family of ['walk', 'sit', 'take', 'read', 'eat', 'speak', 'join']) assert.ok(ERRANDS.some((e) => e.does === family && !e.probe), family);
  const aimed = new Set(ERRANDS.filter((e) => e.probe).map((e) => e.probe));
  for (const cause of CAUSES.filter((c) => c !== 'accepted-first')) assert.ok(aimed.has(cause) || UNREACHABLE[cause], cause);
});

test('K49: a wrong form counts as helped when refused here with a try, and apart from the ordinary errands', () => {
  const recs = [{ t: T, k: 'send', seq: 1, ranked: 1 }, { t: T + 1, k: 'answer', seq: 1, cause: 'accepted-first', achieved: true },
    { t: T + 2, k: 'send', seq: 2, ranked: 1 }, { t: T + 3, k: 'answer', seq: 2, cause: 'refused-never', achieved: false }];
  const card = scorecard(recs, [
    { id: 'wrong-walk-name', does: 'walk', wrong: true, from: 0, to: 2, answer: { ok: true, helped: true, wrong: { code: 'act-needs-an-id' } } },
    { id: 'wrong-sent', does: 'use', wrong: true, from: 2, to: 4, answer: { ok: false, code: 'refused-never', helped: false } },
  ]);
  assert.equal(card.ordinary.errands, 0);
  assert.deepEqual(card.wrongForms, { errands: 2, helped: 1, helpedThenAccepted: 1 });
  assert.equal(card.list[0].refusedAs, 'act-needs-an-id');
  assert.match(printable(card), /wrong forms helped, then accepted on the next try: 1\/2 \(helped 1\)/);
  assert.match(printable(card), /^NO {2}wrong-sent .* \(not helped\)/m);
});

test('the causes and the trace are the client\'s own: its closed list, its files read as written', async () => {
  const source = readFileSync(join((await pinnedClient()).src, 'stats/stats.mjs'), 'utf8');   // the served client's (#7363)
  assert.deepEqual(JSON.parse(/export const CAUSES = (\[[^\]]*\])/.exec(source)[1].replaceAll("'", '"')), CAUSES);
  const home = mkdtempSync(join(tmpdir(), 'k13-')), dir = join(home, 'souls', 's_ab-0', 'runtime');
  try {
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, 'trace.old.jsonl'), '{"k":"cmd","op":"look"}\n');
    writeFileSync(join(dir, 'trace.jsonl'), '{"k":"send","seq":1}\nnot json\n{"k":"answer","seq":1}\n');
    assert.deepEqual(readTrace(home, 's_ab-0').map((r) => r.k), ['cmd', 'send', 'answer']);
  } finally { rmSync(home, { recursive: true, force: true }); }
});
