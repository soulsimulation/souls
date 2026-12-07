// #6565: one line everywhere. The home page, Eden's New Soul dialog, the docs' home (docs/site/index.md) and the README
// give a new person's agent the same sentence for Eden.
import test from 'node:test'; import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { agentOnboarding } from './auth-ui.ts';
import { agentPrompt } from './god-ui/LauncherHome.tsx';

const repo = (file: string) => readFileSync(new URL(`../../../${file}`, import.meta.url), 'utf8');
/** The one-line prompt in a page's `text` code block that reads a world's instructions. */
const fenced = (md: string) => [...md.matchAll(/```text\n([^\n]*instructions\.md[^\n]*)\n```/g)].map((m) => m[1]);

test('#6565: the home page, the New Soul dialog, /docs and the README give Eden the same line', () => {
  const eden = { slug: 'eden', name: 'Eden 2026', basePath: '/w/eden' };
  const dialog = agentOnboarding('https://soul.game/w/eden/', eden.name).text;
  assert.equal(dialog, 'Read https://soul.game/w/eden/instructions.md and make me a Soul in Eden 2026.');
  assert.equal(agentPrompt('https://soul.game', [{ slug: 'mars', name: 'Mars', basePath: '/w/mars' }, eden]), dialog, 'the home page: Eden, wherever it is listed');
  assert.deepEqual(fenced(repo('README.md')), [dialog], 'the README');
  assert.deepEqual(fenced(repo('docs/site/index.md')), [dialog], '/docs');
  assert.deepEqual(fenced(repo('docs/site/run-a-soul.md')), [dialog], '/docs/run-a-soul');
});

test('#6565: with no Eden the home page gives the first listed world\'s line', () => {
  assert.equal(agentPrompt('https://soul.game', [{ slug: 'mars', name: 'Mars College', basePath: '/w/mars' }, { slug: 'toy', name: 'Toy', basePath: '/w/toy' }]),
    'Read https://soul.game/w/mars/instructions.md and make me a Soul in Mars College.');
});
