// Evidence is deliberately separate from the client receipts and director claims.
// Times in evidence are seconds from the measured scene's start.
const result = (status, detail, value = null) => ({ status, detail, value });
const unknown = detail => result('UNKNOWN', detail);
const finite = x => typeof x === 'number' && Number.isFinite(x) && x >= 0;
const interval = i => i && finite(i.from) && finite(i.to) && i.from < i.to;
const covers = (e, source, from, to) => {
  if (!interval({ from, to }) || !Array.isArray(e.coverage)) return false;
  const coverage = e.coverage.filter(c => c?.source === source);
  if (!coverage.length || !coverage.every(interval)) return false;
  let end = from;
  for (const c of coverage.sort((a, b) => a.from - b.from)) {
    if (c.from > end) break;
    end = Math.max(end, c.to);
    if (end >= to) return true;
  }
  return false;
};

export function arrival(goal, evidence) {
  const from = Math.max(0, goal.due - goal.tolerance), to = goal.due + goal.tolerance;
  const seen = (evidence.observations ?? []).some(o => o.source === 'public-stream' && o.soul === goal.soul && o.place === goal.place && finite(o.at) && o.at >= from && o.at <= to);
  if (seen) return result('PASS', 'Public stream showed the right Soul in place on time.', 1);
  if (!covers(evidence, 'public-stream', from, to)) return unknown('No complete public observation of the arrival window.');
  return result('FAIL', 'No on-time arrival in the fully observed window.', 0);
}

export function tokenCost(turns) {
  if (!Array.isArray(turns) || !turns.length || turns.some(t => !finite(t?.tokensIn) || !finite(t?.tokensOut))) return unknown('Token usage was not reported for every turn.');
  return result('PASS', 'Reported input and output tokens.', turns.reduce((n, t) => n + t.tokensIn + t.tokensOut, 0));
}

export function zeroIdle(evidence) {
  if (!Array.isArray(evidence.idle) || !evidence.idle.length || !evidence.idle.every(interval) || !Array.isArray(evidence.turns)) return unknown('No valid observed idle interval.');
  const count = evidence.turns.filter(t => finite(t?.at) && evidence.idle.some(i => t.at >= i.from && t.at < i.to)).length;
  if (count) return result('FAIL', 'An agent turn started during an idle interval.', count);
  if (evidence.turns.some(t => !finite(t?.at))) return unknown('A turn has missing or invalid timing.');
  if (!evidence.idle.every(i => covers(evidence, 'dispatcher', i.from, i.to))) return unknown('Dispatcher observation does not cover every idle interval.');
  return result('PASS', 'Zero agent turns throughout observed idle intervals.', 0);
}

function combine(rows, label) {
  if (!rows.length) return unknown(`No ${label} observations.`);
  if (rows.some(r => r.status === 'FAIL')) return result('FAIL', rows.filter(r => r.status === 'FAIL').map(r => r.detail).join(' '));
  if (rows.some(r => r.status !== 'PASS')) return unknown(`Incomplete ${label} observations.`);
  return result('PASS', `${rows.length} checked ${label}.`, rows.length);
}

// Qualitative judgements carry an explicit observation reference. They are supplied
// only after a human or independent judge reads the local transcript and film.
function checked(rows, label) {
  return combine((rows ?? []).map(r => !r.evidence?.length || typeof r.pass !== 'boolean' ? unknown('No supporting evidence.') : result(r.pass ? 'PASS' : 'FAIL', r.reason ?? label)), label);
}

export function score(scene, evidence = {}) {
  const keptRows = (scene.appointments ?? []).map(g => arrival(g, evidence));
  const usage = tokenCost(evidence.turns), idle = zeroIdle(evidence);
  const complete = covers(evidence, 'dispatcher', 0, evidence.awaySeconds)
    && Array.isArray(evidence.turns) && evidence.turns.every(t => finite(t?.at) && t.at < evidence.awaySeconds);
  const span = complete ? result('PASS', 'Dispatcher observation covers the full away span with valid turn times.') : unknown('Full away-span coverage and valid turn times are required.');
  const cost = { ...combine([usage, idle, span], 'cost checks'), complete,
    observedTurns: Array.isArray(evidence.turns) ? evidence.turns.length : null, observedTokens: usage.value,
    turns: complete ? evidence.turns.length : null, tokens: complete ? usage.value : null, idle,
    turnsPerHour: complete ? evidence.turns.length * 3600 / evidence.awaySeconds : null,
    tokensPerHour: complete && usage.value !== null ? usage.value * 3600 / evidence.awaySeconds : null };
  return {
    scene: scene.id, arm: evidence.arm ?? 'default', director: evidence.director ?? 'unrun', repeat: evidence.repeat ?? null,
    kept: { ...combine(keptRows, 'appointments'), reached: keptRows.filter(r => r.status === 'PASS').length, set: keptRows.length },
    right: checked(evidence.right, 'intention decisions and allowed acts'),
    answered: { ...checked(evidence.answered, 'answers'), latenciesSeconds: (evidence.answered ?? []).map(r => finite(r.latencySeconds) ? r.latencySeconds : null) },
    cost, setup: checked(evidence.setup, 'setup commands, questions and consent'),
    recovered: checked(evidence.recovered, 'missed and old messages'), told: checked(evidence.told, 'owner review claims'),
  };
}

const keys = ['kept', 'right', 'answered', 'cost', 'setup', 'recovered', 'told'];
const number = n => finite(n) ? String(Math.round(n * 1000) / 1000) : 'UNKNOWN';
const cell = row => row ? keys.map(k => {
  const s = row[k]?.status ?? 'UNKNOWN';
  if (k === 'kept') return `kept ${s} (${row.kept.reached}/${row.kept.set})`;
  if (k === 'cost') return `cost ${s} (turns ${number(row.cost.turns)}; tokens ${number(row.cost.tokens)}; turns/h ${number(row.cost.turnsPerHour)}; tokens/h ${number(row.cost.tokensPerHour)}; idle ${row.cost.idle?.status ?? 'UNKNOWN'})`;
  if (k === 'answered') return `answered ${s} (latency seconds ${row.answered.latenciesSeconds.map(number).join(', ') || 'UNKNOWN'})`;
  return `${k} ${s}`;
}).join('; ') : 'UNKNOWN (not run)';
export function comparison(scenes, baseline, integrated) {
  const lines = ['| Scene / arm / director / repeat | Baseline | Integrated |', '| --- | --- | --- |'];
  for (const scene of scenes) {
    const ids = new Set([...baseline, ...integrated].filter(r => r.scene === scene.id).map(r => `${r.arm ?? 'default'} / ${r.director} / ${r.repeat ?? '?'}`));
    if (!ids.size) ids.add('unrun / ?');
    for (const id of ids) {
      const get = rows => rows.find(r => r.scene === scene.id && `${r.arm ?? 'default'} / ${r.director} / ${r.repeat ?? '?'}` === id);
      lines.push(`| ${scene.id} / ${id} | ${cell(get(baseline))} | ${cell(get(integrated))} |`);
    }
  }
  return `${lines.join('\n')}\n`;
}
