// A runner for world-interrupt.test.mjs: a served run and a world from startWorld, stopped in the runner's `finally`.
// The world is a stand-in run.sh (a fake checkout's `v2/tools/dev/run.sh`) whose one program's command line names
// `<dir>`, so the test can see what is left.
//   node world-interrupt.fixture.mjs <dir>
import { chmodSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { servedRun } from '../../lib/served-run.mjs';
import { startWorld, stopWorld } from './world.mjs';

const [dir] = process.argv.slice(2), checkout = join(dir, 'checkout');
mkdirSync(join(checkout, 'v2/tools/dev'), { recursive: true });
writeFileSync(join(checkout, 'v2/tools/dev/run.sh'), `#!/usr/bin/env bash
node -e 'setInterval(() => {}, 1 << 30)' "$MARK/world-program" &
echo "ready $2"
wait
`);
chmodSync(join(checkout, 'v2/tools/dev/run.sh'), 0o755);
const run = servedRun({ log: (l) => console.log(l) });
let world = null;
try {
  world = await startWorld({ dir: join(dir, 'world'), checkout, env: { MARK: dir }, readyMs: 30_000 });
  console.log('running');
  await new Promise(() => setInterval(() => {}, 1 << 30));
} finally {
  if (world) await stopWorld(world);
  await run.stop();
}
