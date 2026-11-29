import test from 'node:test';
import assert from 'node:assert/strict';
import { failedTests, body } from './nightly-report.mjs';

test('failed tests are read from cargo, node TAP and node spec lines, once each', () => {
  const log = [
    '2026-11-28T15:50:12.1234567Z test a4_two_teams ... FAILED',
    '2026-11-28T15:50:12.1234567Z test a3_four_souls ... ok',
    'not ok 3 - the walk keeps its baseline # TODO',
    "2026-11-28T15:41:50.4684101Z packages/camera test: not ok 21 - \\#3379 a world's facts give the camera its solids",
    '\x1b[31m✖ server shard reads its own world (12.5ms)\x1b[39m',
    '✖ failing tests:',
    '✖ server shard reads its own world (12.5ms)',
    'test a4_two_teams ... FAILED',
  ].join('\n');
  assert.deepEqual(failedTests(log), ['a4_two_teams', 'the walk keeps its baseline', "#3379 a world's facts give the camera its solids", 'server shard reads its own world']);
});

test('the comment names each failed job and its tests, a long list cut at 20', () => {
  const many = Array.from({ length: 23 }, (_, i) => `t${i}`);
  const text = body({ runUrl: 'https://github.com/o/r/actions/runs/1', sha: '0123456789abcdef', ref: 'main', event: 'schedule',
    jobs: [{ name: 'v2-worldd-edit', url: 'u1', tests: ['a4'] }, { name: 'packages', url: 'u2', tests: [] }, { name: 'server-1', url: 'u3', tests: many }] });
  assert.match(text, /^\*\*Red\*\* schedule run of `ci` on `main` at 012345678: /);
  assert.match(text, /- \[v2-worldd-edit\]\(u1\): `a4`/);
  assert.match(text, /- \[packages\]\(u2\): no test named/);
  assert.match(text, /`t19`, and 3 more/);
  assert.doesNotMatch(text, /`t20`/);
});
