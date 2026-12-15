// A role the def's looks table names is posed once, by the table; a role it does not name keeps the legacy state pose.
import test from 'node:test'; import assert from 'node:assert/strict'; import * as THREE from 'three';
import { applyLook } from './vocab-look.ts';
import type { MeshCtx } from './registry.ts';

const part = (role: string) => { const m = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshStandardMaterial()); m.userData.role = role; return m; };
function draw(looks_table: unknown[] | undefined) {
  const root = new THREE.Group(), door = part('door'), lid = part('lid'); root.add(door, lid);
  const ctx = { def: { params: {}, state: { open: { type: 'bool', default: false } }, components: {} }, params: {},
    entity: { id: 'chest-1', state: { open: true } }, args: looks_table ? { looks_table } : {}, baked: { box: [1, 1, 1] } } as unknown as MeshCtx;
  applyLook(root, ctx);
  return { door, lid };
}
const deg = (r: number) => Math.round((r * 180) / Math.PI);

test('a role the looks table names is posed once, at the table\'s value; an unnamed role keeps the state pose', () => {
  // the table lifts the lid 50 degrees about x when open; it names no door
  const { door, lid } = draw([{ part: 'lid', field: 'open', do: 'rotate', axis: 'x', at: { true: -50000, false: 0 } }]);
  assert.equal(deg(lid.rotation.x), -50, 'the lid is at the table\'s 50 degrees only, not 108 + 50');
  assert.equal(deg(door.rotation.y), deg(-Math.PI * 0.48), 'the door, not in the table, swings as stateRoles has always drawn it');
});

test('with no looks table every legacy role keeps the state pose', () => {
  const { door, lid } = draw(undefined);
  assert.equal(deg(lid.rotation.x), deg(-Math.PI * 0.6));
  assert.equal(deg(door.rotation.y), deg(-Math.PI * 0.48));
});

test('a pick row\'s parts are the table\'s too', () => {
  const { door, lid } = draw([{ field: 'open', do: 'pick', at: { true: 'door', false: 'lid' } }]);
  assert.equal(door.rotation.y, 0, 'the door is shown by the pick, not swung by stateRoles');
  assert.equal(door.visible, true); assert.equal(lid.visible, false);
});

test('#8444: a row with over_us goes from the state the thing last drew to the new one over that time, from when the page has it', async () => {
  const table = [{ part: 'boom', field: 'low_end', do: 'rotate', axis: 'x', at: { end_1: -9000, end_2: 9000 }, over_us: 300000 }];
  const draw = (low_end: string) => {
    const root = new THREE.Group(), boom = part('boom'), base = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshStandardMaterial()); root.add(boom, base);
    applyLook(root, { def: { params: {}, state: { low_end: { type: 'enum', values: ['end_1', 'end_2'], default: 'end_1' } }, components: {} }, params: {},
      entity: { id: 'see-saw-8444', state: { low_end } }, args: { looks_table: table }, baked: { box: [1, 1, 1] } } as unknown as MeshCtx);
    return { boom, base, frame: () => base.onBeforeRender(null as never, null as never, null as never, null as never, null as never, null as never) };
  };
  assert.equal(deg(draw('end_1').boom.rotation.x), -9, 'first drawn: where the state has it');
  const next = draw('end_2');
  assert.ok(next.boom.rotation.x < 0, 'the new picture starts where the last one was');
  await new Promise((r) => setTimeout(r, 360));
  next.frame();
  assert.equal(deg(next.boom.rotation.x), 9, 'and is at the new state once over_us has passed');
  assert.equal(deg(draw('end_2').boom.rotation.x), 9, 'the same state drawn again is not eased');
});
