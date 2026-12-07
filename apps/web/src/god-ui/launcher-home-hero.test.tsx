// #6422: the homepage opens on one block: the sentence that says what Souls is, three choices in order, and a short
// film of Eden over its still. The world list follows, and the line to hand an agent comes after it.
import test from 'node:test'; import assert from 'node:assert/strict';
import { renderToStaticMarkup } from 'react-dom/server';
import { LauncherHome, type LauncherList, type LauncherWorldCard } from './LauncherHome.tsx';
import { HOME_FILM, HOME_LINE, HomeHero, heroTargets } from './HomeHero.tsx';

Object.assign(globalThis, { location: { origin: 'https://sim.example', pathname: '/', search: '', hash: '' } });
const card = (slug: string, name = slug): LauncherWorldCard => ({ slug, name, basePath: `/w/${slug}`, url: `/w/${slug}/`,
  template: 'empty', templateName: 'Empty', createdAt: 1, god: false, souls: 1, entities: null, seq: null, status: 'running', restarts: 0 });
const home = (worlds: LauncherWorldCard[]) => renderToStaticMarkup(<LauncherHome initial={{ contract: 'local-worlds/1', launcher: 'test', templates: [], worlds } satisfies LauncherList}/>);

test('the blocks in order: the hero, the world list, then the line for an agent', () => {
  const html = home([card('mars-college', 'Mars College'), card('eden', 'Eden 2026')]);
  const hero = html.indexOf('data-home-hero="1"'), cards = html.indexOf('class="lh-cards"'), agents = html.indexOf('data-for-agents="1"');
  assert.ok(hero >= 0 && cards >= 0 && agents >= 0, 'all three drawn');
  assert.ok(hero < cards && cards < agents, 'hero, list, agents');
  assert.ok(html.includes('Persistent 3D worlds where every character is run by its owner’s own AI agent.'), 'the sentence');
  assert.equal(HOME_LINE, 'Persistent 3D worlds where every character is run by its owner’s own AI agent.');
  assert.match(html, /If your agent is reading this/);
  assert.doesNotMatch(html, /Souls are for agents/);
});

test('three choices in order: Watch Eden live, Get a Soul (Eden at #join), Make a world', () => {
  const html = home([card('mars-college', 'Mars College'), card('eden', 'Eden 2026')]);
  const row = /<div class="lh-hero-actions">(.*?)<\/div>/.exec(html)?.[1] ?? '';
  assert.deepEqual([...row.matchAll(/>([^<>]+)<\/(?:a|button)>/g)].map((m) => m[1]), ['Watch Eden live', 'Get a Soul', 'Make a world']);
  assert.match(row, /<a class="lh-hero-first" href="\/w\/eden\/" data-hero-watch="1">/);
  assert.match(row, /<a href="\/w\/eden\/#join" data-hero-join="1">/);
  assert.match(row, /<button type="button" data-hero-make="1">/);
});

test('without Eden the first listed world is the one to watch; with no world only Make a world is offered', () => {
  assert.deepEqual(heroTargets([card('glen', 'Quiet Glen'), card('b')]), { watch: { href: '/w/glen/', label: 'Watch Quiet Glen live' }, join: { href: '/w/glen/#join', label: 'Get a Soul' } });
  assert.equal(heroTargets([]), null);
  const row = /<div class="lh-hero-actions">(.*?)<\/div>/.exec(home([]))?.[1] ?? '';
  assert.deepEqual([...row.matchAll(/>([^<>]+)<\/(?:a|button)>/g)].map((m) => m[1]), ['Make a world']);
});

test('the film: the still is the picture, labelled; the page as served asks for no video', () => {
  const html = home([card('eden')]);
  assert.ok(html.includes(`<img src="${HOME_FILM.still}" width="960" height="540"`), 'the still, with its size');
  assert.match(html, /Recorded in Eden/);
  const video = /<video[^>]*>/.exec(html)?.[0] ?? '';
  assert.ok(video, 'a video element waits');
  assert.match(video, /preload="none"/);
  assert.doesNotMatch(video, /src=|autoplay/i, 'no address until the page is drawn and motion is allowed');
  assert.match(HOME_FILM.loop, /^https:\/\/cdn\.soul\.game\/.+\.mp4$/);
});

test('while the list loads the frame draws the sentence and the still, and no choice yet', () => {
  const html = renderToStaticMarkup(<HomeHero worlds={null}/>);
  assert.ok(html.includes(HOME_LINE) && html.includes(HOME_FILM.still));
  assert.match(html, /<div class="lh-hero-actions"><\/div>/);
});
