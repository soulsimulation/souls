// The root llms.txt Worlds section (#897).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { siteLlmsTxt } from './mcp-card.mjs';

test('root llms.txt: the docs index plus one reader line per listed world; nothing added without worlds', () => {
  const idx = '# Souls\n\n> x\n';
  assert.equal(siteLlmsTxt(idx, { origin: 'https://soul.game', worlds: [] }), idx);
  const out = siteLlmsTxt(idx, { origin: 'https://soul.game', worlds: [{ slug: 'eden-2026', name: 'Eden 2026' }, { slug: 'odd', name: 'A [weird]\nname' }] });
  assert.match(out, /\n## Worlds\n\n- \[Eden 2026\]\(https:\/\/soul\.game\/w\/eden-2026\/llms\.txt\): a world in Souls/);
  assert.ok(out.includes('- [A  weird  name](https://soul.game/w/odd/llms.txt)'), 'a name cannot break the link');
});
