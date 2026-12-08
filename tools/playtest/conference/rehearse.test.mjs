import assert from 'node:assert/strict';
import { test } from 'node:test';
import { mkdirSync, mkdtempSync, readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { SLIDES, lecternTurns, completed, discoverConference, performConference, rehearsalTemplate, conferenceMemberships, performSlotPointComponent } from './rehearse.mjs';

const exportedReplies = JSON.parse(readFileSync(new URL('./exported-replies.fixture.json', import.meta.url)));

// Real exported standing/active and cleared replies. Alternate activity words below are explicit synthetic controls.
function projectedLook(words = []) {
  const reply = structuredClone(exportedReplies.look[words.length ? 'active' : 'clear']);
  if (words.length) reply.in = reply.in.map(line => line.replace('speaker-introduction', words[0]));
  return reply;
}

test('exported look consumer separates standing body state from active native memberships and omits cleared memberships', () => {
  const active = projectedLook(['speaker-introduction']);
  assert.equal(active.doing, 'standing'); assert(Array.isArray(active.in));
  assert(conferenceMemberships(active).some(line => line.includes('speaker-introduction')), 'standing does not mean introduction ended');
  const clear = projectedLook(); assert.equal(clear.doing, 'standing'); assert.equal(Object.hasOwn(clear, 'in'), false);
  assert.deepEqual(conferenceMemberships(clear), []);
  assert(conferenceMemberships(projectedLook(['round-of-applause'])).some(line => line.includes('round-of-applause')));
  for (const bad of [{ ...clear, ok: false }, { ...clear, room: null }, { ...clear, in: 'speaker-introduction' }, { ...clear, in: [null] }])
    assert.throws(() => conferenceMemberships(bad), /activity/);
});

const receipt = () => ({ ok: true, phase: 'done', receipt: { answers: [{ answer: 'receipt' }] } });

test('a sent or accepted command is not proof of completed presentation work', () => {
  assert.throws(() => completed({ ok: true, phase: 'started' }, 'lecture'), /started/);
  assert.throws(() => completed({ ok: false, phase: 'refused', code: 'link-full' }, 'lecture'), /link-full/);
  assert.throws(() => completed({ ok: true, phase: 'done' }, 'lecture'), /terminal receipt/);
});

test('the rehearsal reuses both existing definitions and refuses an incomplete fixture catalog', () => {
  const definitions = ['core-hall_lecture', 'core-conference_question'].map((name) => ({ op: 'define', def: { name } }));
  const scene = rehearsalTemplate({ batches: [{ ops: definitions }] });
  assert.equal(scene.batches[0].ops[0], definitions[0]);
  assert.equal(scene.batches[0].ops[1], definitions[1]);
  assert.throws(() => rehearsalTemplate({ batches: [{ ops: [definitions[0]] }] }), /existing furniture/);
});

test('the rehearsal lecture is compiled from the screen lecture entry without rewriting the shipped revision', async () => {
  const read = file => JSON.parse(readFileSync(new URL(file, import.meta.url)));
  const eden = read('../../../worlds/templates/eden-2026.json');
  const canonical = read('../../../content/kinds/hall/screen_lecture.json');
  const { defOf } = await import('../../entry/look.mjs');
  const original = eden.batches.flatMap(b => b.ops).find(o => o.op === 'define' && o.def.name === 'core-hall_lecture');
  const originalBytes = JSON.stringify(original);
  // #6657: Eden's hall lecture def is made from its entry (defOf), never typed: an entry change regenerates it
  assert.deepEqual(original.def, defOf(read('../../../content/kinds/hall/lecture.json')), 'Eden\'s hall lecture matches its entry');
  const scene = rehearsalTemplate(eden);
  const ops = scene.batches.flatMap(b => b.ops);
  // #5766: the screen lecture is its own entry (Eden's classroom keeps eden:hall_lecture's bytes), so its own def
  const newDef = ops.find(o => o.op === 'define' && o.def.name === 'core-screen_lecture' && o.def.version === 1);
  assert(newDef, 'the screen lecture entry needs a local definition');
  assert.deepEqual(newDef.def, defOf(canonical), 'complete canonical make/state/size, not a hand-copied subset');
  assert.equal(JSON.stringify(ops.find(o => o.op === 'define' && o.def.name === 'core-hall_lecture' && o.def.version === 1)), originalBytes);
  assert.equal(JSON.stringify(original), originalBytes, 'generator must not mutate the shipped definition');
  assert.equal(ops.find(o => o.op === 'place' && o.name === 'presentation-lectern').def, 'core/screen_lecture@1');
  assert.deepEqual(read('../../../worlds/templates/conference-rehearsal.json'), scene);
  const { WorldModel, applyBatch, correctKitDefines, coreLibrary } = await import('../../../packages/world-compiler/src/index.ts');
  const model = new WorldModel({ constants: scene.constants, seed: 1 });
  model.library = coreLibrary();
  for (const [i, batch] of scene.batches.entries()) {
    const r = applyBatch(model, correctKitDefines(batch).batch, 'genesis', i + 1, { trusted: true });
    assert.equal(r.result.accepted, true, JSON.stringify(r.result));
  }
  const placed = [...model.entities.values()].find(e => e.name === 'presentation-lectern');
  assert(placed, 'normal WorldModel must place the lecture');
  const resolved = model.resolvedDef(placed.def);
  assert.equal(resolved.ref, 'core-screen_lecture@1');
  assert.deepEqual(resolved.make, newDef.def.make);
  assert.equal(resolved.version, 1);
});

test('normal export preserves the canonical local lecture revision in the public boot facts', async () => {
  const root = fileURLToPath(new URL('../../../', import.meta.url));
  const scratch = join(root, '.local', 'canonical-conference-fixture-tests');
  mkdirSync(scratch, { recursive: true });
  const out = join(mkdtempSync(join(scratch, 'export-')), 'facts.json');
  execFileSync(process.execPath, ['v2/tools/import-eden/export/export.ts', '--template',
    'worlds/templates/conference-rehearsal.json', '--out', out], { cwd: root, timeout: 30000, stdio: 'pipe' });
  const facts = JSON.parse(readFileSync(out, 'utf8'));
  const thing = facts.things.find(t => t.name === 'presentation-lectern');
  assert.equal(thing.ref, 'core-screen_lecture@1');
  const kind = facts.kinds.find(k => k.ref === thing.ref);
  assert.equal(kind.name, 'core:screen_lecture', 'ordinary native importer maps this public name to eden:screen_lecture');
  const stored = facts.ground.defs.filter(d => d.ref === thing.ref);
  assert.equal(stored.length, 1, 'the page must receive this exact world-local StoredDef');
  const def = JSON.parse(stored[0].body);
  const entry = JSON.parse(readFileSync(join(root, 'content/kinds/hall/screen_lecture.json'), 'utf8'));
  const { defOf } = await import('../../entry/look.mjs');
  const canonical = defOf(entry);
  assert.equal(def.version, 1);
  assert.equal(def.hash, kind.hash);
  for (const key of ['make', 'state']) assert.deepEqual(def[key], canonical[key], `public boot ${key} must match the current entry`);
  assert.deepEqual(def.size, { ...canonical.size, scale: [1, 1] }, 'normal StoredDef adds only its declared identity size scale');
});

test('discovery rejects a client that hides a required argument, before sending any action', async () => {
  // Public inspect answers only: do not import the client's implementation into this diagnostic.
  const offer = (name, more = {}) => ({ name, usage: `act ${name}:target`, ...more });
  const lecture = [offer('take_the_lectern', { params: { place: { type: 'slot', of: ['lectern'] } } }),
    offer('attend', { params: { seat: { type: 'slot' } } }), offer('step_down'), offer('leave')];
  const question = [offer('post_question', { params: { words: { type: 'text' } } }),
    ...['mark_answered', 'withdraw_question'].map((name) => offer(name, { who: { link: 'asker' } }))];
  const calls = [];
  const seat = { label: 'Reader', cli: async (...words) => {
    calls.push(words);
    if (words[0] === 'together') return { ok: true, activities: ['screen-lecture', 'speaker-introduction', 'round-of-applause'].map((word) => ({ word, card: word })) };
    if (words[0] === 'inspect') return { ok: true, offers: words[1] === 'lectern' ? lecture : question, card: 'Post a question, then withdraw your request.' };
    return { ok: true };
  } };
  await discoverConference({ seat, lecture: 'lectern', question: 'question' });
  delete question.find((o) => o.name === 'post_question').params.words;
  await assert.rejects(discoverConference({ seat, lecture: 'lectern', question: 'question' }), /words argument/);
  assert(calls.every(([word]) => ['help', 'look', 'together', 'inspect'].includes(word)), 'discovery sends reads only');
});

test('a gesture that loses the lectern fails the composition before question or handover', async () => {
  const calls = [];
  let presenterParent = 'ground';
  const seats = Array.from({ length: 5 }, (_, index) => ({ label: String(index), body: `body-${index}`,
    cli: async (...words) => {
      calls.push([index, ...words]);
      if (words[0] === 'inspect') return { ok: true, parent: presenterParent };
      if (words[1]?.startsWith('take_the_lectern:')) presenterParent = 'lectern';
      if (words[1] === 'tell_story') presenterParent = 'ground';
      return receipt();
    },
  }));
  await assert.rejects(performConference({ seats, lecture: 'lectern', question: 'question', benches: ['left', 'right'] }), /story gesture preserves/);
  const firstOffer = calls.findIndex((row) => row[1] === 'together' && row[2] === 'offer');
  assert.equal(calls.slice(0, firstOffer).filter((row) => row[2]?.startsWith('attend:')).length, 4,
    'place-taking forms precede the activity that binds those same role links');
  assert(!calls.some((row) => row[2]?.startsWith('post_question:')));
});

function meetingCast({ refusal = 'already_linked', can = 'unknown', current = true, mutateDuplicate = false, missingTerminal = false, wrongSequence = false,
  wrongReadID = false, failRepost = false, leaveRises = false, stuckActivity = false } = {}) {
  const calls = [], events = [], parents = Array(5).fill('ground'); let sequence = 0, posts = 0;
  const question = { words: null, pending: 0, answered: 0 }, lecture = { slide: null, phase: 'announced' };
  const interrupted = new Map();
  const seats = Array.from({ length: 5 }, (_, index) => ({ label: `Person${index}`, soul: `soul${index}`, body: `body${index}`,
    cli: async (...words) => {
      calls.push({ index, words }); events.push(`command:${index}:${words[0]}:${words[1]}`);
      const [verb, form] = words;
      if (verb === 'inspect') return form === 'question'
        ? { ok: true, id: wrongReadID ? 'another-stand' : form, kind: 'eden:conference_question', state: { ...question } }
        : form === 'lectern' ? { ok: true, id: form, state: { ...lecture } } : { ok: true, parent: parents[index] };
      if (verb === 'look') return projectedLook(stuckActivity ? ['round-of-applause'] : []);
      if (verb === 'can') return { ok: true, can, current, ...(can === 'unknown' ? { why: 'not-seen:already_linked' } : can === 'no' ? { reason: refusal } : {}) };
      if (verb === 'receipt') {
        const replaced = interrupted.get(Number(form));
        return { ok: true, receipt: { going: !replaced, answers: [replaced ? { answer: 'refused', reason: 'left', at: 2 } : { answer: 'accepted', at: 1 }] } };
      }
      if (verb === 'together' && form === 'leave' && leaveRises) parents[index] = 'ground';
      if (verb === 'act') {
        if (form.startsWith('take_the_lectern:')) { parents[index] = 'lectern'; lecture.phase = 'speaking'; }
        if (form.startsWith('attend:')) parents[index] = words.find(w => w.startsWith('seat=')).slice(5).split('/')[0];
        if (form === 'rise' || form.startsWith('step_down:') || form.startsWith('post_question:')) parents[index] = 'ground';
        if (form.startsWith('post_question:')) {
          if (question.pending || failRepost && posts > 0) {
            if (mutateDuplicate) question.words = 'unexpected-replacement';
            return { ok: false, phase: 'refused', reason: refusal, code: refusal, sequence: ++sequence,
              ...(missingTerminal ? {} : { receipt: { sequence: wrongSequence ? sequence + 1 : sequence, answers: [{ answer: 'refused', reason: refusal, at: '2026-01-01T00:00:00.000Z' }] } }) };
          }
          question.words = `text-reference-${++posts}`; question.pending = 1; question.answered = 0;
        }
        if (form.startsWith('show_slide:')) lecture.slide = `slide-reference-${calls.length}`;
        if (form.startsWith('step_down:')) Object.assign(lecture, { slide: null, phase: 'ended' });
        if (form.startsWith('mark_answered:')) question.answered = 1;
        if (form.startsWith('withdraw_question:')) Object.assign(question, { words: null, pending: 0, answered: 0 });
        if (form === 'wave') assert(words.includes('for=1'), 'public wave requires a duration');
        if (form === 'tell_story' && !words.includes('--wait')) { interrupted.set(++sequence, false); return { ok: true, sequence }; }
        if (form === 'point') for (const key of interrupted.keys()) interrupted.set(key, true);
      }
      return receipt();
    } }));
  const observe = async (stage, { seat } = {}) => { events.push(`observe:${seat?.label}:${stage}`); };
  return { seats, calls, events, observe, question, lecture };
}

test('#5766: each dressed Soul takes the lectern, shows a slide and steps down, the screen cleared each time', async () => {
  const cast = meetingCast();
  assert.deepEqual(await lecternTurns({ seats: cast.seats.slice(0, 2), lecture: 'lectern' }), { turns: ['Person0', 'Person1'] });
  assert.deepEqual(cast.calls.filter(c => c.words[0] === 'act').map(c => `${c.index}:${c.words[1]}`),
    ['0:take_the_lectern:lectern', '0:show_slide:lectern', '0:step_down:lectern', '1:take_the_lectern:lectern', '1:show_slide:lectern', '1:step_down:lectern']);
  const stuck = meetingCast(); stuck.seats[0].cli = async (...words) => words[0] === 'inspect' ? { ok: true, parent: 'ground' } : { ok: true, phase: 'done', receipt: { answers: [{ answer: 'receipt' }] } };
  await assert.rejects(lecternTurns({ seats: stuck.seats.slice(0, 1), lecture: 'lectern' }), /is at the lectern/);
});

test('#5766: the first presenter shows three slides from the lectern and stepping down clears the screen', async () => {
  const cast = meetingCast();
  const result = await performConference({ ...cast, lecture: 'lectern', question: 'question', benches: ['left', 'right'], slides: SLIDES });
  assert.equal(result.slides, 3);
  const shown = cast.calls.filter(c => c.words[0] === 'act' && c.words[1] === 'show_slide:lectern');
  assert.deepEqual(shown.map(c => c.index), [0, 0, 0], 'only the first presenter shows slides');
  assert.deepEqual(shown.map(c => c.words[2]), SLIDES.map(s => `slide=${s}`));
  const stages = cast.events.filter(e => e.startsWith('observe:Person0:'));
  const at = (stage) => stages.indexOf(`observe:Person0:${stage}`);
  assert(at('lecture-ready') < at('slide-on') && at('slide-on') < at('screen-cleared') && at('screen-cleared') < at('introduction-start'));
  assert.equal(stages.filter(e => e.endsWith(':slide-on')).length, 3);
  assert.equal(cast.lecture.slide, null);
  for (const s of SLIDES) assert(s.length <= 600 && s.split('|').length <= 6 && s.split('|').every(l => l.trim().length <= 60));
  const plain = meetingCast();
  await performConference({ ...plain, lecture: 'lectern', question: 'question', benches: ['left', 'right'] });
  assert(!plain.calls.some(c => c.words[1]?.startsWith('show_slide:')), 'no slides unless asked: the default conference is unchanged');
});

test('full existing meeting observes command-start before sit, seated wave with its argument, question recovery and final cleanup', async () => {
  const cast = meetingCast();
  const result = await performConference({ ...cast, lecture: 'lectern', question: 'question', benches: ['left', 'right'], interruptStory: true });
  assert.equal(result.presentations, 2); assert.equal(result.handover, true); assert.equal(result.interruptedStories, 2);
  const firstSit = cast.events.indexOf('command:1:act:attend:lectern');
  assert(cast.events.indexOf('observe:Person1:attend-start') < firstSit);
  assert(cast.events.indexOf('observe:Person1:attend-done') > firstSit);
  const stages = cast.events.filter(e => e.startsWith('observe:'));
  assert.equal(stages.filter(e => e.endsWith(':rise-done')).length, 8);
  assert(stages.indexOf('observe:Person1:question-refused') < stages.indexOf('observe:Person1:question-recovered'));
  assert.equal(stages.at(-1), 'observe:undefined:conference-clean');
  assert.deepEqual(cast.question, { words: null, pending: 0, answered: 0 });
  assert.equal(cast.calls.filter(c => c.words[0] === 'act' && c.words[1] === 'post_question:question').length, 3,
    'unknown can reaches native duplicate refusal, then a real new post proves recovery');
  for (let i = 0; i < 5; i++) assert(cast.calls.some(c => c.index === i && c.words[0] === 'together' && c.words[1] === 'leave' && c.words[2] === 'round-of-applause'));
  const walkOff = cast.events.indexOf('command:0:act:walk:left');
  assert(walkOff > cast.events.indexOf('observe:Person0:introduction-done') && walkOff < cast.events.indexOf('command:1:act:take_the_lectern:lectern'),
    'the first speaker walks off the lectern\'s place before the next speaker takes it');
});

test('activity-driven rise is observed from before leaving without issuing a redundant rise', async () => {
  const cast = meetingCast({ leaveRises: true });
  await performConference({ ...cast, lecture: 'lectern', question: 'question', benches: ['left', 'right'] });
  assert.equal(cast.calls.filter(c => c.words[0] === 'act' && c.words[1] === 'rise').length, 1, 'questioner rises explicitly; activity departures already released other seats');
  assert.equal(cast.events.filter(e => e.endsWith(':rise-done')).length, 8);
});

test('an unrelated question refusal stops the meeting before recovery or handover', async () => {
  const cast = meetingCast({ refusal: 'out_of_reach' });
  await assert.rejects(performConference({ ...cast, lecture: 'lectern', question: 'question', benches: ['left', 'right'] }), /occupied question link/);
  assert(!cast.events.some(e => e.endsWith(':question-recovered') || e.endsWith(':introduction-start')));
});

test('a definite local refusal remains local; advisory yes still requires the native refusal and real recovery', async () => {
  for (const [can, current] of [['no', true], ['yes', true], ['no', false]]) {
    const cast = meetingCast({ can, current });
    await performConference({ ...cast, lecture: 'lectern', question: 'question', benches: ['left', 'right'] });
    assert.equal(cast.calls.filter(c => c.words[0] === 'act' && c.words[1] === 'post_question:question').length, can === 'no' && current ? 2 : 3);
    assert.deepEqual(cast.question, { words: null, pending: 0, answered: 0 });
  }
});

test('question proof rejects missing native refusal, overwritten original, wrong stand and failed real recovery', async () => {
  for (const [options, message] of [
    [{ missingTerminal: true }, /terminal native refusal/],
    [{ wrongSequence: true }, /identifies the submitted command/],
    [{ mutateDuplicate: true }, /preserves the original question words/],
    [{ wrongReadID: true }, /identifies the original stand/],
    [{ failRepost: true }, /post_question: already_linked/],
  ]) {
    const cast = meetingCast(options);
    await assert.rejects(performConference({ ...cast, lecture: 'lectern', question: 'question', benches: ['left', 'right'] }), message);
    assert(!cast.events.some(e => e.endsWith(':question-recovered') || e.endsWith(':introduction-start')));
  }
});

test('cleanup cannot pass when an ordinary look still reports the activity', async () => {
  const cast = meetingCast(); let looks = 0;
  // The introduction's first look ends it; subsequent final cleanup read must reject a lingering activity.
  for (const seat of cast.seats) { const cli = seat.cli; seat.cli = async (...words) => words[0] === 'look' && ++looks > 1 ? projectedLook(['round-of-applause']) : cli(...words); }
  await assert.rejects(performConference({ ...cast, lecture: 'lectern', question: 'question', benches: ['left', 'right'] }), /activities must end/);
  assert(!cast.events.some(e => e.endsWith(':conference-clean')));
});


test('the concise proof can deliberately interrupt only the first speaker while preserving full default behavior', async () => {
  const cast = meetingCast();
  const result = await performConference({ ...cast, lecture: 'lectern', question: 'question', benches: ['left', 'right'],
    interruptStory: true, interruptFirstOnly: true });
  assert.equal(result.interruptedStories, 1); assert.equal(result.presentations, 2);
  assert.equal(cast.events.filter(e => e.endsWith(':tell-story')).length, 1);
  assert.equal(cast.calls.filter(c => c.words[0] === 'act' && c.words[1] === 'tell_story' && !c.words.includes('--wait')).length, 1);
});


test('authored speaker faces the actual audience and listeners face the stage in both helper and tracked scene', () => {
  const read = file => JSON.parse(readFileSync(new URL(file, import.meta.url)));
  const canonical = read('../../../content/kinds/hall/screen_lecture.json');
  const bench = read('../../../content/kinds/seating/bench.json');
  const scene = rehearsalTemplate(read('../../../worlds/templates/eden-2026.json'));
  const tracked = read('../../../worlds/templates/conference-rehearsal.json');
  assert.deepEqual(tracked, scene, 'boot template and ordinary helper must have identical placement/definitions');
  const rotate = (p, yaw) => [Math.cos(yaw)*p[0]+Math.sin(yaw)*p[2],p[1],-Math.sin(yaw)*p[0]+Math.cos(yaw)*p[2]];
  const world = (place, local) => rotate(local,place.r??0).map((n,i)=>n+place.p[i]);
  const dotToward = (forward, from, to) => {
    const d=[to[0]-from[0],0,to[2]-from[2]], length=Math.hypot(...d);
    assert(length>0,'facing target must be spatially distinct');
    return forward.reduce((sum,n,i)=>sum+n*d[i]/length,0)/Math.hypot(...forward);
  };
  const facing = template => {
    const placed=template.batches.flatMap(b=>b.ops).filter(o=>o.op==='place');
    const lectern=placed.find(o=>o.name==='presentation-lectern');
    const slot=canonical.slots.lectern, stand=canonical.points[slot.stand];
    // #5766: the stand point is straight behind the slot, clear for any body class; the speaker steps up from it.
    assert(stand.at_mm[0]===slot.at_mm[0]&&stand.at_mm[2]<slot.at_mm[2],'speaker steps up to the canonical standing slot from behind it');
    // The stand point names the slot's own way (the thing's +z, toward its origin from behind it), so the walk's
    // arrival turns the speaker the way the slot then holds it.
    assert.equal(stand.yaw_mdeg,0);
    const local=slot.at_mm.map(n=>n/1000),speaker=world(lectern,local);
    const forward=rotate([-local[0],0,-local[2]],lectern.r??0);
    const listeners=placed.filter(o=>o.name.startsWith('audience-')).flatMap(place=>Object.values(bench.slots).map(seat=>({
      position:world(place,seat.at_mm.map(n=>n/1000)),
      // The production seated-heading convention faces local +Z turned by seat yaw then parent yaw.
      forward:rotate(rotate([0,0,1],(seat.yaw_mdeg??0)*Math.PI/180000),place.r??0),
    })));
    assert.equal(listeners.length,4);
    const centroid=[0,1,2].map(i=>listeners.reduce((sum,p)=>sum+p.position[i],0)/listeners.length);
    return {speaker:dotToward(forward,speaker,centroid),listeners:listeners.map(p=>dotToward(p.forward,p.position,speaker))};
  };
  const current=facing(scene);assert(current.speaker>.99,'speaker must address the actual audience centroid');
  // Stage 3 (#5269): within 20 degrees. A seated body keeps its seat's way, so the benches are placed facing the speaker.
  assert(current.listeners.every(dot=>dot>Math.cos(20*Math.PI/180)),'each listener must face the speaker within 20 degrees');
  const square=structuredClone(scene);for(const o of square.batches.flatMap(b=>b.ops))if(o.name?.startsWith('audience-'))o.r=0;
  assert(!facing(square).listeners.every(dot=>dot>Math.cos(20*Math.PI/180)),'benches set square to the room, as before, leave an outer seat more than 20 degrees off');
  const old=structuredClone(scene);old.batches.flatMap(b=>b.ops).find(o=>o.name==='presentation-lectern').r=0;
  assert(facing(old).speaker<-.99,'the prior backwards-facing arrangement must fail the geometric condition');
});


test('separate slot-point component uses one assembly and the same presenter through real interruption, exit and reentry', async () => {
  const cast = meetingCast({ leaveRises: true });
  const members = new Set();
  for (const [index, seat] of cast.seats.entries()) {
    const cli = seat.cli;
    seat.cli = async (...words) => {
      if (words[0] === 'together' && words[1] === 'offer') for (let i = 0; i < 5; i++) members.add(i);
      if (words[0] === 'together' && words[1] === 'leave') {
        assert(members.delete(index), 'standing-slot reentry has no activity offer to leave');
      }
      return cli(...words);
    };
  }
  const rows = []; const result = await performSlotPointComponent({ ...cast, lecture: 'lectern', question: 'question', benches: ['left','right'],
    record: row => rows.push({ ...row, at: performance.now() }) });
  assert.deepEqual(result, { concern: 'conference-slot-point-component', people: 5, presentations: 1, slotEntries: 2,
    interruptedStories: 1, fullMeetingComplete: false });
  const acts = cast.calls.filter(c => c.words[0] === 'act');
  assert.deepEqual(acts.filter(c => c.words[1] === 'take_the_lectern:lectern').map(c => c.index), [0,0]);
  assert.deepEqual(acts.filter(c => c.words[1] === 'step_down:lectern').map(c => c.index), [0,0]);
  assert.equal(acts.filter(c => c.words[1] === 'attend:lectern').length, 4);
  assert.equal(acts.filter(c => c.words[1] === 'tell_story').length, 2);
  const started = rows.find(row => row.words[0] === 'receipt' && row.answer.receipt.going);
  const point = rows.find(row => row.words[0] === 'act' && row.words[1] === 'point');
  assert(started && point && point.at - started.at >= 249, 'the actual started story retains the real 250ms early-interruption interval');
  assert(point.words.includes('toward=question'));
  assert(acts.some(c => c.words[1] === 'clap' && c.words.includes('for=1')));
  assert.equal(cast.calls.filter(c => c.words[0] === 'together' && c.words[1] === 'offer').length, 1);
  assert.equal(cast.calls.filter(c => c.words[0] === 'together' && c.words[1] === 'leave').length, 5);
  assert.equal(members.size, 0);
  assert(!acts.some(c => c.words[1]?.startsWith('post_question:')));
  const observed = cast.events.filter(e => e.startsWith('observe:'));
  assert.equal(observed.filter(e => e.endsWith(':assembly-start')).length, 1);
  for (const stage of ['component-exited','component-reentry-start','component-reentry-ready']) assert(observed.includes(`observe:Person0:${stage}`));
  assert.equal(observed.at(-1), 'observe:undefined:component-clean');
  assert(!observed.some(e => e.endsWith(':conference-clean') || e.endsWith(':introduction-start')));
});

test('component refuses a failed original-presenter reentry and uncleared native membership', async () => {
  const cast = meetingCast(); let entries = 0;
  const cli = cast.seats[0].cli; cast.seats[0].cli = async (...words) => {
    const answer = await cli(...words);
    if (words[1] === 'take_the_lectern:lectern') entries++;
    return words[0] === 'inspect' && entries === 2 ? { ...answer, parent: 'ground' } : answer;
  };
  await assert.rejects(performSlotPointComponent({ ...cast, lecture:'lectern',question:'question',benches:['left','right'] }), /reentry reaches/);
  assert(!cast.events.some(e => e.endsWith(':component-clean')));
  const stuck = meetingCast({ stuckActivity: true });
  await assert.rejects(performSlotPointComponent({ ...stuck, lecture:'lectern',question:'question',benches:['left','right'] }), /activities must end/);
});


test('component does not count a failed or absent public parent read as a successful slot exit', async () => {
  for (const answer of [{ok:false,code:'not_found'}, {ok:true}, {ok:true,parent:17}]) {
    const cast=meetingCast();const cli=cast.seats[0].cli;let stepped=false;
    cast.seats[0].cli=async(...words)=>{
      const result=await cli(...words);
      if(words[1]==='step_down:lectern') stepped=true;
      return stepped&&words[0]==='inspect'?answer:result;
    };
    await assert.rejects(performSlotPointComponent({...cast,lecture:'lectern',question:'question',benches:['left','right']}),/authoritative parent read/);
    assert(!cast.events.some(e=>e.endsWith(':component-reentry-ready')||e.endsWith(':component-clean')));
  }
});


test('component final ordinary step-down refusal propagates without declaring completion', async () => {
  const cast = meetingCast({ leaveRises: true });
  const cli = cast.seats[0].cli; let departures = 0;
  cast.seats[0].cli = async (...words) => {
    if (words[0] === 'act' && words[1] === 'step_down:lectern' && ++departures === 2) {
      return { ok: false, code: 'still-linked', phase: 'refused' };
    }
    return cli(...words);
  };
  await assert.rejects(performSlotPointComponent({ ...cast, lecture: 'lectern', question: 'question', benches: ['left','right'] }), /step_down.*still-linked/);
  assert.equal(departures, 2);
  assert(!cast.events.some(e => e.endsWith(':component-clean')));
});
