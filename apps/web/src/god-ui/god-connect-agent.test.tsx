// #5006 rows 2, 3 and 5: on a world the new engine runs, God Mode shows its creator the one line for its agent, with
// the creator grant it pairs with, until the agent is connected; the agent's creator request comes up on the page as an
// approval card, for that world's owner alone.
import test from 'node:test';
import assert from 'node:assert/strict';
import { renderToStaticMarkup } from 'react-dom/server';

Object.assign(globalThis, { location: { origin: 'https://soul.example', pathname: '/w/hamlet/', search: '', hash: '', href: 'https://soul.example/w/hamlet/' } });
const { Connect, OwnerGod } = await import('./GodModal.tsx');
const { creatorPrompt } = await import('./god-api.ts');
const { CHECKING_MOST_MS, agentPaired, gatewayState, godAgentState } = await import('./god-agent-state.ts');
const { approvedElsewhere, isCreatorRequest, nextWaiting, waitingOf } = await import('./V2PairDialog.tsx');

const GRANT = `creator-${'2b'.repeat(16)}-7`, GUIDE = 'https://soul.example/w/hamlet/creator.md';

test('the line for the agent names the world\'s creator guide and the creator grant it pairs with', () => {
  assert.equal(creatorPrompt(GUIDE, GRANT), `Read ${GUIDE} and follow it to build this world as its creator, pairing with --creator ${GRANT}.`);
  const html = renderToStaticMarkup(<Connect url={GUIDE} grant={GRANT} state="not-connected" />);
  assert.ok(html.includes(`data-connect-line="${creatorPrompt(GUIDE, GRANT)}"`), 'the copied line is the whole prompt');
  assert.match(html, new RegExp(`data-creator-grant="${GRANT}"`));
  assert.match(html, /data-gateway-state="not-connected"[^>]*>Not connected</);
  assert.match(html, /a card comes up on this page/, 'the step says where the approval is');
  // an old-engine world keeps its line and steps
  const old = renderToStaticMarkup(<Connect url={GUIDE} state="not-paired" />);
  assert.ok(old.includes(`data-connect-line="Read ${GUIDE} and follow it to build this world as its god."`));
  assert.doesNotMatch(old, /--creator/);
});

test('#5006: on a new-engine world the creator\'s own tools (Build among them) show without the agent; elsewhere they wait for it', () => {
  const tools = <button data-build-open="place">Place</button>;
  const v2 = renderToStaticMarkup(<OwnerGod connectUrl={GUIDE} grant={GRANT} tools={tools} forsake={null} paired={false} ownTools />);
  assert.match(v2, /data-gateway-state="checking"/, 'the inbox not read yet: checking (#7517)');
  assert.match(v2, /data-god-tools="1"[^>]*><button data-build-open="place"/, 'and Build beside it');
  assert.doesNotMatch(v2, /data-god-console/, 'the command box waits for the agent');
  const old = renderToStaticMarkup(<OwnerGod connectUrl={GUIDE} tools={tools} forsake={null} paired={false} />);
  assert.doesNotMatch(old, /data-build-open/, 'an old-engine world\'s tools wait for its agent, as before');
});

test('on a new-engine world the agent is paired while the creator\'s mailbox says it is connected, and only then', () => {
  const v2 = (connected: boolean) => ({ v2: true as const, connected });
  assert.equal(agentPaired(0, v2(false)), false, 'not connected: the panel shows the line to give it');
  assert.equal(agentPaired(0, v2(true)), true, 'connected: the command box');
  assert.equal(agentPaired(0, null), false, 'not known yet');
  assert.equal(agentPaired(1, { connected: false }), true, 'an old-engine world counts its paired agents as before');
  assert.equal(godAgentState(agentPaired(0, v2(false)), v2(false)).live, 'off', 'the God button is not green');
  assert.equal(godAgentState(agentPaired(0, v2(true)), v2(true)).live, 'on');
});

test('the creator\'s agent request shows only on its own world\'s page, for its owner; Soul requests as before', () => {
  const list = waitingOf({ waiting: [
    { code: 'BCDF-GHJK', device: 'laptop', label: 'souls-god.mjs', soul: GRANT, age: 3, former: null, name: null },
    { code: 'LMNP-QRST', device: 'laptop', label: 'Claude Code on this computer', soul: null, age: 9, former: null, name: 'Fern' },
  ] });
  assert.equal(list.length, 2, 'a creator grant is a well-formed request');
  assert.equal(isCreatorRequest(list[0]!), true);
  assert.equal(isCreatorRequest(list[1]!), false);
  assert.equal(nextWaiting(list, new Set(), GRANT)?.code, 'BCDF-GHJK', 'the owner: its agent\'s request first');
  assert.equal(nextWaiting(list, new Set(), null)?.code, 'LMNP-QRST', 'anyone else: never a creator\'s request');
  assert.equal(nextWaiting(list, new Set(), `creator-${'3c'.repeat(16)}-1`)?.code, 'LMNP-QRST', 'another world\'s creator grant is not this page\'s');
  assert.equal(nextWaiting(list, new Set(['BCDF-GHJK']), GRANT)?.code, 'LMNP-QRST', 'a closed card stays closed');
});

test('#5764: a request approved on the agent\'s link gives the card on the open world page the Soul it made', () => {
  const before = new Set(['s_wren']);
  assert.equal(approvedElsewhere(before, [{ id: 's_wren' }, { id: 's_new' }]), 's_new', 'the one Soul that was not the person\'s when the card opened');
  assert.equal(approvedElsewhere(new Set(), [{ id: 's_first' }]), 's_first', 'a person\'s first Soul');
  assert.equal(approvedElsewhere(before, [{ id: 's_wren' }]), null, 'declined or run out: no new Soul, nothing to follow');
  assert.equal(approvedElsewhere(before, [{ id: 's_wren' }, { id: 's_a' }, { id: 's_b' }]), null, 'two new Souls: not guessed');
  assert.equal(approvedElsewhere(null, [{ id: 's_new' }]), null, 'no list when the card opened: not guessed');
});

test('#8060: checking ends: after CHECKING_MOST_MS with no word the panel gives the line and says the agent is not known, never that it is not connected', () => {
  const unknown = { v2: true as const, connected: false, unknown: true as const };
  assert.ok(CHECKING_MOST_MS <= 5000);
  for (const inbox of [null, unknown]) {
    assert.equal(gatewayState(false, inbox, GRANT, false), 'checking');
    assert.equal(gatewayState(false, inbox, GRANT, true), 'no-answer');
  }
  // the world's word, when it comes late, still decides
  assert.equal(gatewayState(true, { connected: true }, GRANT, true), null);
  assert.equal(gatewayState(false, { connected: false }, GRANT, true), 'not-connected');
  const html = renderToStaticMarkup(<Connect url={GUIDE} grant={GRANT} state="no-answer" />);
  assert.match(html, /data-connect-line/); assert.match(html, /has not said yet whether your agent is connected/);
  assert.doesNotMatch(html, /Not connected/);
});

test('#7517: after a reload, until the inbox has said, God Mode is checking: never Not connected, nor the line again', () => {
  // the page just loaded: no inbox yet (the server snapshot), on a world the new engine runs
  const html = renderToStaticMarkup(<OwnerGod connectUrl={GUIDE} grant={GRANT} tools={null} forsake={null} paired={false} ownTools />);
  assert.match(html, /data-gateway-state="checking"[^>]*>Checking</);
  assert.doesNotMatch(html, /Not connected/);
  assert.doesNotMatch(html, /data-connect-line/, 'the line is not given again before the page knows');
  // the mailbox read, the gateway's word not come yet: still checking; then connected (the box) or not (the line)
  const v2 = (connected: boolean, unknown?: true) => ({ v2: true as const, connected, ...(unknown ? { unknown } : {}) });
  assert.equal(gatewayState(agentPaired(0, null), null, GRANT), 'checking');
  assert.equal(gatewayState(agentPaired(0, v2(false, true)), v2(false, true), GRANT), 'checking');
  assert.equal(gatewayState(agentPaired(0, v2(true)), v2(true), GRANT), null, 'connected: the command box');
  assert.equal(gatewayState(agentPaired(0, v2(false)), v2(false), GRANT), 'not-connected', 'said not connected: the line');
  // the God button: loading, not "agent not connected"
  assert.deepEqual(godAgentState(agentPaired(0, null), null, false, 0, true), { live: 'unknown', words: 'agent status loading' });
  assert.equal(godAgentState(agentPaired(0, v2(false, true)), v2(false, true), false, 0, true).live, 'unknown');
  assert.equal(godAgentState(agentPaired(0, v2(false)), v2(false), false, 0, true).live, 'off');
  // #7583: after a reload, before the world's status has come (null: which engine, whether paired, not known yet):
  // loading, never "agent not connected"; once the inbox has said, its word
  assert.deepEqual(godAgentState(agentPaired(undefined, null), null, false, 0, null), { live: 'unknown', words: 'agent status loading' });
  assert.equal(godAgentState(agentPaired(undefined, v2(false, true)), v2(false, true), false, 0, null).live, 'unknown');
  assert.equal(godAgentState(agentPaired(undefined, v2(true)), v2(true), false, 0, null).live, 'on');
  assert.equal(godAgentState(agentPaired(undefined, v2(false)), v2(false), false, 0, null).live, 'off');
  // an old-engine world: paired, inbox not read yet, still checking; never paired, the line as before
  assert.equal(gatewayState(true, null, null), 'checking');
  assert.equal(gatewayState(false, null, null), 'not-paired');
  assert.equal(gatewayState(true, { connected: false }, null), 'connecting');
});
