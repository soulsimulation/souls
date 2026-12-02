// Test farm filming for #5780 (job branch only, never merged): stage hamlet-reshoot with its world kept, check the take
// was drawn on the GPU, re-shoot the same 20 s three ways through reshoot.mjs's command, then stop the world.
//   node tools/launch-video/farm-5780-film.mjs <out> <bodies catalogue>
import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { stage } from './scene.mjs';

const [out, bodies] = process.argv.slice(2);
const scene = JSON.parse(readFileSync(new URL('./scenes/hamlet-reshoot.json', import.meta.url), 'utf8'));
const r = await stage(scene, { out, keep: true, bodies });
let code = 0;
try {
  console.log(JSON.stringify({ take: r.clip, fps: r.sidecar.pacing?.fps, gpu: r.sidecar.gpu, move: r.run.take.move,
    commands: r.run.commands.map((c) => ({ soul: c.soul, at: c.at, words: c.words.join(' '), error: c.error ?? null, answer: c.answer?.ok ?? c.answer?.code ?? c.answer?.reason ?? null })) }));
  if (!/NVIDIA|A5000/i.test(r.sidecar.gpu ?? '')) { console.log(`not on the GPU: ${r.sidecar.gpu}; no re-shoots`); code = 3; }
  else for (const a of [
    ['--aspect', '16:9', '--camera', 'track', '--subject', 'ada', '--lens', '50'],
    ['--aspect', '9:16', '--camera', 'orbit', '--subject', 'ada', '--lens', '35'],
    ['--aspect', '1:1', '--camera', 'plan', '--subject', 'bo', '--speed', '2'],
  ]) {
    const p = spawn(process.execPath, ['tools/launch-video/reshoot.mjs', '--recording', scene.name, '--root', out, '--from', '2', '--to', '22', ...a], { stdio: ['ignore', 'pipe', 'inherit'] });
    let text = ''; p.stdout.on('data', (d) => { text += d; });
    const exit = await new Promise((ok) => p.on('close', ok));
    console.log(`reshoot ${a.join(' ')} -> exit ${exit} ${text.trim()}`);
  }
} finally { await r.world.stop(); }
process.exit(code);
