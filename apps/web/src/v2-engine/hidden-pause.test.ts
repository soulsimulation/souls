// #6359: the page pauses its stream reader once it has been hidden 30 s, and never for a recording source.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { HIDDEN_PAUSE_MS, pausesWhenHidden, watchHidden } from './hidden-pause.ts';

/** A document whose visibility the test sets, and timers the test runs by hand. */
function page() {
  let now = 0, n = 0;
  const timers = new Map<number, { at: number; f: () => void }>(), listeners = new Set<() => void>();
  const doc = {
    visibilityState: 'visible' as DocumentVisibilityState,
    addEventListener: (_: string, f: () => void) => { listeners.add(f); },
    removeEventListener: (_: string, f: () => void) => { listeners.delete(f); },
  };
  return {
    doc: doc as unknown as Pick<Document, 'visibilityState' | 'addEventListener' | 'removeEventListener'>,
    timers: { setTimeout: (f: () => void, ms: number) => (timers.set(++n, { at: now + ms, f }), n), clearTimeout: (t: unknown) => { timers.delete(t as number); } },
    show(state: DocumentVisibilityState) { doc.visibilityState = state; for (const f of [...listeners]) f(); },
    pass(ms: number) { now += ms; for (const [k, t] of [...timers]) if (t.at <= now) { timers.delete(k); t.f(); } },
    listening: () => listeners.size,
  };
}

test('#6359: hidden under 30 s changes nothing; hidden 30 s pauses the reader, shown again resumes it once', () => {
  const p = page(), said: string[] = [];
  const stop = watchHidden(p.doc, () => said.push('pause'), () => said.push('resume'), p.timers);
  p.show('hidden'); p.pass(HIDDEN_PAUSE_MS - 1); p.show('visible'); p.pass(HIDDEN_PAUSE_MS);
  assert.deepEqual(said, [], 'a moment away (another app, a phone call) does not pause it');
  p.show('hidden'); p.pass(HIDDEN_PAUSE_MS);
  assert.deepEqual(said, ['pause']);
  p.show('hidden'); p.pass(5 * 60_000);
  assert.deepEqual(said, ['pause'], 'paused once, however long it stays hidden');
  p.show('visible'); p.show('visible');
  assert.deepEqual(said, ['pause', 'resume']);
  stop();
  assert.equal(p.listening(), 0, 'the clean-up removes the listener');
  p.show('hidden'); p.pass(HIDDEN_PAUSE_MS);
  assert.deepEqual(said, ['pause', 'resume'], 'and nothing after it');
});

test('#6359: a page opened hidden pauses 30 s later', () => {
  const p = page(), said: string[] = [];
  p.show('hidden');
  watchHidden(p.doc, () => said.push('pause'), () => said.push('resume'), p.timers);
  p.pass(HIDDEN_PAUSE_MS);
  assert.deepEqual(said, ['pause']);
});

test('#6359: the clean feed, a shot and a tracked camera are never paused', () => {
  assert.equal(pausesWhenHidden(''), true);
  assert.equal(pausesWhenHidden('?dev=1&hour=12:00'), true);
  assert.equal(pausesWhenHidden('?feed=1'), false);
  assert.equal(pausesWhenHidden('?shot=1&hour=06:00'), false);
  assert.equal(pausesWhenHidden('?track=ada'), false);
  assert.equal(pausesWhenHidden('?track='), false);
  assert.equal(pausesWhenHidden('?feed=0'), true);
});
