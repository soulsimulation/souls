// The Mars labels script's planning (K19, #6070): template names found on a copy, and the command each label sends.
// The script on a real local Mars world is proved by the search runner (tools/client-eval/search), which applies it.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { LABELS, commandOf, resolveName } from './labels.mjs';

const S = 'cd5ce79e0e0cf90b312c5ba60b941f58';
const nodes = [
  { id: `${S}-1`, kind: 'eden:ground', parent: `${S}-0` },
  { id: `${S}-65`, kind: 'eden:mars_fidelity_chiba@1', name: 'chiba', parent: `${S}-1` },
  { id: `${S}-74`, kind: 'eden:floor', parent: `${S}-65` },
  { id: `${S}-121`, kind: 'eden:mars_classroom_folding_table', name: 'classroom-folding-table', parent: `${S}-74`, at: [0.264, 3.248, 3.935] },
  { id: `${S}-215`, kind: 'eden:mars_fire_bowl_fire', name: 'field-fire-bowl', parent: `${S}-65` },
  { id: `${S}-49`, kind: 'eden:mars_fidelity_kitchen', name: 'kitchen', parent: `${S}-1` },
  { id: `${S}-90`, kind: 'eden:window', parent: `${S}-49` },
  { id: `${S}-24`, kind: 'eden:mars_water_urn', name: 'tier', parent: `${S}-1` },
  { id: `${S}-25`, kind: 'eden:mars_water_urn', name: 'tier', parent: `${S}-1` },
];

test('a template name, with or without its building, names one node; none or several are said, never guessed', () => {
  assert.equal(resolveName(nodes, 'chiba/field-fire-bowl').id, `${S}-215`);
  assert.equal(resolveName(nodes, 'field-fire-bowl').id, `${S}-215`);
  assert.equal(resolveName(nodes, 'kitchen/field-fire-bowl').status, 'unresolved');
  assert.equal(resolveName(nodes, 'kitchen/window').id, `${S}-90`);
  assert.deepEqual(resolveName(nodes, 'tier'), { status: 'ambiguous', choices: [`${S}-24`, `${S}-25`] });
});

test('each kind of label becomes its creator command; one already named is left alone', () => {
  const classroom = LABELS.places.find((p) => p.name === 'Classroom');
  assert.deepEqual(commandOf('place', classroom, nodes).args.slice(0, 4), ['name-place', 'Classroom', '--around', `${S}-121`]);
  const gallery = commandOf('place', LABELS.places.find((p) => p.name === 'Gallery'), nodes).args;
  assert.deepEqual(gallery.slice(0, 6), ['name-place', 'Gallery', '--rect', '-9.6,-23.5,3.9,8', '--in', `${S}-65`]);
  assert.equal(commandOf('place', classroom, [...nodes, { id: `${S}-236`, kind: 'eden:place', name: 'Classroom' }]).status, 'already');
  // The part: where one stands, 1.2 m from the table in its floor's frame, facing it.
  const part = commandOf('part', LABELS.parts[0], nodes).args;
  assert.deepEqual(part.slice(0, 8), ['label', 'Classroom projector', '--at', '0.264,3.248,5.135', '--in', `${S}-74`, '--yaw', '-3.142']);
  // A row the world has keeps its title: the owner's name goes first among its aliases, the template's name last.
  const bowl = commandOf('about', LABELS.about.find((a) => a.node === 'chiba/field-fire-bowl'), nodes);
  assert.deepEqual(bowl.args, ['about', `${S}-215`, '--alias', 'Fire bowl', '--alias', 'the fire', '--alias', 'fire pit', '--alias', 'campfire', '--alias', 'field-fire-bowl']);
  // A row titled on an earlier run is found by that title.
  const titled = nodes.map((n) => (n.id === `${S}-90` ? { ...n, name: 'Serving hatch' } : n));
  assert.equal(commandOf('about', LABELS.about.find((a) => a.node === 'kitchen/window'), titled).id, `${S}-90`);
});

test('the file names every label once, and says why the draft entries it leaves out are left out', () => {
  const names = [...LABELS.places, ...LABELS.parts].map((p) => p.name);
  assert.equal(new Set(names).size, names.length);
  assert.deepEqual(LABELS.not_applied.map((n) => n.name), ['Tool camp fridge', 'Mural', "Mimos aliases 'tea room' and 'study lounge'"]);
  for (const a of LABELS.about) assert.ok(a.node && (a.title_as_alias || a.title) && a.what, a.node);
});
