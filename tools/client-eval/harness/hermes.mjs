// Hermes Agent under the kit (K27, #6078): recipe B through Hermes's own wake path, with no model. Hermes runs `next`
// as a background command with notify_on_complete; its idle loop drains the completion and starts a turn with the
// command's output (hermes-bridge.py, run by the Python of an installed Hermes: HERMES_PYTHON). The turn is the kit's
// scripted agent, as in script.mjs: each owner's message answered and closed, anything else taken with `look`; then
// `next` is started again. Every completion counts as a turn, as Hermes would wake its model for it.
//
//   HERMES_PYTHON=<hermes venv>/bin/python node tools/client-eval/harness/kit.mjs run --dir .local/<fresh> \
//     --harness tools/client-eval/harness/hermes.mjs
import { execFileSync, spawn } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const BRIDGE = join(dirname(fileURLToPath(import.meta.url)), 'hermes-bridge.py');

export async function makeHarness({ seat, turns, command, log = () => {} }) {
  const python = process.env.HERMES_PYTHON;
  if (!python) throw new Error('HERMES_PYTHON: the python of an installed Hermes Agent');
  const hermesHome = join(seat.folder, '.hermes-kit');
  mkdirSync(hermesHome, { recursive: true });
  // Hermes runs a background command in an interactive login shell (`$SHELL -lic`): HOME is its own folder here, so no
  // profile of the machine's runs.
  const env = { PATH: process.env.PATH, HOME: hermesHome, HERMES_HOME: hermesHome };
  const version = execFileSync(python, ['-c', 'import importlib.metadata as m; print(m.version("hermes-agent"))'], { env, encoding: 'utf8' }).trim();
  const spec = JSON.stringify({ command: `'${process.execPath}' '${seat.cliPath}' next --soul ${seat.soul}`, cwd: seat.folder, env: { ...seat.env, HOME: hermesHome } });
  let bridge = null, closed = null;
  const h = {
    name: 'Hermes Agent', version, recipe: 'B', killed: false, stopped: null, killOnNextHand: false,
    async start() {
      if (bridge) return;
      Object.assign(h, { killed: false, stopped: null });
      const child = spawn(python, [BRIDGE, spec], { cwd: seat.folder, env, stdio: ['pipe', 'pipe', 'inherit'] });
      bridge = child;
      closed = new Promise((ok) => child.on('close', ok));
      const end = () => { if (bridge === child) { child.stdin.end(); bridge = null; } };
      // One completion at a time: Hermes's idle loop takes one input, runs its turn, then reads the next.
      let chain = Promise.resolve();
      createInterface({ input: child.stdout }).on('line', (raw) => { chain = chain.then(async () => {
        let ev;
        try { ev = JSON.parse(raw); } catch { return; }
        if (ev.exit_code === undefined || bridge !== child) return;
        const lines = String(ev.output).split('\n').filter((l) => l.startsWith('{')).flatMap((l) => { try { return [JSON.parse(l)]; } catch { return []; } });
        const turn = { at: Date.now(), lines, closed: [] };
        turns.push(turn);
        if (ev.exit_code === 4 || ev.exit_code === 1 || ev.exit_code === 2) { h.stopped = { code: ev.exit_code, line: lines.at(-1) }; log(`hermes: next ended ${ev.exit_code}`); end(); return; }
        if (h.killOnNextHand) { h.killOnNextHand = false; await h.kill(); return; }
        for (const l of lines) {
          if (l.kind !== 'mail') continue;
          const a = (await command(['ack', l.id, `seen: ${String(l.text).slice(0, 40)}`, '--close', 'done', '--soul', seat.soul])).lines.at(-1);
          if (a?.ok !== false) turn.closed.push(l.id);
        }
        if (!turn.closed.length) await command(['look', '--soul', seat.soul]);
        if (bridge === child) child.stdin.write('go\n');
      }); });
    },
    /** Ends Hermes as its own exit does: SIGTERM, and the bridge's handler runs Hermes's kill_all on `next`. */
    async kill() {
      const child = bridge;
      bridge = null;
      if (child) { child.kill('SIGTERM'); await closed; }
      h.killed = true;
    },
  };
  return h;
}
