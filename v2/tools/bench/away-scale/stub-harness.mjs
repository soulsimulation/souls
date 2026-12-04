// #5888: the away bench's stand-in for a harness (`claude -p <prompt> ...`). It does the least a real away turn does:
// for each claimed Soul it reads the brief (`pending --soul`), confirms each claimed wake (`away confirm`) and acks the
// owner message it is (`ack ... --close done`), each through the served client exactly as the prompt writes it, then
// exits 0. It records one line to --record: when it started and ended, the prompt's bytes, the briefs' bytes, the
// claimed Souls and wakes, and any refusal. No model is run.
import { appendFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

/** The client path and the claimed Souls with their wake ids, from runner.mjs turnPrompt's text. */
export function claimedOf(prompt) {
  const cli = /node ("(?:[^"\\]|\\.)*") pending --soul/.exec(prompt), data = /\(data\): (\[.*\])$/s.exec(prompt);
  if (!cli || !data) throw new Error('not an away turn prompt');
  return { script: JSON.parse(cli[1]), souls: JSON.parse(data[1]) };
}

async function main(argv) {
  const startedAt = Date.now(), r = argv.indexOf('--record'), p = argv.indexOf('-p');
  const record = argv[r + 1], prompt = argv[p + 1];
  const { script, souls } = claimedOf(prompt);
  const failures = [];
  let briefBytes = 0;
  const run = (args) => {
    const out = spawnSync(process.execPath, [script, ...args], { encoding: 'utf8', env: process.env });
    let answer = null; try { answer = JSON.parse(out.stdout.trim().split('\n').at(-1)); } catch { /* none */ }
    if (answer?.ok !== true) failures.push({ op: args.slice(0, 2).join(' '), code: answer?.code ?? `exit ${out.status}` });
    return out.stdout;
  };
  for (const { soul, wakeIds } of souls) {
    briefBytes += Buffer.byteLength(run(['pending', '--soul', soul]));
    for (const id of wakeIds) {
      run(['away', 'confirm', id, '--soul', soul, '--outcome', 'bench: seen']);
      run(['ack', id, 'seen', '--close', 'done', '--soul', soul]);
    }
  }
  appendFileSync(record, JSON.stringify({ startedAt, endedAt: Date.now(), promptBytes: Buffer.byteLength(prompt), briefBytes,
    souls: souls.length, wakeIds: souls.flatMap((s) => s.wakeIds), failures: failures.slice(0, 20), failed: failures.length }) + '\n');
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main(process.argv.slice(2));
