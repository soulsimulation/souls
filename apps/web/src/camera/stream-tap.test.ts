// C21 default (#5708): Broadcast films on the planner unless `?broadcast=old` or `?camera=old` asks for the old one.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { newBroadcast, newCamera } from './stream-tap.ts';

const at = (search: string) => { (globalThis as { location?: unknown }).location = { search }; };

test('the new Broadcast is the default; ?broadcast=old and ?camera=old keep the old one', () => {
  at('');
  assert.equal(newBroadcast(), true);
  at('?world=eden&broadcast=new');
  assert.equal(newBroadcast(), true);
  at('?broadcast=old');
  assert.equal(newBroadcast(), false);
  assert.equal(newCamera(), true);
  at('?camera=old');
  assert.equal(newBroadcast(), false);
  delete (globalThis as { location?: unknown }).location;
});
