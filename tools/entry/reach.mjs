// #8405: the entry check's reach rule, the one the world applies to a put or a take at run time
// (v2/crates/sim/src/slots/hand_places.rs, #8375), applied to the entry before it lands. A place of a thing's slot
// where a hand puts a thing or takes one is reached when some point a body works from there (a stand point, a slot's
// stand, a seat) brings it within an arm of the body's shoulder, for the standard 1.75 m build: across the floor, and
// in height outside the shoulder's span from crouched to standing. A place above the standing reach is out of reach.
// The rule is mirrored here (sim's slots are no part of what the kit or replica's WASM exposes); reach.test.mjs reads
// the Rust constants and fails when they change. Lengths are integers, in µm, as the Rust's are.
const isObj = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);

/** hand_places.rs `ARM`: how far a hand reaches from the shoulder, for the standard body. */
export const ARM = 950_000;
/** hand_places.rs `SHOULDER_HIGH`: a standing standard body's shoulder above its feet. */
export const SHOULDER_HIGH = 1_450_000;
/** hand_places.rs `SHOULDER_LOW`: a crouching standard body's shoulder above its feet. */
export const SHOULDER_LOW = 700_000;
/** slots/mod.rs `STANDARD_REACH`: the standard body's standing reach. */
export const STANDARD_REACH = 2_060_000;

const um = (v) => (Array.isArray(v) && v.length === 3 && v.every(Number.isInteger) ? v.map((n) => n * 1000) : null);
const isqrt = (n) => { if (n < 2n) return n; let x = BigInt(Math.floor(Math.sqrt(Number(n)))); while (x * x > n) x -= 1n; while ((x + 1n) * (x + 1n) <= n) x += 1n; return x; };
const hyp = (a, b) => Number(isqrt(BigInt(a) * BigInt(a) + BigInt(b) * BigInt(b)));

/** hand_places.rs `work_points`: its stand points, then each slot's stand, then its seats (slots that admit a body). */
export function workPoints(entry) {
  const points = isObj(entry.points) ? entry.points : {}, slots = isObj(entry.slots) ? entry.slots : {}, out = new Map();
  const add = (name, at) => { if (at && !out.has(name)) out.set(name, at); };
  for (const [n, p] of Object.entries(points)) if (p?.role === 'stand') add(n, um(p.at_mm));
  for (const s of Object.values(slots)) if (typeof s?.stand === 'string') add(s.stand, um(points[s.stand]?.at_mm));
  for (const [n, s] of Object.entries(slots)) if (s?.admits === 'body') add(n, um(s.at_mm));
  return [...out];
}

/** hand_places.rs `from_shoulder` for the standard build: how far `place` is from the shoulder of feet at `at`. */
export function fromShoulder(at, place) {
  const lo = at[1] + SHOULDER_LOW, hi = at[1] + SHOULDER_HIGH;
  const d = hyp(hyp(at[0] - place[0], at[2] - place[2]), Math.max(place[1] - hi, lo - place[1], 0));
  const over = place[1] - at[1] - STANDARD_REACH;
  return over > 0 ? Math.max(d, ARM + over) : d;
}

/** A slot's places (`places_mm`, else its point), µm. */
const placesOf = (slot) => (Array.isArray(slot?.places_mm) ? slot.places_mm.map(um) : [um(slot?.at_mm)]).filter(Boolean);

/**
 * The slots of `entry` a form puts a thing into or takes one from, by a step (`put`, `take`) or a `reparent` effect,
 * each with the form that does it: a slot by its name; a slot or a thing an argument picks in this thing (`select.in`
 * `this`), any slot that holds things. A seat or a bed (a slot that admits a body) is not a hand place.
 */
export function handSlots(entry) {
  const slots = isObj(entry.slots) ? entry.slots : {}, things = Object.keys(slots).filter((n) => slots[n]?.admits !== 'body');
  const out = [];
  for (const [fn, f] of Object.entries(isObj(entry.forms) ? entry.forms : {})) {
    const picked = (v) => (isObj(v) && typeof v.arg === 'string' && f.takes?.[v.arg]?.select?.in === 'this' ? things : []);
    const into = (v) => (typeof v === 'string' ? (things.includes(v) ? [v] : []) : picked(v));
    const seen = new Set();
    const add = (ns) => { for (const n of ns) if (!seen.has(n)) { seen.add(n); out.push({ form: fn, slot: n }); } };
    for (const s of f.steps ?? []) {
      if (s?.step === 'put') add(into(s.slot));
      if (s?.step === 'take' && s.what !== 'this') add(picked(s.what));
    }
    for (const e of f.effects ?? []) {
      if (e?.change !== 'reparent' || e.what === 'actor' || e.what === 'this') continue;
      if (e.into === 'actor_hand') add(picked(e.what));
      else if (e.into !== 'here') add(into(e.into));
    }
  }
  return out;
}

/** The reach findings of an entry: {path, reason, fix}, none when every hand place is reached. */
export function reachFindings(entry) {
  const hands = handSlots(entry);
  if (!hands.length) return [];
  const work = workPoints(entry);
  if (!work.length) {
    const forms = [...new Set(hands.map((h) => h.form))];
    return [{ path: `forms.${forms[0]}`, reason: `${forms.join(', ')} put${forms.length === 1 ? 's' : ''} or take${forms.length === 1 ? 's' : ''} at slot ${[...new Set(hands.map((h) => h.slot))].join(', ')}, and the kind names no stand point or seat a body works from`,
      fix: 'add a point with role "stand" (or a slot\'s "stand") from which a body reaches each place' }];
  }
  const out = [];
  for (const slot of new Set(hands.map((h) => h.slot))) {
    for (const [k, place] of placesOf(entry.slots[slot]).entries()) {
      const [name, d] = work.map(([n, at]) => [n, fromShoulder(at, place)]).reduce((a, b) => (b[1] < a[1] ? b : a));
      if (d <= ARM) continue;
      const mm = place.map((v) => v / 1000);
      out.push({ path: `slots.${slot}`, reason: `slot ${slot}'s place ${k + 1} at [${mm.join(', ')}] mm is ${(d / 1000).toFixed(0)} mm from the shoulder at its nearest stand point ${name}; a hand reaches ${ARM / 1000} mm`,
        fix: `add a stand point within reach of [${mm.join(', ')}] mm, or move the place nearer one` });
    }
  }
  return out;
}
