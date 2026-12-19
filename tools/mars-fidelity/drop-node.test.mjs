// #8819: one node leaves a model and nothing else changes. The last test reads Chiba's two shipped models.
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { dropNode, readGlb } from './drop-node.mjs';

const DRAPE = 'auditorium cream cloth audience drape';
const file = (f) => new URL(`../../worlds/core-assets/mars-fidelity/${f}`, import.meta.url);
/** Each node as what it draws, its indices resolved: name, place, parent, and the accessors and material of its mesh. */
const drawn = (g) => g.nodes.map((n, i) => {
  const { mesh, children, ...own } = n;
  return { ...own, parent: g.nodes.find((p) => p.children?.includes(i))?.name ?? null, mesh: mesh === undefined ? null : g.meshes[mesh].primitives.map((p) => ({ ...p,
    attributes: Object.fromEntries(Object.entries(p.attributes).map(([k, a]) => [k, g.accessors[a]])), indices: g.accessors[p.indices], material: g.materials[p.material] })) };
});
const glb = (json) => { let t = JSON.stringify(json); while (t.length % 4) t += ' '; const h = Buffer.alloc(20); h.write('glTF', 'latin1'); h.writeUInt32LE(2, 4); h.writeUInt32LE(t.length + 24, 8); h.writeUInt32LE(t.length, 12); h.writeUInt32LE(0x4e4f534a, 16); return Buffer.concat([h, Buffer.from(t), Buffer.from('rest')]); };
const tri = (position, material) => ({ primitives: [{ attributes: { POSITION: position, NORMAL: 1 }, indices: 3, material }] });
const small = () => ({ asset: { version: '2.0' }, scenes: [{ nodes: [0] }], nodes: [{ name: 'body', children: [1, 2] }, { name: 'cloth', mesh: 0 }, { name: 'wall', mesh: 1 }], meshes: [tri(0, 0), tri(2, 1)],
  accessors: [{ name: 'cloth position' }, { name: 'shared normal' }, { name: 'wall position' }, { name: 'shared index' }], materials: [{ name: 'cream' }, { name: 'ply' }] });

test('the node goes with what only it used; shared accessors and the rest of the file stay', () => {
  const was = small(), { json, rest } = readGlb(dropNode(glb(was), 'cloth'));
  assert.deepEqual(drawn(json), drawn(was).filter((n) => n.name !== 'cloth'));
  assert.deepEqual(json.accessors.map((a) => a.name), ['shared normal', 'wall position', 'shared index']);
  assert.deepEqual(json.materials.map((m) => m.name), ['ply']);
  assert.equal(rest.toString(), 'rest');
});

test('a missing node, a parent and a shared mesh are refused', () => {
  assert.throws(() => dropNode(glb(small()), 'curtain'), /0 nodes are named/);
  assert.throws(() => dropNode(glb(small()), 'body'), /only a leaf/);
  const shared = small(); shared.nodes[2].mesh = 0;
  assert.throws(() => dropNode(glb(shared), 'cloth'), /used by another node/);
});

test('Chiba 2 is Chiba without the cloth of the projector table, and nothing else', { skip: !existsSync(file('chiba.glb')) && 'the media is not pulled (pnpm assets:pull)' }, () => {
  const a = readFileSync(file('chiba.glb')), b = readFileSync(file('chiba-2.glb')), was = readGlb(a), now = readGlb(b);
  assert.ok(dropNode(a, DRAPE).equals(b), 'the shipped file is what the tool makes');
  assert.deepEqual(drawn(now.json), drawn(was.json).filter((n) => n.name !== DRAPE));
  assert.equal(drawn(was.json).length - drawn(now.json).length, 1);
  assert.ok(was.rest.equals(now.rest), 'the same binary chunk');
});
