#!/usr/bin/env node
// Where a public stream part's bytes go: the part's own fields, its packed and unpacked effects (by change kind,
// motion sample field and event name), and its observation context (digests, the projection delta by key and node
// row field). Reads every numbered part file under each `g/<hex>/` folder below <world dir> (read only), for example
// the world folder of a viewer bench run (tools/bench/capacity/viewers/v2.mjs), and prints one JSON summary.
//   node v2/tools/bench/stream-bytes/part-bytes.mjs <world dir>
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { brotliCompressSync, constants as zlibConstants } from 'node:zlib';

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

// Byte-exact ports of lz.rs's two packers: `greedy` (before 2 Dec 2026: one candidate per key) and `chain` (hash chains
// and a lazy step). Each part's own bytes check them: field 6 (and a packed field 10) must equal what its writer's
// packer gives, counted in `portMismatch`. They give what each part would take under the other packer.
const putv = (out, n) => { while (n >= 0x80) { out.push((n & 0x7f) | 0x80); n = Math.floor(n / 128); } out.push(n); };
const putLen = (n) => Math.ceil(Math.max(1, n.toString(2).length) / 7);
const BITS = 14, WIN = 1 << 16, DEPTH = 48;
const key = (r, i) => Math.imul(r.readUInt32LE(i), 0x9E3779B1) >>> (32 - BITS);
function emit(out, raw, lit, i, len, off) { putv(out, i - lit); for (let j = lit; j < i; j++) out.push(raw[j]); putv(out, len - 3); putv(out, off); }
function finish(out, raw, lit) { putv(out, raw.length - lit); for (let j = lit; j < raw.length; j++) out.push(raw[j]); putv(out, 0); return Buffer.from(out); }
function greedy(raw) {
  const out = []; putv(out, raw.length); const t = new Array(1 << BITS).fill(-1); let i = 0, lit = 0;
  while (i + 4 <= raw.length) {
    const k = key(raw, i), c = t[k]; t[k] = i;
    if (c >= 0 && i - c <= WIN && raw.readUInt32LE(c) === raw.readUInt32LE(i)) {
      let l = 4; while (i + l < raw.length && raw[c + l] === raw[i + l]) l++;
      emit(out, raw, lit, i, l, i - c); i += l; lit = i;
    } else i++;
  }
  return finish(out, raw, lit);
}
function chain(raw) {
  const out = []; putv(out, raw.length); const head = new Array(1 << BITS).fill(-1), prev = new Array(WIN).fill(-1);
  const ins = (i) => { const k = key(raw, i); prev[i % WIN] = head[k]; head[k] = i; };
  const best = (i) => {
    let c = head[key(raw, i)], f = null;
    for (let d = 0; d < DEPTH; d++) {
      if (c < 0 || i - c > WIN) break;
      const bl = f ? f[0] : 3;
      if (i + bl < raw.length && raw[c + bl] === raw[i + bl]) {
        let l = 0; while (i + l < raw.length && raw[c + l] === raw[i + l]) l++;
        if (l > bl && l > putLen(i - c) + 1) f = [l, i - c];
      }
      const nx = prev[c % WIN]; if (nx >= 0 && nx >= c) break; c = nx;
    }
    return f;
  };
  let i = 0, lit = 0;
  while (i + 4 <= raw.length) {
    let h = best(i); ins(i);
    if (!h) { i++; continue; }
    if (i + 5 <= raw.length) { const h2 = best(i + 1); if (h2 && h2[0] > h[0] + 1) { ins(i + 1); i++; h = h2; } }
    emit(out, raw, lit, i, h[0], h[1]);
    const end = i + h[0]; for (let j = i + 1; j < Math.min(end, raw.length - 3); j++) ins(j);
    i = end; lit = i;
  }
  return finish(out, raw, lit);
}
// A CBOR byte string; a packed context `{1: 2, 2: packed}`; a part's file with fields 6 and 10 replaced.
function bstr(b) {
  const n = b.length;
  const head = n < 24 ? [0x40 | n] : n < 256 ? [0x58, n] : n < 65536 ? [0x59, n >> 8, n & 255] : [0x5a, n >>> 24, (n >> 16) & 255, (n >> 8) & 255, n & 255];
  return Buffer.concat([Buffer.from(head), b]);
}
const wrapped = (packed) => Buffer.concat([Buffer.from([0xa2, 0x01, 0x02, 0x02]), bstr(packed)]);
function spliced(b, top, f6, f10) {
  const out = [b.subarray(0, [...top.values()][0].k.s)];
  for (const [k, { k: kk, x }] of top) {
    out.push(b.subarray(kk.s, x.s));
    out.push(k === 6 ? bstr(f6) : k === 10 ? bstr(f10) : b.subarray(x.s, x.e));
  }
  return Buffer.concat(out);
}
// What the viewers' origin sends a browser (v2/tools/origin/origin.mjs): a file of 16 KiB or more as brotli 5 when
// that is at most 0.9 of it, else as it is.
const BR = { params: { [zlibConstants.BROTLI_PARAM_QUALITY]: 5 } };
const browser = (b) => { if (b.length < 16 * 1024) return b.length; const p = brotliCompressSync(b, BR).length; return p <= b.length * 0.9 ? p : b.length; };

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

/** The summary of every part under `dir`. */
export function analyse(dir) {
  const files = parts(dir);
  const S = { parts: 0, bytes: 0, textBytes: 0, ctxBytes: 0, ctxPlainBytes: 0, field6Packer: {}, contextForm: {}, counterfactual: {}, browser: {}, top: {}, field6Packed: 0, field6Raw: 0, effects: 0, motions: 0, motionNodes: 0,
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
    // The part under each packer and each context form: none (field 6 greedy, context plain), packer (chain, plain),
    // context (greedy, context packed by greedy), both (chain, context packed by chain).
    const g6 = greedy(raw), c6 = chain(raw);
    const f6 = Buffer.from(packed);
    const writer6 = f6.equals(c6) ? 'chain' : f6.equals(g6) ? 'greedy' : 'mismatch';
    add(S.field6Packer, writer6, 1);
    if (top.has(10)) {
      const cb = Buffer.from(top.get(10).x.v); const outer = dec(cb).v;
      const isPacked = outer.size === 2 && outer.get(1)?.x.v === 2;
      const plain = isPacked ? unpack(Buffer.from(outer.get(2).x.v)) : cb;
      if (isPacked && !Buffer.from(outer.get(2).x.v).equals(chain(plain))) add(S.field6Packer, 'contextMismatch', 1);
      add(S.contextForm, isPacked ? 'packed' : 'plain', 1);
      const arms = {
        none: spliced(b, top, g6, plain),
        packer: spliced(b, top, c6, plain),
        context: spliced(b, top, g6, wrapped(greedy(plain))),
        both: spliced(b, top, c6, wrapped(chain(plain))),
      };
      for (const [arm, file] of Object.entries(arms)) {
        add(S.counterfactual, arm, file.length);
        add(S.browser, arm, browser(file));
      }
      add(S.counterfactual, 'actual', b.length);
      if (!arms[isPacked ? 'both' : 'none'].equals(b)) add(S.field6Packer, 'spliceMismatch', 1);
      const c = dec(plain).v;
      S.ctxBytes += cb.length; S.ctxPlainBytes += plain.length;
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
  return { files: files.length, secs, bytesPerS: Math.round(S.bytes / secs), ...S };
}

export { greedy, chain, unpack };
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) console.log(JSON.stringify(analyse(process.argv[2]), null, 1));
