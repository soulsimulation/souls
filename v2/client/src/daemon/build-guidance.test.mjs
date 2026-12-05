// #5896: execute the daemon's look/event guidance with the existing decoded row shapes.
// The daemon starts a resident process on import; load only these synchronous functions with its copy dependencies.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import * as joining from '../together/join.mjs';
import { assemblyLook, leaveStatus } from '../together/assembly.mjs';
import { crewNeeds, isCrew } from '../carry/carry.mjs';
import { doingLines, memberNotes, nameIn, shownEvent } from '../together/members.mjs';
import { brief } from '../brief/brief.mjs';

const source = readFileSync(new URL('./daemon.mjs', import.meta.url), 'utf8');
const doingCalls = [...source.matchAll(/doing: (\w+)\(rows(?:, mineIn\(rows\))?\)/g)].map(m => m[1]);
assert.equal(doingCalls.length, 2, 'both look and pending brief membership callsites');
const functions = ['shownOf', 'toJoinOf', 'doneCrew', 'seeGoals', ...new Set(doingCalls.filter(n => n !== 'doingLines'))].map(name => {
  const start = source.indexOf(`function ${name}(`);
  assert.ok(start >= 0);
  return source.slice(start, source.indexOf('\n}', start) + 2);
}).join('\n');
const id = n => `${'ab'.repeat(16)}-${n}`;
const [ground, me, other, site, build, child, load, seated] = [1, 2, 3, 4, 5, 6, 7, 8].map(id);
const soul = id(20);
const read = name => JSON.parse(readFileSync(new URL(`../../../../content/kinds/construction/${name}.json`, import.meta.url), 'utf8'));

function fixture({ childFirst = true, ordinary = false } = {}) {
  const carry = read('carry'), assembly = read('rack_bay'), part = read('rack_upright');
  carry.state = { member_steps: { default: 'assembly' } };
  const kinds = { [carry.kind]: carry, [assembly.kind]: assembly, [part.kind]: part };
  const members = [{ body: me, soul, role: 'mars:front' }, { body: other, role: 'mars:back' }];
  const parent = { id: build, kind: `${carry.kind}_activity`, parent: site, started: true, members };
  const crew = { id: child, kind: `${carry.kind}_activity`, parent: ground, started: true, members, load, goal: { bay: site, slot: 1 } };
  const rows = new Map([
    [ground, { id: ground, name: 'prepared ground', kind: 'eden:ground', path: [], parent: null }],
    [me, { id: me, kind: 'souls:body', soul, parent: ground }],
    [site, { id: site, name: 'prepared assembly', kind: assembly.kind, parent: ground }],
    [load, { id: load, name: 'loose part', kind: part.kind, parent: ground }],
    ...(childFirst ? [[child, crew], [build, parent]] : [[build, parent], [child, crew]]),
  ]);
  if (ordinary) rows.delete(build);
  const poses = new Map(), goalsSeen = new Map(), receipts = new Map();
  const env = { ...joining, assemblyLook, leaveStatus, crewNeeds, isCrew, nameIn, shownEvent, doingLines, receipts,
    mineIn: () => [soul, me], heldKinds: () => kinds, posesOf: () => poses, copy: {},
    groundIn: () => ground, state: {}, goalsSeen, keepKinds: () => {}, activityKinds: new Map(),
    activitiesServed: () => ({}), home: {}, seat: { world: 'test' } };
  const daemon = new Function(...Object.keys(env), `${functions}\nreturn { shownOf, toJoinOf, doing: [${doingCalls.join(', ')}] };`)(...Object.values(env));
  const event = (what = 'started') => memberNotes({ actor: other, node: child, events: [{ name: `souls:activity-${what}`, fields: { 1: child } }] }, [soul, me])[0];
  return { rows, poses, goalsSeen, receipts, daemon, event };
}

for (const childFirst of [true, false]) test(`#5896: joined build look takes precedence with child first=${childFirst}`, () => {
  const { rows, daemon } = fixture({ childFirst });
  const lines = daemon.toJoinOf(rows, () => 3);
  assert.match(lines.join('\n'), /0 of 6 places filled/);
  assert.match(lines.join('\n'), /world runs its steps.*`wait`/);
  assert.doesNotMatch(lines.join('\n'), /part take|carry leave/);
});

for (const phase of ['ready', 'goal-filled', 'goal-cleared']) test(`#5896: joined build child ${phase} event gives no manual part or leave command`, () => {
  const { rows, poses, goalsSeen, daemon, event } = fixture();
  if (phase !== 'ready') {
    rows.set(seated, { id: seated, kind: 'mars:rack_upright', parent: site });
    poses.set(seated, { slot: 1 });
  }
  if (phase === 'goal-cleared') { goalsSeen.set(child, rows.get(child).goal); delete rows.get(child).goal; }
  const note = event();
  assert.equal(note?.kind, 'activity');
  const shown = daemon.shownOf(rows, note);
  assert.match(shown.next, /world runs its steps.*`wait`/);
  assert.doesNotMatch(shown.next, /part take|carry leave/);
  const left = daemon.shownOf(rows, event('left'));
  assert.doesNotMatch(JSON.stringify(left), /carry leave/);
});

test('#5896: ordinary crew look and events retain manual take and completed-goal leave guidance', () => {
  const { rows, poses, daemon, event } = fixture({ ordinary: true });
  assert.match(daemon.toJoinOf(rows, () => 3).join('\n'), /part take/);
  assert.match(daemon.shownOf(rows, event()).next, /part take/);
  rows.set(seated, { id: seated, kind: 'mars:rack_upright', parent: site }); poses.set(seated, { slot: 1 });
  assert.match(daemon.toJoinOf(rows, () => 3).join('\n'), /carry leave/);
  assert.match(daemon.shownOf(rows, event()).next, /carry leave/);
});

for (const childFirst of [true, false]) for (const started of [true, false]) test(`#5896: actual brief.in describes the four-member build with sole child holder, childFirst=${childFirst}, started=${started}`, () => {
  const { rows, daemon, receipts } = fixture({ childFirst });
  rows.get(child).members = [rows.get(child).members[0]];
  rows.get(build).members = [...rows.get(build).members, { body: id(30), role: 'mars:side' }, { body: id(31), role: 'mars:side' }];
  rows.get(build).started = started;
  for (const doing of daemon.doing) {
    const result = brief(rows, { me: soul, doing: doing(rows, [soul, me]) });
    const lines = result.in.join('\n');
    assert.match(lines, /prepared assembly.*build/);
    assert.match(lines, /4 members/);
    assert.ok(lines.includes(started ? ', started,' : ', not started yet,'));
    assert.match(lines, /world runs its steps.*`wait`/);
    assert.doesNotMatch(lines, /alone in carry|others left|offered|carry leave/);
    assert.equal(result.in.length, 1);
    assert.equal(rows.get(child).members.length, 1, 'physical holder facts remain intact');
    receipts.set(1, { buildLeave: true, target: build, answers: [{ answer: 'accepted' }] });
    assert.match(doing(rows, [soul, me]).join('\n'), /leave requested.*remain engaged/);
    receipts.clear();
  }
});

test('#5896: ordinary nonbuild brief membership wording is unchanged', () => {
  const { rows, daemon } = fixture({ ordinary: true });
  for (const doing of daemon.doing) assert.deepEqual(doing(rows, [soul, me]), doingLines(rows, [soul, me]));
});
