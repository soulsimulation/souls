#!/usr/bin/env node
// The runbook's command check (Engine v2 O13, #2829). Index commands use repository scripts and take at most a world
// name. Detail pages can also name installed scripts or built programs and explain their inputs. The checker reads
// their sources but never executes a command from the runbook.
//   node v2/tools/ops/runbook-check.mjs [v2/docs/runbook]
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from '../../../tools/lib/is-main.mjs';

const ROOT = fileURLToPath(new URL('../../../', import.meta.url));
const OPS = 'v2/tools/ops/';
const INSTALLED_OPS = '/usr/local/lib/souls/ops/';
const INSTALLED_WATCH = '/usr/local/lib/souls/watch/watch/';   // install.sh watch
const PROGRAM_SOURCES = new Map([
  ['/usr/local/lib/souls/supervisor', 'v2/crates/supervisor/src/main.rs'],
  ['v2/target/release/ops', 'v2/tools/ops/src/main.rs'],
]);
const HOST = /\b(?:\d{1,3}\.){3}\d{1,3}\b|\b[a-z0-9-]+\.(?:com|net|org|io|dev|game|local|lan)\b|\bssh\b/i;

function commands(text) {
  const cmds = [];
  for (const [, lang, body] of text.matchAll(/```([a-z]*)\n([\s\S]*?)```/g)) {
    if (lang === 'caddyfile') continue;
    for (const l of body.replace(/\\\n\s*/g, ' ').split('\n')) if (l.trim() && !l.trim().startsWith('#')) cmds.push(l.replace(/\s+#.*$/, '').trim());
  }
  for (const row of text.split('\n').filter((l) => /^\| \d/.test(l))) {
    for (const [, c] of (row.split('|')[4] ?? '').matchAll(/`([^`]+)`/g)) if (/\s/.test(c)) cmds.push(c);
  }
  return cmds;
}

export function problems(c, { index = false, page = '' } = {}) {
  const why = [];
  const [program, subcommand] = c.replace(/^(?:[A-Z_]+=\S+\s+)+/, '').replace(/^(?:bash|node)\s+/, '').split(/\s+/);
  const script = index ? program : program.replace(INSTALLED_OPS, OPS).replace(INSTALLED_WATCH, `${OPS}watch/`);
  if (script.startsWith(OPS) && /\.(?:sh|mjs)$/.test(script) && !script.split('/').includes('..')) {
    if (!existsSync(join(ROOT, script))) why.push(`missing script ${script}`);
  } else if (!index && PROGRAM_SOURCES.has(program)) {
    const source = readFileSync(join(ROOT, PROGRAM_SOURCES.get(program)), 'utf8');
    if (!subcommand || !source.includes(`Some("${subcommand}")`)) why.push(`unknown subcommand ${subcommand ?? '(missing)'}`);
  } else {
    why.push(index ? 'not a v2/tools/ops script' : 'unknown operations command');
  }
  const fills = [...c.matchAll(/<([^>]+)>|\$\{?([A-Z_]+)/g)]
    .filter((m) => m[1] !== 'world' && (index || !m[1] || !page.includes('`' + m[0] + '`')))
    .map((m) => m[1] ?? `$${m[2]}`);
  if (fills.length) why.push(`fill in ${fills.join(', ')}`);
  if (HOST.test(c)) why.push('host name');
  return why;
}

if (isMain(import.meta.url)) {
  const dir = process.argv[2] ?? join(ROOT, 'v2/docs/runbook');
  const index = readFileSync(join(dir, 'README.md'), 'utf8');
  const background = new Set([...(index.split(/^## Background.*$/m)[1] ?? '').split(/^## /m)[0].matchAll(/\]\(([^)#]+)\)/g)].map((m) => m[1]));
  let bad = 0;
  let all = 0;
  for (const page of readdirSync(dir).filter((f) => f.endsWith('.md') && !background.has(f)).sort()) {
    const content = readFileSync(join(dir, page), 'utf8');
    for (const c of commands(content)) {
      all++;
      const why = problems(c, { index: page === 'README.md', page: content });
      if (why.length) {
        bad++;
        console.log(`${page}: ${c.slice(0, 100)}\n    ${why.join('; ')}`);
      }
    }
  }
  console.log(`${all - bad} of ${all} commands pass; ${bad} fail (background, not checked: ${[...background].join(', ')})`);
  process.exitCode = bad ? 1 : 0;
}
