// The gathering rehearsal's record keeping, on fixtures: no world, no client, no model.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CAST, INTENTION, STAGE, classify, factsOf, failed, follow, fromLast, handsOf, jumps, outcomeOf, picBehind, presence, seenAt, stepper, stepsMarkdown, summarise, toldSince, worldMs, worldXZ } from './rehearse.mjs';

test('an answer is one word: done, refused with the world\'s reason, not sent, or sent', () => {
  assert.equal(outcomeOf({ ok: true, phase: 'done' }), 'done');
  assert.equal(outcomeOf({ ok: true, joined: 't-1', role: 'player' }), 'done');
  assert.equal(outcomeOf({ ok: true, sent: true, verb: 'hands:set-down' }), 'sent');
  assert.equal(outcomeOf({ ok: false, sent: true, phase: 'refused', reason: 'moves_by', code: 'moves_by' }), 'refused:moves_by');
  assert.equal(outcomeOf({ ok: false, sent: false, code: 'stopped-locally' }), 'not-sent:stopped-locally');
  assert.equal(outcomeOf({ ok: false, code: 'calendar.no-board' }), 'failed:calendar.no-board');
  assert.equal(outcomeOf(null), 'failed:no-answer');
});

test('the public record keeps an answer\'s facts and no ids', () => {
  const facts = factsOf({ ok: false, code: 'moves_by', detail: 'how pushed_by_one', try: { act: 'wave:0123456789abcdef0123456789abcdef-0' }, holding: [{ id: 'x', kind: 'eden:chair' }], receipt: { sequence: 3 } });
  assert.deepEqual(facts, { code: 'moves_by', detail: 'how pushed_by_one', try: 'wave', holding: ['eden:chair'] });
});

test('a body\'s place is its own offset under each parent\'s', () => {
  const nodes = new Map([
    ['w.1', { pos: [0, 0, 0], parent: null }],
    ['w.2', { pos: [74_000_000, 0, -7_000_000], parent: 'w.1' }],
    ['w.3', { pos: [-1_400_000, 100_000, 3_000_000], parent: 'w.2' }],
    ['b.0', { pos: [0, 0, 0], parent: 'w.3', slot: 1 }],
  ]);
  assert.deepEqual(worldXZ(nodes, 'b-0').map((n) => Math.round(n * 10) / 10), [72.6, -4]);
  assert.deepEqual(worldXZ(nodes, 'gone-9'), [0, 0]);
});

test('a walk is no jump; a place changed without the way between is', () => {
  const walk = Array.from({ length: 20 }, (_, i) => ({ t: i * 200, x: 70 + i * 0.3, z: 0 }));
  assert.deepEqual(jumps(walk), []);
  // a stream part that came late: 2 m in 1.4 s is a walk
  assert.deepEqual(jumps([{ t: 0, x: 0, z: 0 }, { t: 1400, x: 2, z: 0 }]), []);
  const sat = [{ t: 0, x: 76.7, z: 2.1 }, { t: 200, x: 72.6, z: -4 }];
  assert.deepEqual(jumps(sat), [{ at: 200, from: [76.7, 2.1], to: [72.6, -4], metres: 7.3 }]);
});

test('entry and exit are read from where the public stream had a body', () => {
  const at = (t, x, z) => ({ t: t * 1000, x, z });
  // outside on the square, in through the door, out again, then put straight into a seat in the hall
  const samples = [at(0, 75, 8), at(5, 74, -2), at(6, 74, -3.5), at(30, 72.6, -4), at(31, 76, 2), at(60, 76.7, 2.1), at(61, 72.6, -4)];
  assert.deepEqual(presence(samples, 0), [[6, 31], [61, null]]);
  assert.deepEqual(presence([], 0), []);
});

test('who was dealt in is who holds a hand of cards', () => {
  const nodes = new Map([['b.1', { kind: 'souls:body', parent: 'w.1' }], ['h.1', { kind: 'eden:table_hand', parent: 'b.1', fields: { 28: 5 } }],
    ['h.2', { kind: 'eden:table_hand', parent: 'w.9', fields: { 28: 5 } }], ['c.1', { kind: 'eden:chair', parent: 'w.1' }]]);
  assert.deepEqual(handsOf(nodes, [{ name: 'Hana', body: 'b-1' }, { name: 'Idris', body: 'b-2' }]), { Hana: 5, nobody: 5 });
});

test('what a Soul was told meanwhile is its events that were not there before', () => {
  const a = { kind: 'turn', at: 1 }, b = { kind: 'heard', at: 2 };
  assert.deepEqual(toldSince([a], [a, b]), [b]);
  assert.deepEqual(toldSince(null, [a]), [a]);
  assert.deepEqual(toldSince([a, b], [b]), []);
});

const row = (over) => ({ n: 1, phase: 'C entry', who: 'Hana', words: ['join', 'the card table'], outcome: 'done', takes: ['done', 'sent'], checks: [], ...over });

test('a step fails on the wrong answer or a failed check, and is one of three kinds', () => {
  assert.equal(failed(row({})), false);
  assert.equal(failed(row({ outcome: 'refused:slot_taken', takes: ['refused:'] })), false, 'a no the step needs is no failure');
  const refused = row({ outcome: 'refused:slot_taken' });
  assert.equal(failed(refused), true);
  assert.equal(classify(refused), 'refusal');
  const moved = row({ checks: [{ name: 'moved', contract: true, pass: false, detail: '7.3 m at once' }] });
  assert.equal(failed(moved), true);
  assert.equal(classify(moved), 'defect', 'the answer was yes and the public stream shows what the contract forbids');
  assert.equal(classify(row({ outcome: 'failed:calendar.no-board', setup: true })), 'setup');
  assert.equal(classify(row({ outcome: 'refused:moves_by', takes: ['refused:moves_by'], checks: [{ name: 'try', pass: false }] })), 'refusal');
});

test('the summary names the first failed step and counts each kind', () => {
  const rows = [row({ n: 1 }), row({ n: 2, outcome: 'refused:x' }), row({ n: 3, checks: [{ name: 'moved', contract: true, pass: false }] })];
  const s = summarise(rows);
  assert.equal(s.steps, 3);
  assert.equal(s.failed, 2);
  assert.equal(s.first.n, 2);
  assert.equal(s.firstRefusal.n, 2);
  assert.equal(s.firstDefect.n, 3);
  assert.equal(s.firstSetup, null);
  assert.deepEqual(s.byClass, { refusal: 1, defect: 1 });
});

test('the step table marks a failure with its kind and holds no ids', () => {
  const md = stepsMarkdown([row({}), row({ n: 2, checks: [{ name: 'moved', contract: true, pass: false, detail: '7.3 m at once, from 76.7,2.1 to 72.6,-4' }] })]);
  assert.match(md, /\| 1 \| C entry \| Hana \| `join the card table` \| done \|/);
  assert.match(md, /\*\*done\*\* \(defect\) \| FAIL moved: 7\.3 m at once/);
  assert.doesNotMatch(md, /[0-9a-f]{32}/);
});

test('the picture is behind by the world it does not show yet, and a still world is not behind', () => {
  const pointer = { anchorWorld: 10_000_000, anchorWallMs: 1_000, quietUntil: null };
  assert.equal(worldMs(pointer, 3_000), 12_000);
  assert.equal(picBehind({ pointer, played: 9_000_000 }, 3_000), 3_000);
  assert.equal(picBehind({ pointer, played: 12_500_000 }, 3_000), 0);
  assert.equal(picBehind({ pointer: { ...pointer, quietUntil: 12_000_000 }, played: 9_000_000 }, 3_000), 0);
  assert.equal(picBehind({ pointer: null, played: null }, 3_000), Infinity, 'nothing seen yet');
});

test('a late picture is counted apart and is no failure', () => {
  const rows = [row({ late_ms: 300 }), row({ n: 2, late_ms: 14_260 }), row({ n: 3, outcome: 'refused:x', late_ms: 5_000 })], s = summarise(rows);
  assert.deepEqual(s.late, [{ n: 2, s: 14.3 }, { n: 3, s: 5 }]);
  assert.equal(s.failed, 1);
  assert.match(stepsMarkdown(rows), /\| picture late by 14\.3 s \|/);
});

/** A made-up world, its stream and a machine's clock that goes on only while somebody waits. The stream writes a part each
 *  half second in which something changed, and the viewer gets it `lag(world ms)` later. `acts`: [world ms, (view) => …, true when
 *  a whole copy brings it and not a part]. */
function madeUp({ lag, acts, from = 0, quiet = true }) {
  let now = from, next = from + 500;
  const nodes = new Map([['b.1', { pos: [76.7e6, 0, 2.1e6], parent: null }]]), tracks = new Map([['b-1', []]]), rows = [];
  const viewer = { nodes, pile: 0, copies: 0, played: from * 1000, pointer: { anchorWorld: 0, anchorWallMs: 0, quietUntil: null } };
  const seat = { name: 'Hana', body: 'b-1', cli: async () => { await clock.sleep(1000); return { ok: true, phase: 'done' }; } };
  const part = follow(tracks, viewer);
  const clock = { now: () => now, sleep: async (ms) => {
    for (const end = now + ms; now < end;) {
      now = Math.min(end, now + 50);
      for (; next + lag(next) <= now; next += 500) {
        const all = acts.filter(([t]) => t > next - 500 && t <= next), due = all.filter(([, , copy]) => !copy);
        for (const [, act, copy] of all) if (copy) { act(viewer); viewer.copies++; }
        if (quiet && !due.length) { viewer.pointer = { ...viewer.pointer, quietUntil: next * 1000 }; continue; }
        for (const [, act] of due) act(viewer);
        viewer.played = next * 1000;
part(viewer);
      }
    }
  } };
  return { clock, viewer, seat, rows, tracks, ...stepper({ viewer, tracks, rows, clock }) };
}
const put = (x, z) => (v) => v.nodes.set('b.1', { pos: [x * 1e6, 0, z * 1e6], parent: null });
const pile = (v) => { v.pile = 1; };
const cardDown = (w, ms) => async (_, settle) => { if (ms) await settle(ms); return [{ name: 'card down', contract: true, pass: w.viewer.pile === 1, detail: `pile ${w.viewer.pile}` }]; };

test('a check looks at the picture of the answer\'s moment, however late it comes', async () => {
  const w = madeUp({ lag: () => 9000, acts: [[900, pile]] });
  await w.step('C play', w.seat, ['act'], { check: cardDown(w) });
  assert.equal(failed(w.rows[0]), false, JSON.stringify(w.rows[0].checks));
  assert(w.rows[0].late_ms > 8000 && w.rows[0].late_ms < 10_500, `${w.rows[0].late_ms}`);
  assert.deepEqual(summarise(w.rows).late.map((l) => l.n), [1]);
});

test('a wait inside a check counts in its step\'s row: the longest one, and one that runs out', async () => {
  // the first wait finds the picture in time; what happens a second later is shown 12 s late
  const late = madeUp({ lag: (t) => (t > 2000 ? 12_000 : 100), acts: [[900, () => {}], [2400, pile]] });
  await late.step('C play', late.seat, ['act'], { check: cardDown(late, 1500) });
  assert.equal(failed(late.rows[0]), false, JSON.stringify(late.rows[0].checks));
  assert(late.rows[0].late_ms > 11_000, `${late.rows[0].late_ms}`);
  // or is not shown at all: the check saw an old picture, which is no defect of the world
  const gone = madeUp({ lag: (t) => (t > 2000 ? Infinity : 100), acts: [[900, () => {}], [2400, pile]] });
  await gone.step('C play', gone.seat, ['act'], { check: cardDown(gone, 1500) });
  assert.deepEqual(gone.rows[0].checks.filter((c) => !c.pass).map((c) => c.name), ['picture', 'card down']);
  assert.equal(classify(gone.rows[0]), 'picture');
  assert.equal(gone.rows[0].late_ms, 60_000);
  // the world's own no stays a refusal, and a check that fails on the right picture stays a defect
  assert.equal(classify({ ...gone.rows[0], outcome: 'refused:x' }), 'refusal');
  const bad = madeUp({ lag: () => 100, acts: [] });
  await bad.step('C play', bad.seat, ['act'], { check: cardDown(bad, 1500) });
  assert.equal(classify(bad.rows[0]), 'defect');
});

test('a body put elsewhere in the first part after a still time jumped, however long the world was still', async () => {
  for (const still of [300, 500, 1000, 3000, 60_000]) {
    const w = madeUp({ lag: () => 200, acts: [[500, () => {}], [1000 + still, put(72.6, -4)]] });
    await w.clock.sleep(700 + still);
    await w.step('C entry', w.seat, ['join']);
    const c = w.rows[0].checks.find((x) => x.name === 'moved');
    assert.equal(c.pass, false, `still for ${still} ms`);
    assert.match(c.detail, /^7\.3 m at once, from 76\.7,2\.1 to 72\.6,-4$/);
  }
});

test('a jump behind a whole copy of the stream is not judged: neither passed nor failed', async () => {
  // the copy comes in the step itself, or before its command with the first part after it in the step
  for (const copied of [5000, 3000]) {
    const w = madeUp({ lag: () => 200, acts: [[500, () => {}], [copied, put(72.6, -4), true], [5500, () => {}]] });
    await w.clock.sleep(4600);
    await w.step('C entry', w.seat, ['join']);
    const c = w.rows[0].checks.find((x) => x.name === 'moved'), md = stepsMarkdown(w.rows);
    assert.deepEqual([c.pass, c.unjudged], [null, 'whole copy']);
    assert.equal(failed(w.rows[0]), false);
    assert.match(md, /moved not judged: whole copy/);
    assert.doesNotMatch(md, /ok moved|FAIL moved/);
    const s = summarise(w.rows, { copies: w.viewer.copies });
    assert.deepEqual([s.copies, s.unjudged, s.failed], [1, [1], 0]);
  }
});

test('a jump of 3 m counts between two parts with the command in between', async () => {
  const w = madeUp({ lag: () => 200, acts: [[500, () => {}], [1000, put(79.7, 2.1)]] });
  await w.clock.sleep(950);
  await w.step('C entry', w.seat, ['join']);
  assert.match(w.rows[0].checks.find((x) => x.name === 'moved').detail, /^3 m at once, from 76\.7,2\.1 to 79\.7,2\.1$/);
});

test('3 m between two parts is a jump, a walk is none, and after a whole copy the way is not known', () => {
  const track = (places, opts = () => ({})) => { const t = []; places.forEach(([at, x], i) => seenAt(t, { t: at, x, z: 0 }, opts(i))); return jumps(fromLast(t, places[0][0]), { speed: 4 }).map((j) => j.metres); };
  assert.deepEqual(track([[500, 0], [1000, 3]]), [3]);
  assert.deepEqual(track([[500, 0], [9000, 0.7], [9500, 2.1], [10_000, 3.5], [10_500, 4.9]]), []);
  assert.deepEqual(track([[500, 0], [9000, 12]]), [12]);
  assert.deepEqual(track([[500, 0], [9000, 12]], (i) => ({ copied: i === 1 })), []);
  assert.deepEqual(fromLast([], 5), []);
});

test('the scenario is one intention, five scripted Souls and no new construction', () => {
  assert.equal(CAST.length, 5);
  assert.deepEqual(CAST.map((c) => c.role), ['host', 'helper who agrees', 'helper who declines', 'guest', 'late guest']);
  assert(INTENTION.length > 40 && !/\n/.test(INTENTION));
  assert.equal(STAGE.template, 'worlds/templates/eden-district.json');
  assert.deepEqual(STAGE.add.map((op) => op.def), ['core/card_table@1'], 'the setup stores one card table and builds nothing');
});
