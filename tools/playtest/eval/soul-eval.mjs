#!/usr/bin/env node
// Soul Client eval (#1752): one command measures an agent driving a Soul on a fixed battery of plain instructions.
//
//   node tools/playtest/eval/soul-eval.mjs run --battery tools/playtest/eval/battery/m4-v1.json --seat tools/playtest/eval/seats/scripted-m4-v1.json \
//        [--world local:eden-2026] [--repeats 2] [--items a,b] [--out <dir>] [--max-usd 0]
//        on the new engine, the scripted seat or a live one (tools/playtest/arena/new-engine/battery.mjs; `--engine v2`
//        is accepted and changes nothing since #7780)
//   node tools/playtest/eval/soul-eval.mjs report <out> [--against <other out>]
//
// A live seat (claude-headless) needs --max-usd: the run stops before an episode once its spend reaches the cap. Each
// local episode runs on its own fresh fake-mind world, which keeps its own model budget (default $0.50 a day).
// Docs: docs/testing/soul-eval.md.
import { isMain } from '../../lib/is-main.mjs';
import { resolve, join, relative } from 'node:path';
import { existsSync, readdirSync } from 'node:fs';
import { readJson } from '../lib/jsonl.mjs';
import { summarize } from './measure.mjs';
import { renderReport } from './report.mjs';

export const RESULT_SCHEMA = 'soul-eval/1';
const REPO = resolve(new URL('../../..', import.meta.url).pathname);
// #2446: hello-hamlet boots in seconds where Eden 2026 takes minutes on a loaded host (battery m4-hamlet-v1)
export const GENESIS = { 'eden-2026': 'worlds/templates/eden-2026.json', 'hello-hamlet': 'worlds/templates/hello-hamlet.json' };
const log = (...a) => process.stderr.write(`[soul-eval] ${a.join(' ')}\n`);

export function parseArgs(argv) {
  const [cmd, ...rest] = argv, o = { _: [] };
  for (let i = 0; i < rest.length; i++) {
    const a = rest[i];
    if (a.startsWith('--')) { const k = a.slice(2), v = rest[i + 1]; if (v == null || v.startsWith('--')) o[k] = true; else { o[k] = v; i++; } }
    else o._.push(a);
  }
  return { cmd, o };
}

/** --battery and --seat take a path, or a bare name: a battery in battery/<name>.json; seat `scripted` is the scripted owner
 *  (its script for the battery when seats/scripted-<battery>.json has one; a case battery carries its own scripts). */
export function resolveInputs(o) {
  const named = (v) => typeof v === 'string' && /^[\w-]+$/.test(v) && !existsSync(resolve(v));
  const battery = readJson(named(o.battery) ? join(REPO, 'tools/playtest/eval/battery', `${o.battery}.json`) : resolve(o.battery ?? join(REPO, 'tools/playtest/eval/battery/m4-v1.json')));
  const own = battery && join(REPO, 'tools/playtest/eval/seats', `scripted-${battery.battery}.json`);
  const seatCfg = named(o.seat) ? (o.seat === 'scripted' ? (battery?.kind !== 'cases' && existsSync(own) ? readJson(own) : { adapter: 'scripted-owner' }) : readJson(join(REPO, 'tools/playtest/eval/seats', `${o.seat}.json`)))
    : readJson(resolve(o.seat ?? join(REPO, 'tools/playtest/eval/seats/scripted-m4-v1.json')));
  return { battery, seatCfg };
}

export async function runEval(o) {
  const { battery, seatCfg } = resolveInputs(o);
  if (!battery || !seatCfg) throw new Error('--battery and --seat must be readable JSON');
  // The battery runs on the new engine (arena/new-engine/battery.mjs; 0.135 P2's `--engine v2`, the only engine since
  // #7780): each item on its own run.sh world of the battery's template, the seat through the new client; the same
  // result and REPORT.md. A case battery and a remote world (--world <url>) were the old engine's and are refused.
  if (battery.kind === 'cases') throw new Error('a case battery restarts the old engine\'s world; it does not run on the new engine (#7780)');
  if (o.world && !String(o.world).startsWith('local:')) throw new Error('--world <url> drove the old engine\'s client; the eval runs local worlds only (#7780)');
  const template = String(o.world ?? `local:${battery.world ?? 'eden-2026'}`).slice('local:'.length);
  if (!GENESIS[template]) throw new Error(`unknown local world ${template}`);
  const { runBatteryV2 } = await import('../arena/new-engine/battery.mjs');
  const out = resolve(o.out ?? join(REPO, '.local/soul-eval', `${battery.battery}-v2-${new Date().toISOString().replace(/[:.]/g, '-')}`));
  // `--add <file>`: kinds and things each world's creator adds before the seat joins (client-eval/library-growth, #8645)
  const setup = o.add ? (await import('../../client-eval/library-growth/addition.mjs')).adding(resolve(String(o.add))) : null;
  const r = await runBatteryV2({ setup, battery, seatCfg, genesis: GENESIS[template], out, items: o.items ? new Set(String(o.items).split(',')) : null, repeats: Number(o.repeats ?? 1), maxUsd: Number(o['max-usd'] ?? 0), log });
  process.stdout.write(r.report);
  log(`wrote ${relative(process.cwd(), out)}/result.json and REPORT.md`);
  return { out, result: r.result };
}

/** #2047: the share of episodes that may error before a run counts as having measured nothing (declared, not tuned). */
export const MAX_ERRORED_SHARE = 0.2;
/** Why this run measured too little to pass (every episode errored, or more than MAX_ERRORED_SHARE did), or null. */
export function unmeasured(episodes) {
  const errored = episodes.filter((e) => e.error).length;
  if (!episodes.length) return 'the run measured nothing: no episode ran';
  if (errored === episodes.length) return `the run measured nothing: all ${errored} episode(s) errored (first: ${episodes[0].error})`;
  if (errored / episodes.length > MAX_ERRORED_SHARE) return `${errored} of ${episodes.length} episodes errored, over the declared ${MAX_ERRORED_SHARE * 100}% (first: ${episodes.find((e) => e.error).error})`;
  return null;
}

/** result.json, or one rebuilt from the episodes a stopped run left (episodes/<n>/episode.json and run.json). */
export function loadResult(dir) {
  // a,b,…: one arm run in several invocations (one repeat each); its episodes are joined, repeat k from the k-th run
  if (String(dir).includes(',')) {
    const parts = String(dir).split(',').map((p) => loadResult(p));
    if (parts.some((p) => !p)) return null;
    const episodes = parts.flatMap((p, k) => p.episodes.map((e) => ({ ...e, repeat: k + 1 })));
    return { ...parts[0], repeats: parts.length, spentUsd: parts.reduce((s, p) => s + (p.spentUsd ?? 0), 0), stoppedBy: parts.map((p) => p.stoppedBy).filter(Boolean).join('; ') || null, episodes, summary: summarize(episodes.filter((e) => !e.error)) };
  }
  const d = resolve(dir), r = readJson(join(d, 'result.json'));
  if (r) return { ...r, summary: summarize((r.episodes ?? []).filter((e) => !e.error)) };   // totals are always refolded from the episodes
  const meta = readJson(join(d, 'run.json'));
  if (!meta) return null;
  const eps = existsSync(join(d, 'episodes')) ? readdirSync(join(d, 'episodes')).sort().map((e) => readJson(join(d, 'episodes', e, 'episode.json'))).filter(Boolean) : [];
  for (const [i, e] of eps.entries()) e.repeat ??= Number(/-r(\d+)$/.exec(readdirSync(join(d, 'episodes')).sort()[i])?.[1] ?? 1);
  return { ...meta, stoppedBy: 'the run stopped before it wrote result.json; rebuilt from its finished episodes', spentUsd: eps.reduce((s, e) => s + (e.seat.costUsd ?? 0) + (e.kickoff?.costUsd ?? 0), 0), episodes: eps, summary: summarize(eps) };
}

async function main() {
  const { cmd, o } = parseArgs(process.argv.slice(2));
  if (cmd === 'run') {   // a seat's in-flight turn or timers must not hold the lock past the result
    const { result } = await runEval(o), why = unmeasured(result.kind === 'cases' ? result.cases : result.episodes);   // a case battery's records are its cases
    if (why) log(`FAILED: ${why}`);
    process.exit(why ? 1 : 0);
  }
  if (cmd === 'report') {
    const dir = o._[0]; if (!dir) throw new Error('report <out> [--against <out>]');
    const a = loadResult(dir), b = o.against ? loadResult(o.against) : null;
    if (!a) throw new Error(`no result.json in ${dir}`);
    process.stdout.write(renderReport(a, b));
    return;
  }
  process.stderr.write('usage: soul-eval.mjs run|report (see the header)\n'); process.exitCode = 2;
}
if (isMain(import.meta.url) || process.argv[1]?.endsWith('soul-eval.mjs')) main().catch((e) => { log(e.stack ?? e.message); process.exitCode = 1; });
