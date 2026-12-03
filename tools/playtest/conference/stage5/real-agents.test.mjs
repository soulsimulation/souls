// Conference stage 5 (#5710): what a seat is told and what the run reads back. No world, no model.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { DRESSING, LECTURE, bodiesFor, checkoutNames, fromCheckout, hallTemplate, readCast, strayIn, summaryOf, turnText, usageLimited } from './real-agents.mjs';

test('the processes a run left are those in its own folder, never the run or what started it', () => {
  const dir = '/x/.local/run-1', rows = [
    { pid: 10, ppid: 1, args: 'zsh -c node real-agents.mjs run --dir /x/.local/run-1', cwd: '/x' },
    { pid: 11, ppid: 10, args: 'node real-agents.mjs run --dir /x/.local/run-1', cwd: '/x' },
    { pid: 20, ppid: 1, args: 'node eden.mjs listen --follow', cwd: '/x/.local/run-1/seats/bo' },
    { pid: 21, ppid: 1, args: 'node /x/.local/run-1/served-client.mjs serve', cwd: '/' },
    { pid: 30, ppid: 1, args: 'node eden.mjs listen --follow', cwd: '/x/.local/run-10/seats/bo' },
    { pid: 31, ppid: 1, args: 'node /x/.local/run-1b/eden.mjs', cwd: '/x' },
    { pid: 32, ppid: 1, args: 'worldd serve', cwd: null },
  ];
  assert.deepEqual(strayIn(rows, dir, 11).map((r) => r.pid), [20, 21]);
});

test('an owner says only what a person would: no role, id, command or join line', () => {
  const cast = readCast();
  assert.equal(cast.seats.length, 4);
  for (const s of cast.seats) assert.doesNotMatch(s.message, /`|eden\.mjs|\bjoin\b|speaker|listener|lectern|\brole\b|bench|[a-f0-9]{8}|-\d+\b/i, s.name);
  assert.equal(cast.seats.filter((s) => /giving it/.test(s.message)).length, 1, 'one is told it gives the talk');
});

test('each Soul wears its own body preset, from the catalogue', () => {
  const cast = readCast(), catalogue = { bodies: ['pip', 'kalama', 'ghost', 'kweku', 'duck'].map((preset) => ({ preset })) };
  assert.deepEqual(bodiesFor(cast, catalogue), ['default', 'pip', 'ghost', 'kweku']);
  assert.throws(() => bodiesFor(cast, { bodies: [{ preset: 'pip' }] }), /no ghost/);
  assert.throws(() => bodiesFor({ seats: [{ body: 'pip' }, { body: 'pip' }] }, catalogue), /its own body/);
});

test('the hall is stage 3\'s, each place named for what it is', async () => {
  const { rehearsalTemplate } = await import('../rehearse.mjs');
  const t = hallTemplate(JSON.parse(readFileSync(join(REPO_ROOT, 'worlds/templates/eden-2026.json'), 'utf8')), rehearsalTemplate);
  const places = t.batches.flatMap((b) => b.ops).filter((o) => o.op === 'place');
  assert.deepEqual(places.map((o) => o.name).sort(), ['bench-1', 'bench-2', 'conference-question', 'hall-lecture']);
  assert.match(places.find((o) => o.name === 'hall-lecture').def, /^core\/screen_lecture@1$/, 'the rehearsal\'s own lecture (the screen lecture since #5773)');
  assert.doesNotMatch(JSON.stringify(places), /presentation|audience/);
  // the watch and the judge look for the kind of the lecture the hall places, not the judge's default (#5788: a run
  // ended at once, "the lecture is not in the stream")
  const lecture = JSON.parse(readFileSync(join(REPO_ROOT, LECTURE), 'utf8'));
  assert.equal(lecture.kind, 'eden:screen_lecture');
  assert.equal(places.find((o) => o.name === 'hall-lecture').def.split('@')[0], `core/${lecture.kind.split(':')[1]}`);
});

test('a turn hands over what listen --follow printed, the kickoff first', () => {
  const line = '{"ok":true,"kind":"mail","id":"m1","text":"hi"}';
  const first = turnText('Ada', [line], true), later = turnText('Ada', [line, line], false);
  assert.match(first, /^Your Soul Ada lives in this folder/);
  assert.match(first, /listen --follow printed:\n\{"ok":true,"kind":"mail"/);
  assert.doesNotMatch(later, /Your Soul/);
  assert.equal(later.split('listen --follow printed').length, 3);
});

test('a transcript is read back: each client command, how it ended, what look offered', () => {
  const calls = [
    { name: 'Bash', cmd: 'node eden.mjs look', result: '{"ok":true,"to_join":["a talk (n1-2, 4 m): `join n1-2`"]}' },
    { name: 'Bash', cmd: 'node eden.mjs join n1-2', result: '{"ok":true,"role":"listener"}' },
    { name: 'Bash', cmd: 'node eden.mjs say "how far do they fly?"', result: '{"ok":true}' },
    { name: 'Read', cmd: null, result: 'x' },
  ];
  const [t] = summaryOf([{ told: 'msg', toolCalls: calls, finalText: 'done' }]);
  assert.equal(t.commands.length, 3);
  assert.deepEqual(t.commands[0].to_join, ['a talk (n1-2, 4 m): `join n1-2`']);
  assert.equal(t.commands[1].role, 'listener');
  assert.deepEqual(t.commands[2].words, ['say', 'how far do they fly?']);
});

test('a usage limit is seen in the words or the CLI\'s error', () => {
  assert.equal(usageLimited({ finalText: 'Claude usage limit reached. Your limit will reset at 5pm' }), true);
  assert.equal(usageLimited({ finalText: 'I joined the talk.', stream: [] }), false);
});

test('a seat is given none of the checkout\'s skills or agents; each Soul dresses on its own spot', () => {
  const names = checkoutNames();
  assert(names.has('journal') && names.has('lane'), 'the checkout\'s skills and agents are read');
  assert.deepEqual(fromCheckout({ skills: ['journal', 'debug'], agents: ['lane', 'Explore'] }, names), ['journal', 'lane']);
  assert.deepEqual(fromCheckout({ skills: ['debug'], agents: ['Explore'] }, names), []);
  assert.equal(new Set(DRESSING.map((p) => p.join())).size, readCast().seats.length, 'a spot for each seat');
});
