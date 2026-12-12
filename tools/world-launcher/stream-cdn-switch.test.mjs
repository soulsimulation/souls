// #4159: the stream CDN switch edits only the named world's v2StreamOrigin, in either binding form, and keeps the file's mode.
//   node --test tools/world-launcher/stream-cdn-switch.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { FIRST_LOAD_CDN, STREAM_CDN, defaulted, streamOriginOf, switched } from './stream-cdn-switch.mjs';

const one = { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile: '/x/routes.json', clientDir: '/x/client' };
const two = { schema: 'souls/cutover-binding/2', worlds: [one, { ...one, oldWorldId: 'mars-1', canonicalSlug: 'mars' }] };

test('on sets, off removes, only the named world; an unknown slug is refused', () => {
  assert.equal(switched(one, 'eden', true).v2StreamOrigin, STREAM_CDN);
  assert.deepEqual(switched(switched(one, 'eden', true), 'eden', false), one);
  const on = switched(two, 'eden', true);
  assert.deepEqual(on.worlds.map((w) => w.v2StreamOrigin ?? null), [STREAM_CDN, null]);
  assert.deepEqual(switched(on, 'eden', false), two);
  assert.throws(() => switched(two, 'nowhere', true), /no world nowhere/);
});

test('#4986: --first-load switches firstLoadOrigin and leaves the stream switch as it was', () => {
  const both = switched(switched(two, 'eden', true), 'eden', true, 'firstLoadOrigin');
  assert.deepEqual(both.worlds.map((w) => [w.v2StreamOrigin ?? null, w.firstLoadOrigin ?? null]), [[STREAM_CDN, FIRST_LOAD_CDN], [null, null]]);
  assert.equal(FIRST_LOAD_CDN, 'https://cdn.soul.game');
  assert.deepEqual(switched(both, 'eden', false, 'firstLoadOrigin'), switched(two, 'eden', true));
  assert.throws(() => switched(two, 'eden', true, 'clientDir'), /no switch for clientDir/);
});

test('the command: the file rewritten whole with its mode, the old one kept beside it', () => {
  const scratch = new URL('../../.local/', import.meta.url).pathname;
  mkdirSync(scratch, { recursive: true });
  const dir = mkdtempSync(join(scratch, 'stream-cdn-switch-')), file = join(dir, 'cutover-binding.json');
  try {
    writeFileSync(file, JSON.stringify(two), { mode: 0o640 });
    const run = (mode) => execFileSync(process.execPath, [new URL('./stream-cdn-switch.mjs', import.meta.url).pathname, '--binding', file, 'eden', mode], { encoding: 'utf8' });
    assert.equal(JSON.parse(run('on')).v2StreamOrigin, STREAM_CDN);
    assert.equal(JSON.parse(readFileSync(file, 'utf8')).worlds[0].v2StreamOrigin, STREAM_CDN);
    assert.equal(statSync(file).mode & 0o777, 0o640);
    assert.equal(JSON.parse(run('off')).v2StreamOrigin, undefined);
    assert.deepEqual(JSON.parse(readFileSync(file, 'utf8')), two);
    assert.equal(readdirSync(dir).filter((n) => n.includes('.bak.')).length >= 1, true);
    // started through a link, as production's /srv/sim-worlds/production is: it still runs
    const link = join(dir, 'linked-switch.mjs');
    symlinkSync(new URL('./stream-cdn-switch.mjs', import.meta.url).pathname, link);
    assert.equal(JSON.parse(execFileSync(process.execPath, [link, '--binding', file, 'eden', 'on'], { encoding: 'utf8' })).v2StreamOrigin, STREAM_CDN);
    const first = JSON.parse(execFileSync(process.execPath, [link, '--binding', file, '--first-load', 'eden', 'on'], { encoding: 'utf8' }));
    assert.deepEqual([first.v2StreamOrigin, first.firstLoadOrigin], [STREAM_CDN, FIRST_LOAD_CDN]);
    assert.equal(JSON.parse(execFileSync(process.execPath, [link, '--binding', file, '--first-load', 'eden', 'off'], { encoding: 'utf8' })).firstLoadOrigin, undefined);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('#6530: --default on: every world follows it; off by name writes false, on by name follows again', () => {
  const routes = { fresh: { stream: '/s/fresh/', canonical: true }, draft: { stream: '/s/draft/', canonical: false } };
  const site = defaulted(two, true);
  assert.equal(site.streamOriginDefault, STREAM_CDN);
  assert.deepEqual(['eden', 'mars', 'fresh'].map((s) => streamOriginOf(site, s)), [STREAM_CDN, STREAM_CDN, STREAM_CDN]);
  const marsOff = switched(site, 'mars', false);
  assert.equal(marsOff.worlds[1].v2StreamOrigin, false);
  assert.deepEqual(['eden', 'mars'].map((s) => streamOriginOf(marsOff, s)), [STREAM_CDN, null]);
  assert.deepEqual(switched(marsOff, 'mars', true), site, 'on again: it follows the default, nothing of its own left');
  // a created world: no binding entry, in the routes table
  const freshOff = switched(site, 'fresh', false, 'v2StreamOrigin', routes);
  assert.deepEqual(freshOff.routeOnlyWorlds, { fresh: { v2StreamOrigin: false } });
  assert.equal(streamOriginOf(freshOff, 'fresh'), null);
  assert.deepEqual(switched(freshOff, 'fresh', true, 'v2StreamOrigin', routes), site);
  assert.throws(() => switched(site, 'draft', false, 'v2StreamOrigin', routes), /no world draft/, 'not routed to the new engine');
  assert.throws(() => switched(site, 'fresh', true, 'firstLoadOrigin', routes), /only its stream/);
  const siteOff = defaulted(site, false);
  assert.deepEqual(siteOff, { ...two, streamOriginDefault: false }, 'off is written as false, so a release keeps it off');
  assert.deepEqual(['eden', 'mars', 'fresh'].map((s) => streamOriginOf(siteOff, s)), [null, null, null]);
  assert.equal(switched(siteOff, 'mars', true).worlds[1].v2StreamOrigin, STREAM_CDN, 'with the site off, on by name names the CDN');
  // with no default, a created world can still be named on, as a bound one is
  assert.equal(streamOriginOf(switched(two, 'fresh', true, 'v2StreamOrigin', routes), 'fresh'), STREAM_CDN);
});

test('#6530: the command --default on, then a created world off by name, read from the routes table', () => {
  const scratch = new URL('../../.local/', import.meta.url).pathname;
  mkdirSync(scratch, { recursive: true });
  const dir = mkdtempSync(join(scratch, 'stream-cdn-default-')), file = join(dir, 'cutover-binding.json'), routesFile = join(dir, 'routes.json');
  try {
    writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { stream: '/s/eden/', canonical: true }, fresh: { stream: '/s/fresh/', canonical: true } } }));
    writeFileSync(file, JSON.stringify({ ...two, worlds: two.worlds.map((w) => ({ ...w, routesFile })) }), { mode: 0o640 });
    const run = (...a) => JSON.parse(execFileSync(process.execPath, [new URL('./stream-cdn-switch.mjs', import.meta.url).pathname, '--binding', file, ...a], { encoding: 'utf8' }));
    assert.deepEqual(run('--default', 'on'), { streamOriginDefault: STREAM_CDN });
    assert.equal(run('fresh', 'off').streamOrigin, null);
    assert.equal(run('mars', 'on').streamOrigin, STREAM_CDN);
    const now = JSON.parse(readFileSync(file, 'utf8'));
    assert.deepEqual([now.streamOriginDefault, now.routeOnlyWorlds], [STREAM_CDN, { fresh: { v2StreamOrigin: false } }]);
    assert.equal(statSync(file).mode & 0o777, 0o640);
    assert.deepEqual(run('--default', 'off'), { streamOriginDefault: null });
    assert.equal(JSON.parse(readFileSync(file, 'utf8')).streamOriginDefault, false);
    assert.equal(run('fresh', 'on').streamOrigin, STREAM_CDN, 'a created world named on while the site is off');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
