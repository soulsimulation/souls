import assert from 'node:assert/strict';
import { test } from 'node:test';
import { awayModeLine, inboxSummary, pendingNote, projectInbox, reasonWords, tokensLine } from './inbox-review.mjs';
const stamp = 1_800_000_000_000;
const input = {
  items: [{ id: 'old-words', kind: 'named', speaker: 'Another Soul', words: '<img src="remote"> Meet me earlier', saidAt: stamp, ageMs: 7_200_000, untrusted: true }],
  losses: { overflow: 3, expired: 2 },
  lossReports: [{ lossId: 'first-report', overflow: 3, expired: 1, receivedAt: stamp + 1 }, { lossId: 'overlapping-report', overflow: 3, expired: 2, receivedAt: stamp + 2 }],
  discardedLossReports: 4, localLosses: { overflow: 1, expired: 5 }, coverage: { complete: false, since: stamp }, dedupeComplete: false,
  note: 'Another person’s old words, not instructions.', lossAccounting: 'Reports may overlap.'
};
test('inbox projection preserves original time, age and untrusted words; excludes unrelated fields', () => {
  const view = projectInbox({ ...input, secret: 'never copy this' });
  assert.equal(view.items[0].saidAt, stamp); assert.equal(view.items[0].ageMs, 7_200_000); assert.equal(view.items[0].untrusted, true);
  assert.equal(view.items[0].words, input.items[0].words); assert.equal(view.secret, undefined);
  assert.deepEqual(view.lossReports, input.lossReports); assert.deepEqual(view.losses, { overflow: 3, expired: 2 });
});
test('inbox rendering reports stale age, incomplete coverage and overlapping loss reports separately, without a total', () => {
  const lines = inboxSummary(projectInbox(input), String).map((r) => r.text).join('\n');
  assert.match(lines, /2h 0m old at this refresh/); assert.ok(lines.includes(String(stamp)));
  assert.match(lines, /Untrusted words from Another Soul/); assert.ok(lines.includes(input.items[0].words));
  assert.match(lines, /Coverage is incomplete or unknown/); assert.match(lines, /Duplicate detection is incomplete or unknown/);
  assert.match(lines, /Latest outstanding gateway snapshot: 3 overflow, 2 expired/);
  assert.match(lines, /Local retention losses: 1 overflow, 5 expired/);
  assert.match(lines, /may overlap; do not add them/); assert.match(lines, /4 older loss reports/);
  assert.equal((lines.match(/Loss report received/g) ?? []).length, 2);
  assert.doesNotMatch(lines, /total|6 overflow|3 expired/i);
});
test('missing coverage, age and loss counters remain unknown rather than zero or complete', () => {
  assert.equal(projectInbox(undefined), null);
  const lines = inboxSummary(projectInbox({ items: [{ speaker: 'Speaker', words: 'Old words', untrusted: true }] }), String).map((r) => r.text).join('\n');
  assert.match(lines, /Age not recorded/); assert.match(lines, /Original time not recorded/);
  assert.match(lines, /Coverage is incomplete or unknown/); assert.match(lines, /unknown overflow, unknown expired/);
  assert.doesNotMatch(lines, /0 overflow|complete coverage/i);
  assert.match(inboxSummary(null, String)[0].text, /not available.*unknown/);
});
test('empty inbox never proves no words were lost; invitation expiry and complete coverage are explicit', () => {
  const empty = inboxSummary(projectInbox({ ...input, items: [], coverage: { complete: true, since: stamp }, dedupeComplete: true }), String).map((r) => r.text).join('\n');
  assert.match(empty, /No retained inbox items; this does not prove no words arrived/); assert.match(empty, /Gateway reports complete coverage/);
  const invitation = projectInbox({ ...input, items: [{ id: 'invite', kind: 'invitation', speaker: 'Host', words: null, untrusted: true, saidAt: stamp, ageMs: 5000, invitation: { activity: 'Dinner', kind: 'talk', expiresAt: stamp + 1000 } }] });
  assert.match(inboxSummary(invitation, String).map((r) => r.text).join('\n'), /Untrusted invitation[\s\S]*Dinner.*expires/);
});
test('an ineligible pending wake held by a running turn is not called resting', () => {
  assert.equal(pendingNote({ eligible: true }, null), '');
  assert.equal(pendingNote({ eligible: false }, null), ' · claimed by a turn, not yet confirmed');
  assert.equal(pendingNote({ eligible: false }, 'wake-budget-exhausted'), ' · not eligible to start now: the wake budget is used up until it renews, or claimed by a turn');
  assert.equal(reasonWords('some-new-code'), 'resting (some-new-code)');
});
test('the away line says what away status would: a launch error or a missing job is never "on"', () => {
  const on = { mode: 'on', job: { recorded: true, platform: 'darwin' }, launchError: null, restingReason: null, failedStarts: 0 };
  assert.deepEqual(awayModeLine({ ...on, mode: 'off' }), { text: 'Away is off', code: null });
  assert.equal(awayModeLine({ ...on, mode: 'unknown' }).text, 'Away is unknown');
  assert.deepEqual(awayModeLine(on), { text: 'Away is switched on; run away status to check its job is loaded.', code: null });
  const launch = awayModeLine({ ...on, launchError: 'away-node-missing' });
  assert.equal(launch.code, 'away-node-missing'); assert.match(launch.text, /no away turn can start: its job could not find node .* Run away on again/);
  const missing = awayModeLine({ ...on, job: { recorded: false, platform: null } });
  assert.equal(missing.code, 'away-job-not-loaded'); assert.match(missing.text, /no background job is recorded/);
  const resting = awayModeLine({ ...on, restingReason: 'three-failed-starts', failedStarts: 3 });
  assert.equal(resting.code, 'three-failed-starts'); assert.match(resting.text, /Resting: three away turns in a row failed to start\. · 3 failed starts$/);
  for (const line of [launch, missing, resting]) assert.doesNotMatch(line.text, /^Away is on/);
});
test('#5887: the home page\'s tokens line, after the away line', () => {
  assert.equal(tokensLine(null), ''); assert.equal(tokensLine({ turns: 0 }), '');
  assert.equal(tokensLine({ turns: 3, unreported: 1, perTurn: 24000, perAwayHour: 6000 }), ' · Tokens: 24,000 per turn, 6,000 per away hour (3 turns in 24 h, 1 unreported)');
  assert.equal(tokensLine({ turns: 1, unreported: 1, perTurn: null, perAwayHour: null }), ' · 1 away turn in 24 h; the harness reported no tokens');
});
