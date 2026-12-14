const LIST_ORIGIN = { x: 4, z: 8.5 };

function shifted([x, y, z], at) {
  return [x + (at.x - LIST_ORIGIN.x), y, z + (at.z - LIST_ORIGIN.z)];
}

/** Absolute placements in metres, for one numeric creator batch operation per call. */
export function siteOps(list, { plan, ground, at }) {
  return [
    { op: 'place', name: 1, kind: plan, in: ground, at: [at.x, 0, at.z], title: 'joined build' },
    ...list.map(({ op }) => ({ ...op, in: ground, name: 1, at: shifted(op.at, at) })),
  ];
}

/**
 * Data for a souls-scene/1 file. The plan is the point given to `god scene place --at x,z`.
 * Supply the footprint in metres around that point, including the extents of the staged parts.
 * Scene result keys part-1, part-2, ... correspond to the site-list rows in order.
 */
export function siteScene(list, { plan, name, what, about, footprint_m }) {
  const ops = siteOps(list, { plan, ground: 'spot', at: { x: 0, z: 0 } });
  return {
    schema: 'souls-scene/1',
    name,
    what,
    about,
    footprint_m: [...footprint_m],
    ops: ops.map(({ yaw, ...op }, i) => ({
      ...op,
      name: i === 0 ? 'plan' : `part-${i}`,
      ...(yaw === undefined ? {} : { yaw: (yaw / 180_000) * Math.PI }),
    })),
  };
}

/** The exact Soul client act, accepting either spelling of the creator's plan id. */
export function openRequest(planId, servedName) {
  return { op: 'act', verb: 'activity:propose', target: planId.replace(/\.(\d+)$/, '-$1'), params: { 1: servedName } };
}

/** The four builder points in metres, in the order the builders take them. */
export function stations(at) {
  return [
    [at.x - 3, 0, at.z - 5],
    [at.x - 3.5, 0, at.z - 4.134],
    [at.x - 4.5, 0, at.z - 4.134],
    [at.x - 5, 0, at.z - 5],
  ];
}

/** The foreman opens the build from this point in metres. */
export function foremanPoint(at) {
  return [at.x - 10, 0, at.z - 14.5];
}
