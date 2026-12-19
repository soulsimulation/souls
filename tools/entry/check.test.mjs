// Tests for the check gate (Soul Actions SA-P2, #2862). Each test is one acceptance item of the issue.
import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {mkdtempSync, mkdirSync, readFileSync, writeFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import * as C from './check.mjs';
import * as F from './format.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const CHECK = fileURLToPath(new URL('./check.mjs', import.meta.url));
const EXAMPLES = ['kitchen/kettle', 'seating/bench', 'gathering/lecture'].map(p => `${root}content/kinds/${p}.json`);
// One fixture per rule the data can break (`shape` is the format's own, tested in format.test.mjs).
const RULES = Object.keys(C.RULES).filter(r => r !== 'shape');
// The fixtures are the examples with one fault each, built here so they follow the examples as the format grows.
const ex = i => JSON.parse(readFileSync(EXAMPLES[i], 'utf8'));
const mk = (i, name, fn) => { const e = ex(i); e.kind = `fixture:${name.replace(/-/g, '_')}`; fn(e); return JSON.stringify(e, null, 2); };
const FIX = {
  exact: () => mk(0, 'exact', () => {}).replace(/"after_us": 150000000/, '"after_us": 1.5e8'),
  targets: () => mk(1, 'targets', e => { e.forms.sit.takes.seat.select.of = 'things'; }),
  makes: () => mk(0, 'makes', e => { e.forms.conjure = {who: 'anyone', starts: 'act', needs: [], steps: [], effects: [{change: 'create', kind: 'eden:bench', into: 'actor_hand', event: 'made'}]}; }),
  'engine-names': () => mk(0, 'engine-names', e => { e.state.server_flag = {...e.state.heating, n: 9}; }),
  'no-waiting': () => mk(0, 'no-waiting', e => { e.forms.boiled.effects.push({change: 'timer', form: 'boiled', after_us: 1000000, event: 'checked_again'}); }),
  bounded: () => mk(2, 'bounded', e => { delete e.links.listener.most; }),
  'way-out': () => mk(0, 'way-out', e => { e.forms.switch_on.needs.find(n => n.field === 'heating').is = true; }),
  moves: () => mk(0, 'moves', e => { delete e.motion; }),
  crew: () => mk(1, 'crew', e => { delete e.points.grip_left; }),
  card: () => mk(0, 'card', e => { delete e.card; }),
  'no-labels': () => mk(0, 'no-labels', e => { e.text.card = 'A cosy kettle for quiet afternoons.'; }),
  hatch: () => mk(0, 'hatch', e => { e.text.why_hatch = 'a function'; e.forms.judge = {who: 'anyone', starts: 'act', needs: [], steps: [], effects: [], hatch: {module: `prov-1220${'ab'.repeat(32)}`, reads: [{field: 'water'}], steps_most: 10, answers: 'verdict', why: 'why_hatch'}}; }),
  drawn: () => mk(0, 'drawn', e => { e.looks.shape.shapes.find(s => s.role === 'lid').role = 'cap'; }),
  // #8405: the sawhorse as it was before #8375, its one stand point at the middle, two of its places beyond an arm
  reach: () => { const e = JSON.parse(readFileSync(`${root}content/kinds/furniture/sawhorse.json`, 'utf8')); e.kind = 'fixture:reach'; e.points = {side: {role: 'stand', at_mm: [0, 0, 750], yaw_mdeg: 180000}}; return JSON.stringify(e, null, 2); },
  refs: () => mk(0, 'refs', e => { e.forms.pour.effects.push({change: 'remove', what: 'this', event: 'used_up'}, {change: 'create', kind: 'fixture:missing', into: 'actor_hand', event: 'made'}); }),
};
const dir = mkdtempSync(join(tmpdir(), 'entry-fixtures-'));
const fixtureFile = rule => { const f = join(dir, `${rule}.json`); writeFileSync(f, FIX[rule]()); return f; };
test.after(() => rmSync(dir, {recursive: true, force: true}));
const run = (...args) => spawnSync(process.execPath, [CHECK, ...args], {encoding: 'utf8'});

test('A1: one fixture per rule fails with that rule\'s finding and nothing else', () => {
  for (const rule of RULES) {
    const file = fixtureFile(rule);
    const {findings} = C.checkText(readFileSync(file, 'utf8'));
    const rows = rule === 'refs' ? C.checkFiles([file], [file]).flatMap(r => r.findings) : findings;
    assert.ok(rows.length > 0, `${rule}: expected a finding`);
    assert.deepEqual([...new Set(rows.map(f => f.rule))], [rule], `${rule}: ${JSON.stringify(rows)}`);
    for (const f of rows) assert.ok(f.path && f.reason && f.fix && 'form' in f && 'field' in f, `${rule}: a finding names form, field and fix`);
    const r = run(file);
    assert.equal(r.status, 1, `${rule}: exits non-zero`);
    assert.ok(r.stdout.includes(`"rule":"${rule}"`), `${rule}: named in the output`);
  }
});

test('card: a card with a purpose text over 80 characters is refused, with the field and the fix', () => {
  const long = JSON.parse(FIX.card()); long.card = {text: 'card'}; long.text.card = 'A kettle: fill it, switch it on, and it boils water for tea, which you can then pour into a cup.';
  const f = C.checkText(JSON.stringify(long)).findings;
  assert.deepEqual(f.map(x => x.rule), ['card']);
  assert.equal(f[0].field, 'card');
  assert.match(f[0].fix, /80/);
  const none = C.checkText(FIX.card()).findings;
  assert.deepEqual(none.map(x => [x.rule, x.path]), [['card', 'card']]);
  assert.match(none[0].fix, /"card"/);
});

test('A1: a finding names the form and the field', () => {
  const f = C.checkText(FIX.targets()).findings[0];
  assert.equal(f.form, 'sit');
  assert.equal(f.path, 'forms.sit.takes.seat.select.of');
  assert.match(f.fix, /free_slots/);
});

test('A1: the rules the format already makes impossible are reported under their rule', () => {
  const kettle = JSON.parse(readFileSync(EXAMPLES[0], 'utf8'));
  const rule = e => [...new Set(C.checkText(JSON.stringify(e)).findings.map(f => f.rule))];
  const a = structuredClone(kettle); a.forms.switch_on.steps[0] = {step: 'teleport'};
  assert.deepEqual(rule(a), ['engine-names']);
  const b = structuredClone(kettle); b.forms.switch_on.effects[1].after_ticks = 3000;
  assert.deepEqual(rule(b), ['exact']);
  const c = structuredClone(kettle); c.forms.switch_on.steps.push({step: 'wait', us: 0});
  assert.deepEqual(rule(c), ['no-waiting']);
  const d = structuredClone(kettle); d.forms.switch_on.effects.push({change: 'create', kind: 'eden:kettle', into: 'nowhere', event: 'made'});
  assert.deepEqual(rule(d), ['makes']);
});

test('A2: the three example entries pass, as a family and as the whole folder', () => {
  for (const args of [[], ['check'], ['check', 'kitchen'], ['seating'], ...EXAMPLES.map(p => [p])]) {
    const r = run(...args);
    assert.equal(r.status, 0, `${args.join(' ')}: ${r.stdout}`);
    assert.match(r.stdout.trim().split('\n').at(-1), /"ok":true/);
  }
  assert.equal(run('nosuchfamily').status, 2);
});

test('A3: 1,000 entries are checked in under 10 seconds', () => {
  const dir = mkdtempSync(join(tmpdir(), 'entry-check-'));
  try {
    mkdirSync(join(dir, 'many'));
    const texts = EXAMPLES.map(p => readFileSync(p, 'utf8'));
    for (let i = 0; i < 1000; i++) writeFileSync(join(dir, 'many', `k${i}.json`), texts[i % 3].replace(/"kind": "eden:(\w+)"/, `"kind": "eden:$1_${i}"`));
    const t = performance.now();
    const r = run(join(dir, 'many'));
    const took = performance.now() - t;
    assert.equal(r.status, 0, r.stdout.slice(-300));
    assert.equal(JSON.parse(r.stdout.trim().split('\n').at(-1)).checked, 1000);
    assert.ok(took < 10000, `took ${Math.round(took)} ms`);
    console.log(`1000 entries checked in ${Math.round(took)} ms`);
  } finally { rmSync(dir, {recursive: true, force: true}); }
});

test('0.134 B2: a body\'s family may hold up to 48 forms (it cannot be split); a thing still at most 32', () => {
  const humanoid = JSON.parse(readFileSync(`${root}content/kinds/body/humanoid.json`, 'utf8'));
  const forms = n => Object.fromEntries(Array.from({length: n}, (_, i) => [`move_${i}`, {who: 'anyone', starts: 'act', needs: [], steps: [{step: 'move', move: 'wave'}], effects: []}]));
  const bounded = e => (C.checkText(JSON.stringify(e)).findings ?? []).filter(f => f.rule === 'bounded' && f.field === 'forms');
  assert.ok(Object.keys(humanoid.forms).length > C.BUDGET.forms, 'the humanoid holds more than a thing may');
  assert.deepEqual(bounded(humanoid), [], 'the humanoid family is within its budget');
  assert.deepEqual(bounded({...humanoid, forms: forms(48)}), []);
  assert.equal(bounded({...humanoid, forms: forms(49)}).length, 1, 'a family over 48 is refused');
  assert.equal(bounded({...humanoid, owner: 'thing', forms: forms(33)}).length, 1, 'a thing over 32 is refused');
});

test('#6592: a role\'s part is a form of the body\'s kind that takes no thing or place; any other act is refused by name', () => {
  const body = `${root}content/kinds/body/humanoid.json`, floor = JSON.parse(readFileSync(`${root}content/kinds/together/dance_floor.json`, 'utf8'));
  const withAct = act => { const e = structuredClone(floor); e.roles.dancer.part.act = act; const f = join(dir, `part-${act}.json`); writeFileSync(f, JSON.stringify(e)); return f; };
  const findings = act => C.checkFiles([withAct(act)], [withAct(act), body]).flatMap(r => r.findings);
  assert.deepEqual(findings('dance'), []);
  assert.deepEqual(findings('cheer'), [], 'a form that takes nothing');
  const [none] = findings('moonwalk');
  assert.deepEqual([none.rule, none.path, none.field], ['refs', 'roles.dancer.part.act', 'dancer']);
  assert.match(none.reason, /"moonwalk" is not a form of eden:humanoid/);
  const [thing] = findings('wave_at');
  assert.match(thing.reason, /"wave_at" of eden:humanoid takes toward \(thing\): a part takes no thing or place/);
  assert.equal(findings('go_to')[0].path, 'roles.dancer.part.act', 'a place is refused too');
  const r = run(`${root}content/kinds/together/dance_floor.json`, `${root}content/kinds/games/chess_table.json`);
  assert.equal(r.status, 0, r.stdout);
});

test('#6375: a timer form whose only "arming" is a need on a timed field\'s crossing is refused way-out; one a form arms is not', () => {
  const e = JSON.parse(FIX.bounded()); e.kind = 'fixture:crossing'; e.links.listener.most = 40;
  e.state.left_us = {n: 40, type: 'timed', unit: 'us', default: {value: 3600000000, per_s: -1000000, set_us: 0}, min: 0, audience: {rule: 'everyone'}};
  e.forms.lapse = {who: 'world', starts: 'timer', needs: [{need: 'state', field: 'left_us', at_most: 0}], steps: [], effects: [{change: 'remove', what: 'this', event: 'lapsed'}]};
  const found = C.checkText(JSON.stringify(e)).findings;
  assert.deepEqual(found.map(f => [f.rule, f.path]), [['way-out', 'forms.lapse']], JSON.stringify(found));
  const armedByAForm = structuredClone(e); Object.values(armedByAForm.forms).find(f => f.starts === 'act').effects.push({change: 'timer', form: 'lapse', after_us: 3600000000, event: 'lapse_armed'});
  assert.deepEqual(C.checkText(JSON.stringify(armedByAForm)).findings, []);
});

test('#8186: a form for its holder on a kind that offers no way to hold it is refused way-out; a take, or a drive seat, is a way', () => {
  // the kettle with its take gone: its fill and pour are for whoever holds it, and nothing it offers puts it in a hand
  const e = JSON.parse(mk(0, 'unheld', x => { delete x.forms.take; }));
  const found = C.checkText(JSON.stringify(e)).findings;
  assert.deepEqual(found.map(f => [f.rule, f.path]), [['way-out', 'forms.fill.who'], ['way-out', 'forms.pour.who']], JSON.stringify(found));
  assert.match(found[0].fix, /take/);
  assert.deepEqual(C.checkText(JSON.stringify(ex(0))).findings, [], 'with its take, the kettle passes');
  // not the kettle: a vehicle's holder is whoever sits in its drive seat, a slot that admits a body
  const boat = JSON.parse(mk(0, 'boat', x => {
    delete x.forms.take; delete x.forms.pour; x.forms.fill.needs = x.forms.fill.needs.filter(n => n.need !== 'held_by_actor');
    x.slots = {...x.slots, stern: {admits: 'body', posture: 'sit', most: 1, at_mm: [0, 500, 0]}};
    x.vehicle = {drive: 'stern', steer: 'fill', speed_mm_s: 1000, ground: 'deep_water'};
  }));
  assert.deepEqual(C.checkText(JSON.stringify(boat)).findings.filter(f => f.rule === 'way-out'), [], 'a drive seat a body can take');
});

test('#8533: an act\'s count, thing or slot argument needs a published value: a how-to step\'s value, a choice list or a selector', () => {
  const targets = e => C.checkText(JSON.stringify(e)).findings.filter(f => f.rule === 'targets').map(f => f.path);
  // a count no how-to step gives
  const pour = JSON.parse(mk(0, 'count', x => { x.forms.pour.takes = {...x.forms.pour.takes, grams: {type: 'count'}}; x.forms.pour.effects.push({change: 'set', field: 'water', to: {arg: 'grams'}, event: 'measured'}); }));
  assert.deepEqual(targets(pour), ['forms.pour.takes.grams']);
  pour.howtos = {...pour.howtos, measure: {text: 'card', steps: [{form: 'pour', args: {grams: 1}}]}};
  assert.deepEqual(targets(pour), [], 'a how-to step that gives the count passes');
  // a thing or slot with no selector
  const bench = ex(1); delete bench.forms.sit.takes.seat.select;
  assert.deepEqual(targets(bench), ['forms.sit.takes.seat']);
  bench.forms.sit.takes.seat.of = Object.keys(bench.slots).filter(s => bench.slots[s].admits === 'body').slice(0, 1);
  assert.deepEqual(targets(bench), [], 'a slot with its choices listed passes');
});

test('#8585: a selector may ask for a thing that has a state field, by its name', () => {
  const findings = e => C.checkText(JSON.stringify(e)).findings.map(f => `${f.rule} ${f.path}`);
  const pitcher = JSON.parse(readFileSync(`${root}content/kinds/water/pitcher.json`, 'utf8'));
  assert.equal(pitcher.forms.pour.takes.into.select.has, 'water');
  assert.deepEqual(findings(pitcher), [], 'the pitcher pours into a thing that has water');
  for (const bad of [7, 'Water', '', ['water']]) {
    const e = structuredClone(pitcher); e.forms.pour.takes.into.select.has = bad;
    assert.ok(findings(e).some(f => f.endsWith('forms.pour.takes.into.select.has')), `has ${JSON.stringify(bad)} is refused`);
  }
});
