// WIP for #5818 (removed before the PR is ready): with TOGETHER_SEED set, randomUUID, randomBytes and Math.random
// come from a seeded generator, so a run's invite, receipt and conversation ids repeat exactly on a replay.
import crypto from 'node:crypto';
import {syncBuiltinESMExports} from 'node:module';
const seed = process.env.TOGETHER_SEED;
if (seed) {
  let s = [...seed].reduce((h, c) => Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0, 2166136261);
  const next = () => {s = (s + 0x6D2B79F5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296;};
  const bytes = n => Buffer.from(Array.from({length: n}, () => Math.floor(next() * 256)));
  crypto.randomBytes = (n, cb) => {const b = bytes(n); if (cb) {cb(null, b); return;} return b;};
  crypto.randomUUID = () => {const b = bytes(16); b[6] = (b[6] & 0x0f) | 0x40; b[8] = (b[8] & 0x3f) | 0x80; const h = b.toString('hex'); return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;};
  Math.random = next;
  syncBuiltinESMExports();
}
// TOGETHER_CLOCK_SCALE=k: the process's clocks run k times fast, as on a machine k times slower per unit of work
const k = Number(process.env.TOGETHER_CLOCK_SCALE);
if (k > 1) {
  const now = performance.now.bind(performance), t0 = now(), d0 = Date.now(), dnow = Date.now;
  performance.now = () => t0 + (now() - t0) * k;
  Date.now = () => d0 + (dnow() - d0) * k;
}
