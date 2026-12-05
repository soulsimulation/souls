// #5919: a ranked list's own arguments as the world receives them. A walk's gait from whichever walk names it, an
// argument a fallback would lose refused by name, and the parameters an act's answer echoes.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { rankedArgs, receivedParams } from './ranked.mjs';

const walk = (id, args) => ({ verb: 'eden:walk', this: id, ...(args ? { args } : {}) });

test('a gait on the last walk of the list is the whole walk list\'s, and leaves that walk\'s arguments', () => {
  const list = [walk('a1'), walk('b2'), walk('c3', { gait: 'run' })];
  assert.deepEqual(rankedArgs(list, list), { gait: 'run' });
  assert.deepEqual(list[2].args, {}, 'taken out, so nothing is left on the fallback');
  const first = [walk('a1', { gait: 'jog' }), walk('b2')];
  assert.deepEqual(rankedArgs(first, first), { gait: 'jog' }, 'on the first, as before');
  const same = [walk('a1', { gait: 'run' }), walk('b2', { gait: 'run' })];
  assert.deepEqual(rankedArgs(same, same), { gait: 'run' }, 'the same gait twice is one gait');
  assert.deepEqual(rankedArgs([walk('a1')], [walk('a1')]), { gait: undefined }, 'none named: a plain walk');
});

test('two different gaits are refused by name before anything is sent', () => {
  const list = [walk('a1', { gait: 'jog' }), walk('b2', { gait: 'run' })];
  const r = rankedArgs(list, list);
  assert.equal(r.code, 'act-gait-twice');
  assert.match(r.detail, /jog and run/);
});

test('another argument on a kept fallback is refused by name, saying which and where', () => {
  const list = [{ verb: 'eden:dance', this: 'me', form: 'dance' }, { verb: 'eden:yoga', this: 'me', form: 'yoga', args: { for: 60 } }];
  const r = rankedArgs(list, list);
  assert.equal(r.code, 'act-args-not-first');
  assert.match(r.detail, /for=60 on yoga:me/);
  assert.match(r.detail, /on the first act, or send that act in its own call/);
  // A fallback the local check dropped carries nothing to lose; a fallback kept as the first act sends its own.
  assert.deepEqual(rankedArgs(list, [list[1]]), { gait: undefined }, 'the first kept act carries its own arguments');
  assert.deepEqual(rankedArgs(list, [list[0]]), { gait: undefined }, 'a dropped fallback is not sent at all');
  // A gait on a fallback walk is not one of these: it is the list's.
  const walks = [walk('a1'), walk('b2', { gait: 'run' })];
  assert.deepEqual(rankedArgs(walks, walks), { gait: 'run' });
});

test('the answer echoes what the world received: targets, gait and the first act\'s arguments', () => {
  assert.deepEqual(receivedParams('a1 b2 c3', 'run', {}), { targets: ['a1', 'b2', 'c3'], gait: 'run' });
  assert.deepEqual(receivedParams('me', undefined, { for: 60, note: { 23: 'hello there' } }), { targets: ['me'], args: { for: 60, note: 'hello there' } });
  assert.deepEqual(receivedParams(undefined, undefined, undefined), { targets: [] });
});
