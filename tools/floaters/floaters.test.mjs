// Runs the tools of this folder once, with no network, archive or browser (CI's `floaters` job, #8771): the model build
// on a tiny made-up archive, which takes every library the real one takes (glTF-Transform, meshopt, Draco, sharp), and
// the preview page's bundle. Needs `npm ci` here first.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Document, NodeIO } from '@gltf-transform/core';
import sharp from 'sharp';
import { CHARACTERS, KIN } from './sources.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const run = (...args) => execFileSync(process.execPath, args, { cwd: HERE, encoding: 'utf8', timeout: 120_000 });

/** A small textured ball inside the crop box, one triangle far outside it (the table), a morph target and an animation. */
async function scan() {
  const doc = new Document(), buffer = doc.createBuffer(), N = 24;
  const pos = [], uv = [], idx = [];
  for (let i = 0; i <= N; i++) for (let j = 0; j <= N; j++) {
    const a = Math.PI * i / N, b = 2 * Math.PI * j / N;
    pos.push(0.005 + 0.02 * Math.sin(a) * Math.cos(b), 0.02 + 0.02 * Math.cos(a), -0.02 + 0.02 * Math.sin(a) * Math.sin(b));
    uv.push(j / N, i / N);
    if (i < N && j < N) { const k = i * (N + 1) + j; idx.push(k, k + 1, k + N + 1, k + 1, k + N + 2, k + N + 1); }
  }
  const far = pos.length / 3;
  pos.push(1, 0, 1, 2, 0, 1, 1, 0, 2); uv.push(0, 0, 1, 0, 0, 1); idx.push(far, far + 1, far + 2);
  const accessor = (type, array) => doc.createAccessor().setType(type).setArray(array).setBuffer(buffer);
  const png = await sharp({ create: { width: 16, height: 16, channels: 3, background: '#357' } }).png().toBuffer();
  const material = doc.createMaterial().setBaseColorTexture(doc.createTexture().setImage(png).setMimeType('image/png'));
  const prim = doc.createPrimitive().setMaterial(material).setIndices(accessor('SCALAR', new Uint16Array(idx)))
    .setAttribute('POSITION', accessor('VEC3', new Float32Array(pos))).setAttribute('TEXCOORD_0', accessor('VEC2', new Float32Array(uv)))
    .addTarget(doc.createPrimitiveTarget().setAttribute('POSITION', accessor('VEC3', new Float32Array(pos.length).fill(0.001))));
  const node = doc.createNode('head').setMesh(doc.createMesh().addPrimitive(prim));
  doc.createScene().addChild(node);
  const sampler = doc.createAnimationSampler().setInput(accessor('SCALAR', new Float32Array([0, 1]))).setOutput(accessor('VEC3', new Float32Array(6)));
  doc.createAnimation().addSampler(sampler).addChannel(doc.createAnimationChannel().setTargetNode(node).setTargetPath('translation').setSampler(sampler));
  return new NodeIO().writeBinary(doc);
}

test('build-assets.mjs rebuilds, crops and copies every model of sources.mjs', async () => {
  const tmp = mkdtempSync(join(tmpdir(), 'floaters-'));
  try {
    const archive = join(tmp, 'archive'), out = join(tmp, 'out'), glb = await scan(), all = [...CHARACTERS, ...KIN];
    mkdirSync(join(archive, 'web'), { recursive: true });
    writeFileSync(join(archive, 'scan.glb'), glb);
    for (const s of all) writeFileSync(join(archive, 'web', `${s.archiveId}.glb`), glb);
    writeFileSync(join(archive, 'manifest.json'), JSON.stringify({ models: all.map(s => ({ id: s.archiveId, path: 'scan.glb', title: s.id })) }));
    run('build-assets.mjs', '--archive', archive, '--out', out);

    const { models } = JSON.parse(readFileSync(join(out, 'manifest.json'), 'utf8'));
    assert.deepEqual(models.map(m => m.id), all.map(s => s.id));
    for (const m of models) assert.equal(statSync(join(out, m.file)).size, m.bytes, m.id);
    const ball = 24 * 24 * 2, of = kind => models.filter(m => m.source.process.kind === kind);
    const [rebuilt] = of('rebuilt'), [cropped] = of('cropped-copy');
    assert.deepEqual([rebuilt.model.morphTargets, rebuilt.model.animations], [0, 0], 'the talking-face rig is stripped');
    assert.match(rebuilt.model.textures.join(), /^image\/webp 16x16$/);
    assert.ok(rebuilt.model.extensions.includes('KHR_draco_mesh_compression'), rebuilt.model.extensions.join());
    assert.ok(rebuilt.model.triangles > 0 && rebuilt.model.triangles < ball, `simplified: ${rebuilt.model.triangles} of ${ball}`);
    assert.ok(cropped.model.bounds.max[0] < 0.1, 'the table is cropped away');
    assert.equal(of('copy').length, all.length - 2);
  } finally { rmSync(tmp, { recursive: true, force: true }); }
});

test('preview.mjs bundles the preview page, the renderer it draws with included', () => {
  const page = join(HERE, '.out', 'preview.js');
  rmSync(page, { force: true });
  run('preview.mjs', '--bundle');
  assert.match(readFileSync(page, 'utf8'), /FloaterView/);
});
