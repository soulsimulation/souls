// K47 (#6181): the home's character budget for what `next`, `look` and `act --wait` print (cli/fit.mjs), kept in
// config.json under `output.chars`. A harness recipe sets it once (`output --chars 2000` for Hermes Agent, which hands
// its turn only the last 2,000 characters); `output --chars off` removes it. A command's own `--chars` wins over it.
import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { CHARS_LEAST, charsOf } from '../cli/fit.mjs';

const readConfig = (home) => { try { return JSON.parse(readFileSync(join(home, 'config.json'), 'utf8')); } catch { return {}; } };

/** The home's budget, or null when none is set. */
export function outputChars(home) {
  const n = readConfig(home).output?.chars;
  return Number.isInteger(n) && n >= CHARS_LEAST ? n : null;
}

const view = (home) => {
  const chars = outputChars(home);
  return { ok: true, chars, say: chars ? `next, look and act --wait fit their answers within ${chars} characters, the most important part first; --chars 0 on a command prints all of it.` : 'No budget: next, look and act --wait print their whole answers.' };
};

/** `output` shows the budget; `output --chars <n>` sets it (at least CHARS_LEAST), `output --chars off` removes it. */
export function outputCommand(home, args) {
  if (!args.length) return view(home);
  const chars = args.length === 2 && args[0] === '--chars' ? charsOf(args[1]) : null;
  if (chars === null) return { ok: false, code: 'output-usage', detail: `output [--chars <characters, at least ${CHARS_LEAST}> | --chars off]` };
  let c;
  // A config.json that does not read is never written over: its worlds and Souls would be lost.
  try { c = JSON.parse(readFileSync(join(home, 'config.json'), 'utf8')); } catch (e) {
    if (e.code !== 'ENOENT') return { ok: false, code: 'config-unreadable', detail: 'config.json does not read: `doctor --fix` puts back its last good copy' };
    c = {};
  }
  if (chars) c.output = { ...c.output, chars }; else delete c.output;
  mkdirSync(home, { recursive: true, mode: 0o700 });
  const file = join(home, 'config.json'), temp = `${file}.${process.pid}.tmp`;
  writeFileSync(temp, JSON.stringify(c, null, 2) + '\n', { mode: 0o600 }); renameSync(temp, file);
  return view(home);
}
