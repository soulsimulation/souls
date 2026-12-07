// node --test apps/web/src/explore-control.test.ts — 0.156: Explore never stays hidden after a lost graphics context.
import test from 'node:test';
import assert from 'node:assert/strict';
import { GRAPHICS_LOST, exploreAvailable } from './explore-control.ts';

const LOST = 'The 3D graphics context was lost.';  // LiveWorld's onContextLost reason
const live = (o: { loading?: boolean; unavailableReason?: string | null } = {}) => ({ presentation: 'live' as const, loading: false, unavailableReason: null, ...o });
const history = { presentation: 'history' as const, loading: false, unavailableReason: null };

test('the shell keeps "seen" through history: returning to live with a lost context shows Explore again', () => {
  // Shell.tsx: exploreSeen.current = !!viewerState && (exploreSeen.current || exploreOn)
  let seen = false;
  const step = (s: Parameters<typeof exploreAvailable>[1]) => { const on = exploreAvailable(seen, s); seen = !!s && (seen || on); return on; };
  assert.equal(step(live({ loading: true })), false, 'not before the live view is ready');
  assert.equal(step(live()), true);
  assert.equal(step(history), false, 'history playback hides it');
  assert.equal(step(live({ unavailableReason: LOST })), true, 'back to live with the context lost: shown');
  assert.equal(step(live({ loading: true, unavailableReason: 'Reconnecting; displaying the last recorded frame.' })), true, 'a blip keeps it');
  assert.equal(step(null), false); assert.equal(seen, false, 'no viewer (a world change) starts over');
});

test('a context lost before Explore was ever shown does not hide it; other reasons still wait', () => {
  assert.ok(GRAPHICS_LOST.test(LOST));
  assert.equal(exploreAvailable(false, live({ unavailableReason: LOST })), true);
  assert.equal(exploreAvailable(false, live({ unavailableReason: 'Waiting for a recorded world frame.' })), false);
  assert.equal(exploreAvailable(false, live({ unavailableReason: 'This browser could not start 3D graphics.' })), false);
  assert.equal(exploreAvailable(true, history), false);
});
