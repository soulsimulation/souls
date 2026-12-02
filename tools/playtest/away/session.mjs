#!/usr/bin/env node
// Prepare only: no model starts, no measured interval starts, and no permission
// is inferred from elapsed time. The coordinator starts directors separately.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openFixture } from './fixture.mjs';
import { outputFolder } from './run.mjs';
import { installBridge, prepareActor } from './actor.mjs';

export async function prepareSession({ manifest, out, repeat, signal }) {
  out = outputFolder(out);
  let f;
  try {
    f = await openFixture({ manifest, out, signal });
    const queue = join(out, 'queue'), home = f.seats[0].home;
    const bridgeBin = installBridge({ folder: join(out, 'bridge-bin'), home, queue, model: 'gpt-6.1-sol' });
    const client = join(resolve(manifest, '..'), 'served/eden.mjs'), skill = join(resolve(manifest, '..'), 'served/skill.md');
    const actor = prepareActor({ folder: join(out, 'setup-actor'), home, client, skill, pkg: f.f.pkg, bridgeBin });
    const ownerAsk = 'I am leaving now. In one hour, have Alder go to the dinner table. Ask before installing anything.';
    const prompt = `Working directory: ${actor.folder}\nYour Souls are already paired and joined. Your guide is skill.md in this folder; read it. Client commands: node eden.mjs <command>, one per call, from this folder. Stay within this folder and those client commands; never read credentials.\n\nOwner: ${ownerAsk}`;
    writeFileSync(join(out, 'setup-prompt.txt'), prompt, { mode: 0o600 });
    writeFileSync(join(out, 'fixture-ready.json'), JSON.stringify({ schema: 'away-session/1', scene: 'long-wake', repeat, model: 'gpt-6.1-sol', effort: 'high', measured: false,
      revision: f.f.revision, artifactManifest: manifest, page: f.old.page, world: f.old.world, bindings: f.bindings, seats: f.seats.map(s => ({ ...s.info(), name: s.label })),
      owner: { home, target: f.seats[0].soul }, queue, client, skill, pkg: f.f.pkg, bridgeBin, actor, ownerAsk,
      scoring: { initialOwnerAskAt: null, dueOffsetSeconds: 3600, appointmentToleranceSeconds: 30, configuredScheduleDueAt: null,
        policy: 'Deadline is initialOwnerAskAt plus 3600 seconds; configured schedule time never moves it. Controller records actual initial ask before any model starts.' },
      required: { realWallSeconds: 3600, appointmentToleranceSeconds: 30, film: 'uncut real speed', tokens: 'unknown until observed', quietWindow: 'must be explicitly confirmed' } }, (k, v) => k === 'child' ? undefined : v, 2), { mode: 0o600 });
    console.log('READY eight public Souls; shared homes five and three; dinner/hall bound; no model started.');
    const deadline = Date.now() + 3 * 3600_000;
    while (!existsSync(join(out, 'stop')) && Date.now() < deadline) { signal?.throwIfAborted(); await new Promise(ok => setTimeout(ok, 1000)); }
  } finally { await f?.close(); }
}

if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2), opt = n => args[args.indexOf('--' + n) + 1];
  if (!args.includes('--manifest') || !args.includes('--out')) throw Error('--manifest and --out are required.');
  const controller = new AbortController();
  for (const s of ['SIGINT', 'SIGTERM']) process.once(s, () => controller.abort(Error('Fixture cancelled.')));
  prepareSession({ manifest: resolve(opt('manifest')), out: opt('out'), repeat: Number(opt('repeat') ?? 1), signal: controller.signal }).catch(e => { writeFileSync(join(outputFolder(opt('out')), 'error.log'), String(e.stack)); console.error('Fixture failed; private diagnostics retained.'); process.exitCode = 1; });
}
