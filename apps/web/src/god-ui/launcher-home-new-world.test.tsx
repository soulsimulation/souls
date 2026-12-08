// #6420: a new world in one click: the New world dialog opens ready (a name, a starter template, Create enabled), and
// the new world opens at #god, which opens God Mode for its owner only.
import test from 'node:test'; import assert from 'node:assert/strict';
import { renderToStaticMarkup } from 'react-dom/server';
import { publishSession } from '../auth-session.ts';
import { defaultTemplate, godArrival, NewWorldDialog, suggestName, type LauncherTemplate } from './LauncherHome.tsx';
import { opensGodOnArrival } from './GodButton.tsx';

Object.assign(globalThis, { location: { origin: 'https://sim.example', pathname: '/', search: '?new=1', hash: '', href: 'https://sim.example/?new=1' } });
const t = (id: string, name = id): LauncherTemplate => ({ id, name, description: '', batches: 0 });
const SOUL_GAME = [t('empty', 'Empty plain'), t('eden', 'Eden village'), t('mars', 'Mars camp')];

test('the dialog opens ready: a two-word name and its address, the sign-in name as god, a starter, Create enabled', () => {
  publishSession({ mode: 'clerk', ready: true, authed: true, label: 'kim', avatarUrl: null, getToken: async () => null, login() {}, logout() {} });
  const html = renderToStaticMarkup(<NewWorldDialog templates={[...SOUL_GAME, t('starter', 'Starter')]} onClose={() => {}}/>);
  const name = /<input id="lh-name"[^>]* value="([^"]*)"/.exec(html)?.[1] ?? '';
  assert.match(name, /^[A-Z][a-z]+ [A-Z][a-z]+$/, 'a generated two-word name');
  assert.match(html, new RegExp(`/w/${name.toLowerCase().replace(' ', '-')}</code>`), 'the address preview under it');
  assert.match(html, /<input id="lh-god"[^>]* value="kim"/, 'the sign-in name as god');
  assert.match(html, /data-template="starter"><input type="radio" name="template" checked=""/, 'the starter chosen');
  const create = /<button type="submit"[^>]*data-create="1"[^>]*>/.exec(html)?.[0] ?? '';
  assert.ok(create && !/disabled/.test(create), 'Create world enabled at once');
  assert.doesNotMatch(html, /validated edits|Soul/, 'no validated edits, nothing about Souls');
});

test('a generated name comes from the short lists, never the account', () => {
  assert.equal(suggestName(() => 0), 'Willow Hollow');
  assert.equal(suggestName(() => 0.9999), 'Juniper Rise');
  for (let i = 0; i < 50; i++) assert.match(suggestName(), /^[A-Z][a-z]+ [A-Z][a-z]+$/);
});

test('the default template: starter, else hello-hamlet, else the first that is not empty, else empty', () => {
  assert.equal(defaultTemplate([...SOUL_GAME, t('hello-hamlet'), t('starter')]), 'starter');
  assert.equal(defaultTemplate([...SOUL_GAME, t('hello-hamlet')]), 'hello-hamlet');
  assert.equal(defaultTemplate(SOUL_GAME), 'eden', "soul.game's list of 6 Dec: Eden village, not Empty plain");
  assert.equal(defaultTemplate([t('empty')]), 'empty');
  assert.equal(defaultTemplate([]), 'empty');
});

test('after Create the page goes to the new world at #god', () => {
  assert.equal(godArrival('/w/willow-hollow/', 'https://sim.example/?new=1'), 'https://sim.example/w/willow-hollow/#god');
  assert.equal(godArrival('https://soul.example/w/a/#watch', 'https://sim.example/'), 'https://soul.example/w/a/#god');
});

test('#god opens God Mode for the world\'s owner; a visitor gets nothing from it', () => {
  assert.equal(opensGodOnArrival('#god', true), true);
  assert.equal(opensGodOnArrival('#god', false), false, 'a visitor, or before the world has answered');
  assert.equal(opensGodOnArrival('#watch', true), false);
  assert.equal(opensGodOnArrival('', true), false);
});
