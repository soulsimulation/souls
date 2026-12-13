import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ARRIVAL_WAIT_MS, ArrivalWatch, JoinWatch, arrivalNote } from './soul-arrival.ts';

test('#7892: the note names the Soul as the owner\'s', () => {
  assert.equal(arrivalNote('Ash'), 'This is Ash, your Soul.');
  assert.equal(arrivalNote('  '), 'This is your Soul.');
  assert.equal(arrivalNote(null), 'This is your Soul.');
});

test('#7892: a Soul newly on the owner\'s list arrives once, when its body is in the picture; the first list is not new', () => {
  const w = new ArrivalWatch(), here = new Set<string>();
  w.listed(['s_old'], 0);
  here.add('s_old');
  assert.deepEqual(w.due((id) => here.has(id), 1), [], 'what the person already had is not announced');
  w.listed(['s_old', 's_new'], 10);
  assert.equal(w.pending, 1);
  assert.deepEqual(w.due((id) => here.has(id), 20), [], 'not yet in the picture: it waits');
  here.add('s_new');
  assert.deepEqual(w.due((id) => here.has(id), 30), ['s_new']);
  assert.deepEqual(w.due((id) => here.has(id), 40), [], 'once');
  w.listed(['s_old', 's_new'], 50);
  assert.equal(w.pending, 0, 'a list asked again does not make it new again');
});

test('#7892: the card\'s own arrival is not made twice; a Soul that never comes is forgotten', () => {
  const w = new ArrivalWatch();
  w.listed([], 0);
  w.announced('s_card');
  w.listed(['s_card', 's_late'], 10);
  assert.equal(w.pending, 1, 'the one the card announced is not waited for');
  assert.deepEqual(w.due(() => false, 10 + ARRIVAL_WAIT_MS + 1), []);
  assert.equal(w.pending, 0);
  assert.deepEqual(w.due(() => true, 10 + ARRIVAL_WAIT_MS + 2), [], 'past its wait it never takes the camera');
});

test('#7892: a body joining the picture is noticed; the first picture is not a join', () => {
  const j = new JoinWatch();
  assert.equal(j.seen(['s_a', 's_b']), false);
  assert.equal(j.seen(['s_a', 's_b']), false);
  assert.equal(j.seen(['s_a', 's_b', 's_c']), true);
  assert.equal(j.seen(['s_a']), false, 'leaving is not joining');
});
