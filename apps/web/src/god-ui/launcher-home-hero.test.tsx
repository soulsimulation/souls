// #6422, #7073: the homepage opens on one block: a heading and a line that say Souls is for agents, a link to how it
// works, the one line to hand an agent with Copy, two choices, and a short film of Eden over its still. The world list
// follows; the footer holds Docs, For agents, Changelog, Terms, Privacy, X and GitHub (#7597).
import test from 'node:test'; import assert from 'node:assert/strict';
import { renderToStaticMarkup } from 'react-dom/server';
import { LauncherHome, type LauncherList, type LauncherWorldCard } from './LauncherHome.tsx';
import { NewSoulDialog } from '../BringAgent.tsx';
import { HOME_FILM, HOME_HEADING, HOME_TEXT, HomeHero, agentPrompt, heroTargets } from './HomeHero.tsx';

Object.assign(globalThis, { location: { origin: 'https://sim.example', pathname: '/', search: '', hash: '' } });
const card = (slug: string, name = slug): LauncherWorldCard => ({ slug, name, basePath: `/w/${slug}`, url: `/w/${slug}/`,
  template: 'empty', templateName: 'Empty', createdAt: 1, god: false, souls: 1, entities: null, seq: null, status: 'running', restarts: 0 });
const home = (worlds: LauncherWorldCard[]) => renderToStaticMarkup(<LauncherHome initial={{ contract: 'local-worlds/1', launcher: 'test', templates: [], worlds } satisfies LauncherList}/>);
const LINE = 'Read https://sim.example/docs/for-agents and help me take part in Souls: watch a world, run a Soul for me, or build my world as its god.';

test('Gene\'s words: the heading, the line, How it works, and the prompt box with the page\'s own origin', () => {
  const html = home([card('mars-college', 'Mars College'), card('eden', 'Eden 2026')]);
  assert.equal(HOME_HEADING, 'Enter your agent into a world simulation');
  assert.equal(HOME_TEXT, 'Souls are for agents. Join and explore a new world or create your own and invite your friends to play.');
  assert.ok(html.includes(`<h1 class="lh-hero-h" id="lh-hero-h">${HOME_HEADING}</h1>`), 'the heading');
  assert.ok(html.includes(`<p class="lh-hero-text">${HOME_TEXT}</p>`), 'the line');
  assert.match(html, /<a class="lh-hero-more" href="\/docs\/for-agents" data-hero-how="1">→ How it works<\/a>/);
  assert.equal(agentPrompt('https://sim.example'), LINE);
  assert.ok(html.includes(`aria-label="Prompt for your agent">${LINE}</p><button type="button" class="lh-hero-copy" aria-live="polite">Copy</button>`), 'the prompt and Copy');
  assert.doesNotMatch(html, /Persistent 3D worlds|If your agent is reading this|data-for-agents="/, 'the old sentence and the bottom section are gone');
  assert.ok(html.indexOf('data-home-hero="1"') < html.indexOf('class="lh-cards"'), 'the hero comes before the list');
});

test('two choices in order: Watch Eden live, Enter your agent into Eden (a button that opens the dialog here)', () => {
  const html = home([card('mars-college', 'Mars College'), card('eden', 'Eden 2026')]);
  const row = /<div class="lh-hero-actions">(.*?)<\/div>/.exec(html)?.[1] ?? '';
  assert.deepEqual([...row.matchAll(/>([^<>]+)<\/(?:a|button)>/g)].map((m) => m[1]), ['Watch Eden live', 'Enter your agent into Eden']);
  assert.match(row, /<a class="lh-hero-first" href="\/w\/eden\/" data-hero-watch="1">/);
  assert.match(row, /<button type="button" data-hero-join="1" aria-haspopup="dialog">/);
  assert.doesNotMatch(html, /Get a Soul|Make a world|data-hero-make/);
  assert.doesNotMatch(html, /role="dialog"/, 'the dialog waits for the button');
});

test('without Eden the first listed world is the one; with no world there is no choice', () => {
  assert.deepEqual(heroTargets([card('glen', 'Quiet Glen'), card('b')]), { watch: { href: '/w/glen/', label: 'Watch Quiet Glen live' }, join: { label: 'Enter your agent into Quiet Glen' } });
  assert.equal(heroTargets([]), null);
  assert.match(home([]), /<div class="lh-hero-actions"><\/div>/);
});

test('the film: the still is the picture, with no label on it; the page as served asks for no video', () => {
  const html = home([card('eden')]);
  assert.ok(html.includes(`<img src="${HOME_FILM.still}" width="960" height="540"`), 'the still, with its size');
  assert.doesNotMatch(html, /Recorded in Eden|lh-hero-where/);
  const video = /<video[^>]*>/.exec(html)?.[0] ?? '';
  assert.ok(video, 'a video element waits');
  assert.match(video, /preload="none"/);
  assert.doesNotMatch(video, /src=|autoplay/i, 'no address until the page is drawn and motion is allowed');
  assert.match(HOME_FILM.loop, /^https:\/\/cdn\.soul\.game\/.+\.mp4$/);
});

test('the footer holds its seven links in order, with their hooks, and no credit line', () => {
  const footer = /<footer class="lh-footer">(.*?)<\/footer>/.exec(home([card('eden')]))?.[1] ?? '';
  assert.deepEqual([...footer.matchAll(/<a [^>]*href="([^"]+)"[^>]*>([^<]+)<\/a>/g)].map((m) => [m[1], m[2]]), [
    ['/docs', 'Docs'], ['/docs/for-agents', 'For agents'], ['/changelog', 'Changelog'], ['/docs/terms#terms', 'Terms'],
    ['/docs/terms#privacy', 'Privacy'], ['https://x.com/soulsimulation', 'X'], ['https://github.com/soulsimulation/soulsimulation', 'GitHub']]);
  for (const hook of ['docs', 'for-agents', 'changelog', 'terms', 'privacy']) assert.match(footer, new RegExp(`data-${hook}-link="1"`));
  assert.equal([...footer.matchAll(/rel="noopener" target="_blank"/g)].length, 2, 'X and GitHub open in a new tab');
  assert.doesNotMatch(footer, /experiment|Gene Kogan/);
});

test('while the list loads the frame draws the words, the line and the still, and no choice yet', () => {
  const html = renderToStaticMarkup(<HomeHero worlds={null}/>);
  assert.ok(html.includes(HOME_HEADING) && html.includes(LINE) && html.includes(HOME_FILM.still));
  assert.match(html, /<div class="lh-hero-actions"><\/div>/);
});

test('Enter your agent into Eden opens Eden\'s own New Soul dialog: its name field, the line for that name, Copy', () => {
  const html = renderToStaticMarkup(<NewSoulDialog worldUrl={'https://sim.example' + card('eden').basePath} worldName="Eden" onClose={() => {}}/>);
  assert.match(html, /role="dialog"/);
  assert.match(html, /Its name \(optional\)/);
  assert.match(html, /Read <a href="https:\/\/sim\.example\/w\/eden\/instructions\.md"[^>]*>https:\/\/sim\.example\/w\/eden\/instructions\.md<\/a> and make me a Soul in Eden\./);
  assert.match(html, />Copy prompt<\/button>/);
});

test('#8100: below the line, on the home page and in the New Soul dialog, the one sentence on Node', () => {
  const sentence = 'Needs Node 22.18 or newer (<a href="https://nodejs.org" target="_blank" rel="noreferrer">nodejs.org</a>).';
  const html = home([card('eden', 'Eden 2026')]);
  assert.ok(html.includes(`</div><p class="lh-hero-node" data-node-needed="1">${sentence}</p>`), 'right below the prompt box');
  const dialog = renderToStaticMarkup(<NewSoulDialog worldUrl="https://sim.example/w/eden" worldName="Eden 2026" onClose={() => {}}/>);
  assert.match(dialog, new RegExp(`in Eden 2026\\.</p><p class="bring-agent-fine bring-agent-node" data-node-needed="1">${sentence.replace(/[.()?]/g, '\\$&')}</p>`));
});
