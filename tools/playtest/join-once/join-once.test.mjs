import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { CASES } from './cases.mjs';
import { commandFrom, floorOf, heldOf, lineFor, metresTo, publishedEnd, sceneOf } from './join-once.mjs';

const entryOf = (c) => JSON.parse(readFileSync(join(REPO_ROOT, c.entry), 'utf8'));

test('#5381: the meal has a talk\'s shape: a required cook at a place in the thing, diners who sit near, one form in and one out each', () => {
  const e = entryOf(CASES.meal);
  assert.deepEqual(e.roles.cook, { need: 'required', leads: ['diner'], places: { in: 'this', slots: ['at_the_pot'] } });
  assert.equal(e.slots.at_the_pot.at_mm[1], 0, 'the cook stands at floor height');
  // #8131: diners are the open role and eat while the meal is served; #8357: each diner's hand goes to its own bowl
  assert.deepEqual(e.roles.diner, { need: 'optional', open: true, part: { act: 'dine', on: 'this', hands_at: 'bowl', while: { field: 'served', is: true }, on_beat: true }, places: { in: 'this', slots: ['west_1', 'west_2', 'west_3', 'east_1', 'east_2', 'east_3'], posture: 'sit' } });
  const links = (f, change) => (f.effects ?? []).filter((x) => x.change === change && x.from === 'actor').map((x) => x.link);
  for (const [role, enter, exit] of [['cook', 'join_cook', 'leave_cook'], ['diner', 'join_diner', 'leave_diner']]) {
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

test('#5381: the meal world is the meal drawn from its own entry, its places its own (#8301), and nothing else', () => {
  const { template, map, entry } = sceneOf(CASES.meal);
  const ops = template.batches[0].ops;
  assert.deepEqual(ops.filter((o) => o.op === 'define').map((o) => o.def.name), ['core-shared_meal']);
  assert.deepEqual(ops.filter((o) => o.op === 'place').map((o) => o.def), ['core/shared_meal@1']);
  assert.deepEqual(map.rows.map((r) => r.def).sort(), ['core/shared_meal@1']);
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
  // #8133: the DJ's part, `play_music` on the beat (a band player's, #8134) while the music plays, as the dancers' is their dance
  assert.deepEqual(e.roles.dj, { need: 'required', leads: ['dancer'], part: { act: 'play_music', while: { field: 'playing', is: true }, on_beat: true }, places: { in: 'this', slots: ['at_the_deck'] } });
  // #5883: one standing slot of 120 places on the floor (E16, a grid apart_mm apart inside its fits_mm), all facing
  // the deck; the kind's budget of 64 points and slots no longer limits the dancers.
  assert.deepEqual(e.roles.dancer.places.slots, ['on_the_floor']);
  assert.equal(e.links.dancer.most, 120);
  assert.equal(e.slots.on_the_floor.most, 120);
  assert.ok(e.slots.on_the_floor.apart_mm >= 560, 'places at least a body apart');
  assert.equal(e.roles.dancer.need, 'optional');
  for (const s of ['at_the_deck', ...e.roles.dancer.places.slots]) {
    assert.equal(e.slots[s].admits, 'body');
    assert.equal(e.slots[s].at_mm[1], 0, `${s} is at floor height`);
    assert.equal(e.points[e.slots[s].stand].role, 'stand', `${s} is a standing place`);
  }
  assert.ok(e.geometry.bounds_mm[1] < 220, 'the floor is walked over (below the lowest height a box blocks a body at)');
  // The dancers face the deck: the floor slot's yaw turns the thing's +z toward the deck's side (-z), and the deck is
  // in front of the floor's places, clear of them.
  assert.equal(e.slots.on_the_floor.yaw_mdeg, 180000);
  assert.ok(e.slots.at_the_deck.at_mm[2] < -e.slots.on_the_floor.fits_mm[2] / 2, 'the DJ stands beyond the dancers\' places');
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
  // #8306: the deck is the form's slot argument, its one choice, so the DJ's role ends when it steps off the deck
  assert.deepEqual(e.forms.play_the_deck.steps, [{ step: 'walk_to', point: { arg: 'place' } }], 'the DJ only walks to its place');
  assert.deepEqual(Object.keys(e.forms.play_the_deck.takes), ['place']);
  assert.deepEqual(e.forms.play_the_deck.takes.place.of, ['at_the_deck'], 'its one choice: a bare act cannot pick a dancer\'s spot');
  assert.equal(new Set(CASES.dance.people.map((p) => p.body)).size, CASES.dance.people.length, 'each Soul in a different body');
});

test('#5380: the conference: a required speaker at the lectern, listeners who sit near, one Soul one role, listeners facing the speaker', () => {
  const e = entryOf(CASES.conference);
  assert.deepEqual(e.roles.speaker, { need: 'required', leads: ['listener'], places: { in: 'this', slots: ['lectern'] } });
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

test('#6091: the panel: two speakers, a moderator and three listeners pass the floor, one of them silent while it holds it', () => {
  const c = CASES.panel, e = entryOf(c);
  assert.equal(e.kind, 'eden:hall_panel');
  assert.equal(e.roles.speaker.need, 'required');
  assert.equal(e.roles.moderator.need, 'replaceable');
  assert.equal(e.roles.listener.need, 'optional');
  assert.equal(e.roles.now.floor, 'floor');
  assert.equal(e.links.floor.most, 1);
  // the floor is whoever took it last: taking it takes it down from all, then links the actor (#6092)
  assert.deepEqual(e.forms.take_the_floor.effects.map((x) => [x.change, x.from]), [['unlink', 'all'], ['link', 'actor']]);
  assert.deepEqual(e.forms.take_the_floor.who, { link: 'speaker' });
  assert.deepEqual(e.forms.open_the_floor.who, { link: 'moderator' });
  // one command each: the speakers and the moderator by role, the listeners by the plain join
  assert.deepEqual(c.people.map((p) => p.role ?? null), ['speaker', 'speaker', 'moderator', null, null, null]);
  // each Soul looks different: the speakers keep the default body (#5848), each with its own look; the others a preset
  const looks = c.people.map((p) => p.body ?? `default:${p.look}`);
  assert.equal(new Set(looks).size, c.people.length, 'each Soul in a different body');
  for (const p of c.people.filter((x) => x.role === 'speaker')) assert.ok(p.look && !p.body, `${p.name} keeps the default body with a look`);
  // the turns, replayed on the floor's own rule: each expected holder follows from the one before
  let floor = 'open', passes = 0, silent = null, takenFromSilent = false;
  for (const t of c.turns) {
    const by = c.people.find((p) => p.name === t.person);
    if (t.silent) { assert.equal(floor, t.person, 'a Soul goes silent while it holds the floor'); silent = t.person; continue; }
    if (t.back) { assert.equal(silent, t.person); silent = null; continue; }
    assert.notEqual(t.person, silent, 'a silent Soul sends nothing');
    const form = t.words[1].split(':')[0], was = floor;
    assert.ok(e.forms[form], `${form} is a form of the panel`);
    floor = form === 'take_the_floor' ? t.person : 'open';
    if (form === 'take_the_floor') assert.equal(by.role, 'speaker');
    if (form === 'open_the_floor') assert.equal(by.role, 'moderator');
    if (form === 'take_the_floor' && was !== 'open' && was !== t.person) passes++;
    if (form === 'take_the_floor' && was === silent) takenFromSilent = true;
    assert.equal(t.floor, floor, `after ${t.person} ${form}`);
  }
  assert.ok(passes >= 2, `the floor passes between the speakers at least twice (${passes})`);
  assert.ok(takenFromSilent, 'the other speaker takes the floor from the silent one');
  assert.equal(silent, null, 'the silent one answers again before anyone leaves');
  assert.equal(c.people.find((p) => p.name === c.observer).role, 'moderator', 'the observer reads the floor and never holds it');
  const { template } = sceneOf(c);
  assert.deepEqual(template.batches[0].ops.filter((o) => o.op === 'place').map((o) => o.def), ['core/hall_panel@1', 'core/bench@1', 'core/bench@1']);
});

test('#6091: who has the floor, read from a look line', () => {
  assert.equal(floorOf('the panel (p1, 3.2 m, speakers Ada and Bo, moderator Cy, Bo has the floor) has free places: listener (2). Joining walks you to your place: `join p1 speaker` or `join p1`'), 'Bo');
  assert.equal(floorOf('you are the moderator at the panel (p1), Ada has the floor: stay as long as you like; to go: `leave p1`'), 'Ada');
  assert.equal(floorOf('you are the speaker at the panel (p1), you have the floor: stay as long as you like; to go: `leave p1`'), 'you');
  assert.equal(floorOf('you are the listener at the panel (p1), the floor is open: stay as long as you like; to go: `leave p1`'), 'open');
  assert.equal(floorOf('the hall lecture (l1, 3.2 m, speaker Sol) has free places: listener (4). `join l1`'), null, 'a lecture says nothing of a floor');
});

test('#5381: how far a thing is, read from look\'s here list', () => {
  assert.equal(metresTo({ here: ['bench-west (n2, 1.3 m)', 'meal-table (n1, 5.4 m)'] }, 'n1'), 5.4);
  assert.equal(metresTo({ here: ['meal-table (n10, 5.4 m)'] }, 'n1'), null);
});


test('#6929: every dance-over member must read the matching end and ordinary leave before leaving', () => {
  assert.equal(CASES['dance-over'].people.length, 4);
  assert.equal(CASES['dance-over'].endBeforeLeave, 'the_music_stopped');
  const id = 'dance-id', why = 'the_music_stopped';
  const event = { what: 'ended', activity: id, why, next: `it is over: \`leave ${id}\`` };
  assert.equal(publishedEnd({ events: [event] }, id, why), event);
  for (const wrong of [null, { ...event, what: 'left' }, { ...event, activity: 'other-dance' },
    { ...event, why: 'member-left' }, { ...event, next: 'act leave_the_dance:dance-id' },
    { ...event, next: undefined }]) {
    assert.equal(publishedEnd({ events: wrong ? [wrong] : [] }, id, why), null);
  }
  assert.equal(publishedEnd({}, id, why), null);
});

test('#8132: the card table: four sit in, one deals, four cards in turn round the table, and the card on top takes the pile', () => {
  const c = CASES.cards, e = entryOf(c);
  assert.equal(e.kind, 'eden:card_table');
  assert.equal(e.roles.player.open, true, 'a plain join takes a seat');
  assert.equal(e.links.player.most, c.people.length);
  assert.deepEqual(e.roles.now, { floor: 'turn', stage: 'phase' });
  assert.equal(new Set(c.people.map((p) => p.body ?? `default:${p.look ?? ''}`)).size, c.people.length, 'each Soul looks different');
  assert.ok(c.people.every((p) => !p.body), 'all on the humanoid body, whose hands hold the cards');
  // the turns, replayed on the entry's own rules: the turn passes in joining order, the last card's player takes the pile
  const order = c.people.map((p) => p.name), observer = c.observer;
  let turn = null, top = null, pile = 0, winner = null;
  for (const t of c.turns) {
    const form = t.words[1].split(':')[0];
    assert.ok(e.forms[form], `${form} is a form of the card table`);
    if (form === 'deal') { assert.equal(turn, null); turn = t.person; pile = 0; }
    if (form === 'play_card') { assert.equal(turn, t.person, `${t.person} plays on its own turn`); assert.ok(pile < 4); pile++; top = t.person; turn = order[(order.indexOf(t.person) + 1) % order.length]; }
    if (form === 'take_the_pile') { assert.equal(top, t.person, 'the card on top takes the pile'); assert.equal(pile, 4); winner = t.person; turn = null; }
    if (t.floor) assert.equal(t.floor, turn === observer ? 'you' : turn, `after ${t.person} ${form}`);
  }
  assert.equal(pile, 4, 'four cards, one each');
  assert.equal(winner, 'Dov');
  assert.deepEqual(c.turns.at(-1).inspect.linked.winner, [winner], 'the winner is read from the table after the last turn');
  assert.deepEqual(c.turns.at(-1).inspect.linked.player, order, 'the players in joining order');
  const { template } = sceneOf(c);
  assert.deepEqual(template.batches[0].ops.filter((o) => o.op === 'place').map((o) => o.def), ['core/card_table@1']);
  // #8219: the hand each holds is the table's own kind, made by its sit-in in a hand and given back by its leave; a hand
  // of cards a creator placed is another kind, kept for ever, which the table neither makes nor takes
  assert.ok(e.forms.sit_in.effects.some((x) => x.change === 'create' && x.kind === c.holds && x.into === 'actor_hand'), 'sitting in deals a hand of cards into a hand');
  assert.ok(e.forms.sit_in.needs.some((n) => n.need === 'hand' && n.free === true), 'with both hands full, sitting in is refused with a reason');
  // #8854: every card is in one place: the hand comes out of the pack, and what is left of it goes back first
  const dealt = e.forms.sit_in.effects.find((x) => x.change === 'create').set.find((x) => x.field === 'cards').to;
  assert.equal(e.forms.sit_in.effects.find((x) => x.change === 'set' && x.field === 'cards')?.by, -dealt, 'sitting in takes the hand out of the pack');
  const out = e.forms.leave.effects, back = out.findIndex((x) => x.change === 'transfer' && x.from?.held === c.holds && x.into === 'this');
  assert.ok(back >= 0 && back < out.findIndex((x) => x.change === 'remove'), 'leaving puts the cards back in the pack before the hand is taken');
  assert.ok(e.forms.leave.effects.some((x) => x.change === 'remove' && x.what?.held === c.holds), 'leaving gives the hand back');
  const kindAt = (f) => JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds/games', f), 'utf8'));
  assert.equal(kindAt('table_hand.json').kind, c.holds);
  assert.deepEqual(kindAt('table_hand.json').loose, { ever: true }, 'a table hand put down stays: its cards came out of the pack (#8854)');
  assert.deepEqual(kindAt('card_hand.json').loose, { ever: true }, 'a placed hand of cards is kept for ever, however it is taken up');
  assert.ok(!JSON.stringify(e.forms).includes('eden:card_hand'), 'the table names no placed hand of cards');
  assert.deepEqual(heldOf({ holding: [{ id: 'n1', kind: `${c.holds}@3` }, { id: 'n2', kind: 'eden:cup@1' }] }, c.holds).map((h) => h.id), ['n1']);
  assert.deepEqual(heldOf({ holding: 'nothing' }, c.holds), []);
});
