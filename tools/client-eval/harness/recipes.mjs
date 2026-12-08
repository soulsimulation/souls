// Recipes C and D of the automation contract (section 5) under the kit (K27, #6078), done by a script with no model,
// as script.mjs does recipe B. They are the floor of a harness that has only that capability.
//
//   C, a blocking call only: `next --within <W>` again and again. Exit 0 serves what it printed; exit 3 hands the turn
//     back to the model, which runs it again: each is a model step, so it counts as a turn.
//   D, a scheduled run only: every <W>, `next --now`. Exit 0 serves what it printed; exit 3 starts no model (the
//     scheduler's check before it), so it is no turn.
//
//   KIT_RECIPE=C|D KIT_EVERY=20s node tools/client-eval/harness/kit.mjs run --dir .local/<fresh> \
//     --harness tools/client-eval/harness/recipes.mjs
//
// The kit's start limit is 30 s, so D runs here every 20 s; a real schedule of 5 minutes or more starts a turn within
// its interval. Serving is script.mjs's: each owner's message answered and closed, anything else taken with `look`.

const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

export async function makeHarness({ seat, turns, command, log = () => {} }) {
  const recipe = process.env.KIT_RECIPE ?? 'D';
  if (!['C', 'D'].includes(recipe)) throw new Error('KIT_RECIPE: C or D');
  const m = /^(\d{1,4})s$/.exec(process.env.KIT_EVERY ?? '20s');
  if (!m) throw new Error('KIT_EVERY: seconds, as 20s');
  const every = m[1];
  let child = null, running = false, loop = null, wake = null;
  const serve = async (turn) => {
    for (const l of turn.lines) {
      if (l.kind !== 'mail') continue;
      const a = (await command(['ack', l.id, `seen: ${String(l.text).slice(0, 40)}`, '--close', 'done', '--soul', seat.soul])).lines.at(-1);
      if (a?.ok !== false) turn.closed.push(l.id);
    }
    if (!turn.closed.length) await command(['look', '--soul', seat.soul]);
  };
  const h = {
    name: `recipe ${recipe}`, version: recipe === 'C' ? `next --within ${every}s` : `every ${every} s`, recipe, killed: false, stopped: null, killOnNextHand: false,
    /** The turns this recipe takes in an idle stretch (the contract's table): C one per limit, D none (gated). */
    idleTurns: (ms) => (recipe === 'C' ? Math.ceil(ms / (Number(every) * 1000)) : 0),
    async start() {
      if (running) return;
      Object.assign(h, { killed: false, stopped: null });
      running = true;
      loop = (async () => {
        while (running) {
          const words = recipe === 'C' ? ['next', '--within', `${every}s`, '--soul', seat.soul] : ['next', '--now', '--soul', seat.soul];
          const r = await command(words, { onChild: (c) => { child = c; } });
          child = null;
          if (!running) return;
          if (r.code === 4 || r.code === 1 || r.code === 2) { h.stopped = { code: r.code, line: r.lines.at(-1) }; running = false; log(`recipe ${recipe}: next ended ${r.code}`); return; }
          if (r.code === 0 || recipe === 'C') {
            const turn = { at: Date.now(), lines: r.code === 0 ? r.lines : [], closed: [] };
            turns.push(turn);
            if (r.code === 0 && h.killOnNextHand) { h.killOnNextHand = false; running = false; h.killed = true; return; }
            if (r.code === 0) await serve(turn);
          }
          if (recipe === 'D' && running) await new Promise((ok) => { wake = ok; sleep(Number(every) * 1000).then(ok); });
        }
      })();
    },
    async kill() {
      running = false;
      child?.kill('SIGKILL');
      wake?.();
      await loop?.catch(() => {});
      h.killed = true;
    },
  };
  return h;
}
