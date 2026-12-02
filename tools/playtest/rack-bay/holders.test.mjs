// How far each counted holder is from its hands (#5442), on made-up streams. No world runs here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { holdersOf, poseOn, turned } from './holders.mjs';

const ONE = 2 ** 30, H = 759_250_125, NONE = [ONE, 0, 0, 0], QUARTER = [H, 0, H, 0];   // +x to −z
const slotMm = (kind, n) => (kind === 'mars:plan' && n === 1 ? [0, 0, -2896] : null);
/** A part standing in place 1 of a plan at (4, 8.5) m, its crew under it, its holders 350 mm off their ends. */
function held({ plan = NONE, bodies = [[4.9595, 5.604], [3.0405, 5.604]], crew = {}, grips = {} } = {}) {
  const hold = (body, x) => ({ body, grip: 'point:foot', gripUm: [0, 0, 0], handsUm: [[x, 1_050_000, 0], [x, 1_350_000, 0]] });
  return new Map([
    { id: 'g.0', kind: 'eden:ground', parent: 'z.0', pos: [0, 0, 0], rot: NONE },
    { id: 's.1', kind: 'mars:plan@3', parent: 'g.0', slot: null, pos: [4e6, 0, 8.5e6], rot: plan },
    { id: 'p.1', kind: 'mars:post@1', parent: 's.1', slot: 1, pos: [0, 0, 0], rot: NONE },
    { id: 'c.1', kind: 'mars:carry_activity@1', parent: 'p.1', slot: null, pos: [0, 0, 0], rot: NONE, crewMembers: [{ body: 'b.1' }, { body: 'b.2' }], carryField: 'valid',
      carryGrips: { crew: 'c.1', load: 'p.1', phase: 'souls:held', holds: [hold('b.1', 609_500), hold('b.2', -609_500)], ...grips }, ...crew },
    ...bodies.map(([x, z], k) => ({ id: `b.${k + 1}`, kind: 'souls:body@1', parent: 'g.0', slot: null, pos: [x * 1e6, 0, z * 1e6], rot: NONE })),
  ].map((n) => [n.id, n]));
}
const only = (nodes) => { const h = holdersOf(nodes, slotMm); assert.equal(h.length, 1); return h[0]; };

test('each holder\'s distance is from its own body to its own hands, through the plan, its place and its turn', () => {
  assert.deepEqual(turned(QUARTER, [1e6, 0, 0]).map((c) => Math.round(c) + 0), [0, 0, -1e6]);
  assert.deepEqual(poseOn(held(), 'p.1', slotMm).pos, [4e6, 0, 5.604e6]);
  const h = only(held());
  assert.deepEqual([h.part, h.how, h.counted, h.kept, h.members.map((m) => m.mm)], ['p.1', 'standing', 2, 0, [350, 350]]);
  // the plan turned a quarter: place 1 is at x 4 − 2.896, and its ends along z
  const t = only(held({ plan: QUARTER, bodies: [[1.104, 7.5405], [1.104, 9.4595]] }));
  assert.deepEqual(t.members.map((m) => m.mm), [350, 350]);
});

test('a counted holder who walked off is still counted, and its distance says where it is (#5644, 7288468161)', () => {
  const h = only(held({ bodies: [[4.9595 + 0.98, 5.604], [3.0405, 5.604]] }));
  assert.deepEqual([h.counted, h.members.map((m) => m.mm)], [2, [1330, 350]]);
  // two holders who changed ends are not at their own hands, though somebody is at each end
  assert.ok(only(held({ bodies: [[3.0405, 5.604], [4.9595, 5.604]] })).members.every((m) => m.mm > 1500));
});

test('a share kept for a Soul that left counts, and no member stands for it', () => {
  const h = only(held({ crew: { crewMembers: [{ body: 'b.1' }], fields: { 5: 1 } } }));
  assert.deepEqual([h.counted, h.kept, h.members.length], [2, 1, 1]);
  assert.equal(only(held({ crew: { crewMembers: [], fields: { 5: 2 } } })).counted, 2);
});

test('what the stream doesn\'t give is "not read", never a number', () => {
  const why = (o, k = 0) => { const m = only(o instanceof Map ? o : held(o)).members[k]; assert.equal(m.mm, null); return m.why; };
  assert.match(why({ crew: { carryGrips: undefined, carryField: 'absent' } }), /^not read: its crew has no grips/);
  assert.match(why({ crew: { carryGrips: undefined, carryField: 'invalid' } }), /could not be read/);
  assert.match(why({ grips: { load: 'p.9' } }), /another part/);
  assert.match(why({ grips: { phase: 'souls:released' } }), /let go/);
  assert.match(why({ grips: { holds: [] } }, 1), /don't name it/);
  assert.match(why({ bodies: [[4, 5]] }, 1), /body's place/);
  const far = held(); far.get('p.1').slot = 2;
  assert.match(why(far), /part's place/);
  const other = held(); other.set('g.9', { id: 'g.9', kind: 'eden:ground', parent: 'z.0' }); other.get('b.1').parent = 'g.9';
  assert.match(why(other), /another ground/);
});

test('a carried load is measured in its crew\'s slot; an empty crew and another activity hold nothing', () => {
  const nodes = held({ crew: { parent: 'g.0', pos: [10e6, 1e6, 2e6], slots: [[1, 0, 0, 0]] }, bodies: [[10.9595, 2], [9.0405, 2]] });
  Object.assign(nodes.get('p.1'), { parent: 'c.1', slot: 1 });
  const h = only(nodes);
  assert.deepEqual([h.how, h.members.map((m) => m.mm)], ['carried', [350, 350]]);
  assert.deepEqual(holdersOf(held({ crew: { parent: 'g.0' } }), slotMm), []);
  assert.deepEqual(holdersOf(held({ crew: { kind: 'mars:talk_activity@1' } }), slotMm), []);
  assert.deepEqual(holdersOf(held({ crew: { crewMembers: undefined } }), slotMm), []);
});


test('a membership-only build parent under the plan is not a held part', () => {
  const nodes = held();
  nodes.set('build.1', {id: 'build.1', kind: 'mars:carry_activity@1', parent: 's.1',
    crewMembers: [{body: 'b.1'}, {body: 'b.2'}], carryField: 'absent'});
  const rows = holdersOf(nodes, slotMm);
  assert.equal(rows.length, 1);
  assert.equal(rows[0].part, 'p.1');
  assert.equal(rows[0].crew, 'c.1');
});

test('a membership parent does not report its child crew as a carried part', () => {
  const nodes = held();
  nodes.set('build.1', {id: 'build.1', kind: 'mars:carry_activity@1', parent: 's.1',
    crewMembers: [{body: 'b.1'}, {body: 'b.2'}], carryField: 'absent'});
  nodes.set('child.1', {id: 'child.1', kind: 'mars:carry_activity@1', parent: 'build.1',
    crewMembers: [], carryField: 'absent'});
  assert.deepEqual(holdersOf(nodes, slotMm).map(row => row.part), ['p.1']);
});
