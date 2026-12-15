// Creator staging on open, flat ground. Native movement and seating still decide what a crew can do.
const SCENE_HALF_MAX = 50000;
const DEFAULT_WINDOW = [-9000, -9000, 9000, 9000];
const STEP = 250;
const CARDINAL = [0, 90000, 180000, 270000];
const BODY_RADIUS = 280;
const WALK_ROOM = BODY_RADIUS + 60 + 1;
const BODY_LOW = 220;
const BODY_HIGH = 1800;
const EXIT = 2 * BODY_RADIUS;

const int = n => Number.isSafeInteger(n) && Math.abs(n) <= SCENE_HALF_MAX;
const vec = (value, n) => Array.isArray(value) && value.length === n && Array.from(value).every(int);
const record = v => v !== null && typeof v === 'object' && !Array.isArray(v);
const cardinal = v => int(v / 1000) && v % 90000 === 0;
const direction = angle => ((angle % 360000) + 360000) % 360000;
const refusal = (place, category, reason) => ({ ok: false, place, category, reason });
const validBox = box => vec(box, 4) && box[0] < box[2] && box[1] < box[3];
const centered = (x, z, w, d) => [x - w / 2, z - d / 2, x + w / 2, z + d / 2];
const move = ([l, b, r, t], x, z) => [l + x, b + z, r + x, t + z];
const pad = ([l, b, r, t], n) => [l - n, b - n, r + n, t + n];
const cover = ([l, b, r, t], dx, dz) => [
  l + Math.min(0, dx), b + Math.min(0, dz), r + Math.max(0, dx), t + Math.max(0, dz),
];
const contains = (outside, inside) => outside[0] <= inside[0] && outside[1] <= inside[1]
  && inside[2] <= outside[2] && inside[3] <= outside[3];
const union = (a, b) => [
  Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3]),
];
const hits = (a, b) => a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];

function yawPoint(x, z, yaw) {
  switch (direction(yaw)) {
    case 90000: return [z, -x];
    case 180000: return [-x, -z];
    case 270000: return [-z, x];
    default: return [x, z];
  }
}

function yawBox([l, b, r, t], yaw) {
  const [x1, z1] = yawPoint(l, b, yaw);
  const [x2, z2] = yawPoint(r, t, yaw);
  return [Math.min(x1, x2), Math.min(z1, z2), Math.max(x1, x2), Math.max(z1, z2)];
}

function readGeometry(entry) {
  const { bounds_mm: bounds, solids_mm: solids = [] } = entry?.geometry ?? {};
  if (!vec(bounds, 3) || bounds.some(n => n <= 0) || !Array.isArray(solids)) return null;
  const [w, h, d] = bounds;
  let box = centered(0, 0, w, d);
  let laid = centered(0, 0, h, w);
  const boxes = [];
  for (const solid of solids) {
    if (!Array.isArray(solid) || solid.length !== 7) return null;
    const [x, z, hx, hz, yaw, bottom, top] = solid;
    if (!vec([x, z, hx, hz, bottom, top], 6) || !cardinal(yaw)
      || hx <= 0 || hz <= 0 || bottom < 0 || bottom >= top || top > h) return null;
    const footprint = move(yawBox(centered(0, 0, 2 * hx, 2 * hz), yaw), x, z);
    if (footprint[1] < -d / 2 || footprint[3] > d / 2) return null;
    box = union(box, footprint);
    laid = union(laid, [bottom - h / 2, footprint[0], top - h / 2, footprint[2]]);
    if (bottom < BODY_HIGH && top > BODY_LOW) boxes.push(footprint);
  }
  return { bounds, box, laid, boxes: entry.geometry.solids_mm === undefined && h > BODY_LOW ? [box] : boxes };
}

function stationField(entry, name, fallback) {
  const state = entry.state ?? {};
  if (!Object.hasOwn(state, name)) return fallback;
  const field = state[name];
  if (!record(field) || field.type !== 'int' || field.unit !== 'mm' || !int(field.default)) return NaN;
  return field.default;
}

function loadProfile(entry, geometry) {
  // worldd::buildsafe::rest_as_kinds uses raise::Spec and Load::resting. Y-long parts
  // with an origin foot lay +y along requested +x, +x across it, with thickness upright.
  const [w, h, d] = geometry.bounds;
  const axis = geometry.bounds.indexOf(Math.max(...geometry.bounds));
  const long = geometry.bounds[axis];
  const middle = axis === 1 ? h / 2 : 0;
  if (!record(entry.points)) return null;
  const grips = Object.values(entry.points).filter(point => point?.role === 'grip');
  if (grips.some(point => !vec(point.at_mm, 3))) return null;
  const along = grips.map(point => point.at_mm[axis] - middle).sort((a, b) => a - b);
  const back = along[0], front = along.at(-1);
  const crew = entry.state?.carry_crew?.default ?? entry.state?.hold_crew?.default ?? 2;
  if (!Number.isInteger(crew) || crew < 2 || crew > 6 || crew > along.length || !(front > back)
    || back < -long / 2 || front > long / 2) return null;
  const foot = entry.points.foot;
  const lays = axis === 1 && vec(foot?.at_mm, 3) && foot.at_mm.every(n => n === 0);
  if ((foot || entry.state?.raise_crew) && !lays) return null;
  if (lays && (d > w || d > BODY_LOW || h <= Math.max(w, d)
    || (entry.state?.raise_crew?.default ?? 2) !== 2)) return null;

  const span = stationField(entry, 'member_stand_mm', null);
  const across = stationField(entry, 'member_across_mm', 0);
  const layFoot = stationField(entry, 'member_raise_foot_mm', 0);
  if (Number.isNaN(span) || Number.isNaN(across) || Number.isNaN(layFoot)
    || (span !== null && span <= 0)) return null;
  if (!lays && axis === 1) {
    // Native standing grips map negative offsets to one end and zero or positive offsets to the other.
    if (crew !== 2 || back >= 0 || front < 0) return null;
    return { rest: geometry.box, ownSolids: geometry.boxes, stations: [[w / 2 + 350, 0], [-w / 2 - 350, 0]] };
  }

  // worldd::steps::stations follows the positive long axis of the rest pose; Load::places
  // keeps low loads' ends at least radius + margin beyond their extremities.
  const up = lays ? d : h;
  const halfWidth = Math.max(...geometry.bounds.filter((_, i) => i !== axis)) / 2;
  const endClear = BODY_RADIUS + 60;
  const ends = span !== null ? [-span, span] : [
    back - (up <= BODY_LOW ? Math.max(long / 2 + back + endClear, 250) : 350),
    front + (up <= BODY_LOW ? Math.max(long / 2 - front + endClear, 250) : 350),
  ];
  const axial = [[ends[1], across], [ends[0], -across]];
  for (const [i, grip] of along.slice(1, crew - 1).entries()) {
    axial.push([grip, (i % 2 === 0 ? 1 : -1) * (halfWidth + 450)]);
  }
  const stations = (lays || axis === 0) ? axial : axial.map(([a, c]) => [-c, a]);
  return {
    rest: lays ? geometry.laid : geometry.box,
    ownSolids: lays ? [] : geometry.boxes,
    stations,
    ...(lays && { raise: { width: w, height: h, foot: layFoot, symmetric: entry.state?.symmetry?.default === 'front_back' } }),
  };
}

function raiseSpace(slot, profile) {
  const { width, height, foot } = profile.raise;
  const [x, , z] = slot.at_mm;
  // member_raise_lay lays along local -z; keep the whole throw and both possible
  // crew sides free. This also keeps initial stock away from immediately raisable feet.
  const side = width / 2 + 420 + WALK_ROOM;
  const box = [-side, Math.min(0, -foot - height) - WALK_ROOM, side, Math.max(0, -foot) + WALK_ROOM];
  return move(yawBox(box, (slot.turn_mdeg ?? 0) + (slot.approach_mdeg ?? 0)), x, z);
}

function accessProfile(profile, yaw) {
  const stock = yawBox(profile.rest, yaw);
  const own = profile.ownSolids.map(box => yawBox(box, yaw));
  const feet = profile.stations.map(([x, z]) => {
    const [a, b] = yawPoint(x, z, yaw);
    const body = centered(a, b, 2 * WALK_ROOM, 2 * WALK_ROOM);
    const dx = Math.abs(a) >= Math.abs(b) ? Math.sign(a) * EXIT : 0;
    const dz = dx === 0 ? Math.sign(b) * EXIT : 0;
    return { body, path: cover(body, dx, dz) };
  });
  if (feet.some(({ path }) => own.some(solid => hits(path, solid)))) return null;
  return { stock, feet };
}

function stationsHaveRoom(stations) {
  // Size::apart_mm and Size::room_mm both keep two standard bodies one diameter apart.
  const diameterSquared = (2 * BODY_RADIUS) ** 2;
  return stations.every(([x, z], i) => stations.slice(0, i).every(([a, b]) =>
    (x - a) ** 2 + (z - b) ** 2 >= diameterSquared));
}

// A span between two raised supports can start parallel to its seat and approach
// sideways without turning between them. Either side may supply any matching slot.
function spanApproachAxis(job, byPlace) {
  const { joins, at_mm: at } = job.slot;
  if (job.raiseArea || !Array.isArray(joins) || joins.length !== 2) return null;
  const [a, b] = joins.map(join => byPlace.get(join?.to));
  if (!a?.raiseArea || !b?.raiseArea) return null;
  const [l, near, r, far] = yawBox(job.profile.rest, job.slot.turn_mdeg ?? job.slot.yaw_mdeg ?? 0);
  const width = r - l, depth = far - near;
  if (width === depth) return null;
  const along = width > depth ? 0 : 2;
  const u = a.slot.at_mm[along], v = b.slot.at_mm[along];
  if (at[along] <= Math.min(u, v) || at[along] >= Math.max(u, v)) return null;
  return width > depth ? 1 : 0;
}

function findStock(job, outline, window, gap, fixed, delivery, placed, axial, sideAxis = null) {
  const [sx, , sz] = job.slot.at_mm;
  // A raise starts with the middle of the loose part half a length beyond
  // the foot, along the slot's approach. The creator takes whole millimetres.
  const raise = job.profile.raise;
  const turn = direction((job.slot.turn_mdeg ?? 0) + (job.slot.approach_mdeg ?? 0));
  const [ox, oz] = raise ? yawPoint(0, -raise.foot - Math.floor(raise.height / 2), turn) : [0, 0];
  const target = [sx + ox, sz + oz];
  const aligned = direction(raise ? turn + 90000
    : job.slot.turn_mdeg ?? job.slot.yaw_mdeg ?? 0);
  const outward = axial && yawPoint(0, -1, turn);
  const straight = axial || sideAxis !== null;
  const headings = straight ? [aligned] : CARDINAL.map(offset => direction(aligned + offset));
  const obstacles = [outline, ...fixed, ...placed.map(p => p.stock)];
  const previousAccess = placed.flatMap(p => p.access);
  // Only a part aligned with its own lay may start inside that lay. Keep
  // the space for every other raise, even for another part of the same kind.
  const reserved = axial ? delivery.filter(box => box !== job.raiseArea) : delivery;
  const stockObstacles = [...obstacles, ...reserved];
  let best;
  let bestScore = Infinity;

  for (const yaw of headings) {
    const shape = accessProfile(job.profile, yaw);
    if (!shape) continue;
    const { stock, feet } = shape;
    // Use each edge as the start of a bounded grid. Anchor the tangent grid at
    // the projected slot; clamp to the edge so a narrow legal first row is sampled.
    for (const axis of [0, 1]) for (const sign of [-1, 1]) {
      if (axial && outward[axis] !== sign) continue;
      if (sideAxis !== null && sideAxis !== axis) continue;
      const side = sign > 0 ? 2 : 0;
      const other = 1 - axis;
      const edge = sign > 0
        ? Math.ceil(outline[axis + side] + gap - stock[axis])
        : Math.floor(outline[axis + side] - gap - stock[axis + 2]);
      const lower = Math.ceil(window[other] - stock[other]);
      const upper = Math.floor(window[other + 2] - stock[other + 2]);
      if (upper < lower) continue;
      const anchor = Math.max(lower, Math.min(upper, target[other]));
      if (straight && anchor !== target[other]) continue;
      const dx = axis === 0 ? sign * EXIT : 0;
      const dz = axis === 1 ? sign * EXIT : 0;
      const egress = [cover(stock, dx, dz), ...feet.map(({ body }) => cover(body, dx, dz))];
      const paths = [...feet.map(({ path }) => path), ...egress];
      const far = sign > 0 ? window[axis + 2] - stock[axis + 2] : window[axis] - stock[axis];
      for (let normal = edge; sign * normal <= sign * far; normal += sign * STEP) {
        const normalCost = (normal - target[axis]) ** 2;
        if (normalCost >= bestScore) {
          if (sign * (normal - target[axis]) >= 0) break;
          continue;
        }
        // Prefer a short slide from the open end. The stock and its own
        // intended lay must overlap along their length.
        const beyond = sign * (normal - target[axis]);
        if (axial && beyond < 0) continue;
        if (axial && beyond >= raise.height) break;
        const first = straight ? anchor : anchor - Math.floor((anchor - lower) / STEP) * STEP;
        for (let tangent = first; tangent <= (straight ? anchor : upper); tangent += STEP) {
          const score = normalCost + (tangent - target[other]) ** 2;
          if (score >= bestScore) continue;
          const [x, z] = axis === 0 ? [normal, tangent] : [tangent, normal];
          const envelope = move(stock, x, z);
          if (!contains(window, envelope) || stockObstacles.some(box => hits(pad(envelope, gap), box))
            || previousAccess.some(box => hits(envelope, box))) continue;
          const access = paths.map(box => move(box, x, z));
          if (access.some(path => obstacles.some(box => hits(path, box)))) continue;
          best = { x, z, yaw, stock: envelope, access };
          bestScore = score;
        }
      }
    }
  }
  return best;
}

/**
 * Stage one part per authored slot. All distances are whole mm except derived half-mm box edges.
 * The bounded search defaults to a plan-relative 18 × 18 m window, replaceable with windowMm.
 * startingPeopleMm contains plan-relative [x,z] body centres; reservedMm contains relative boxes.
 * clearanceMm is a geometric spacing input, not measured build tolerance.
 * The footprint covers the plan and stock, symmetrically about originMm. Station and departure
 * reservations check the initial staging and pickup neighbourhood only. Subsequent routing and
 * seating require native verification.
 * For parts raised from a floor lay, prefer an aligned extension at its open
 * end. Otherwise search about the centre of the lay with all raises reserved.
 * For a span between raised supports, try an aligned side approach before the wider search.
 * Row labels follow authored order and never assign stock to a crew or change native selection.
 */
export function layoutStock(plan, originMm, options = {}) {
  if (!record(options)) return refusal(null, 'input', 'expected layout options');
  const {
    kindEntries, windowMm = DEFAULT_WINDOW, clearanceMm = 100, startingPeopleMm = [], reservedMm = [],
  } = options;
  if (!Array.isArray(originMm) || originMm.length !== 3 || originMm[1] !== 0
    || !Array.from(originMm).every(n => Number.isSafeInteger(n) && Number.isSafeInteger(Math.abs(n) + SCENE_HALF_MAX))
    || !(kindEntries instanceof Map) || !validBox(windowMm) || !int(clearanceMm) || clearanceMm < 0
    || !Array.isArray(startingPeopleMm) || !Array.from(startingPeopleMm).every(point => vec(point, 2))
    || !Array.isArray(reservedMm) || !Array.from(reservedMm).every(validBox)) {
    return refusal(null, 'input', 'expected a flat whole-mm origin, kind map and bounded relative reservations');
  }
  const shape = readGeometry(plan);
  if (!shape || !record(plan.slots) || !Object.keys(plan.slots).length) {
    return refusal(null, 'geometry', 'expected plan bounds and ordered ordinary slots');
  }
  const outline = shape.box;
  if (!contains(windowMm, outline)) return refusal(null, 'input', 'window does not contain the plan outline');
  const fixed = [...reservedMm, ...startingPeopleMm.map(([x, z]) => centered(x, z, 2 * WALK_ROOM, 2 * WALK_ROOM))];
  const jobs = [];
  const delivery = [];
  for (const [place, slot] of Object.entries(plan.slots)) {
    if (slot?.admits !== 'thing' || slot.most !== 1 || !Array.isArray(slot.kinds)
      || slot.kinds.length !== 1 || typeof slot.kinds[0] !== 'string' || !vec(slot.at_mm, 3)
      || !['yaw_mdeg', 'turn_mdeg', 'approach_mdeg'].every(field => cardinal(slot[field] ?? 0))) {
      return refusal(place, 'unsupported', 'expected a single-kind ordinary slot with a cardinal heading');
    }
    const [kind] = slot.kinds;
    const entry = kindEntries.get(kind);
    const geometry = readGeometry(entry);
    if (!geometry || entry.kind !== kind) return refusal(place, 'geometry', 'missing or unsupported kind bounds or solids');
    const profile = loadProfile(entry, geometry);
    const approach = slot.approach_mdeg ?? 0;
    if (!profile || (profile.raise ? (approach !== 0 && (approach !== 180000 || !profile.raise.symmetric))
      : approach !== 0)) {
      return refusal(place, 'unsupported', 'kind or slot has no supported native rest and pickup profile');
    }
    if (!stationsHaveRoom(profile.stations)) {
      return refusal(place, 'unsupported', 'pickup stations are too close for standard bodies');
    }
    const raiseArea = profile.raise && raiseSpace(slot, profile);
    if (raiseArea) delivery.push(raiseArea);
    jobs.push({ place, kind, slot, profile, raiseArea });
  }
  const rows = [];
  const placed = [];
  const byPlace = new Map(jobs.map(job => [job.place, job]));
  for (const job of jobs) {
    const find = (axial, axis) => findStock(job, outline, windowMm, clearanceMm, fixed, delivery, placed, axial, axis);
    const side = spanApproachAxis(job, byPlace);
    const next = (job.raiseArea && find(true)) || (side !== null && find(false, side)) || find(false);
    if (!next) return refusal(job.place, 'no-fit', 'bounded search exhausted with stock and pickup clearances');
    placed.push(next);
    rows.push({
      place: job.place, kind: job.kind, atMm: [originMm[0] + next.x, 0, originMm[2] + next.z], yawMdeg: next.yaw,
    });
  }
  const envelopes = [outline, ...placed.map(p => p.stock)];
  const footprintMm = [0, 1].map(axis => 2 * Math.max(...envelopes.flatMap(box =>
    [Math.abs(box[axis]), Math.abs(box[axis + 2])])));
  return { ok: true, rows, footprintMm };
}
