// #5766: only the live world's slide face is registered. God mode's preview ghost builds under the real thing's id; it
// must not replace (and dispose) the live face, and its own canvas goes when the ghost is cleared.
//   node --import=./tools/test-harness/web-loader.mjs --test apps/web/src/gen-mesh/kits/slide-face.test.ts
import test from 'node:test';
import assert from 'node:assert/strict';
import type * as THREE from 'three';
import { forgetAllText, showWords, textHeld } from './slide.ts';

test('a preview built under the live thing\'s id leaves the live face showing, and a cleared preview frees its canvas', async () => {
  const globals = globalThis as unknown as { document?: unknown };
  const previousDocument = globals.document;
  const canvases: { width: number; height: number }[] = [];
  globals.document = { createElement: () => { const c = { width: 0, height: 0, getContext: () => null }; canvases.push(c); return c; } };
  try {
    const { slidePlane } = await import('./sign.mesh.ts');
    forgetAllText();
    const face = { at: [0, 2.4, -3.175] as [number, number, number], w: 3.12, h: 1.755, lit: true, slide: true, shows: 'slide' };
    const live = slidePlane('e_lectern', face, 0) as THREE.Mesh;
    showWords('e_lectern', 'slide', 'Tides | Twice a day');
    assert.deepEqual(live.userData.slide, { title: 'Tides', lines: ['Twice a day'] });
    const preview = slidePlane('e_lectern', face, 0, false) as THREE.Mesh;
    assert.deepEqual(preview.userData.slide, { title: 'Tides', lines: ['Twice a day'] }, 'the preview draws the words once');
    assert.deepEqual(textHeld(), { words: 1, faces: 1 }, 'the preview is not registered');
    assert.ok(canvases[0].width > 0, 'the live face keeps its canvas');
    showWords('e_lectern', 'slide', 'Moons');
    assert.deepEqual(live.userData.slide, { title: 'Moons', lines: [] }, 'the live face still follows the words');
    assert.deepEqual(preview.userData.slide, { title: 'Tides', lines: ['Twice a day'] }, 'the preview does not');
    preview.geometry.dispose();
    assert.deepEqual([canvases[1].width, canvases[1].height], [0, 0], 'a cleared preview lets go of its canvas');
    assert.ok(canvases[0].width > 0, 'and the live face keeps its own');
    forgetAllText();
  } finally { globals.document = previousDocument; }
});
