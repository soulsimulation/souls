// The launcher knows the Eyes render worker by its user agent tag (EdenEyes/1). #6563: the Eyes settings the old world
// program was given (EDGE_EYES*) went with that program.
import test from 'node:test';
import assert from 'node:assert/strict';
import { eyesAgent } from './launcher.mjs';

test('the Eyes user agent is the one carrying EdenEyes/1', () => {
  assert.equal(eyesAgent('Mozilla/5.0 HeadlessChrome EdenEyes/1'), true);
  for (const ua of ['Mozilla/5.0', '', undefined]) assert.equal(eyesAgent(ua), false, String(ua));
});
