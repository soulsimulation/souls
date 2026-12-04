import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { CASES } from './cases.mjs';
import { commandFrom, lineFor, metresTo, sceneOf } from './join-once.mjs';

const entryOf = (c) => JSON.parse(readFileSync(join(REPO_ROOT, c.entry), 'utf8'));

test('#5381: the meal has a talk\'s shape: a required cook at a place in the thing, diners who sit near, one form in and one out each', () => {
  const e = entryOf(CASES.meal);
  assert.deepEqual(e.roles.cook, { need: 'required', places: { in: 'this', slots: ['at_the_pot'] } });
  assert.equal(e.slots.at_the_pot.at_mm[1], 0, 'the cook stands at floor height');
  assert.deepEqual(e.roles.diner, { need: 'optional', places: { in: 'here', posture: 'sit', within_mm: 6000 } });
  const links = (f, change) => (f.effects ?? []).filter((x) => x.change === change && x.from === 'actor').map((x) => x.link);
  for (const [role, enter, exit] of [['cook', 'take_the_pot', 'step_away_from_the_pot'], ['diner', 'sit_down_to_eat', 'leave_the_table']]) {
    assert.equal(e.forms[enter].who, 'anyone');
    assert.deepEqual(links(e.forms[enter], 'link'), [role]);
    assert.deepEqual(e.forms[exit].who, { link: role });
    assert.deepEqual(links(e.forms[exit], 'unlink'), [role]);
  }
});

// The cook's line from the first walk's own look (id replaced): the lead role by name, a plain join last.
const LINE = 'the shared meal (m1-2, 3.2 m) has free places: cook, diner (4). Joining walks you to your place and you stay until you send `leave m1-2`: `join m1-2 cook` or `join m1-2`';

test('#5381: each seat takes its one command from the line its look gives; a plain join never takes the cook', () => {
  assert.equal(lineFor({ to_join: ['a dance (n9, 8 m)', LINE] }, 'm1-2'), LINE);
  assert.equal(lineFor({ to_join: [LINE] }, 'm1'), null, 'an id is matched whole');
  assert.equal(commandFrom(LINE, 'cook'), 'join m1-2 cook');
  assert.equal(commandFrom(LINE), 'join m1-2');
  const taken = 'the shared meal (m1-2, 3.2 m, cook Cook) has free places: diner (3). Joining walks you to your place and you stay until you send `leave m1-2`: `join m1-2`';
  assert.equal(commandFrom(taken, 'cook'), null, 'a taken cook has no command');
  assert.equal(commandFrom(taken), 'join m1-2');
});

test('#5381: the meal world is the core kit\'s benches and the meal drawn from its own entry, and nothing else', () => {
  const { template, map, entry } = sceneOf(CASES.meal);
  const ops = template.batches[0].ops;
  assert.deepEqual(ops.filter((o) => o.op === 'define').map((o) => o.def.name), ['core-shared_meal']);
  assert.deepEqual(ops.filter((o) => o.op === 'place').map((o) => o.def), ['core/shared_meal@1', 'core/bench@1', 'core/bench@1']);
  assert.deepEqual(map.rows.map((r) => r.def).sort(), ['core/bench@1', 'core/shared_meal@1']);
  assert.equal(map.rows.find((r) => r.def === 'core/shared_meal@1').entry, entry.kind);
});

test('#5382: the party has the same shape: a required host at the cake in the thing, guests who sit near, one form in and one out each', () => {
  const e = entryOf(CASES.party);
  assert.deepEqual(e.roles.host, { need: 'required', places: { in: 'this', slots: ['at_the_cake'] } });
  assert.equal(e.slots.at_the_cake.at_mm[1], 0, 'the host stands at floor height');
  assert.deepEqual(e.roles.guest, { need: 'optional', places: { in: 'here', posture: 'sit', within_mm: 6000 } });
  const links = (f, change) => (f.effects ?? []).filter((x) => x.change === change && x.from === 'actor').map((x) => x.link);
  for (const [role, enter, exit] of [['host', 'host_the_party', 'stop_hosting'], ['guest', 'join_the_party', 'leave_the_party']]) {
    assert.equal(e.forms[enter].who, 'anyone');
    assert.deepEqual(links(e.forms[enter], 'link'), [role]);
    assert.deepEqual(e.forms[exit].who, { link: role });
    assert.deepEqual(links(e.forms[exit], 'unlink'), [role]);
  }
  const { template } = sceneOf(CASES.party);
  assert.deepEqual(template.batches[0].ops.filter((o) => o.op === 'place').map((o) => o.def), ['core/party@1', 'core/bench@1', 'core/bench@1']);
});

test('#5383: the card game has the same shape: a required dealer at the deck in the thing, players who sit near, one form in and one out each', () => {
  const e = entryOf(CASES.game);
  assert.deepEqual(e.roles.dealer, { need: 'required', places: { in: 'this', slots: ['at_the_deck'] } });
  assert.equal(e.slots.at_the_deck.at_mm[1], 0, 'the dealer stands at floor height');
  assert.deepEqual(e.roles.player, { need: 'optional', places: { in: 'here', posture: 'sit', within_mm: 6000 } });
  const links = (f, change) => (f.effects ?? []).filter((x) => x.change === change && x.from === 'actor').map((x) => x.link);
  for (const [role, enter, exit] of [['dealer', 'take_the_deck', 'stop_dealing'], ['player', 'sit_in_to_play', 'leave_the_game']]) {
    assert.equal(e.forms[enter].who, 'anyone');
    assert.deepEqual(links(e.forms[enter], 'link'), [role]);
    assert.deepEqual(e.forms[exit].who, { link: role });
    assert.deepEqual(links(e.forms[exit], 'unlink'), [role]);
  }
  const { template } = sceneOf(CASES.game);
  assert.deepEqual(template.batches[0].ops.filter((o) => o.op === 'place').map((o) => o.def), ['core/card_game@1', 'core/bench@1', 'core/bench@1']);
});

test('#5430: the dance floor: a required DJ at the deck in the thing, dancers who stand on the floor\'s own spots, one form in and one out each', () => {
  const e = entryOf(CASES.dance);
  assert.deepEqual(e.roles.dj, { need: 'required', places: { in: 'this', slots: ['at_the_deck'] } });
  // #5873: 31 spots in rings round the middle, nearest first (the place budget of one kind; 120 waits for #5883).
  assert.deepEqual(e.roles.dancer.places.slots, Array.from({ length: 31 }, (_, k) => `spot_${k + 1}`));
  assert.equal(e.links.dancer.most, 31);
  assert.equal(e.roles.dancer.need, 'optional');
  for (const s of ['at_the_deck', ...e.roles.dancer.places.slots]) {
    assert.equal(e.slots[s].admits, 'body');
    assert.equal(e.slots[s].at_mm[1], 0, `${s} is at floor height`);
    assert.equal(e.points[e.slots[s].stand].role, 'stand', `${s} is a standing place`);
  }
  assert.ok(e.geometry.bounds_mm[1] < 220, 'the floor is walked over (below the lowest height a box blocks a body at)');
  // #5873: each dancer faces the middle of the floor, so the dancers make a ring: a slot's yaw turns the thing's +z, so
  // the way it faces, (sin, cos) of its yaw, points from the spot at the middle to within a degree.
  const [dx, dz] = [0, 0];
  for (const s of e.roles.dancer.places.slots) {
    const { at_mm: [x, , z], yaw_mdeg: yaw } = e.slots[s], want = Math.atan2(dx - x, dz - z), got = (yaw / 1000) * Math.PI / 180;
    assert.ok(Math.abs(Math.atan2(Math.sin(got - want), Math.cos(got - want))) < Math.PI / 180, `${s} faces the middle`);
    assert.equal(e.points[e.slots[s].stand].yaw_mdeg, yaw, `${s}: its stand point faces the same way`);
  }
  const links = (f, change) => (f.effects ?? []).filter((x) => x.change === change && x.from === 'actor').map((x) => x.link);
  for (const [role, enter, exit] of [['dj', 'play_the_deck', 'stop_playing'], ['dancer', 'join_the_dance', 'leave_the_dance']]) {
    assert.equal(e.forms[enter].who, 'anyone');
    assert.deepEqual(links(e.forms[enter], 'link'), [role]);
    assert.deepEqual(e.forms[exit].who, { link: role });
    assert.deepEqual(links(e.forms[exit], 'unlink'), [role]);
  }
  const { template } = sceneOf(CASES.dance);
  assert.deepEqual(template.batches[0].ops.filter((o) => o.op === 'place').map((o) => o.def), ['core/dance_floor@1']);
  // #5873: one command each. The dancer's join is its whole turn: walk to its spot, then existing moves, then it stays
  assert.deepEqual(CASES.dance.people.filter((p) => p.then), []);
  const steps = e.forms.join_the_dance.steps;
  assert.deepEqual(steps[0], { step: 'walk_to', point: { arg: 'spot' } });
  assert.deepEqual(steps.slice(1).map((s) => s.move), ['dance', 'jump', 'dance', 'cheer']);
  for (const s of steps.slice(1)) {
    assert.equal(s.step, 'move');
    assert.ok(existsSync(join(REPO_ROOT, 'content/moves', `${s.move}.json`)), `${s.move} is an existing move`);
  }
  assert.deepEqual(e.forms.play_the_deck.steps, [{ step: 'walk_to', point: 'at_the_deck' }], 'the DJ only walks to the deck, never a spot');
  assert.equal(e.forms.play_the_deck.takes, undefined, 'no slot argument: a bare act cannot pick a dancer\'s spot');
  assert.equal(new Set(CASES.dance.people.map((p) => p.body)).size, CASES.dance.people.length, 'each Soul in a different body');
});

test('#5380: the conference: a required speaker at the lectern, listeners who sit near, one Soul one role, listeners facing the speaker', () => {
  const e = entryOf(CASES.conference);
  assert.deepEqual(e.roles.speaker, { need: 'required', places: { in: 'this', slots: ['lectern'] } });
  assert.equal(e.roles.listener.places.posture, 'sit');
  // one Soul, one role (#5788: a listener took the lectern): each joining form needs the actor off the other role
  assert.deepEqual(e.forms.take_the_lectern.needs.at(-1), { need: 'unlinked', link: 'listener', end: 'actor' });
  assert.deepEqual(e.forms.attend.needs.at(-1), { need: 'unlinked', link: 'speaker', end: 'actor' });
  // the speaker's place in the case is the entry's stand point (the thing is not turned)
  const stand = e.points[e.slots.lectern.stand].at_mm, [sx, sz] = CASES.conference.speaker;
  assert.equal(CASES.conference.thing.r, undefined);
  assert.deepEqual([sx, sz], [CASES.conference.thing.p[0] + stand[0] / 1000, CASES.conference.thing.p[2] + stand[2] / 1000]);
  // every bench seat faces the speaker within 10 degrees: a seat sits at the bench's slot offset and faces the bench's +z,
  // (sin, cos) of its turn (the meal's benches, a quarter turn, face their table)
  const bench = JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds/seating/bench.json'), 'utf8'));
  for (const b of CASES.conference.seats) {
    for (const s of Object.values(bench.slots)) {
      const [ox, , oz] = s.at_mm.map((v) => v / 1000), x = b.p[0] + ox * Math.cos(b.r) + oz * Math.sin(b.r), z = b.p[2] - ox * Math.sin(b.r) + oz * Math.cos(b.r);
      const off = Math.atan2(Math.sin(b.r - Math.atan2(sx - x, sz - z)), Math.cos(b.r - Math.atan2(sx - x, sz - z)));
      assert.ok(Math.abs(off) < (10 * Math.PI) / 180, `${b.name}: a seat ${((off * 180) / Math.PI).toFixed(1)} degrees off the speaker`);
    }
  }
  // the speaker keeps the default body (#5848: every preset is too large for the lectern); each listener wears its own
  const people = CASES.conference.people;
  assert.equal(people.find((p) => p.role === 'speaker').body, undefined);
  assert.equal(new Set(people.filter((p) => !p.role).map((p) => p.body)).size, 3);
  const { template } = sceneOf(CASES.conference);
  assert.deepEqual(template.batches[0].ops.filter((o) => o.op === 'place').map((o) => o.def), ['core/screen_lecture@1', 'core/bench@1', 'core/bench@1']);
});

test('#5881: one lecture with any aid beside it: each aid shows and clears from afar and draws what it shows', () => {
  const variants = ['lecture', 'lecture-whiteboard', 'lecture-tv', 'lecture-projector'].map((n) => CASES[n]);
  assert.deepEqual(variants.map((c) => c.aids.map((a) => a.entry)), [[], ['content/kinds/signage/wall_board.json'],
    ['content/kinds/music/television.json'], ['content/kinds/signage/projector_screen.json']]);
  for (const c of variants) {
    // the one lecture, never a copy per aid; the aid is its own thing beside it
    assert.equal(c.entry, 'content/kinds/hall/lecture.json');
    const { template, map } = sceneOf(c);
    assert.deepEqual(template.batches[0].ops.filter((o) => o.op === 'place').map((o) => o.def),
      ['core/hall_lecture@1', ...c.aids.map((a) => `core/${a.entry.split('/').at(-1).replace('.json', '')}@1`), 'core/bench@1', 'core/bench@1']);
    for (const a of [{ entry: c.entry }, ...c.aids]) {
      const kind = JSON.parse(readFileSync(join(REPO_ROOT, a.entry), 'utf8')).kind;
      assert.equal(map.rows.filter((r) => r.kind === kind && r.entry === kind).length, 1, `the map names ${kind}'s own entry`);
    }
    const speaker = c.people.find((p) => p.role === 'speaker');
    assert.equal(speaker.body, undefined, 'the speaker keeps the default body (#5848)');
    assert.equal(new Set(c.people.filter((p) => !p.role).map((p) => p.body)).size, 3);
    for (const a of c.aids) {
      const e = JSON.parse(readFileSync(join(REPO_ROOT, a.entry), 'utf8'));
      const { show, clear } = e.forms, field = show.effects[0].field;
      // one aimed point at the aid made from where the body stands (#5063): the speaker never leaves the lectern
      for (const f of [show, clear]) assert.deepEqual(f.steps, [{ step: 'move', move: 'point', at: f.steps[0].at, from: 'here' }]);
      assert.deepEqual(show.effects[0], { change: 'set', field, to: { arg: 'words' }, event: 'shown' });
      assert.deepEqual(clear.effects, [{ change: 'set', field, to: null, event: 'cleared' }]);
      assert.equal(e.looks.shape.faces.filter((f) => f.shows === field).length, 1, `${e.kind} draws ${field}`);
      assert.deepEqual(speaker.then.slice(0, 2), ['act', 'show:{aid}']);
      assert.deepEqual(speaker.beforeLeave, ['act', 'clear:{aid}', '--wait']);
    }
  }
});

test('#5381: how far a thing is, read from look\'s here list', () => {
  assert.equal(metresTo({ here: ['bench-west (n2, 1.3 m)', 'meal-table (n1, 5.4 m)'] }, 'n1'), 5.4);
  assert.equal(metresTo({ here: ['meal-table (n10, 5.4 m)'] }, 'n1'), null);
});
