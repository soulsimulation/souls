// The conversation-walk rehearsal's record keeping, on fixtures: no world, no client, no model.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CAST, LINES, STAGE, classify, failed, inHall, keptUp, stayed, stepsMarkdown, summarise, travel, turnFlags } from './rehearse.mjs';

const walk = (from, to, seconds, t0 = 0) => Array.from({ length: seconds * 5 + 1 }, (_, i) => {
  const f = i / (seconds * 5);
  return { t: t0 + i * 200, x: from[0] + (to[0] - from[0]) * f, z: from[1] + (to[1] - from[1]) * f };
});
const still = (at, seconds, t0 = 0) => Array.from({ length: seconds * 5 + 1 }, (_, i) => ({ t: t0 + i * 200, x: at[0], z: at[1] }));

test('travel is end to end, and its time runs from the first change of place to the last', () => {
  const t = travel([...still([0, 0], 2), ...walk([0, 0], [12, 0], 8, 2200), ...still([12, 0], 3, 10_400)]);
  assert.equal(t.metres, 12);
  assert(t.seconds >= 7.8 && t.seconds <= 8.6, `about eight seconds, not ${t.seconds}`);
  assert.deepEqual(travel([]), { metres: 0, seconds: 0 });
});

test('a follower keeps up when it goes most of the way, ends near, and never falls far behind', () => {
  const lead = walk([68, 9], [73, -0.2], 8);
  const behind = walk([69, 9.8], [73.6, 1.6], 8);
  assert.equal(keptUp(lead, behind).pass, true);
  // one who stayed where he was
  const k = keptUp(lead, still([69, 9.8], 8));
  assert.equal(k.pass, false);
  assert.equal(k.follow, 0);
  // one who went the way but far behind the whole time
  assert.equal(keptUp(lead, walk([69, 20], [73, 8], 8)).pass, false);
});

test('a body stays when it moves no more than a step', () => {
  assert.deepEqual(stayed(still([74, -6], 4)), { pass: true, most: 0 });
  assert.equal(stayed(walk([74, -6], [77, -8], 4)).pass, false);
  assert.equal(stayed([]).pass, false);
});

const row = (over) => ({ n: 1, phase: 'B walk', who: 'Ada', words: ['act', 'walk:73.3,-0.2', '--wait'], outcome: 'done', takes: ['done', 'sent'], checks: [], ...over });

test('a failed step is a refusal, a defect or a script gap', () => {
  assert.equal(failed(row({})), false);
  const refused = row({ outcome: 'refused:not-a-member' });
  assert.equal(failed(refused), true);
  assert.equal(classify(refused), 'refusal');
  const lagged = row({ checks: [{ name: 'followed', contract: true, pass: false, detail: 'Ben 0 m' }] });
  assert.equal(classify(lagged), 'defect', 'done, while the public stream shows the follower stayed behind');
  assert.equal(classify(row({ outcome: 'failed:walk.no-ground-there', gap: true, takes: ['done'] })), 'script gap');
  assert.equal(classify(row({ outcome: 'failed:no-answer' })), 'defect');
});

test('the summary names the first failed step and counts each kind', () => {
  const s = summarise([row({ n: 1 }), row({ n: 2, outcome: 'refused:x' }), row({ n: 3, checks: [{ name: 'Cyrus did not hear', contract: true, pass: false }] })]);
  assert.equal(s.steps, 3);
  assert.equal(s.failed, 2);
  assert.equal(s.first.n, 2);
  assert.equal(s.firstDefect.n, 3);
  assert.equal(s.firstGap, null);
  assert.deepEqual(s.byClass, { refusal: 1, defect: 1 });
});

test('the record marks failures and lists who heard each line, with no ids', () => {
  const md = stepsMarkdown([row({}), row({ n: 2, checks: [{ name: 'followed', contract: true, pass: false, detail: 'Ada went 9 m, Ben 0 m' }] })],
    [{ key: 'secret', by: 'Ben', mode: 'private', heardBy: ['Ada'], notHeardBy: ['Cyrus'], stream: 'words not shown' }]);
  assert.match(md, /\| 1 \| B walk \| Ada \| `act walk:73\.3,-0\.2 --wait` \| done \|/);
  assert.match(md, /\*\*done\*\* \(defect\) \| FAIL followed: Ada went 9 m, Ben 0 m/);
  assert.match(md, /\| secret \| Ben \| private \| Ada \| Cyrus \| words not shown \|/);
  assert.doesNotMatch(md, /[0-9a-f]{32}/);
});

test('the scenario: three Souls, a doorway on the hall\'s wall, each private line kept from the third', () => {
  assert.deepEqual(CAST.map((c) => c.name), ['Ada', 'Ben', 'Cyrus']);
  assert.equal(STAGE.template, 'worlds/templates/eden-district.json');
  assert(!inHall(STAGE.doorway) && !inHall(STAGE.stopped) && inHall(STAGE.inside) && inHall(STAGE.further));
  assert(Math.hypot(STAGE.doorway[0] - STAGE.door[0], STAGE.doorway[1] - STAGE.door[1]) < 2, 'Cyrus stands at the door');
  for (const [k, l] of Object.entries(LINES)) {
    assert(CAST.some((c) => c.name === l.by), k);
    if (l.mode === 'private') assert(l.deaf.includes('Cyrus'), `${k}: a private line is checked against the one outside it`);
    assert(!l.hears.includes(l.by) && !l.deaf.includes(l.by), k);
  }
  assert.equal(new Set(Object.values(LINES).map((l) => l.words)).size, Object.keys(LINES).length, 'each line is told apart by its words');
});

test('a turn aloud after its speaker\'s private one says --aloud, in the order the script speaks', () => {
  const last = {};
  for (const key of ['square', 'secret', 'moving', 'movingSecret', 'waiting', 'resume', 'resumeReply', 'inside', 'stay', 'bye']) {
    const line = LINES[key], flags = turnFlags(line);
    const want = line.mode === 'private' ? ['--private'] : last[line.by] === 'private' ? ['--aloud'] : [];
    assert.deepEqual(flags, want, key);
    last[line.by] = line.mode;
  }
});
