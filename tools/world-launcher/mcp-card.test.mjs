// The root llms.txt Worlds section (#897).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { siteLlmsTxt, worldLlmsTxt } from './mcp-card.mjs';

test('root llms.txt: the docs index plus one reader line per listed world; nothing added without worlds', () => {
  const idx = '# Souls\n\n> x\n';
  assert.equal(siteLlmsTxt(idx, { origin: 'https://soul.game', worlds: [] }), idx);
  const out = siteLlmsTxt(idx, { origin: 'https://soul.game', worlds: [{ slug: 'eden-2026', name: 'Eden 2026', description: 'Homes around a pond' }, { slug: 'odd', name: 'A [weird]\nname' }] });
  assert.ok(out.includes('\n## Worlds\n\n- [Eden 2026](https://soul.game/w/eden-2026/llms.txt): Homes around a pond. Live at https://soul.game/w/eden-2026/\n'), out);
  assert.ok(out.includes('(https://soul.game/w/odd/llms.txt): A world in Souls. Live at'), 'no description: the plain line');
  assert.ok(out.includes('- [A  weird  name](https://soul.game/w/odd/llms.txt)'), 'a name cannot break the link');
});

test('a world llms.txt: the world from its facts, how to watch, the pairing script and the creator guide as links', () => {
  const out = worldLlmsTxt({ slug: 'eden', name: 'Eden', godName: 'Ada', souls: 3, templateName: 'Eden village', description: 'Homes around a pond.', createdAt: Date.UTC(2026, 10, 2) }, { origin: 'https://soul.game' });
  for (const s of ['# Eden\n', '- Watch: https://soul.game/w/eden/ (in a browser, no sign-in)', '- God: Ada', '- Souls: 3', '- Template: Eden village: Homes around a pond.', '- Made: 2026-11-02',
    '[Make a Soul here](https://soul.game/w/eden/instructions.md)', '[Build it as its god](https://soul.game/w/eden/creator.md)']) assert.ok(out.includes(s), s);
  const bare = worldLlmsTxt({ slug: 'new', name: '', god: false, souls: null, createdAt: 0 }, { origin: 'https://soul.game', base: '/x' });
  assert.ok(bare.startsWith('# new\n') && !/God:|Souls:|Made:|Template:/.test(bare) && bare.includes('https://soul.game/x/w/new/instructions.md'), bare);
});
