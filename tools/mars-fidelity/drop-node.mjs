#!/usr/bin/env node
// Takes one named leaf node out of a GLB and leaves the rest as it is (#8819): the node, its mesh, and the accessors and
// material only that mesh used go from the JSON; the binary chunk is copied byte for byte, so every other mesh is the
// one that shipped. A changed model is a new file with a new hash: the input is never written.
//   node tools/mars-fidelity/drop-node.mjs <in.glb> <out.glb> <node name>
// worlds/core-assets/mars-fidelity/chiba-2.glb is chiba.glb without 'auditorium cream cloth audience drape'. Its rendition
// (worlds/core-assets/renditions.json) is chiba.glb's shipped rendition without the same node, so the page loads what it
// loaded before but for the cloth; encoding the model afresh (tools/blobs/def-renditions.mjs) would change other bytes.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';

const JSON_CHUNK = 0x4e4f534a;
export function readGlb(glb) {
  if (glb.toString('latin1', 0, 4) !== 'glTF' || glb.readUInt32LE(4) !== 2 || glb.readUInt32LE(16) !== JSON_CHUNK) throw Error('not a GLB 2 file');
  const n = glb.readUInt32LE(12);
  return { json: JSON.parse(glb.toString('utf8', 20, 20 + n)), rest: glb.subarray(20 + n) };
}
const accessorsOf = (p) => [...Object.values(p.attributes), ...(p.indices === undefined ? [] : [p.indices])];
/** `list` without the entries in `gone`, and where each kept index went. */
const without = (list, gone) => { const at = new Map(), kept = []; list.forEach((x, i) => { if (!gone.has(i)) { at.set(i, kept.length); kept.push(x); } }); return { kept, at: (i) => at.get(i) }; };

export function dropNode(glb, name) {
  const { json: g, rest } = readGlb(glb), hits = g.nodes.flatMap((n, i) => (n.name === name ? [i] : []));
  if (hits.length !== 1) throw Error(`${hits.length} nodes are named ${JSON.stringify(name)}; one is needed`);
  const [node] = hits, mesh = g.nodes[node].mesh;
  if (g.nodes[node].children?.length || mesh === undefined) throw Error(`${name}: only a leaf with a mesh can be taken out`);
  if (g.nodes.filter((n) => n.mesh === mesh).length !== 1) throw Error(`${name}: its mesh is used by another node`);
  if (g.animations?.length || g.skins?.length || g.meshes.some((m) => m.primitives.some((p) => p.targets || p.extensions))) throw Error('animations, skins, morphs and primitive extensions name indices this tool does not follow');
  const left = g.meshes.flatMap((m, i) => (i === mesh ? [] : m.primitives)), mine = g.meshes[mesh].primitives;
  const only = (of) => { const used = new Set(left.flatMap(of)); return new Set(mine.flatMap(of).filter((i) => i !== undefined && !used.has(i))); };
  const nodes = without(g.nodes, new Set([node])), meshes = without(g.meshes, new Set([mesh]));
  const accessors = without(g.accessors, only(accessorsOf)), materials = without(g.materials ?? [], only((p) => [p.material]));
  for (const n of nodes.kept) {
    if (n.mesh !== undefined) n.mesh = meshes.at(n.mesh);
    if (n.children) n.children = n.children.filter((i) => i !== node).map(nodes.at);
  }
  for (const s of g.scenes) s.nodes = s.nodes.filter((i) => i !== node).map(nodes.at);
  for (const p of left) {
    for (const k of Object.keys(p.attributes)) p.attributes[k] = accessors.at(p.attributes[k]);
    if (p.indices !== undefined) p.indices = accessors.at(p.indices);
    if (p.material !== undefined) p.material = materials.at(p.material);
  }
  Object.assign(g, { nodes: nodes.kept, meshes: meshes.kept, accessors: accessors.kept, ...(g.materials ? { materials: materials.kept } : {}) });
  const text = Buffer.from(JSON.stringify(g)), pad = Buffer.alloc((4 - (text.length % 4)) % 4, 0x20), head = Buffer.alloc(20);
  head.write('glTF', 'latin1'); head.writeUInt32LE(2, 4); head.writeUInt32LE(20 + text.length + pad.length + rest.length, 8);
  head.writeUInt32LE(text.length + pad.length, 12); head.writeUInt32LE(JSON_CHUNK, 16);
  return Buffer.concat([head, text, pad, rest]);
}

if (isMain(import.meta.url)) {
  const [input, output, name] = process.argv.slice(2);
  if (!name) { console.error('usage: drop-node.mjs <in.glb> <out.glb> <node name>'); process.exit(2); }
  if (resolve(input) === resolve(output)) throw Error('a changed model is a new file: name another output');
  const out = dropNode(readFileSync(input), name);
  writeFileSync(output, out);
  console.log(JSON.stringify({ output, bytes: out.length, sha256: createHash('sha256').update(out).digest('hex') }));
}
