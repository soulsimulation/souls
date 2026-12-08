// Loading kinds and case files from disk, for Node. The rules themselves (rules.ts) read nothing.

import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import type { Entry, Input, Verdict, WhoVerdict } from './rules.ts';

export const PACKAGE = resolve(import.meta.dirname, '..');
export const ROOT = resolve(PACKAGE, '../..');
export const CASES = join(PACKAGE, 'cases');
/** Where kinds come from: the published entries, then the test kinds only cases use. */
export const KIND_DIRS = [join(ROOT, 'content/kinds'), join(CASES, 'kinds')];

export type Case = Omit<Input, 'kinds'> & { name: string; expect: Partial<Verdict | WhoVerdict> & Record<string, unknown> };

function jsonFiles(dir: string, deep: boolean): string[] {
  const out: string[] = [];
  for (const e of readdirSync(dir, { withFileTypes: true }).sort((a, b) => (a.name < b.name ? -1 : 1))) {
    if (e.isDirectory() && deep) out.push(...jsonFiles(join(dir, e.name), deep));
    else if (e.isFile() && e.name.endsWith('.json')) out.push(join(dir, e.name));
  }
  return out;
}

export function loadKinds(dirs: string[] = KIND_DIRS): Record<string, Entry> {
  const kinds: Record<string, Entry> = {};
  for (const dir of dirs) {
    for (const file of jsonFiles(dir, true)) {
      const entry = JSON.parse(readFileSync(file, 'utf8'));
      if (entry.format !== 'souls-entry/1') continue;
      if (kinds[entry.kind]) throw new Error(`${file}: kind ${entry.kind} defined twice`);
      kinds[entry.kind] = entry;
    }
  }
  return kinds;
}

/** Every case file directly in `dir` (not its kinds/ folder), as [file, case]. Who-may cases (cases/who/) share the shape. */
export function loadCases(dir: string = CASES, format: string = 'souls-form-cases/1'): [string, Case][] {
  const out: [string, Case][] = [];
  for (const file of jsonFiles(dir, false)) {
    const doc = parse(readFileSync(file, 'utf8'));
    if (doc.format !== format) throw new Error(`${file}: format is not ${format}`);
    for (const c of doc.cases) out.push([file, c]);
  }
  return out;
}

/** `now_us`: world time of this act, when it differs from the state's (a timed value read later). `due`: the world
 *  starts this form as its pending timer comes due (in a case with `world_timers`). */
export type EffectStep = { act: Input['act']; actor?: string; now_us?: number; receipt: string; draw?: number[]; due?: boolean; expect?: Record<string, unknown> };
/** `world_timers`: the runner keeps each node's pending timers as the world does; `pending_after`: each node's pending
 *  timers at the end, as sorted [form, due_us] pairs. */
export type EffectCase = { name: string; state: Input['state']; do: EffectStep[]; after?: Record<string, unknown>; lists?: { node: string; actor?: string; expect: unknown }[]; world_timers?: boolean; pending_after?: Record<string, [string, number][]> };

/**
 * A case's pending timers, kept as the world keeps them (#6372), for a case with `world_timers`: a done act's timers are
 * set at its time plus `after_us`, each id `<receipt>.t<k>`, clearing those it `replaces`; a `due` step is the world
 * starting that form as its timer comes due, so one of that form must be due at exactly the step's time, and it is
 * cleared whether the form is then done or refused. Every form a timer starts is a `due` step, and no timer is left
 * pending past its time.
 */
export function caseTimers() {
  const pending: Record<string, { id: string; form: string; due_us: number }[]> = {};
  return {
    /** Clears the `form` timer of `node` due at `now`; what is wrong when there is none. */
    fire(node: string, form: string, now: number): string | null {
      const list = pending[node] ?? [];
      const at = list.findIndex((t) => t.form === form && t.due_us === now);
      if (at < 0) return `no ${form} timer of ${node} is due at ${now}: ${JSON.stringify(list)}`;
      list.splice(at, 1);
      return null;
    },
    /** The nodes with their pending timers on them, as `effects` reads them. */
    on<N extends object>(nodes: Record<string, N>): Record<string, N> {
      return Object.fromEntries(Object.entries(nodes).map(([id, n]) => [id, pending[id]?.length ? { ...n, timers: pending[id] } : n]));
    },
    /** A done result's timers, set at `now`. */
    set(timers: { node: string; form: string; after_us: number; replaces?: string[] }[], receipt: string, now: number): void {
      timers.forEach((t, j) => {
        pending[t.node] = (pending[t.node] ?? []).filter((p) => !t.replaces?.includes(p.id));
        pending[t.node].push({ id: `${receipt}.t${j}`, form: t.form, due_us: now + t.after_us });
      });
    },
    /** A pending timer that came due before `now` and was not fired, as the world would have fired it; or null. */
    overdue(now: number): string | null {
      for (const [node, list] of Object.entries(pending)) for (const t of list) if (t.due_us < now) return `the ${t.form} timer of ${node} came due at ${t.due_us} and was not fired`;
      return null;
    },
    /** `node`'s pending timers as sorted [form, due_us] pairs. */
    of(node: string): [string, number][] {
      return (pending[node] ?? []).map((t): [string, number] => [t.form, t.due_us]).sort();
    },
  };
}

/** Every effect case in `dir` (souls-effect-cases/1), as [file, case]. */
export function loadEffectCases(dir: string = join(CASES, 'effects')): [string, EffectCase][] {
  const out: [string, EffectCase][] = [];
  for (const file of jsonFiles(dir, false)) {
    const doc = parse(readFileSync(file, 'utf8'));
    if (doc.format !== 'souls-effect-cases/1') throw new Error(`${file}: format is not souls-effect-cases/1`);
    for (const c of doc.cases) out.push([file, c]);
  }
  return out;
}

/** Deep equality of JSON values; object key order does not matter, array order does. */
export function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (Array.isArray(a) || Array.isArray(b)) return Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((v, i) => same(v, b[i]));
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object') return false;
  const ka = Object.keys(a), kb = Object.keys(b);
  return ka.length === kb.length && ka.every((k) => Object.prototype.hasOwnProperty.call(b, k) && same((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]));
}

/** The keys of `expect` that the verdict does not match (each key compared whole). */
export function mismatches(expect: Record<string, unknown>, verdict: Verdict | Record<string, unknown>): string[] {
  return Object.keys(expect).filter((k) => !same(expect[k], (verdict as Record<string, unknown>)[k]));
}

export type TimedCase = {
  name: string;
  kind: string;
  field: string;
  stored: unknown;
  values: [number | bigint, unknown][];
  crossings: { at_least?: number | bigint; at_most?: number | bigint; from_us: number | bigint; expect: unknown }[];
};

/** JSON with every whole number beyond a safe integer read as a big integer, as T0's encoding reads it (SA-F5a). */
export function parse(text: string): any {
  const big = (_key: string, value: unknown, context?: { source?: string }) =>
    typeof value === 'number' && !Number.isSafeInteger(value) && /^-?\d+$/.test(context?.source ?? '') ? BigInt(context!.source!) : value;
  return JSON.parse(text, big as (key: string, value: unknown) => unknown);
}

/** Every timed-value case in `dir` (souls-timed-cases/1), as [file, case]. */
export function loadTimedCases(dir: string = join(CASES, 'timed')): [string, TimedCase][] {
  const out: [string, TimedCase][] = [];
  for (const file of jsonFiles(dir, false)) {
    const doc = parse(readFileSync(file, 'utf8'));
    if (doc.format !== 'souls-timed-cases/1') throw new Error(`${file}: format is not souls-timed-cases/1`);
    for (const c of doc.cases) out.push([file, c]);
  }
  return out;
}
