// A world's public stream pointer, read from outside (#8040, #8112): how far it is behind now. No imports, so the same
// file runs in Node (the release's look, tools/release/look.mjs) and in the outside check's worker
// (v2/tools/ops/outside/worker.mjs). It lives outside v2/ because nothing outside v2/ may import from it (K14).

/** #8040: how far (s) the world's public stream pointer is behind now: the later of the world time its newest part
 *  ends at (field 4) and the world time it says it is still until (field 7, `quiet_until`: a still world's present, an
 *  asleep world's next due change), against the world time now from its anchor (fields 5 and 6, world time against
 *  wall time). `p`: the pointer's numbered fields (replica::stream::Pointer) as a Map; `nowMs`: wall time. Negative is
 *  ahead (asleep until a due change). → seconds, or null when it is not a pointer. */
export function streamBehind(p, nowMs) {
  const n = (k) => (p?.get?.(k) === undefined ? null : Number(p.get(k)));
  const [to, quiet, world, wall] = [n(4), n(7), n(5), n(6)];
  if (!Number.isFinite(world) || !Number.isFinite(wall)) return null;
  const reach = Math.max(...[to, quiet].filter(Number.isFinite));
  if (!Number.isFinite(reach)) return null;
  const now = world + (nowMs - wall) * 1000;
  return Math.round((now - reach) / 1e5) / 10;
}

/** The CBOR a pointer is written in (RFC 8949, definite lengths): maps as Maps, byte strings as Uint8Arrays, integers
 *  as Numbers (a pointer's microseconds stay well under 2^53). Throws on anything else or a short input. */
export function decodeCbor(bytes) {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const view = new DataView(b.buffer, b.byteOffset, b.byteLength);
  let at = 0;
  const need = (n) => { if (at + n > b.length) throw new Error('cbor: short input'); };
  const arg = (info) => {
    if (info < 24) return info;
    const size = { 24: 1, 25: 2, 26: 4, 27: 8 }[info];
    if (!size) throw new Error('cbor: an indefinite or reserved length');
    need(size);
    const v = size === 1 ? view.getUint8(at) : size === 2 ? view.getUint16(at) : size === 4 ? view.getUint32(at) : Number(view.getBigUint64(at));
    at += size;
    return v;
  };
  const item = () => {
    need(1);
    const head = b[at++], major = head >> 5, info = head & 31;
    if (major === 7) {
      if (info === 20) return false;
      if (info === 21) return true;
      if (info === 22) return null;
      if (info === 23) return undefined;
      const size = { 25: 2, 26: 4, 27: 8 }[info];
      if (!size) throw new Error('cbor: an unknown simple value');
      need(size);
      const v = size === 2 ? half(view.getUint16(at)) : size === 4 ? view.getFloat32(at) : view.getFloat64(at);
      at += size;
      return v;
    }
    const n = arg(info);
    if (major === 0) return n;
    if (major === 1) return -1 - n;
    if (major === 2 || major === 3) {
      need(n);
      const s = b.subarray(at, at + n);
      at += n;
      return major === 2 ? s : new TextDecoder().decode(s);
    }
    if (major === 4) return Array.from({ length: n }, item);
    if (major === 5) { const m = new Map(); for (let i = 0; i < n; i++) { const k = item(); m.set(k, item()); } return m; }
    return item(); // a tag: its value
  };
  const v = item();
  if (at !== b.length) throw new Error('cbor: bytes after the value');
  return v;
}

function half(h) {
  const e = (h >> 10) & 31, f = h & 1023, s = h >> 15 ? -1 : 1;
  return e === 0 ? s * 2 ** -14 * (f / 1024) : e === 31 ? (f ? NaN : s * Infinity) : s * 2 ** (e - 15) * (1 + f / 1024);
}
