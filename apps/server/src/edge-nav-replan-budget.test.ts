// #1502: when navigation warms, the walks waiting for it are planned again on the tick without building a whole menu
// (a cold build is 100-500 ms on Eden 2026 and stops the clock), at most NAV_REPLAN_TICK_MS (40 ms) of re-planning a tick;
// the rest wait on to a later tick, flag and deadline unchanged. Each re-plan equals what the whole-menu path gave.
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { bootEden } from '../test/eden-capabilities-timing.ts';

const NO_EDEN = existsSync(new URL('../../../worlds/templates/eden-2026.json', import.meta.url)) ? false : 'needs worlds/templates/eden-2026.json (lane/engine content)';
/* eslint-disable @typescript-eslint/no-explicit-any */

test('#1502 R1: read offers made from words (the campus residences and a room) re-plan as the whole-menu path gives', { timeout: 900_000, skip: NO_EDEN }, async (t) => {
  const w = await bootEden(); t.after(() => w.close());
  const L: any = w.edge, E: any = w.host.engine;
  assert.ok(E.navWarmV1(Infinity)); await w.settle(2);
  L.capabilitiesPage(w.soul, { all: true });   // a kept menu, as an agent's read leaves it
  const walkVerbs = new Set(['walk_to', 'mars:walk_to']);
  const viaWhole = (id: string) => { const m = L.wordsMenu(w.soul), od = L.resolveOnDemand(w.soul, id, [...m.caps], new Map(m.plans)); return { cap: od.caps.find((c: any) => c.id === id), plan: od.plans.get(id) }; };
  let checked = 0;
  for (const id of ['read:g-campus-residence-1', 'read:g-campus-residence-1.living', 'read:g-campus-residence-2', 'read:g-campus-residence-2.living']) {
    const whole = viaWhole(id);
    if (!whole.plan) { t.diagnostic(`${id}: not offered from the whole menu here`); continue; }
    assert.ok(whole.plan.steps.some((x: any) => walkVerbs.has(x.verb)), `${id} walks`);
    // the plan as it was bound (its own steps), planned again: the act-time path (launch) calls this same navReplan
    const again = L.navReplan(w.soul, id, structuredClone(whole.plan.steps));
    assert.ok(Array.isArray(again), `${id}: re-planned, not ${JSON.stringify(again)}`);
    assert.deepEqual(again, whole.plan.steps.map((x: any) => x), `${id}: as the whole-menu path`);
    checked++;
  }
  assert.ok(checked >= 2, `read cases checked: ${checked}`);
});
