import test from 'node:test';
import assert from 'node:assert/strict';
import { placeTimeLink, readPlaceTimeLink, TICK_US } from './meta.mjs';
import { TICK_US as PAGE_TICK_US } from '../../apps/web/src/v2-engine/takes.ts';
import { momentTick } from '../../apps/web/src/v2-engine/moment-link.ts';
import { linkPlace } from '../../apps/web/src/place-link.ts';

test('L4: a sidecar\'s world, place and time make a link the page reads back to the same place and time', () => {
  assert.equal(TICK_US, PAGE_TICK_US);
  const meta = { world: { id: 'eden' }, place: { id: 'p_square', x: 12.5, z: -40 }, worldTime: { from: 35_000_000_000, to: 35_000_000_200, unit: 'tick' } };
  const link = placeTimeLink(meta);
  assert.equal(link, `https://soul.game/w/eden?at=12.5,-40#t=${35_000_000_000 * TICK_US}`);
  assert.deepEqual(readPlaceTimeLink(link), { world: { id: 'eden' }, place: { x: 12.5, z: -40 }, worldTime: { from: 35_000_000_000, unit: 'tick' } });
  // the page reads the same point and the same take tick
  const u = new URL(link);
  assert.deepEqual(linkPlace(u.search), { at: [12.5, -40] });
  assert.equal(momentTick(u.hash), meta.worldTime.from);
});

test('L4: a place with no point links by id; a clock time or no time adds no #t; no world id, no link', () => {
  const link = placeTimeLink({ world: { id: 'my eden' }, place: { id: 'p_square' }, worldTime: { from: '12:00', unit: 'clock' } }, 'https://soul.example');
  assert.equal(link, 'https://soul.example/w/my%20eden?place=p_square');
  assert.deepEqual(readPlaceTimeLink(link), { world: { id: 'my eden' }, place: { id: 'p_square' } });
  assert.deepEqual(linkPlace(new URL(link).search), { place: 'p_square' });
  assert.equal(placeTimeLink({ world: { id: 'eden' } }), 'https://soul.game/w/eden');
  assert.equal(placeTimeLink({ world: { template: 'hello-hamlet' }, place: { x: 1, z: 2 } }), null);
  assert.equal(placeTimeLink(undefined), null);
});
