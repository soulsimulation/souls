#!/usr/bin/env node
// Where a public stream part's bytes go: the part's own fields, its packed and unpacked effects (by change kind,
// motion sample field and event name), and its observation context (digests, the projection delta by key and node
// row field). Reads every numbered part file under each `g/<hex>/` folder below <world dir> (read only), for example
// the world folder of a viewer bench run (tools/bench/capacity/viewers/v2.mjs), and prints one JSON summary.
//   node v2/tools/bench/stream-bytes/part-bytes.mjs <world dir>
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

// --- CBOR (the T6 profile: uint, nint, bytes, text, array, map) with byte spans
function dec(b, at = 0) {
  const ib = b[at], major = ib >> 5, ai = ib & 31;
  let n, p = at + 1;
  if (ai < 24) n = ai;
  else if (ai === 24) { n = b[p]; p += 1; }
  else if (ai === 25) { n = b.readUInt16BE(p); p += 2; }
  else if (ai === 26) { n = b.readUInt32BE(p); p += 4; }
  else if (ai === 27) { n = Number(b.readBigUInt64BE(p)); p += 8; }
  else throw new Error(`bad cbor at ${at}`);
  switch (major) {
    case 0: return { v: n, s: at, e: p };
    case 1: return { v: -1 - n, s: at, e: p };
    case 2: return { v: b.subarray(p, p + n), s: at, e: p + n, bytes: true };
    case 3: return { v: b.subarray(p, p + n).toString('latin1'), s: at, e: p + n };
    case 4: { const a = []; for (let i = 0; i < n; i++) { const x = dec(b, p); a.push(x); p = x.e; } return { v: a, s: at, e: p, arr: true }; }
    case 5: { const m = new Map(); for (let i = 0; i < n; i++) { const k = dec(b, p); const x = dec(b, k.e); m.set(k.v, { k, x }); p = x.e; } return { v: m, s: at, e: p, map: true }; }
    default: throw new Error(`major ${major}`);
  }
}
const len = (x) => x.e - x.s;
const entryLen = (m, k) => { const r = m.get(k); return r ? r.x.e - r.k.s : 0; };

// --- the stream's LZ (replica/src/stream/lz.rs)
function getv(b, st) { let n = 0, sh = 0; for (;;) { const x = b[st.at++]; n += (x & 0x7f) * 2 ** sh; if (!(x & 0x80)) return n; sh += 7; } }
function unpack(p) {
  const st = { at: 0 }; const size = getv(p, st); const out = Buffer.alloc(size); let o = 0;
  for (;;) {
    const n = getv(p, st); p.copy(out, o, st.at, st.at + n); o += n; st.at += n;
    const code = getv(p, st); if (code === 0) break;
    const l = code + 3, off = getv(p, st); for (let j = 0; j < l; j++) { out[o] = out[o - off]; o++; }
  }
  return out;
}

// lz.rs's packer, to show what the context (field 10, not packed) would take if it were.
function putv(out, n) { while (n >= 0x80) { out.push((n & 0x7f) | 0x80); n = Math.floor(n / 128); } out.push(n); }
function pack(raw) {
  const out = []; putv(out, raw.length);
  const table = new Map(); let i = 0, lit = 0;
  while (i + 4 <= raw.length) {
    const k = raw.readUInt32LE(i); const cand = table.get(k); table.set(k, i);
    if (cand !== undefined && i - cand <= 65536) {
      let l = 4; while (i + l < raw.length && raw[cand + l] === raw[i + l]) l++;
      putv(out, i - lit); for (let j = lit; j < i; j++) out.push(raw[j]); putv(out, l - 3); putv(out, i - cand); i += l; lit = i;
    } else i++;
  }
  putv(out, raw.length - lit); for (let j = lit; j < raw.length; j++) out.push(raw[j]); putv(out, 0);
  return out.length;
}

const add = (o, k, n) => { o[k] = (o[k] ?? 0) + n; };
function parts(dir) {
  const found = [];
  const walk = (d, depth) => {
    if (depth > 12) return;
    for (const name of readdirSync(d)) {
      const f = join(d, name);
      if (!statSync(f).isDirectory()) continue;
      if (name === 'g') for (const g of readdirSync(f)) {
        const gd = join(f, g);
        for (const p of readdirSync(gd)) if (/^\d+$/.test(p)) found.push({ file: join(gd, p), text: join(gd, `${p}.text`) });
      } else walk(f, depth + 1);
    }
  };
  walk(dir, 0);
  return found;
}

const files = parts(process.argv[2]);
const S = { parts: 0, bytes: 0, textBytes: 0, ctxBytes: 0, ctxPackedAbout: 0, top: {}, field6Packed: 0, field6Raw: 0, effects: 0, motions: 0, motionNodes: 0,
  effectParts: {}, changeKinds: {}, changeKindCount: {}, events: {}, eventCount: {}, handoff: {}, ctx: {}, delta: {}, deltaRows: {},
  nodeRowFields: {}, span: { from: Infinity, to: -Infinity }, perPartMotionsPerNode: {} };
for (const { file, text } of files) {
  const b = readFileSync(file);
  try { S.textBytes += statSync(text).size; } catch { /* a part with no text file */ }
  const top = dec(b).v;
  S.parts++; S.bytes += b.length;
  for (const [k] of top) add(S.top, k, entryLen(top, k));
  S.span.from = Math.min(S.span.from, top.get(2).x.v); S.span.to = Math.max(S.span.to, top.get(3).x.v);
  const packed = top.get(6).x.v; S.field6Packed += packed.length;
  const raw = unpack(Buffer.from(packed)); S.field6Raw += raw.length;
  const part = dec(raw).v;
  const nodes = {};
  for (const ef of part.get(2).x.v) {
    S.effects++;
    const m = ef.v;
    for (const k of [1, 2, 3, 4, 5, 6]) add(S.effectParts, `envelope.${k}`, entryLen(m, k));
    if (m.has(7)) for (const ch of m.get(7).x.v) {
      const rec = ch.v;
      const kind = rec.get(1)?.x.v;
      add(S.changeKinds, `kind${kind}`, len(ch)); add(S.changeKindCount, `kind${kind}`, 1);
      if (kind === 7) {
        S.motions++;
        const h = rec.get(2).x.v;
        for (const [hk] of h) add(S.handoff, hk, entryLen(h, hk));
        const node = raw.subarray(h.get(1).x.s, h.get(1).x.e).toString('hex');
        nodes[node] = (nodes[node] ?? 0) + 1;
      }
    }
    for (const k of [9, 10, 11]) add(S.effectParts, `body.${k}`, entryLen(m, k));
    if (m.has(8)) for (const ev of m.get(8).x.v) { const name = ev.v.get(1).x.v; add(S.events, name, len(ev)); add(S.eventCount, name, 1); }
    add(S.effectParts, 'events', entryLen(m, 8));
  }
  const nn = Object.keys(nodes).length; S.motionNodes += nn;
  for (const c of Object.values(nodes)) add(S.perPartMotionsPerNode, c, 1);
  if (top.has(10)) {
    const cb = top.get(10).x.v; const c = dec(Buffer.from(cb)).v;
    S.ctxBytes += cb.length; S.ctxPackedAbout += pack(Buffer.from(cb));
    for (const [k] of c) add(S.ctx, k, entryLen(c, k));
    const d = c.get(5).x.v;
    for (const [k] of d) {
      add(S.delta, k, entryLen(d, k));
      const v = d.get(k).x;
      if (v.arr) { add(S.deltaRows, k, v.v.length); if (k === 2) for (const row of v.v) { const val = row.v[1]; if (val?.map) for (const [rk] of val.v) add(S.nodeRowFields, rk, entryLen(val.v, rk)); else if (val) add(S.nodeRowFields, 'non-map', len(val)); } }
    }
  }
}
const secs = (S.span.to - S.span.from) / 1e6;
console.log(JSON.stringify({ files: files.length, secs, bytesPerS: Math.round(S.bytes / secs), ...S }, null, 1));
