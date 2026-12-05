#!/usr/bin/env node
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, isAbsolute, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { mechanics } from './mechanics.mjs';
import { comparison, score } from './judge.mjs';

export const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
export const catalog = JSON.parse(readFileSync(new URL('./scenes.json', import.meta.url), 'utf8'));
export function outputFolder(folder, root = ROOT) {
  const out = resolve(folder), scratch = join(root, '.local');
  const rel = relative(scratch, out);
  if (rel === '' || rel.startsWith('..') || isAbsolute(rel)) throw Error('Output must be a child of the checkout ignored scratch folder.');
  execFileSync('git', ['check-ignore', '-q', out], { cwd: root });
  mkdirSync(out, { recursive: true });
  return out;
}

export function plan() {
  return { schema: 'away-plan/1', productCommit: execFileSync('git', ['rev-parse', 'HEAD'], { cwd: ROOT, encoding: 'utf8' }).trim(),
    sceneCount: catalog.scenes.length, models: catalog.models, comparisons: catalog.comparisons, worlds: catalog.world,
    cells: catalog.scenes.flatMap(s => (s.arms ?? ['default']).flatMap(arm => catalog.models.flatMap(m => Array.from({ length: m.repeats }, (_, i) => ({ scene: s.id, arm, model: m.model, effort: m.effort, repeat: i + 1, durationSeconds: s.durationSeconds, status: 'UNKNOWN', reason: 'Not run.' }))))),
    required: ['quiet machine for the whole run', 'prebuilt matching engine, replica and pages', 'actual named model via harness login', 'isolated owner homes', 'real public stream', 'uncut page film and inspected frames'],
    productionAppointment: { status: 'UNKNOWN', reason: 'Separate explicitly authorized dedicated paired Soul and hours-later filmed appointment required.' },
  };
}

export function baseline(out) {
  const p = plan();
  const rows = p.cells.map(c => score(catalog.scenes.find(s => s.id === c.scene), { director: c.model, arm: c.arm, repeat: c.repeat }));
  writeFileSync(join(out, 'plan.json'), JSON.stringify(p, null, 2) + '\n');
  writeFileSync(join(out, 'baseline.json'), JSON.stringify(rows, null, 2) + '\n');
  writeFileSync(join(out, 'scorecard.md'), comparison(catalog.scenes, rows, []));
  return p;
}

const isMain = resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url);
if (isMain) {
  const args = process.argv.slice(2), option = (name, fallback) => { const i = args.indexOf(`--${name}`); return i < 0 ? fallback : args[i + 1]; };
  const mode = args[0] ?? 'plan';
  if (!['plan', 'parts', 'baseline', 'score'].includes(mode)) throw Error('Use plan | parts | baseline | score. Real-world runs use plumbing.mjs.');
  if (mode === 'plan') console.log(JSON.stringify(plan(), null, 2));
  else {
    const out = outputFolder(option('out', join(ROOT, '.local/away', `${mode}-${Date.now()}`)));
    if (mode === 'parts') {
      const report = mechanics(out); writeFileSync(join(out, 'parts.json'), JSON.stringify(report, null, 2) + '\n');
      console.log(JSON.stringify(report)); process.exitCode = report.rows.some(r => r.status === 'FAIL') ? 1 : 0;
    } else if (mode === 'baseline') {
      const p = baseline(out); console.log(JSON.stringify({ sceneCount: p.sceneCount, cells: p.cells.length, status: 'UNKNOWN', reason: 'Plan only: no measured scene has run.' }));
    } else {
      const input = option('evidence'); if (!input) throw Error('--evidence is required');
      const e = JSON.parse(readFileSync(input, 'utf8')), s = catalog.scenes.find(s => s.id === e.scene);
      if (!s) throw Error('Unknown scene.');
      const row = score(s, e); writeFileSync(join(out, 'score.json'), JSON.stringify(row, null, 2) + '\n'); console.log(JSON.stringify(row));
    }
  }
}
