#!/usr/bin/env node
// #5891: a stand-in `claude` for the native Away proof. It takes the turn the dispatcher gives it exactly as Claude
// would (`-p <prompt> --allowedTools Bash(node "<client>":*)`), confirms each claimed wake through the real client, and
// appends one line per turn to `<home>/../turns.jsonl`. It calls no model and reads nothing else.
import { appendFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';

const argv = process.argv.slice(2), prompt = argv[argv.indexOf('-p') + 1] ?? '';
const allowed = argv[argv.indexOf('--allowedTools') + 1] ?? '';
const script = JSON.parse(/^Bash\(node (".*"):\*\)$/.exec(allowed)?.[1] ?? 'null');
const k = prompt.lastIndexOf('(data): '), claimed = k >= 0 ? JSON.parse(prompt.slice(k + 8)) : [];
const confirms = [];
for (const { soul, wakeIds } of claimed) for (const id of wakeIds) {
  const r = spawnSync(process.execPath, [script, 'away', 'confirm', id, '--soul', soul, '--outcome', 'native proof: seen'], { encoding: 'utf8' });
  confirms.push({ wakeId: id, status: r.status, ok: /"ok":\s*true/.test(r.stdout ?? '') });
}
appendFileSync(join(dirname(process.env.SOULS_HOME), 'turns.jsonl'), JSON.stringify({ at: Date.now(), turnId: process.env.SOULS_AWAY_TURN_ID, claimed, confirms }) + '\n');
process.exit(confirms.every((c) => c.ok) ? 0 : 1);
