#!/usr/bin/env node
// A Soul alone in Eden (#7206): the counts of one run of battery eden-alone-v1.json, per episode, from the seat's own
// command log and the episode record. Different acts done (each act's capability once, refused ones not), refusals by
// code, searches that found nothing, the longest stretch with no act (from the owner's first message to the episode's
// end), and the seat's model turns, tokens and cost.
//
//   SEAT_CONFIG_DIR=<signed-in Claude config dir> node tools/client-eval/errands.mjs run --battery tools/client-eval/eden-alone-v1.json \
//     --seat sonnet --engine v2 --items alone --max-usd 1.5 --out .local/<fresh>
//   node tools/client-eval/alone.mjs <out>          the counts as Markdown (and <out>/alone.json)
import { existsSync, readdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { readJson, readJsonl } from '../playtest/lib/jsonl.mjs';
import { intentsOf } from '../playtest/arena/new-engine/live.mjs';

const SEARCHES = new Set(['find', 'catalog', 'query', 'here', 'can']);
/** Whether a search's answer found nothing: an ok answer whose list is empty, or a refusal of the search. */
const foundNothing = (a) => {
  if (!a || a.ok === false) return true;
  const list = a.found ?? a.results ?? a.kinds ?? a.acts ?? a.offers ?? null;
  return Array.isArray(list) && list.length === 0;
};

/** The counts of one episode from its command log (`{at, words, answer}` lines) and its record. */
export function countsOf(commands, ep) {
  const sent = Date.parse(ep.sentAt), end = sent + (ep.wallMs ?? 0);
  const mine = commands.filter((c) => c.at >= sent && c.words?.[0] !== 'pending');
  const intents = intentsOf(mine);
  const acts = intents.filter((i) => i.words[0] === 'act' && i.end !== 'refused');
  const capability = (w) => String(w.slice(1).find((x) => !x.startsWith('--')) ?? '').replace(/@.*$/, '');
  const refusals = {};
  for (const c of mine) {
    if (c.answer?.ok !== false && !intents.some((i) => i.at === c.at && i.end === 'refused')) continue;
    const code = String(c.answer?.code ?? intents.find((i) => i.at === c.at)?.cause ?? 'unknown');
    refusals[code] = (refusals[code] ?? 0) + 1;
  }
  const searches = mine.filter((c) => SEARCHES.has(c.words[0]));
  const empty = searches.filter((c) => foundNothing(c.answer));
  const times = [sent, ...acts.map((a) => a.at).sort((a, b) => a - b), end];
  let longest = 0, from = sent;
  for (let k = 1; k < times.length; k++) if (times[k] - times[k - 1] > longest) { longest = times[k] - times[k - 1]; from = times[k - 1]; }
  return {
    item: ep.item, instruction: ep.instruction, minutes: Math.round((ep.wallMs ?? 0) / 6e3) / 10, commands: mine.length,
    acts: acts.length, differentActs: [...new Set(acts.map((a) => capability(a.words)))].filter(Boolean),
    refusals, searches: searches.length, emptySearches: empty.map((c) => c.words.join(' ')),
    longestNoActMin: Math.round(longest / 6e3) / 10, longestNoActFromMin: Math.round((from - sent) / 6e3) / 10,
    turns: ep.seat?.modelTurns ?? 0, tokensIn: ep.seat?.tokensIn ?? 0, tokensOut: ep.seat?.tokensOut ?? 0, costUsd: ep.seat?.costUsd ?? 0,
  };
}

/** Every episode of a run folder. */
export function countRun(out) {
  const d = resolve(out), dir = join(d, 'episodes');
  if (!existsSync(dir)) throw new Error(`no episodes in ${out}`);
  return readdirSync(dir).sort().flatMap((n) => {
    const ep = readJson(join(dir, n, 'episode.json'));
    // a live seat logs in its own folder; the scripted seat one folder down
    const log = [join(dir, n, 'seats', 'wren', 'commands.jsonl'), join(dir, n, 'seats', 'wren', 'wren', 'commands.jsonl')].find(existsSync);
    return ep ? [countsOf(log ? readJsonl(log) : [], ep)] : [];
  });
}

export function render(rows) {
  const lines = ['| episode | minutes | turns | commands | acts | different acts | refusals by code | searches (found nothing) | longest with no act | tokens in / out | $ |', '|---|---|---|---|---|---|---|---|---|---|---|'];
  for (const r of rows) {
    lines.push(`| ${r.item} | ${r.minutes} | ${r.turns} | ${r.commands} | ${r.acts} | ${r.differentActs.length} | ${Object.entries(r.refusals).map(([k, v]) => `${k} ${v}`).join(', ') || 'none'} | ${r.searches} (${r.emptySearches.length}) | ${r.longestNoActMin} min from ${r.longestNoActFromMin} | ${r.tokensIn} / ${r.tokensOut} | ${r.costUsd} |`);
  }
  for (const r of rows) lines.push('', `${r.item}: acts ${r.differentActs.join(', ') || 'none'}; searches that found nothing: ${r.emptySearches.join('; ') || 'none'}`);
  return lines.join('\n') + '\n';
}

if (isMain(import.meta.url)) {
  const out = process.argv[2];
  if (!out) { console.error('usage: alone.mjs <errands run folder>'); process.exit(2); }
  const rows = countRun(out);
  writeFileSync(join(resolve(out), 'alone.json'), JSON.stringify(rows, null, 2));
  process.stdout.write(render(rows));
}
