// The refusals of the effect cases as form cases (#8183 review), so the Rust rules, which do not apply effects, are
// held to the same answers: each step of cases/effects/*.json that the rules refuse, with the state that step sees
// (the case's acts before it applied, its pending timers on), becomes a case of cases/effects_refusals.json. The file
// is written by `node packages/form-rules/src/effects-refusals.ts` and checked current by effects.test.ts.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { apply, effects, type State } from './effects.ts';
import { CASES, caseTimers, loadEffectCases, loadKinds } from './load.ts';
import { decide, type Entry } from './rules.ts';

export const REFUSALS = join(CASES, 'effects_refusals.json');

/** The file's text: every refused step of every effect case, in case order, as a souls-form-cases/1 document. */
export function effectRefusals(kinds: Record<string, Entry> = loadKinds()): string {
  const cases: unknown[] = [];
  for (const [file, c] of loadEffectCases()) {
    let state: State = structuredClone(c.state);
    const timers = caseTimers();
    c.do.forEach((step, k) => {
      const now = step.now_us ?? state.now_us ?? 0;
      if (step.due) timers.fire(step.act.this, step.act.form, now);
      const seen = { ...state, nodes: c.world_timers ? timers.on(state.nodes) : state.nodes, actor: step.actor ?? state.actor, now_us: now };
      const asker = { sees: 'all' as const };
      const verdict = decide({ kinds, act: step.act, state: seen, asker });
      // a copy: the pending timers it holds are the runner's, cleared as later steps fire them
      if (verdict.verdict !== 'yes') cases.push({ name: `${file.slice(CASES.length + 1)}: ${c.name}: step ${k}`, act: step.act, state: structuredClone(seen), asker, expect: verdict });
      const result = effects({ kinds, act: step.act, state: seen, receipt: step.receipt, draw: step.draw });
      const once = apply(state, result);
      if (!once.ok || result.verdict !== 'yes') return;
      state = once.state;
      if (c.world_timers && 'timers' in result) timers.set(result.timers, step.receipt, now);
    });
  }
  const about = 'Generated: the refused steps of cases/effects/*.json, each with the state it sees, so the Rust rules give the same answers (#8183). Write it with `node packages/form-rules/src/effects-refusals.ts`; effects.test.ts fails when it is stale.';
  return `{"format": "souls-form-cases/1", "about": ${JSON.stringify(about)}, "cases": [\n${cases.map((c) => JSON.stringify(c)).join(',\n')}\n]}\n`;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) writeFileSync(REFUSALS, effectRefusals());
