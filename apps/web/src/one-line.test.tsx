// #6565: one line everywhere. The home page's New Soul dialog for Eden (#7073), Eden's own, the docs' home
// (docs/site/index.md) and the README give a new person's agent the same sentence for Eden.
import test from 'node:test'; import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { agentOnboarding, LOOK_ASK } from './auth-ui.ts';
import { agentPrompt, heroWorld } from './god-ui/HomeHero.tsx';

const repo = (file: string) => readFileSync(new URL(`../../../${file}`, import.meta.url), 'utf8');
/** The one-line prompt in a page's `text` code block that reads a world's instructions. */
const fenced = (md: string) => [...md.matchAll(/```text\n([^\n]*instructions\.md[^\n]*)\n```/g)].map((m) => m[1]);

test('#6565: the home page, the New Soul dialog, /docs and the README give Eden the same line', () => {
  const eden = { slug: 'eden', name: 'Eden 2026', basePath: '/w/eden' };
  const dialog = agentOnboarding('https://soul.game/w/eden/', eden.name).text;
  assert.equal(dialog, 'Read https://soul.game/w/eden/instructions.md and make me a Soul in Eden 2026. ' + LOOK_ASK);
  const home = heroWorld([{ slug: 'mars', name: 'Mars', url: '/w/mars/', basePath: '/w/mars' }, { ...eden, url: '/w/eden/' }]);
  assert.equal(home && agentOnboarding('https://soul.game' + home.basePath, home.name).text, dialog, 'the home page\'s dialog: Eden, wherever it is listed');
  assert.deepEqual(fenced(repo('README.md')), [dialog], 'the README');
  assert.deepEqual(fenced(repo('docs/site/index.md')), [dialog], '/docs');
  assert.deepEqual(fenced(repo('docs/site/run-a-soul.md')), [dialog], '/docs/run-a-soul');
});

test('#6565: with no Eden the home page\'s dialog is for the first listed world', () => {
  const home = heroWorld([{ slug: 'mars', name: 'Mars College', url: '/w/mars/', basePath: '/w/mars' }, { slug: 'toy', name: 'Toy', url: '/w/toy/', basePath: '/w/toy' }]);
  assert.equal(home && agentOnboarding('https://soul.game' + home.basePath, home.name).text,
    'Read https://soul.game/w/mars/instructions.md and make me a Soul in Mars College. ' + LOOK_ASK);
});

test('#7547: the line asks what the Soul looks like, keeps a photo on the owner\'s machine, and falls back to its persona', () => {
  assert.match(LOOK_ASK, /what it looks like, in words or a photo/); assert.match(LOOK_ASK, /photo stays here: only the look goes to the world/);
  assert.match(LOOK_ASK, /`look set`/); assert.match(LOOK_ASK, /`help looks`/); assert.match(LOOK_ASK, /if I say nothing, give it a look that fits who it is/);
});

test('#7073: the hero\'s line, with the site\'s own origin', () => {
  assert.equal(agentPrompt('https://soul.game'), 'Read https://soul.game/docs/for-agents and help me take part in Souls: watch a world, run a Soul for me, or build my world as its god.');
});
