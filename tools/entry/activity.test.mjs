// An activity from a short file (#6478): the four short files expand to their hand-written entries, apart from form
// names; a bad short file is refused by name; --check fails when a written entry and its short file differ.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {ACTIVITIES_DIR, CASES_DIR, casesOf, check, expand, expandFile, shortErrors, write} from './activity.mjs';
import {hashKinds, validateEntry} from './format.mjs';
import {provenCases} from './prove.mjs';

const party = () => JSON.parse(readFileSync(join(ACTIVITIES_DIR, 'party.json'), 'utf8'));

test('A1: each short file expands to its hand-written entry, apart from form names and key order', () => {
  const rows = check();
  // The shared meal's entry is written from its short file since #8131 (a cook serves, diners eat).
  const mine = rows.filter((r) => ['party', 'card_game', 'hall_lecture'].some((n) => r.file === `content/activities/${n}.json`));
  assert.equal(mine.length, 3);
  for (const r of mine) {
    assert.equal(r.mode, 'hand-written', r.file);
    assert.deepEqual(r.differences, [], r.file);
    assert.equal(Object.keys(r.names).length, 4, `${r.file}: each of the four forms matched one written form`);
  }
  // The party's activity, everything but how it looks, is at most 30 lines.
  const lines = readFileSync(join(ACTIVITIES_DIR, 'party.json'), 'utf8').split('\n');
  assert.ok(lines.findIndex((l) => l.startsWith('  "looks"')) <= 30);
});

test('A1: the forms written for a role', () => {
  const e = expand(party());
  assert.deepEqual(Object.keys(e.forms), ['join_host', 'leave_host', 'join_guest', 'leave_guest']);
  assert.deepEqual(e.forms.join_guest.steps.map((s) => s.step), ['walk_to', 'sit']);
  assert.deepEqual(e.forms.leave_guest.steps.map((s) => s.step), ['rise']);
  assert.deepEqual(e.forms.join_host.takes.place.select, {of: 'free_slots', in: 'this', anchor: 'me', order: 'nearest', rank: 1});
  assert.deepEqual(e.links.guest, {n: 2, from: 'body', most: 12, audience: {rule: 'everyone'}});
  assert.deepEqual(e.howtos.join.steps, [{form: 'join_guest'}, {form: 'leave_guest'}]);
  assert.deepEqual(validateEntry(e), []);
  // Events left out are named for what happened.
  const s = party();
  delete s.roles.guest.join;
  delete s.roles.host.leave;
  const d = expand(s);
  assert.deepEqual(d.forms.join_guest.effects.map((x) => x.event), ['joined_as_guest', 'sat_down']);
  assert.deepEqual(d.forms.leave_host.effects.map((x) => x.event), ['left_as_host', 'left_place']);
});

test('A3: an unknown key, or a role with no link count, is refused by name', () => {
  const s = party();
  s.colour = 'red';
  s.roles.guest.size = 3;
  delete s.roles.host.most;
  const errors = shortErrors(s);
  assert.ok(errors.some((e) => e.path === 'colour' && /unknown key/.test(e.reason)), JSON.stringify(errors));
  assert.ok(errors.some((e) => e.path === 'roles.guest.size' && /unknown key/.test(e.reason)));
  assert.ok(errors.some((e) => e.path === 'roles.host.most' && /link's most/.test(e.reason)));
  const t = party();
  t.roles.guest.places = {in: 'here', posture: 'lie', within_mm: 6000};
  t.forms = {join_host: {}};
  const more = shortErrors(t);
  assert.ok(more.some((e) => e.path === 'roles.guest.places.posture'));
  assert.ok(more.some((e) => e.path === 'forms.join_host'));
});

test('the "from" key: accepted, checked, and in no hash', () => {
  const e = expand(party(), {from: 'content/activities/party.json'});
  assert.equal(Object.keys(e)[0], 'from');
  assert.deepEqual(validateEntry(e), []);
  assert.ok(validateEntry({...e, from: 'elsewhere.json'}).some((x) => x.path === 'from'));
  const {from, ...bare} = e;
  assert.equal(from, 'content/activities/party.json');
  const a = hashKinds([e]).get('eden:party'), b = hashKinds([bare]).get('eden:party');
  assert.equal(a.hash, b.hash);
  assert.equal(a.beside, b.beside);
});

test('A2: the cases written for each of the four pass the rules', () => {
  const entries = ['party', 'shared_meal', 'card_game', 'hall_lecture'].map((n) => expandFile(join(ACTIVITIES_DIR, `${n}.json`)).entry);
  const dir = mkdtempSync(join(tmpdir(), 'activity-cases-'));
  mkdirSync(join(dir, 'effects'));
  for (const e of entries) {
    const {rules, effects} = casesOf(e);
    const local = e.kind.split(':')[1];
    writeFileSync(join(dir, `${local}.json`), JSON.stringify(rules));
    writeFileSync(join(dir, 'effects', `${local}.json`), JSON.stringify(effects));
  }
  // the forms whose cases the tool cannot write (the meal's bread, #8301) bring their own, written by hand
  for (const f of ['shared_meal_bread.json', 'effects/shared_meal_bread.json']) writeFileSync(join(dir, f), readFileSync(join(CASES_DIR, f)));
  const v = provenCases(entries, {cases: dir});
  assert.deepEqual(v.findings, []);
  assert.ok(v.ok && v.rule_cases >= 20 && v.effect_cases >= 16);
});

test('A4: --check fails when a written entry differs from its short file, or its short file is gone', () => {
  const root = mkdtempSync(join(tmpdir(), 'activity-check-'));
  const activities = join(root, 'activities'), kinds = join(root, 'kinds');
  mkdirSync(activities);
  const s = {...party(), kind: 'test:party_copy'};
  writeFileSync(join(activities, 'party_copy.json'), JSON.stringify(s, null, 2));
  const w = write(join(activities, 'party_copy.json'), {out: join(kinds, 'party'), cases: join(root, 'cases'), activities});
  assert.ok(w.ok, JSON.stringify(w));
  assert.deepEqual(check({activities, kinds}).flatMap((r) => r.differences), []);
  // The entry edited by hand.
  const file = join(kinds, 'party', 'party_copy.json');
  const text = readFileSync(file, 'utf8');
  writeFileSync(file, text.replace('"most": 12', '"most": 13'));
  assert.match(check({activities, kinds})[0].differences[0], /not the expansion/);
  // The short file edited, the entry not written again.
  writeFileSync(file, text);
  writeFileSync(join(activities, 'party_copy.json'), JSON.stringify({...s, card: 'Another sentence.'}, null, 2));
  assert.match(check({activities, kinds})[0].differences[0], /not the expansion/);
  // A hand-written entry is never overwritten.
  writeFileSync(file, JSON.stringify({...JSON.parse(text), from: undefined}));
  assert.equal(write(join(activities, 'party_copy.json'), {out: join(kinds, 'party'), cases: join(root, 'cases'), activities}).ok, false);
  // The short file gone.
  writeFileSync(file, text);
  const other = join(root, 'empty');
  mkdirSync(other);
  assert.match(check({activities: other, kinds})[0].differences[0], /is gone/);
});

test('#6760: standing places on open ground expand to their hand-written entries, with no form and no case', () => {
  const rows = check().filter((r) => ['group_jumping_jacks', 'nod_to_each_other'].some((n) => r.file === `content/activities/${n}.json`));
  assert.equal(rows.length, 2);
  for (const r of rows) assert.deepEqual(r.differences, [], r.file);
  const s = JSON.parse(readFileSync(join(ACTIVITIES_DIR, 'group_jumping_jacks.json'), 'utf8'));
  const e = expand(s);
  assert.deepEqual(e.forms, {});
  // #6481: its participants stand in rows sized by who joined, the starter (no shape of its own) in them too.
  assert.deepEqual(e.roles.participant.places, {in: 'here', within_mm: 5000, shape: 'rows', apart_mm: 1500});
  assert.deepEqual(e.roles.starter.places, {in: 'here', within_mm: 5000});
  assert.equal(e.links.participant.most, 30);
  assert.equal(e.slots, undefined);
  assert.deepEqual(validateEntry(e), []);
  for (const [bad, path] of [[{shape: 'blob'}, 'shape'], [{facing: 'partner'}, 'facing'], [{apart_mm: 0}, 'apart_mm'], [{slots: ['x']}, 'slots']]) {
    const v = structuredClone(e);
    Object.assign(v.roles.participant.places, bad);
    assert.ok(validateEntry(v).some((x) => x.path === `roles.participant.places.${path}`), JSON.stringify(bad));
  }
  const {rules, effects} = casesOf(e);
  assert.equal(rules.cases.length + effects.cases.length, 0);
  // #6481: a kind may say how long its proposal lasts, carried from the short file; it is no role.
  const lasting = expand({...s, roles: {...s.roles, lasts_s: 120}});
  assert.equal(lasting.roles.lasts_s, 120);
  assert.deepEqual(validateEntry(lasting), []);
  assert.deepEqual(casesOf(lasting), casesOf(e));
  assert.ok(validateEntry({...lasting, roles: {...lasting.roles, lasts_s: 0}}).some((x) => x.path === 'roles.lasts_s'));
  // A standing place takes no join, leave or how-to, and needs its distance.
  s.roles.starter.join = {};
  s.roles.starter.howto = {lead: 'Lead.'};
  delete s.roles.participant.places.within_mm;
  const errors = shortErrors(s);
  assert.ok(errors.some((x) => x.path === 'roles.starter.join'), JSON.stringify(errors));
  assert.ok(errors.some((x) => x.path === 'roles.starter.howto'));
  assert.ok(errors.some((x) => x.path === 'roles.participant.places.within_mm'));
});

test('#6484: a member who stays where it is (no posture, no slots) joins by the link alone, and its cases pass', () => {
  const s = JSON.parse(readFileSync(join(ACTIVITIES_DIR, 'band.json'), 'utf8'));
  const e = expand(s);
  assert.deepEqual(e.roles.player.places, {in: 'here', within_mm: 12000});
  assert.equal(e.forms.join_player.takes, undefined);
  assert.deepEqual(e.forms.join_player.steps, []);
  assert.deepEqual(e.forms.join_player.effects.map((x) => x.change), ['link']);
  assert.deepEqual(e.forms.leave_player.effects.map((x) => x.change), ['unlink']);
  assert.deepEqual(validateEntry(e), []);
  const {rules} = casesOf(e);
  assert.ok(rules.cases.some((c) => c.name === 'band/join_player_every_need_met' && c.act.args === undefined));
  assert.ok(!rules.cases.some((c) => c.name === 'band/join_player_its_place_is_taken'));
  delete s.roles.player.places.within_mm;
  assert.ok(shortErrors(s).some((x) => x.path === 'roles.player.places.within_mm'));
});

test('#8301: the activity\'s own seats: a sitting slot facing its way, got onto from its stand point on the floor', () => {
  const s = JSON.parse(readFileSync(join(ACTIVITIES_DIR, 'shared_meal.json'), 'utf8'));
  const e = expand(s);
  assert.deepEqual(e.roles.diner.places, {in: 'this', slots: ['west_1', 'west_2', 'west_3', 'east_1', 'east_2', 'east_3'], posture: 'sit'});
  assert.deepEqual(e.slots.west_1, {admits: 'body', posture: 'sit', most: 1, at_mm: [-720, 460, -400], yaw_mdeg: 90000, stand: 'by_west_1', hands_at: 'bowl_west_1'});
  // a diner's part is the table's own form, done at its own bowl
  assert.deepEqual(e.roles.diner.part, {act: 'dine', on: 'this', hands_at: 'bowl', while: {field: 'served', is: true}, on_beat: true});
  assert.deepEqual(e.forms.dine.steps, [{step: 'move', move: 'dine', at: {arg: 'bowl'}, for_s: 3600}]);
  assert.deepEqual(e.points.by_west_1, {role: 'stand', at_mm: [-1300, 0, -400], yaw_mdeg: 90000});
  assert.deepEqual(e.forms.join_diner.takes.place.select, {of: 'free_slots', in: 'this', anchor: 'me', order: 'nearest', rank: 1});
  assert.deepEqual(e.forms.join_diner.steps.map((x) => x.step), ['walk_to', 'sit']);
  assert.deepEqual(e.forms.join_diner.effects.map((x) => x.event), ['sat_down_to_eat', 'sat_down']);
  assert.deepEqual(e.forms.leave_diner.steps.map((x) => x.step), ['rise']);
  assert.deepEqual(e.forms.leave_diner.effects.map((x) => x.event), ['left_the_table', 'stood_up']);
  assert.deepEqual(validateEntry(e), []);
  // what a place's hands work at is a contact of the kind; a part on this kind gives it to an argument of type part
  const paths = (x) => validateEntry(x).map((f) => f.path);
  const notContact = structuredClone(e); notContact.slots.west_1.hands_at = 'by_west_1';
  assert.ok(paths(notContact).includes('slots.west_1.hands_at'));
  const notPart = structuredClone(e); notPart.forms.dine.takes.bowl.type = 'thing';
  assert.ok(paths(notPart).includes('roles.diner.part.hands_at'));
  const unnamed = structuredClone(e); delete unnamed.slots.east_3.hands_at;
  assert.ok(paths(unnamed).includes('roles.diner.part.hands_at'));
  const bodyForm = structuredClone(e); delete bodyForm.roles.diner.part.on;
  assert.ok(paths(bodyForm).includes('roles.diner.part.hands_at'));
  // The bread passes hand to hand (#8301): the short file's own bread places come after the roles' places, so a
  // seat's number is unchanged; a diner takes the roll into its hand and sets it down in a free bread place.
  const names = Object.keys(e.slots);
  assert.deepEqual(names.slice(0, 7), ['at_the_pot', 'west_1', 'west_2', 'west_3', 'east_1', 'east_2', 'east_3']);
  assert.deepEqual(e.slots.bread_west_b, {admits: 'thing', kinds: ['eden:bread_roll'], most: 1, at_mm: [-400, 755, -50], fits_mm: [200, 150, 300]});
  assert.deepEqual(e.forms.take_bread.steps, [{step: 'take'}]);
  assert.deepEqual(e.forms.take_bread.effects, [{change: 'reparent', what: {arg: 'bread'}, into: 'actor_hand', event: 'bread_taken'}]);
  assert.deepEqual(e.forms.pass_bread.steps, [{step: 'put', slot: {arg: 'place'}}]);
  assert.deepEqual(e.forms.pass_bread.effects, [{change: 'reparent', what: {arg: 'bread'}, into: {arg: 'place'}, event: 'bread_passed'}]);
  // the world moves the bread only in a hand: the meal's end leaves it where it is, and nothing slides it
  assert.deepEqual(e.forms.finish.effects.map((x) => x.field), ['served']);
  assert.ok(!e.looks.table.some((r) => r.do === 'slide'));
  assert.ok(!('passed' in e.state));
  // a slot of the short file's own never takes a role's place by its name
  const clash = structuredClone(s); clash.slots.west_1 = clash.slots.bread_west_a;
  assert.deepEqual(shortErrors(clash).map((x) => x.path), ['slots.west_1']);
  const badSlot = structuredClone(s); badSlot.slots.bread_west_a.admits = 'nothing';
  assert.ok(paths(expand(badSlot)).includes('slots.bread_west_a.admits'));
  // A seat needs its stand point on the floor; a standing place has none, and no posture but sit is a seat.
  const bad = structuredClone(s);
  delete bad.roles.diner.places.slots.west_1.stand_mm;
  bad.roles.diner.places.slots.west_2.stand_mm = [-1300, 200, 300];
  assert.deepEqual(shortErrors(bad).map((x) => x.path), ['roles.diner.places.slots.west_1.stand_mm', 'roles.diner.places.slots.west_2.stand_mm']);
  const lie = structuredClone(s);
  lie.roles.diner.places.posture = 'lie';
  assert.ok(shortErrors(lie).some((x) => x.path === 'roles.diner.places.posture'));
  const standing = structuredClone(s);
  delete standing.roles.diner.places.posture;
  assert.ok(shortErrors(standing).some((x) => x.path === 'roles.diner.places.slots.west_1.stand_mm' && /unknown key/.test(x.reason)));
});

// #7244: a short file's own forms get their cases too, so a next small kind is one file and a green prove.
const OWN = {
  format: 'souls-activity/1', kind: 'eden:test_toast', card: 'A bottle on a tray: one proposes a toast.', category: 'celebration', synonyms: ['toast'],
  geometry: {bounds_mm: [360, 340, 360]},
  state: {raised: {n: 1, type: 'bool', default: false, audience: {rule: 'everyone'}}},
  roles: {
    proposer: {need: 'replaceable', most: 1, places: {in: 'here', within_mm: 15000}},
    guest: {need: 'optional', open: true, most: 30, places: {in: 'here', within_mm: 15000}},
  },
  forms: {
    raise: {who: {link: 'proposer'}, starts: 'act', needs: [{need: 'state', field: 'raised', is: false}], steps: [],
      effects: [{change: 'set', field: 'raised', to: true, event: 'toast_raised'}, {change: 'timer', form: 'lower', after_us: 6000000, event: 'toast_timed'}]},
    lower: {who: 'world', starts: 'timer', needs: [{need: 'state', field: 'raised', is: true}], steps: [],
      effects: [{change: 'set', field: 'raised', to: false, event: 'toast_lowered'}]},
  },
};

test('#7244: each form a short file adds gets a rule case per need and an effect case, and they pass the rules', () => {
  const e = expand(OWN);
  assert.deepEqual(validateEntry(e), []);
  const {rules, effects, skipped} = casesOf(e);
  assert.deepEqual(skipped, []);
  for (const f of ['raise', 'lower']) {
    assert.ok(rules.cases.some((c) => c.name === `test_toast/${f}_every_need_met` && c.expect.verdict === 'yes'), f);
    assert.ok(rules.cases.some((c) => c.act.form === f && c.expect.need === 0 && c.expect.reason === 'field_differs'), f);
    assert.ok(effects.cases.some((c) => c.name === `test_toast/${f}`), f);
  }
  // A bool's change is stored 1 or 0, and the timer is an event with no change and one entry of `timers`.
  const raised = effects.cases.find((c) => c.name === 'test_toast/raise').do[0].expect;
  assert.deepEqual(raised.changes, [{change: 'set', node: 't1', field: 'raised', n: 1, to: 1}]);
  assert.deepEqual(raised.events, [{event: 'eden:toast_raised', node: 't1', changes: [0]}, {event: 'eden:toast_timed', node: 't1', changes: []}]);
  assert.deepEqual(raised.timers, [{node: 't1', form: 'lower', after_us: 6000000, event: 1}]);
  const dir = mkdtempSync(join(tmpdir(), 'activity-own-'));
  mkdirSync(join(dir, 'effects'));
  writeFileSync(join(dir, 'test_toast.json'), JSON.stringify(rules));
  writeFileSync(join(dir, 'effects', 'test_toast.json'), JSON.stringify(effects));
  const v = provenCases([e], {cases: dir});
  assert.deepEqual(v.findings, []);
});

test('#7244: a form whose cases it cannot write is named with why; one with cases in another file is left to them', () => {
  const s = structuredClone(OWN);
  s.forms.pour = {who: 'anyone', starts: 'act', needs: [{need: 'hand', hand: 'free'}], steps: [], effects: [{change: 'set', field: 'raised', to: false, event: 'poured'}]};
  const {skipped} = casesOf(expand(s));
  assert.deepEqual(skipped.map((x) => x.form), ['pour']);
  assert.match(skipped[0].why, /need 0 \(hand\)/);
  const root = mkdtempSync(join(tmpdir(), 'activity-write-'));
  const acts = join(root, 'activities'), out = join(root, 'kinds'), cases = join(root, 'cases');
  mkdirSync(acts); mkdirSync(join(cases, 'effects'), {recursive: true});
  writeFileSync(join(acts, 'test_toast.json'), JSON.stringify(OWN));
  const hand = casesOf(expand(OWN)).rules.cases.filter((c) => c.act.form === 'raise');
  writeFileSync(join(cases, 'test_toast_raise.json'), JSON.stringify({format: 'souls-form-cases/1', cases: hand}));
  // #8533: left to the other file only when it also does the form in an effect case
  const handDone = casesOf(expand(OWN)).effects.cases.filter((c) => c.do.some((d) => d.act.form === 'raise'));
  writeFileSync(join(cases, 'effects', 'test_toast_raise.json'), JSON.stringify({format: 'souls-effect-cases/1', cases: handDone}));
  const w = write(join(acts, 'test_toast.json'), {out, cases, activities: acts});
  assert.ok(w.ok, JSON.stringify(w));
  const mine = JSON.parse(readFileSync(join(cases, 'test_toast.json'), 'utf8')).cases;
  assert.ok(!mine.some((c) => c.act.form === 'raise'));
  assert.ok(mine.some((c) => c.act.form === 'lower'));
});

test('#7244: the hand-written party has its cases, and they pass', () => {
  const e = JSON.parse(readFileSync(new URL('../../content/kinds/celebration/party.json', import.meta.url), 'utf8'));
  const v = provenCases([e]);
  assert.deepEqual(v.findings, []);
  assert.ok(v.rule_cases >= 6 && v.effect_cases >= 4);
});

test('#8533: a form another file names only in a refusal (the meal\'s world-timer finish) still gets its cases here, so prove passes', () => {
  const dir = mkdtempSync(join(tmpdir(), 'activity-written-'));
  const out = join(dir, 'kinds'), cases = join(dir, 'cases');
  mkdirSync(join(cases, 'effects'), {recursive: true});
  // the bread's hand file gives every-need-met and effect cases: left to it; #8183's file only refuses finish
  for (const f of ['shared_meal_bread.json', 'effects/shared_meal_bread.json', 'fix_sets_state.json']) writeFileSync(join(cases, f), readFileSync(join(CASES_DIR, f)));
  const r = write(join(ACTIVITIES_DIR, 'shared_meal.json'), {out, cases});
  assert.ok(r.ok, JSON.stringify(r));
  const rules = JSON.parse(readFileSync(join(cases, 'shared_meal.json'), 'utf8')).cases.map((c) => c.name);
  assert.ok(rules.includes('shared_meal/finish_every_need_met') && !rules.some((n) => n.includes('pass_bread')), rules.join(', '));
  const v = provenCases([JSON.parse(readFileSync(join(out, 'shared_meal.json'), 'utf8'))], {cases});
  assert.deepEqual(v.findings, []);
});
