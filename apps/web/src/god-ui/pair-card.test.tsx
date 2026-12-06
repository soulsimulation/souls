// #6304: pairing an agent. A1: the world page's card and the /pair page show the code and approve with one click; there
// is no box to tick ("The code matches the one on my screen") on either.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

Object.assign(globalThis, { location: { origin: 'https://soul.example', pathname: '/w/hamlet/', search: '', hash: '', href: 'https://soul.example/w/hamlet/' } });
const { V2PairDialog } = await import('./V2PairDialog.tsx');

const place = { directory: 'https://directory.example' };
const card = (request: Record<string, unknown>) => renderToStaticMarkup(createElement(V2PairDialog, {
  place, onDone: () => {},
  request: { code: 'BCDF-GHJK', device: 'a computer', label: 'Claude Code', soul: null, age: 3, former: null, ...request } as never,
}));

test('A1: the world page\'s card shows the code and offers Approve at once, with no box to tick', () => {
  for (const soul of [null, 'soul-0123', 'creator-0123456789abcdef0123456789abcdef-1']) {
    const html = card({ soul });
    assert.match(html, /data-pair-code="BCDF-GHJK"/, 'the code is shown');
    assert.doesNotMatch(html, /type="checkbox"|data-pair-match|on my screen/, 'no code checkbox');
    const approve = html.match(/<button[^>]*data-pair-approve="BCDF-GHJK"[^>]*>/)?.[0] ?? '';
    assert.ok(approve, 'Approve is there');
    assert.doesNotMatch(approve, /disabled/, 'Approve is one click');
  }
});

test('A1: the /pair page has no code checkbox, and its Approve is enabled once the request is shown', () => {
  for (const [page, script] of [['../../pair.html', '../pairing/card.ts'], ['../../../../v2/web/src/pairing/card.html', '../../../../v2/web/src/pairing/card.ts']]) {
    const html = readFileSync(new URL(page, import.meta.url), 'utf8'), ts = readFileSync(new URL(script, import.meta.url), 'utf8');
    assert.doesNotMatch(html, /type="checkbox"|id="match"|on my screen<\/label>/, `${page}: no code checkbox`);
    assert.doesNotMatch(ts, /'match'/, `${script}: nothing reads a checkbox`);
    assert.match(ts, /\$<HTMLButtonElement>\('approve'\)\.disabled = (false|!!blocked);/, `${script}: a shown request can be approved`);
  }
});

const { refusedLine, answeredLine } = await import('../pairing/words.ts');
const { replacedBy } = await import('./V2PairDialog.tsx');

test('G1: the world page\'s creator card says exactly Gene\'s words: godmode in the world, Code, Device, Asked, two buttons', () => {
  const html = card({ soul: 'creator-0123456789abcdef0123456789abcdef-1', device: 'studio laptop', age: 300 });
  const text = html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim();
  assert.equal(text, '× An agent is asking for godmode in Hamlet Code BCDF-GHJK Device studio laptop Asked 5 minutes ago Approve this device Decline');
});

test('G3: a refusal is one plain sentence with what fixes it; never --force', () => {
  for (const r of ['soul-connected', 'not-the-creator', 'unknown-code', 'something-else']) {
    assert.doesNotMatch(refusedLine(r), /--force|undefined|null/, r);
    assert.match(refusedLine(r), /^Not approved: /, r);
  }
  assert.equal(refusedLine('already-approved'), 'Already approved. Nothing more to do here.');
});

test('A3: a replaced request\'s card says so, and the world page shows the newer request for the same seat in its place', () => {
  assert.match(answeredLine({ state: 'refused', refusal: 'superseded', at: 1_800_000_000 }), /^Replaced, .*Approve the newer request/);
  const w = (code: string, soul: string | null) => ({ code, device: 'd', label: 'souls-god.mjs', soul, age: 1, former: null });
  const grant = 'creator-0123456789abcdef0123456789abcdef-1';
  const old = w('BCDF-GHJK', grant), newer = w('BCDF-GHJL', grant);
  assert.equal(replacedBy(old, newer, new Set(['BCDF-GHJL'])), newer, 'the old one left the list: the newer shows');
  assert.equal(replacedBy(old, newer, new Set(['BCDF-GHJK', 'BCDF-GHJL'])), null, 'both still waiting: the card shown stays');
  assert.equal(replacedBy(old, w('BCDF-GHJM', 'soul-0123'), new Set(['BCDF-GHJM'])), null, 'another seat\'s request replaces nothing');
  assert.equal(replacedBy(w('BCDF-GHJK', null), w('BCDF-GHJL', null), new Set(['BCDF-GHJL'])), null, 'a new Soul\'s card keeps its own course');
});
