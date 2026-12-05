import assert from 'node:assert/strict';
import test from 'node:test';
import {joinBuild, judgeBuild} from './build-case.mjs';

test('each Soul sends one join and the harness sends no per-step commands', async () => {
  const calls = [], seats = ['a', 'b', 'c'].map(name => ({name, command: async (...args) => {
    calls.push([name, ...args]); return {ok: true, phase: 'done'};
  }}));
  await joinBuild(seats, 'build-fixture');
  assert.deepEqual(calls, seats.map(s => [s.name, 'join', 'build-fixture']));
});

test('only missing places, unsupported parts, stuck Souls and a load resting on a Soul fail the build', () => {
  const complete = {places: ['frame', 'beam'], filled: ['frame', 'beam'], unsupported: [], stuck: [], landedOn: [], closeness: [{distanceMm: 80}]};
  assert.deepEqual(judgeBuild(complete), {pass: true, faults: [], filled: 2, of: 2, closeness: complete.closeness});
  for (const [field, value, reason] of [
    ['filled', ['frame'], 'place-unfilled'],
    ['unsupported', ['beam'], 'unsupported-part'],
    ['stuck', ['body-a'], 'soul-stuck'],
    ['landedOn', [{part: 'beam', body: 'body-a'}], 'part-on-soul'],
  ]) {
    const result = judgeBuild({...complete, [field]: value});
    assert.equal(result.pass, false);
    assert.ok(result.faults.some(f => f.reason === reason));
  }
});

test('a refused join stops setup without retrying or driving the Soul', async () => {
  let calls = 0;
  await assert.rejects(joinBuild([{command: async () => { calls++; return {ok: false, code: 'activity.full'}; }}], 'build-fixture'), /activity.full/);
  assert.equal(calls, 1);
});

test('the measured run separates setup actors and only observes after each participant joins once', async () => {
  const {runJoinedBuild} = await import('./build-case.mjs');
  const calls = [], seats = ['a', 'b'].map(name => ({name, command: async (...args) => {
    calls.push([name, ...args]); return {ok: true, phase: 'done'};
  }}));
  let reads = 0, clock = 0;
  const result = await runJoinedBuild({participants: seats,
    prepare: async () => { calls.push(['setup']); return {activity: 'build-fixture', setupActors: ['proposer'], places: ['frame']}; },
    observe: async () => ({filled: ++reads === 1 ? [] : ['frame'], unsupported: [], stuck: [], landedOn: [], closeness: [{distanceMm: 80}]}),
    now: () => clock, sleep: async ms => { clock += ms; }, timeoutMs: 2000, everyMs: 100,
  });
  assert.deepEqual(calls, [['setup'], ['a', 'join', 'build-fixture'], ['b', 'join', 'build-fixture']]);
  assert.deepEqual(result.setupActors, ['proposer']);
  assert.equal(result.pass, true);
  assert.equal(reads, 2);
});

test('filled places accept swapped identical staged parts but reject wrong kinds and foreign parts', async () => {
  const {filledPlaces} = await import('./build-case.mjs');
  const plan = {slots: {left: {kinds: ['mars:deck_beam']}, right: {kinds: ['mars:deck_beam']}}};
  const nodes = new Map([
    ['beam-a', {id: 'beam-a', kind: 'mars:deck_beam@fixture', parent: 'plan', slot: 2}],
    ['beam-b', {id: 'beam-b', kind: 'mars:deck_beam@fixture', parent: 'plan', slot: 1}],
  ]);
  const staged = new Set(nodes.keys());
  assert.deepEqual(filledPlaces(plan, 'plan', staged, nodes), ['left', 'right']);
  nodes.get('beam-b').kind = 'mars:two_by_four@fixture';
  assert.deepEqual(filledPlaces(plan, 'plan', staged, nodes), ['right']);
  nodes.set('foreign', {id: 'foreign', kind: 'mars:deck_beam@fixture', parent: 'plan', slot: 1});
  assert.deepEqual(filledPlaces(plan, 'plan', staged, nodes), ['right']);
});

test('unfinished or refused intents never count as joins or begin observations', async () => {
  const {runJoinedBuild} = await import('./build-case.mjs');
  for (const answer of [
    {ok:true,phase:'running',stillRunning:true},
    {ok:true,phase:'accepted'},
    {ok:true},
    {ok:true,phase:'refused',reason:'activity.full'},
    {ok:false,phase:'refused',code:'activity.full'},
  ]) {
    let observed=0, sent=0;
    await assert.rejects(runJoinedBuild({
      participants:[{name:'builder',command:async()=>{sent++;return answer;}}],
      prepare:async()=>({activity:'build-fixture',setupActors:['proposer'],places:['frame']}),
      observe:async()=>{observed++;return {filled:['frame']};},
    }));
    assert.equal(sent,1);assert.equal(observed,0);
  }
  assert.equal((await joinBuild([{command:async()=>({ok:true,phase:'done'})}],'build-fixture')).length,1);
});


test('the proposal completion gate accepts only actual done receipts', async () => {
  const {completedIntent}=await import('./build-case.mjs');
  const done={ok:true,phase:'done',sequence:1};
  assert.equal(completedIntent(done),done);
  for(const answer of [{ok:true,phase:'running',stillRunning:true},{ok:true,phase:'refused',reason:'activity.full'},{ok:true,phase:'done',stillRunning:true}])
    assert.throws(()=>completedIntent(answer),/intent not completed/);
});

test('preparation only runs the strict callback once and never joins or observes', async () => {
  const {runJoinedBuild} = await import('./build-case.mjs');
  const calls = [];
  const result = await runJoinedBuild({preparationOnly: true,
    prepare: async () => { calls.push('prepare'); return {activity:'build',setupActors:['proposer'],places:['frame']}; },
    participants:[{name:'builder',command:async()=>{calls.push('join');throw Error('unexpected join');}}],
    observe:async()=>{calls.push('observe');throw Error('unexpected observation');},
  });
  assert.deepEqual(calls,['prepare']);
  assert.deepEqual(result,{mode:'preparation-only',prepared:true,joins:0,setupActors:['proposer'],places:['frame']});
  assert.equal(Object.hasOwn(result,'completion'),false);
  assert.equal(Object.hasOwn(result,'pass'),false);
});

test('preparation refusal is retained without any join or observation', async () => {
  const {runJoinedBuild} = await import('./build-case.mjs');
  await assert.rejects(runJoinedBuild({preparationOnly:true,
    prepare:async()=>{throw Error('fixture preparation unproved');},
    participants:[{command:async()=>assert.fail('joined')}],observe:async()=>assert.fail('observed'),
  }),/fixture preparation unproved/);
});
