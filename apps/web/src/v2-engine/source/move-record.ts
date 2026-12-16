import type { HoldLineRec, MoveRec } from './source.ts';

const num = (v: unknown): number => typeof v === 'bigint' ? Number(v) : v as number;
type IdValue = [Uint8Array, number];
const key = (id: IdValue) => `${Array.from(id[0], x => x.toString(16).padStart(2, '0')).join('')}.${num(id[1])}`;
const text = (v: unknown) => v instanceof Uint8Array ? new TextDecoder().decode(v) : v;

/** Native MoveRecord fields, including field9's authoritative end. Both start and release are form-move events. */
export function moveRec(m: Map<number, unknown>, run?: unknown): MoveRec {
  const ends = (m.get(8) as unknown[]).map(num), name = text(m.get(2)), start = num(m.get(7));
  if (typeof name !== 'string' || !ends.length || !Number.isFinite(start)) throw new Error('not a move record');
  const rec: MoveRec = { ...(run === undefined ? {} : { run: typeof run === 'number' || typeof run === 'bigint' ? String(run) : key(run as IdValue) }),
    body: key(m.get(1) as IdValue), name, start, ends, target: m.has(5) ? key(m.get(5) as IdValue) : null };
  if (m.has(4)) {
    const limbs = m.get(4);
    if (!Array.isArray(limbs)) throw new Error('not a move record');
    rec.limbs = limbs.map(v => {
      const name = text(v);
      if (typeof name !== 'string' || !name.length) throw new Error('not a move record');
      return name;
    });
  }
  if (m.has(6)) {
    const contact = text(m.get(6));
    if (typeof contact !== 'string' || !contact.length) throw new Error('not a move record');
    rec.contact = contact;
  }
  if (m.has(9)) {
    const e = m.get(9);
    if (!(e instanceof Map)) throw new Error('not a move end');
    const at = num(e.get(1)), how = text(e.get(2));
    if (!Number.isFinite(at) || at < start || typeof how !== 'string' || !how.length) throw new Error('not a move end');
    rec.ended = { at, how };
  }
  if (m.has(10)) {
    const l = m.get(10), p = l instanceof Map ? l.get(3) : null;
    if (!(l instanceof Map) || !Array.isArray(p) || p.length !== 3) throw new Error('not a landing');
    const at = num(l.get(1)), position = p.map(num) as [number, number, number];
    if (!Number.isFinite(at) || at < start || !position.every(Number.isFinite)) throw new Error('not a landing');
    rec.land = { at, on: key(l.get(2) as IdValue), position };
  }
  if (m.has(11)) rec.holds = holdLine(m.get(11), start);
  if (m.has(12)) {
    const t = m.get(12), xyz = (v: unknown) => Array.isArray(v) && v.length === 3 && v.map(num).every(Number.isFinite) ? v.map(num) as [number, number, number] : null;
    const at = t instanceof Map ? xyz(t.get(2)) : null, to = t instanceof Map ? xyz(t.get(3)) : null;
    if (!(t instanceof Map) || !at || !to) throw new Error('not a touch');
    rec.touch = { on: key(t.get(1) as IdValue), at, to };
  }
  return rec;
}

/** Field 11 (#7373, `HoldLine::to_value`): `{1: on, 2: [[x, y, z], ...], 3: [[at, limb, hold?], ...]}`. Each contact's
 *  hold is a point of the line; a contact with none lets go. */
function holdLine(v: unknown, start: number): HoldLineRec {
  const bad = () => { throw new Error('not a line of holds'); };
  if (!(v instanceof Map)) return bad();
  const points = v.get(2), rows = v.get(3);
  if (!Array.isArray(points) || !points.length || !Array.isArray(rows)) return bad();
  const line = points.map(p => {
    const q = Array.isArray(p) && p.length === 3 ? p.map(num) as [number, number, number] : null;
    return q && q.every(Number.isFinite) ? q : bad();
  });
  const contacts = rows.map(r => {
    if (!Array.isArray(r) || r.length < 2 || r.length > 3) return bad();
    const at = num(r[0]), limb = text(r[1]), hold = r.length === 3 ? num(r[2]) : undefined;
    if (!Number.isFinite(at) || at < start || typeof limb !== 'string' || !limb.length) return bad();
    if (hold !== undefined && !(Number.isInteger(hold) && hold >= 0 && hold < line.length)) return bad();
    return hold === undefined ? { at, limb } : { at, limb, hold };
  });
  return { on: key(v.get(1) as IdValue), line, contacts };
}
