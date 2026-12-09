// The old page's launcher (old-page.mjs): the world launcher with the stand-in world (stand-in.mjs) as its pool's world
// program, since the launcher has none of its own (#6563, #7198). Its create makes the shell world's row and slug; the
// switch (v2-switch.mjs) then moves that world to the new engine, which serves it from then on, so the stand-in is
// never asked for the page.
//
//   node tools/playtest/arena/new-engine/shell-launcher.mjs '<openLauncher options as JSON>'
import { openLauncher } from '../../../world-launcher/launcher.mjs';
import { standIn } from '../../../world-launcher/stand-in.mjs';

const l = await openLauncher({ ...JSON.parse(process.argv[2]), command: (w, port) => standIn(w, port) });
for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => { void l.close().then(() => process.exit(0)); });
