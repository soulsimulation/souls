// #5006 row 4: a creator's request reads as a creator's on the pairing card; a Soul's keeps its words.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { alreadyLine, answeredLine, askedAgo, deviceName, isChatApp, pairWords } from './words.ts';

test('#7750: a chat app is named as an app without exposing its redirect as a device', () => {
  const w = pairWords('soul', null, 'chat app');
  assert.equal(w.heading, 'A chat app is asking to act as your Soul');
  assert.equal(w.approved, 'Approved. The chat app can now act as your Soul.');
  assert.match(w.warn, /started this yourself.*code below matches/);
  assert.equal(isChatApp('creator', 'chat app'), false, 'creator requests retain their own presentation');
  assert.equal(isChatApp('soul', 'Claude Code'), false);
  assert.equal(deviceName('chat: callback.example:8123'), 'a chat app');
  assert.equal(deviceName('studio laptop'), 'studio laptop');
  const answered = answeredLine({ state: 'approved', label: 'chat app', device: 'chat: callback.example:8123', scope: 'soul', at: 1_800_000_000 });
  assert.match(answered, /chat app connects as your Soul/);
  assert.doesNotMatch(answered, /callback|8123/);
});

test('#7750: request age uses singular units and whole seconds', () => {
  for (const [seconds, expected] of [[0, '0 seconds ago'], [1, '1 second ago'], [1.7, '1 second ago'], [2, '2 seconds ago'],
    [90, '2 minutes ago'], [3600, '60 minutes ago'], [5400, '2 hours ago'], [129600, '2 days ago']] as const) {
    assert.equal(askedAgo(seconds), expected);
  }
});

test('#6304 G1: a creator request says exactly Gene\'s words: godmode in the world, no warning, no extra rows', () => {
  const w = pairWords('creator', 'Mars College 2026');
  assert.equal(w.heading, 'An agent is asking for godmode in Mars College 2026');
  assert.equal(w.approved, 'Approved. The agent now has godmode in your world.');
  assert.deepEqual([w.warn, w.term, w.what], ['', '', null]);
  assert.equal(pairWords('creator').heading, 'An agent is asking for godmode in your world');
});

test('a Soul request keeps the Soul words the page starts with', () => {
  const w = pairWords('soul');
  assert.equal(w.heading, 'A device is asking to act as your Soul');
  assert.equal(w.approved, 'Approved. The device now holds your Soul.');
  assert.equal(w.term, 'Soul');
  assert.equal(w.what, null);
  assert.deepEqual(pairWords(undefined), w, 'an answer without a scope is a Soul\'s');
  // the page's own first words are the Soul's, so a Soul's card reads the same before and after the request shows
  const page = readFileSync(new URL('../../pair.html', import.meta.url), 'utf8').replace(/\s+/g, ' ');
  assert.ok(page.includes(`<h1 id="heading">${w.heading}</h1>`));
  assert.ok(page.includes(w.warn), 'the warning on the page is the Soul\'s');
});

test('#5914: an answered code says how it was answered, never unknown-code', () => {
  const at = 1_800_000_000;
  const approved = answeredLine({ state: 'approved', device: 'studio laptop', label: 'Claude Code', scope: 'soul', name: 'Wren', connected: true, at });
  assert.match(approved, /^Already approved: Claude Code on studio laptop is connected as Wren since /);
  assert.match(answeredLine({ state: 'approved', device: 'desk', label: 'Claude Code', scope: 'creator', connected: true, at }), /connected as this world's creator since /);
  assert.match(answeredLine({ state: 'approved', label: 'Claude Code', scope: 'soul', connected: false, at }), /^Already approved, .*: Claude Code connects as your Soul when it next asks\.$/);
  assert.match(answeredLine({ state: 'declined', at }), /^Already declined, /);
  assert.match(answeredLine({ state: 'refused', refusal: 'unknown-soul', at }), /^Already answered: refused \(unknown-soul\)/);
  // the world page never shows the computer's name
  assert.doesNotMatch(answeredLine({ state: 'approved', device: 'studio laptop', label: 'Claude Code', connected: true, at }, { device: false }), /studio laptop/);
  for (const a of [approved, answeredLine({ state: 'declined', at })]) assert.doesNotMatch(a, /unknown-code|Nothing to approve/);
  assert.equal(alreadyLine('already-approved'), 'Already approved. Nothing more to do here.');
  assert.match(alreadyLine('already-declined') ?? '', /^Already declined/);
  assert.equal(alreadyLine('soul-connected'), null, 'another refusal keeps its own words');
});

test('#7891: the one screen follows only its own sign-in\'s way back, and only for the browser that asked', async () => {
  const { askedHere, chatHost, doneHref, oneRefused, returnOf, suggestSoulName } = await import('./words.ts');
  const page = 'https://soul.example/pair?code=BCDF-GHJK';
  assert.deepEqual(returnOf('https://soul.example/w/eden/oauth/authorize?wait=abc_DEF-1', page),
    { href: 'https://soul.example/w/eden/oauth/authorize?wait=abc_DEF-1', world: 'eden' });
  for (const bad of [null, '', 'https://elsewhere.example/w/eden/oauth/authorize?wait=a', '//elsewhere.example/w/eden/oauth/authorize?wait=a',
    'https://soul.example/w/eden/oauth/token?wait=a', 'https://soul.example/w/eden/oauth/authorize?wait=a&redirect_uri=x',
    'https://soul.example/w/eden/oauth/authorize?wait=a#x', 'https://soul.example/w/Eden/oauth/authorize?wait=a', 'javascript:alert(1)']) {
    assert.equal(returnOf(bad, page), null, String(bad));
  }
  assert.equal(doneHref('https://soul.example/w/eden/oauth/authorize?wait=a'), 'https://soul.example/w/eden/oauth/authorize?wait=a&done=1');
  // the sign-in's cookie, named for this code; on https only the __Host- one counts
  assert.equal(askedHere('a=1; __Host-souls-pair-BCDF-GHJK=1', 'BCDF-GHJK', false), true);
  assert.equal(askedHere('__Host-souls-pair-BCDF-GHJL=1', 'BCDF-GHJK', false), false, 'another request\'s');
  assert.equal(askedHere('souls-pair-BCDF-GHJK=1', 'BCDF-GHJK', false), false, 'unprefixed off loopback');
  assert.equal(askedHere('souls-pair-BCDF-GHJK=1', 'BCDF-GHJK', true), true, 'unprefixed on loopback');
  assert.equal(askedHere('', 'BCDF-GHJK', true), false);
  assert.equal(askedHere('__Host-souls-pair-=1', '', false), false);
  assert.equal(chatHost('chat: claude.ai'), 'claude.ai');
  assert.equal(chatHost('studio laptop'), null);
  assert.match(suggestSoulName(() => 0), /^[A-Z][a-z]+$/);
  assert.equal(suggestSoulName(() => 0.999999), suggestSoulName(() => 0.999999));
  assert.equal(oneRefused('name-taken', 'Eden', 'Ash'), 'Another Soul in Eden is called Ash. Choose another name.');
  assert.match(oneRefused('unknown-code', 'Eden', 'Ash'), /^Not approved: /);
});
