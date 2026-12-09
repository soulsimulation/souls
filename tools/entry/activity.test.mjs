// An activity from a short file (#6478): the four short files expand to their hand-written entries, apart from form
// names; a bad short file is refused by name; --check fails when a written entry and its short file differ.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {ACTIVITIES_DIR, casesOf, check, expand, expandFile, shortErrors, write} from './activity.mjs';
import {hashKinds, validateEntry} from './format.mjs';
import {provenCases} from './prove.mjs';

const party = () => JSON.parse(readFileSync(join(ACTIVITIES_DIR, 'party.json'), 'utf8'));

test('A1: each short file expands to its hand-written entry, apart from form names and key order', () => {
  const rows = check();
  const mine = rows.filter((r) => ['party', 'shared_meal', 'card_game', 'hall_lecture'].some((n) => r.file === `content/activities/${n}.json`));
  assert.equal(mine.length, 4);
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
