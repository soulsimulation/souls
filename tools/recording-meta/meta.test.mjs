import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { compact, metaPath, probeClip, recordingMeta, SCHEMA, sidecar, utc, worldFromUrl, writeRecordingMeta } from './meta.mjs';
import { hasFfmpeg, readBack, testDir, tinyClip } from './test-clip.mjs';

const skip = !hasFfmpeg && 'ffmpeg and ffprobe are not installed';
const none = { denylist: [] };

test('M1: the sidecar holds the format, measured size and fps, and leaves unknown fields out', { skip }, () => {
  const clip = tinyClip(testDir('meta'), { width: 64, height: 48, fps: 12 });
  const file = writeRecordingMeta(clip, { tool: 'test/tiny', world: { id: 'dev' }, place: { id: 'p_square', x: 1.5, z: -2 },
    worldTime: { from: 100, to: 120, unit: 'tick' }, wallTime: { from: 0, to: 1000 }, kind: 'staged', camera: { mode: 'fixed', fov: 50 },
    change: '#5779', author: 'octocat' }, { env: {}, ...none });
  assert.equal(file, metaPath(clip));
  const m = JSON.parse(readFileSync(file, 'utf8')), back = readBack(clip);
  assert.equal(m.schema, SCHEMA);
  assert.equal(m.producer.tool, 'test/tiny');
  assert.match(m.producer.commit, /^[\da-f]{40}$/);
  assert.deepEqual([m.width, m.height, m.fps], [back.width, back.height, back.rate]);
  assert.deepEqual([m.width, m.height, m.fps], [64, 48, 12]);
  assert.deepEqual(m.wallTime, { from: '1970-01-01T00:00:00.000Z', to: '1970-01-01T00:00:01.000Z' });
  assert.equal(m.change, 5779);
  assert.equal(m.author, 'octocat');
  // nothing known, nothing written: no nulls, no empty objects
  const bare = recordingMeta(clip, { tool: 'test/tiny', world: { id: null }, camera: {} }, { env: {} });
  assert.deepEqual(Object.keys(bare).sort(), ['fps', 'height', 'producer', 'schema', 'width']);
});

test('M1: fps is measured from the frames, not the rate a WebM container names', { skip }, () => {
  const clip = tinyClip(testDir('meta-webm'), { name: 'clip.webm', width: 80, height: 60, fps: 10, seconds: 2 });
  assert.deepEqual(probeClip(clip), { width: 80, height: 60, fps: 10 });
});

test('M2: a private value refuses the sidecar and nothing is written', { skip }, () => {
  const clip = tinyClip(testDir('meta-refuse'));
  // made up, and joined at run time so the repository's own text carries no device-like value
  const home = ['', 'Users', 'ana', 'worlds', 'dev'].join('/');
  const cases = [
    [{ world: { id: home } }, /home path/],
    [{ camera: { mode: 'page', page: `http://${'localhost'}:4710/w/dev/` } }, /local service URL/],
    [{ place: { id: ['10', '0', '0', '7'].join('.') } }, /private network address/],
    [{ author: ['ana', 'buildbox'].join('@') }, /ssh target/],
  ];
  for (const [fields, rule] of cases) {
    assert.throws(() => writeRecordingMeta(clip, { tool: 'test/tiny', ...fields }, { env: {}, ...none }), rule);
    assert.equal(existsSync(metaPath(clip)), false);
  }
  // a private name only the denylist knows
  assert.throws(() => writeRecordingMeta(clip, { tool: 'test/tiny', world: { id: 'zorbmachine-world' } }, { env: {}, denylist: ['zorbmachine'] }), /private denylist term/);
  // the capture path's form says why on stderr and goes on
  const said = [];
  assert.equal(sidecar(clip, { tool: 'test/tiny', world: { id: home } }, { env: {}, warn: (s) => said.push(s), ...none }), null);
  assert.match(said[0], /recording meta refused: home path/);
  assert.equal(existsSync(metaPath(clip)), false);
});

test('M1: kind and change are checked, not guessed', () => {
  const opts = { probe: () => ({}), commit: () => null, env: {} };
  assert.throws(() => recordingMeta('x.mp4', { tool: 't', kind: 'replay' }, opts), /kind is live or staged/);
  assert.throws(() => recordingMeta('x.mp4', { tool: 't', change: 'soon' }, opts), /pull request number/);
  assert.throws(() => recordingMeta('x.mp4', {}, opts), /producer tool/);
  assert.deepEqual(recordingMeta('x.mp4', { tool: 't' }, { ...opts, env: { RECORDING_CHANGE: '42', RECORDING_AUTHOR: 'octocat' } }),
    { schema: SCHEMA, producer: { tool: 't' }, change: 42, author: 'octocat' });
});

test('helpers: world from a page address, UTC times, compact', () => {
  assert.deepEqual(worldFromUrl('http://127.0.0.1:4710/w/dev/?as=Ada&hour=12:00'), { id: 'dev' });
  assert.equal(worldFromUrl('http://127.0.0.1:4710/'), undefined);
  assert.equal(worldFromUrl('not a url'), undefined);
  assert.equal(utc('2026-12-02T23:00:00Z'), '2026-12-02T23:00:00.000Z');
  assert.equal(utc(null), undefined);
  assert.equal(utc('nonsense'), undefined);
  assert.deepEqual(compact({ a: null, b: { c: undefined }, d: [1, null], e: 0, f: NaN }), { d: [1], e: 0 });
});
