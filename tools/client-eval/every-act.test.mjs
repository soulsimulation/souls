import { test } from 'node:test';
import assert from 'node:assert/strict';
import { judge, kindWords, markdown, offerTogether, summary, RULES } from './every-act.mjs';

test('kindWords: a kind as an agent says it', () => {
  assert.equal(kindWords('eden:floor_lamp'), 'floor lamp');
  assert.equal(kindWords('core:bench-seat'), 'bench seat');
});

test('judge: done, a stated rule, and each defect', () => {
  assert.deepEqual(judge({ phase: 'done' }), { result: 'done', phase: 'done' });
  assert.equal(judge({ phase: 'running' }).result, 'done');
  assert.deepEqual(judge({ hang: true }).why, 'hang');
  const rule = Object.keys(RULES)[0];
  assert.equal(judge({ phase: 'refused', code: rule, detail: 'who may: whoever holds it', try: { act: 'take:a-1' } }).result, 'refused');
  assert.equal(judge({ phase: 'refused', code: 'made-up-code', detail: 'a reason' }).why, 'unruled-refusal');
  assert.equal(judge({ phase: 'refused', code: rule }).why, 'no-usable-reason', 'a code with no detail and no try is not usable');
  assert.equal(judge({ ok: false }).why, 'no-reason');
});

test('summary and markdown: shares and defect causes', () => {
  const rows = [
    { kind: 'k:a', thing: 'a-1', act: 'x', result: 'done' },
    { kind: 'k:a', thing: 'a-1', act: 'y', result: 'refused', code: Object.keys(RULES)[0], reason: 'who may' },
    { kind: 'k:b', thing: 'b|1', act: 'z', result: 'defect', why: 'unruled-refusal', code: 'odd', reason: 'r' },
    { kind: 'k:b', thing: 'b|1', act: 'w', result: 'defect', why: 'hang', reason: 'no answer' },
  ];
  const s = summary(rows);
  assert.deepEqual([s.tries, s.kinds, s.done, s.refused, s.defect], [4, 2, 1, 1, 2]);
  assert.deepEqual(s.defectCauses, { odd: 1, hang: 1 });
  const md = markdown(rows, s);
  assert.match(md, /done 1 \(25%\), refused by a stated rule 1 \(25%\), defect 2 \(50%\)/);
  assert.match(md, /\| k:b \| b\\\|1 \| z \| defect \| odd; r \|/);
});

test('judge: a rule the client checked on the Soul\'s machine, an act offered to nobody, a link the Soul already is', async () => {
  const local = judge({ ok: false, code: 'stopped-locally', sent: false, dropped: [{ reason: 'field_differs', detail: { field: 'level', found: 3, wanted: { at_most: 2 } }, fix: { form: 'dim' } }] });
  assert.equal(local.result, 'refused');
  assert.equal(local.code, 'field_differs');
  assert.match(local.reason, /"field":"level".*fix: dim/);
  // #8435: a client that says the detail in words keeps R2's object as `facts`: the rules read it, the reason is the words
  const worded = (d, words, fix = null) => judge({ ok: false, code: 'stopped-locally', sent: false, dropped: [{ reason: 'field_differs', detail: words, facts: d, fix }] });
  const said = worded({ field: 'level', found: 3, wanted: { at_most: 2 } }, 'its level is 3; it must be at most 2; next: dim', { form: 'dim' });
  assert.deepEqual([said.result, said.reason], ['refused', 'its level is 3; it must be at most 2; next: dim; fix: dim']);
  assert.equal(worded({ field: 'lit', found: true, wanted: { is: false }, already: true }, 'it is already lit; nothing needs doing').result, 'refused');
  assert.equal(worded({ field: 'stage', found: 'seed', wanted: { is: 'fruiting' }, changes: { stops: { form: 'sprout', in_s: 86400, field: 'water', found: 0, wanted: { at_least: 1360000 } } } },
    'its stage is seed; it must be fruiting; the world\'s sprout in 86400 s will be refused: its water will be 0 then, and must be at least 1360000').result, 'refused');
  assert.equal(worded({ field: 'stage', found: 'seed', wanted: { is: 'bare' }, changes: { form: 'sprout', to: 'sprout', in_s: 60 } }, 'its stage is seed; it must be bare; its stage becomes sprout in 60 s, by the world\'s sprout, which is not as needed').why, 'state-no-way');
  assert.equal(judge({ phase: 'refused', code: 'not-permitted', detail: 'who may: nobody: it happens on its own' }).why, 'offered-to-nobody');
  assert.equal(judge({ phase: 'refused', code: 'already_linked', detail: 'Ada (x-4) is already a eden:sleeper of bed' }, undefined, { actor: 'Ada' }).why, 'already-its-own');
  assert.equal(judge({ phase: 'refused', code: 'already_linked', detail: 'Ada (x-4) is already a eden:sleeper of bed', try: { act: 'sit:bed-1' } }, undefined, { actor: 'Bea' }).result, 'refused');
  const { heldIds } = await import('./every-act.mjs');
  assert.deepEqual(heldIds('nothing'), []);
  assert.deepEqual(heldIds([{ id: 'a-1', name: 'pie' }, { id: 'b-2' }]), ['a-1', 'b-2']);
});

test('argsFor: an agent fills a text and a part from the offer; optional ones are left out', async () => {
  const { argsFor, optionalArgs } = await import('./every-act.mjs');
  assert.deepEqual(optionalArgs('act park:x [bike=<id>] [stand=<slot>]'), ['bike', 'stand']);
  assert.deepEqual(argsFor({ usage: 'act go_to_room:x room=<part>', params: { room: { type: 'part' } } }, [{ id: 'p-1' }]), ['room=p-1']);
  // A client that lists a part's names (soul#158) gives the first of them, never a part id (#7195).
  assert.deepEqual(argsFor({ usage: 'act go_to_room:x room=<living|kitchen>', params: { room: { type: 'part', of: ['living', 'kitchen'] } } }, [{ id: 'p-1' }]), ['room=living']);
  assert.deepEqual(argsFor({ usage: 'act write:x words=<text>', params: { words: { type: 'text' } } }), ['words=hello']);
  assert.deepEqual(argsFor({ usage: 'act park:x [stand=<slot>]', params: { stand: { type: 'slot' } } }), []);
  assert.deepEqual(argsFor({ usage: 'act take_out:x thing=<id>', params: { thing: { type: 'id' } } }), []);
});

test('argDefect: an optional argument refused as missing, a part whose names nothing lists', async () => {
  const { argDefect } = await import('./every-act.mjs');
  assert.equal(argDefect('arg-missing', 'stand', 'act park:x [bike=<id>] [stand=<slot>]').why, 'optional-arg-required');
  assert.equal(argDefect('arg-type', 'room', 'act go_to_room:x room=<part>').why, 'part-names-unlisted');
  assert.equal(argDefect('arg-missing', 'drawer', 'act open:x drawer=<part>').why, 'part-names-unlisted');
  assert.deepEqual(argDefect('arg-missing', 'thing', 'act take_out:x thing=<id>'), {}, 'an id the Soul must find is a stated rule');
});

test('finish: a running act is read to its end from its receipt', async () => {
  const { finish, finalAnswer } = await import('./every-act.mjs');
  const running = { ok: true, sequence: 7, phase: 'running', stillRunning: true };
  assert.equal(judge(running).why, 'unfinished', 'still running is not done');
  assert.equal(finalAnswer(running, { receipt: { answers: [{ answer: 'accepted' }] } }), null);
  assert.equal(finalAnswer(running, { receipt: { answers: [{ answer: 'accepted' }, { answer: 'receipt' }] } }).phase, 'done');
  const refused = finalAnswer(running, { receipt: { answers: [{ answer: 'refused', reason: 'out-of-reach', detail: '2 m' }] } });
  assert.deepEqual([refused.phase, refused.code, refused.detail], ['refused', 'out-of-reach', '2 m']);
  const reads = [{ receipt: { answers: [{ answer: 'accepted' }] } }, { receipt: { answers: [{ answer: 'accepted' }, { answer: 'receipt' }] } }];
  const seat = { cli: async () => reads.shift() };
  assert.equal((await finish(seat, running, { every: 1 })).phase, 'done');
  const lasting = await finish({ cli: async () => ({ receipt: { answers: [{ answer: 'accepted' }] } }) }, running, { ms: 0 });
  assert.deepEqual([lasting.ongoing, judge(lasting).result], [true, 'done']);
  assert.equal((await finish({ cli: async () => ({ receipt: { answers: [] } }) }, running, { ms: 0 })).hang, true);
});

test('#7569: a round blocked with words is a refusal by a stated rule; without words it stays a defect', () => {
  const blocked = (detail) => ({ phase: 'refused', code: 'round-blocked', receipt: { answers: [{ answer: 'refused', reason: 'round-blocked', ...(detail ? { detail } : {}) }] } });
  assert.deepEqual(judge(blocked('in the way: street bin 9824, 0.30 m away; stopped at (1.20, 3.40) m')).result, 'refused');
  assert.equal(judge(blocked(null)).why, 'no-usable-reason');
});

test('#7615: a kind\'s acts are set up from its entry: its Souls, its how-to\'s order and values, and the fact missing', async () => {
  const { readFileSync, mkdtempSync, mkdirSync, writeFileSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  const { planOf, soulsNeeded, argsFromFacts, entriesIn, missingSetup } = await import('./every-act.mjs');
  const chess = JSON.parse(readFileSync(new URL('../../content/kinds/games/chess_table.json', import.meta.url), 'utf8'));
  assert.equal(soulsNeeded(chess), 2, 'white and black are required roles');
  // each side taken by its own Soul, begun by the first, each move by the side that holds it
  const { plan } = planOf(chess);
  assert.deepEqual(plan.map((p) => [p.form, p.soul]), [['play_white', 0], ['play_black', 1], ['begin', 0], ['move_white', 0], ['move_black', 1]]);
  // every other offer after the how-to; a form that makes a link nobody holds goes to the next Soul, leaving comes last
  const petanque = JSON.parse(readFileSync(new URL('../../content/kinds/play/petanque_piste.json', import.meta.url), 'utf8'));
  const offers = ['gather', 'join_side_a', 'join_side_b', 'leave_side_a', 'leave_side_b', 'score_side_a', 'score_side_b'];
  assert.deepEqual(planOf(petanque, { offers, souls: 2 }).plan.map((p) => [p.form, p.soul]),
    [['join_side_a', 0], ['gather', 0], ['join_side_b', 1], ['score_side_a', 0], ['score_side_b', 1], ['leave_side_a', 0], ['leave_side_b', 1]]);
  assert.deepEqual(planOf(petanque, { offers, souls: 1 }).plan.map((p) => p.soul), [0, 0, 0, 0, 0, 0, 0], 'one Soul does all a lone Soul can');
  const offer = { usage: 'move_white:<id> from=<count> to=<count> promotion=<count>', params: { from: { type: 'count' }, to: { type: 'count' }, promotion: { type: 'count' } } };
  assert.deepEqual(argsFromFacts(chess, 'move_white', offer, [], plan[3].args), { args: ['from=12', 'to=28', 'promotion=0'], missing: null });
  // a count no how-to step gives is the missing fact, named
  const bare = structuredClone(chess);
  bare.howtos.play.steps = bare.howtos.play.steps.map(({ form }) => ({ form }));
  assert.deepEqual(argsFromFacts(bare, 'move_white', offer), { args: [], missing: "no how-to step gives move_white's from (count)" });
  // a choice takes its first value; a thing argument with no select is the missing fact
  const pick = { forms: { tune: { takes: { station: { type: 'value', of: ['jazz', 'news'] } } }, give: { takes: { to: { type: 'thing' } } } } };
  assert.deepEqual(argsFromFacts(pick, 'tune', {}), { args: ['station=jazz'], missing: null });
  assert.equal(argsFromFacts(pick, 'give', {}).missing, "give's to: a thing its entry neither selects (`select`) nor names the kind of");
  assert.equal(soulsNeeded(pick), 1);
  // the entries a Soul's client keeps, read from its home
  const home = mkdtempSync(join(tmpdir(), 'every-act-'));
  mkdirSync(join(home, '.souls', 'wren', 'kinds'), { recursive: true });
  writeFileSync(join(home, '.souls', 'wren', 'kinds', 'eden.chess_table.json'), JSON.stringify(chess));
  writeFileSync(join(home, '.souls', 'wren', 'kinds', 'note.txt'), 'not an entry');
  assert.deepEqual([...entriesIn(home).keys()], ['eden:chess_table']);
  // what counts as a refusal for missing setup
  assert.ok(missingSetup({ result: 'refused', code: 'not_linked' }));
  assert.ok(missingSetup({ result: 'refused', code: 'not-permitted', reason: 'who may: its white, and it has none now' }));
  assert.ok(!missingSetup({ result: 'refused', code: 'not-permitted', reason: 'who may: whoever holds it' }));
  const s = summary([{ kind: 'k:a', act: 'x', result: 'not-set-up', why: 'no how-to step gives x\'s n (count)' }, { kind: 'k:a', act: 'y', result: 'refused', code: 'arg-missing', reason: 'n' }]);
  assert.deepEqual([s.notSetUp, s.setupRefused], [1, 1]);
  assert.match(markdown([{ kind: 'k:a', thing: 't', act: 'x', result: 'not-set-up', why: "no how-to step gives x's n (count)" }]), /\| x \| not set up \| no how-to step gives x's n \(count\) \|/);
});

test('#6217: an activity played at a kind is offered to the second Soul, which joins by its to_join line', async () => {
  const id = 'aa-1', sent = [];
  const kinds = { ok: true, activities: [{ word: 'hug', where: 'anywhere' }, { word: 'harvest-together', where: 'at a harvest together (eden:harvest_together)' }] };
  const seat = { name: 'Wren', cli: async (...a) => (sent.push(['Wren', ...a]), a[0] === 'together' && a[1] === 'kinds' ? kinds
    : a[0] === 'look' ? { to_join: [`you are the one at the harvest together (${id}), waiting: its other; to go: \`leave ${id}\``] } : { ok: true }) };
  let looks = 0;
  const other = { name: 'Otto', cli: async (...a) => (sent.push(['Otto', ...a]), a[0] === 'look'
    ? { to_join: looks++ === 0 ? [] : looks === 2 ? [`Wren's harvest-together (act-9, 1 m, not started yet) has free places: other: \`join act-9\``] : [`you are the other at the harvest together (${id}): stay as long as you like; to go: \`leave ${id}\``] }
    : { phase: 'done' }) };
  const got = await offerTogether(seat, other, 'eden:harvest_together', id, { pause: 0 });
  assert.deepEqual(got, { word: 'harvest-together', roles: ['one', 'other'] });
  assert.ok(sent.some((s) => s.join(' ') === 'Wren together offer harvest-together Otto'));
  assert.ok(sent.some((s) => s.join(' ') === 'Otto join act-9 --wait'), 'the join is the command its line gives');
  assert.equal(await offerTogether(seat, other, 'eden:bench', id, { pause: 0 }), null, 'no activity is played at a bench');
});

test('#8123: a refusal is by a stated rule only when it names a way; today\'s `try` is words or {act}', () => {
  const refused = (code, detail, t) => judge({ phase: 'refused', code, detail, ...(t ? { try: t } : {}) });
  // a wait for a ride away, as the client gives it (a string)
  assert.equal(refused('boarding-frame-away', 'eden-balloon (a-1) is not at its stop; back in 143 s', "plan 'wait 144s' 'act board:a-1'").result, 'refused');
  assert.match(refused('boarding-frame-away', 'eden-balloon (a-1) is not at its stop; back in 143 s', "plan 'wait 144s' 'act board:a-1'").reason, /try: plan 'wait 144s'/);
  // a hand rule whose try takes something, against one whose try is another act of the same thing
  assert.equal(refused('not-permitted', 'who may: whoever holds it', { act: 'take:a-1' }).result, 'refused');
  assert.equal(refused('not-permitted', 'who may: whoever holds it', { act: 'finish:a-1' }).why, 'hand-try-elsewhere');
  assert.equal(refused('not_holding_kind', 'a watering can in hand (eden:watering_can)', { act: 'walk:a-1' }).why, 'hand-try-elsewhere');
  // empty hands needed, with the next step in words: a rule (#8122's second reading)
  assert.equal(refused('hand_not_empty', 'your hands must be empty: Put down held items before embroidery work.; next: put down what you hold').result, 'refused');
  // the name of what is missing, alone, is no reason
  assert.equal(refused('thing.none-selected', 'bowl', { act: 'take:a-1' }).why, 'no-usable-reason');
  // a state the world brings in time (a ride's trip ends), with when: a rule; one it changes but never to the state wanted, not
  assert.equal(judge({ ok: false, code: 'stopped-locally', dropped: [{ reason: 'field_differs', detail: { field: 'under_way', found: 1, wanted: { is: false }, changes: { trip_end: true, to: false, in_s: 143, met_in_s: 143 } }, fix: null }] }).result, 'refused');
  assert.equal(refused('field_differs', 'need 0 (state) {"field":"apples","found":0,"wanted":{"at_least":1},"changes":{"form":"restock","to":12,"in_s":250,"met_in_s":250}}', { act: 'take_apple:a-1' }).result, 'refused');
  assert.equal(judge({ ok: false, code: 'stopped-locally', dropped: [{ reason: 'field_differs', detail: { field: 'stage', found: 'seed', wanted: { is: 'bare' }, changes: { form: 'sprout', to: 'sprout', in_s: 60 } }, fix: null }] }).why, 'state-no-way');
  // a planter sown dry: the world names the water `sprout` will lack and what it must be, its rule (#8184)
  const dry = { form: 'sprout', in_s: 86400, field: 'water', found: 0, wanted: { at_least: 1360000 } };
  assert.equal(judge({ ok: false, code: 'stopped-locally', dropped: [{ reason: 'field_differs', detail: { field: 'stage', found: 'seed', wanted: { is: 'fruiting' }, changes: { stops: dry } }, fix: null }] }).result, 'refused');
  assert.equal(refused('field_differs', `need 0 (state) {"field":"stage","found":"seed","wanted":{"is":"fruiting"},"changes":{"stops":${JSON.stringify(dry)}}}; the world's sprout in 86400 s will be refused: its water will be 0 then, and must be at least 1360000`).result, 'refused');
  // the same in the world's words alone (#8188), and words that say no such thing are still no way
  assert.equal(refused('field_differs', "its stage is seed; it must be fruiting; the world's sprout in 86400 s will be refused: its water will be 0 then, and must be at least 1360000").result, 'refused');
  assert.equal(refused('field_differs', 'its stage is seed; it must be fruiting').why, 'state-no-way');
  // a state with no form that sets it; with one (fix), a rule
  assert.equal(judge({ ok: false, code: 'stopped-locally', dropped: [{ reason: 'field_differs', detail: { field: 'music', found: 'happy', wanted: { is: 'silent' } }, fix: null }] }).why, 'state-no-way');
  // #8532: a state no act of any kind makes so again (a carved blank), said by the client as `final`, is a stated rule
  assert.equal(judge({ ok: false, code: 'stopped-locally', dropped: [{ reason: 'field_differs', detail: 'its carving is bird; it must be blank; nothing any act does makes it so: it cannot be done on this one; next: use another one', facts: { field: 'carving', found: 'bird', wanted: { is: 'blank' } }, fix: null, final: true }] }).result, 'refused');
  assert.equal(judge({ ok: false, code: 'stopped-locally', dropped: [{ reason: 'field_differs', detail: { field: 'on', found: 0, wanted: { is: true } }, fix: { form: 'switch_on' } }] }).result, 'refused');
  assert.equal(judge({ ok: false, code: 'stopped-locally', dropped: [{ reason: 'field_differs', detail: { field: 'locked', found: false, wanted: { is: true }, already: true }, fix: null }] }).result, 'refused');
  // out of reach with no place to stand; a body's short id or a raw need with no way
  assert.equal(refused('out-of-reach', 'souls:press: 1721 mm to logs of fire (a-1), reach 600 mm', { act: 'add_fuel:a-1' }).why, 'reach-no-way');
  assert.equal(refused('not-permitted', 'who may: its player, a2:0', { act: 'play_primo:a-1' }).why, 'raw-words');
  // words that are the next step; held by another Soul, now a stated rule
  assert.equal(refused('resource-held', 'souls:leg-left is held by souls:seated; try again once that ends: a stop, a leave or a rise ends it').result, 'refused');
  assert.equal(refused('held-by-another', "cup (a-1) is in Bea (b-6)'s hand; next: ask Bea (b-6) to give it", { act: 'sip:a-1' }).result, 'refused');
});

test('#8531: an amount refused, and a thing gone, are stated rules only by the next step in the world\'s own words', () => {
  const refused = (code, detail, t) => judge({ phase: 'refused', code, detail, ...(t ? { try: t } : {}) });
  assert.equal(refused('no_room', "Creel (c-1)'s fish has room for 0; the act puts in 1: This creel already holds one fish; release it before catching again.; next: release").result, 'refused');
  assert.equal(refused('not_enough', "Drill press (d-1)'s cutter uses is 0; the act takes 1, and no act the world's kinds offer refills it; next: find another like Drill press (d-1) that has cutter uses left").result, 'refused');
  assert.equal(refused('not_enough', 'its heat is 0; the act takes 1: Toast the side facing the fire before turning the skewer.; next: toast, an act of eden:marshmallow_fire (find one)').result, 'refused');
  assert.equal(refused('thing-missing', 'cd:11402 is not in the world (gone since it was seen, or never was); next: find one like it, then ask again').result, 'refused');
  // words with no next step are no way, whatever the client's `try`: it named another cell of the same spent press
  assert.equal(refused('not_enough', "Drill press (d-1)'s cutter uses is 0; the act takes 1", { act: 'bore_cell_5:p-1' }).why, 'no-way-named');
  // the answers before #8531, each with the `try` it had, are defects still: the words move a try, not this list
  assert.equal(refused('not_enough', 'not enough: node Drill press (d-1), field cutter_uses, has 0, amount 1', { act: 'bore_cell_5:p-1' }).why, 'no-way-named');
  assert.equal(refused('not_enough', 'not enough: node marshmallow_skewer 11919 (m-1), field heat, has 0, amount 1: Toast the side facing the fire before turning the skewer.', { act: 'take:m-1' }).why, 'no-way-named');
  assert.equal(refused('no_room', 'no room: node Creel (c-1), field fish, room 0, amount 1: This creel already holds one fish; release it before catching again.', { act: 'release:p-1' }).why, 'no-way-named');
  assert.equal(refused('thing-missing', 'cd:11402').why, 'no-usable-reason');
  // stopped on the Soul's machine: the words it shows carry the next step, R2's facts beside them
  const local = (detail) => judge({ ok: false, code: 'stopped-locally', sent: false, dropped: [{ reason: 'no_room', detail, facts: { node: 'c-1', field: 'fish', room: 0, amount: 1 } }], try: { act: 'release:p-1' } });
  assert.equal(local("Creel (c-1)'s fish has room for 0; the act puts in 1; next: release").result, 'refused');
  assert.equal(local("Creel (c-1)'s fish has room for 0; the act puts in 1").why, 'no-way-named');
});

test('judge: a reserved thing is refused by a stated rule with its way out, waiting (#8722)', () => {
  const reserved = judge({ phase: 'refused', code: 'thing-reserved', detail: 'cloth-bound volume (a1-3) is held by Wren (b2-0); next: wait until it is free, then ask again' });
  assert.deepEqual([reserved.result, reserved.code], ['refused', 'thing-reserved']);
  // the same code with no way out named is still a defect
  assert.equal(judge({ phase: 'refused', code: 'thing-reserved', detail: 'cloth-bound volume is held by Wren' }).why, 'no-way-named');
});
