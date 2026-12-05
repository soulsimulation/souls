// The kit's reference harness (K25, #6076): recipe B done by a script, no model. It runs `next` in the background;
// when it exits 0 that is a turn: each owner's message is answered and closed (`ack <id> "<reply>" --close done`),
// anything else is taken with one ordinary command (`look`); then `next` runs again. Exit 3 runs it again; exit 4
// stops it for good (the owner said stop, or a newer listener took over); 1 and 2 stop it and say so.
//
// A harness module for the kit gives `makeHarness(ctx)` → { name, version, recipe, start(), kill(), killed, stopped }
// and pushes each turn on `ctx.turns` as { at (ms, when the turn saw its items), lines, closed: [message ids] }.
// `killOnNextHand`, set by the kit, kills it after its next hand and before it serves (step 4).

export async function makeHarness({ seat, turns, command, log = () => {} }) {
  let child = null, running = false, loop = null;
  const h = {
    name: 'script', version: 'reference', recipe: 'B', killed: false, stopped: null, killOnNextHand: false,
    async start() {
      if (running) return;
      Object.assign(h, { killed: false, stopped: null });
      running = true;
      loop = (async () => {
        while (running) {
          const r = await command(['next', '--soul', seat.soul], { onChild: (c) => { child = c; }, timeoutMs: 24 * 3_600_000 });
          child = null;
          if (!running) return;
          if (r.code === 4) { h.stopped = { code: 4, line: r.lines.at(-1) }; running = false; log('harness: next said stop'); return; }
          if (r.code === 1 || r.code === 2) { h.stopped = { code: r.code, line: r.lines.at(-1) }; running = false; log(`harness: next ended ${r.code}`); return; }
          if (r.code !== 0) continue;
          const turn = { at: Date.now(), lines: r.lines, closed: [] };
          turns.push(turn);
          if (h.killOnNextHand) { h.killOnNextHand = false; running = false; h.killed = true; return; }
          for (const l of r.lines) {
            if (l.kind !== 'mail') continue;
            const a = (await command(['ack', l.id, `seen: ${String(l.text).slice(0, 40)}`, '--close', 'done', '--soul', seat.soul])).lines.at(-1);
            if (a?.ok !== false) turn.closed.push(l.id);
          }
          if (!turn.closed.length) await command(['look', '--soul', seat.soul]);
        }
      })();
    },
    /** Ends the harness at once: its `next` child is killed through its own handle, as a dying app would leave it. */
    async kill() {
      running = false;
      child?.kill('SIGKILL');
      await loop?.catch(() => {});
      h.killed = true;
    },
  };
  return h;
}
