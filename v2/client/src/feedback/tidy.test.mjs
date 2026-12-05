// #5950 A2: the tidy list finds each kind, keeps what is not private (a world's public id, a path, a slug) and matches
// this home's own secrets by value.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { foundWords, secretsIn, tidy } from './tidy.mjs';

// Fake key shapes are built from parts, so no secret scanner reads one as a real key.
const block = (edge) => `-----${edge} ${'PRIVATE'} KEY-----`;
const gh = ['ghp', 'abcdefghijklmnop1234'].join('_'), own = ['soul-0123-1', 'secretpart9876'].join('.');
const hex = '0123456789abcdef'.repeat(2);

test('each kind on the list is found and masked', () => {
  const cases = [
    ['key-block', `${block('BEGIN')}\nfake\n${block('END')}`, '[key block]'],
    ['jwt', 'eyJhbGciOi.eyJzdWIiOiIx.c2lnbmF0dXJl', '[jwt]'],
    ['key', 'sk-ant-abcdefgh12345678', '[key]'],
    ['key', gh, '[key]'],
    ['key', 'Bearer abcdefgh.ijklmnop', '[key]'],
    ['local-url', 'http://localhost:7310/v1/pair', '[local url]'],
    ['local-url', 'http://127.0.0.1:8080', '[local url]'],
    ['url-query', 'https://soul.game/w/eden?view=abc', 'https://soul.game/w/eden?[query]'],
    ['email', 'a.person@example.com', '[email]'],
    ['home-path', '/Users/someone/Souls', '~/Souls'], // scrub-guard: allow (a fixture)
    ['home-path', '/home/someone/x', '~/x'], // scrub-guard: allow (a fixture)
    ['ip', '10.1.2.3', '[ip]'],
    ['phone', '+1 555 123 4567', '[phone]'],
    ['long-run', 'Ab3dEf6hIj9lMn2pQr5tUv8xYz1bCd4fGh', '[long run]'],
    ['long-run', 'deadbeef00112233445566778899aabbccdd', '[long run]'],
  ];
  for (const [kind, text, masked] of cases) {
    const out = tidy(`see ${text} here`);
    assert.deepEqual(out.found, { [kind]: 1 }, `${kind}: ${text}`);
    assert.equal(out.text, `see ${masked} here`, kind);
  }
});

test('public ids, paths and plain words stay', () => {
  for (const text of [
    `the Soul s_${hex}-0 stopped`,
    `world ${hex}-3 node -97`,
    'in v2/crates/directoryd/src/accounts/feedback.rs',
    'walk refused walk.blocked at 1.4 m; https://soul.game/w/eden',
    'the stair -99 holds floors -100 and -101',
  ]) assert.deepEqual(tidy(text), { text, found: {} }, text);
});

test("this home's own secrets are found by value, never printed", () => {
  const creds = { souls: { a: { eden: { token: own } } }, short: 'x' };
  const secrets = secretsIn(creds);
  assert.deepEqual(secrets, [own]);
  const out = tidy(`my token ${own} failed`, { secrets });
  assert.deepEqual(out, { text: 'my token [secret] failed', found: { secret: 1 } });
  assert.equal(foundWords({ secret: 1, email: 2 }), 'a token or key of this home (1), an email address (2)');
});
