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
    assert.match(ts, /\$\('decline'\)\.hidden = false; \$<HTMLButtonElement>\('approve'\)\.disabled = false;/, `${script}: a shown request can be approved`);
  }
});
