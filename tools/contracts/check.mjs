#!/usr/bin/env node
// Which product contracts a pull request changes, and whether its description says so (#6600, contract C14).
//
// Reads the table "Files that define each contract" in docs/architecture/contracts.md (only this repository's paths;
// `soul:` paths belong to the client's repository), compares it with the pull request's changed files and prints one
// line per contract touched: its id, its name, its owner lane, and whether the description has a `Contract: C<n>`
// line for it. Exits 1 when a touched contract has no such line, 2 when the table cannot be read.
//
// --advice (the `contract` job in CI) never fails: a missing line is a `::warning::` annotation naming the contract and
// its owner lane, and every line also goes to $GITHUB_STEP_SUMMARY when that is set. A description never blocks.
//
//   node tools/contracts/check.mjs --base <sha> --head <sha> [--body-file <file>] [--json] [--advice]
//   node tools/contracts/check.mjs --files <a,b,...> [--body <text>] [--json] [--advice]
//
// The description comes from --body, --body-file or the PR_BODY environment variable. --json prints the same lines
// as one JSON object for the coordinator's status tool.
import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
export const DOC = 'docs/architecture/contracts.md';

/** Split one Markdown table row into its cells. */
function cells(line) {
  return line.trim().replace(/^\|/, '').replace(/\|$/, '').split('|').map((c) => c.trim());
}

/** The rows of the first table after the heading line that matches `heading`, or null when there is none. */
function tableAfter(lines, heading) {
  const at = lines.findIndex((l) => heading.test(l));
  if (at < 0) return null;
  const rows = [];
  let i = at + 1;
  while (i < lines.length && !lines[i].trim().startsWith('|')) {
    if (/^#{1,6}\s/.test(lines[i])) return null;
    i++;
  }
  for (; i < lines.length && lines[i].trim().startsWith('|'); i++) rows.push(cells(lines[i]));
  // Header and separator rows first.
  return rows.length > 2 ? rows.slice(2) : null;
}

/**
 * The contracts from the doc's text: [{ id, name, owner, paths }], `paths` only this repository's.
 * Throws when the table "Files that define each contract" is missing or empty.
 */
export function parseContracts(text) {
  const lines = text.split('\n');
  const files = tableAfter(lines, /^#{2,6}\s+Files that define each contract\s*$/);
  if (!files) throw new Error(`no table "Files that define each contract" in ${DOC}`);
  const names = new Map();
  for (const row of tableAfter(lines, /^#{2,6}\s+Product contracts between lanes\s*$/) ?? []) {
    const name = /\*\*(.+?)\*\*/.exec(row[1] ?? '');
    if (/^C\d+$/.test(row[0]) && name) names.set(row[0], name[1]);
  }
  const contracts = [];
  for (const [id, owner, list] of files) {
    if (!/^C\d+$/.test(id ?? '')) continue;
    const paths = [...(list ?? '').matchAll(/`([^`]+)`/g)].map((m) => m[1].trim()).filter((p) => !/^soul:/.test(p));
    contracts.push({ id, name: names.get(id) ?? '', owner, paths });
  }
  if (!contracts.length) throw new Error(`the table "Files that define each contract" in ${DOC} has no rows`);
  return contracts;
}

/** The contract ids a description declares: every C<n> on a line that starts `Contract:` or `Contracts:`. */
export function declared(body) {
  const ids = new Set();
  for (const line of String(body ?? '').split('\n')) {
    const m = /^[\s>*_-]*contracts?\s*[*_]*\s*:(.*)$/i.exec(line);
    if (m) for (const id of m[1].matchAll(/\bC(\d+)\b/g)) ids.add(`C${Number(id[1])}`);
  }
  return ids;
}

const covers = (path, file) => (path.endsWith('/') ? file.startsWith(path) : file === path);

/** One finding per contract the changed files touch: { id, name, owner, files, declared }. */
export function check(contracts, changed, body) {
  const said = declared(body);
  const found = [];
  for (const c of contracts) {
    const files = changed.filter((f) => c.paths.some((p) => covers(p, f)));
    if (files.length) found.push({ id: c.id, name: c.name, owner: c.owner, files, declared: said.has(c.id) });
  }
  return found;
}

export function line(f) {
  const files = f.files.length > 3 ? `${f.files.slice(0, 3).join(', ')} and ${f.files.length - 3} more` : f.files.join(', ');
  const said = f.declared ? `has "Contract: ${f.id}"` : `MISSING "Contract: ${f.id}" in the description`;
  return `${f.id} ${f.name} (owner lane: ${f.owner}): ${said}; files: ${files}`;
}

function args(argv) {
  const out = { json: false, advice: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--json') out.json = true;
    else if (a === '--advice') out.advice = true;
    else if (['--base', '--head', '--files', '--body', '--body-file', '--doc'].includes(a)) out[a.slice(2)] = argv[++i];
    else throw new Error(`unknown argument ${a}`);
  }
  return out;
}

function changedFiles(o) {
  if (o.files !== undefined) return o.files.split(',').map((f) => f.trim()).filter(Boolean);
  if (!o.base || !o.head) throw new Error('give --files, or --base and --head');
  const out = execFileSync('git', ['diff', '--name-only', '--no-renames', `${o.base}...${o.head}`], { cwd: ROOT, encoding: 'utf8' });
  return out.split('\n').filter(Boolean);
}

/** In --advice mode: a line for the job's step summary, when GitHub gives one. */
function summary(text) {
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n`);
}

function main() {
  let o;
  try {
    o = args(process.argv.slice(2));
  } catch (e) {
    console.error(e.message);
    return 2;
  }
  let contracts;
  try {
    contracts = parseContracts(readFileSync(o.doc ?? join(ROOT, DOC), 'utf8'));
  } catch (e) {
    if (o.advice) {
      console.log(`::warning::contracts: ${e.message}`);
      summary(`contracts: ${e.message}`);
      return 0;
    }
    console.error(`contracts: ${e.message}`);
    return 2;
  }
  const body = o.body ?? (o['body-file'] ? readFileSync(o['body-file'], 'utf8') : process.env.PR_BODY ?? '');
  const found = check(contracts, changedFiles(o), body);
  const missing = found.filter((f) => !f.declared);
  if (o.json) {
    console.log(JSON.stringify({ ok: missing.length === 0, contracts: found }, null, 2));
  } else if (!found.length) {
    console.log('No contract files changed.');
  } else {
    for (const f of found) console.log(line(f));
    if (missing.length) {
      const owners = [...new Set(missing.map((f) => f.owner))].join(', ');
      console.log(
        `\nAdd a line "Contract: ${missing.map((f) => f.id).join(', ')}" to the description, and update each contract's ` +
          `page and test (${DOC}). Owner lane: ${owners}.`,
      );
    }
  }
  if (o.advice) {
    for (const f of missing) {
      console.log(`::warning::${line(f)}. Add "Contract: ${f.id}" to the description.`);
    }
    summary(found.length ? found.map((f) => `- ${line(f)}`).join('\n') : 'No contract files changed.');
    return 0;
  }
  return missing.length ? 1 : 0;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) process.exitCode = main();
