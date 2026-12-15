import { test } from 'node:test';
import assert from 'node:assert/strict';
import { loadManifest, select } from '../../assets/pull.mjs';
import { PRESET_MEDIA } from './preset-media.mjs';

test('each of the body presets\' media globs names files in the asset manifest', async () => {
  const { files } = await loadManifest();
  for (const glob of PRESET_MEDIA) assert.ok(select(files, { only: [glob] }).length > 0, `${glob} names no manifest file`);
});
