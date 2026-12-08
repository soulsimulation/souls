// The launcher's tests: a stand-in world program (fake-world.mjs, or a script that ends by importing it) as a pool's
// injected `command`. The launcher has no world program of its own (#6563): a pool without a command refuses every world.
import { worldIdOf } from './registry.mjs';

export const FAKE_WORLD = new URL('./fake-world.mjs', import.meta.url).pathname;

/** `{ cmd, args, env }` that runs `script` as world `w` on `port`: its key, id, path and data directory, its genesis file,
 *  and the owner it is born with (WORLD_OWNER_ID, as a world records its creator), then `env`. */
export function standIn(w, port, { script = FAKE_WORLD, env = {} } = {}) {
  return { cmd: process.execPath, args: [script], env: {
    PATH: process.env.PATH, HOME: process.env.HOME, TMPDIR: process.env.TMPDIR,
    WORLD_KEY: w.worldKey ?? w.slug, WORLD_ID: worldIdOf(w), WORLD_SLUG: w.slug, WORLD_PATH: `/w/${w.slug}`, PORT: String(port),
    ...(w.dataDir ? { DATA_DIR: w.dataDir } : {}), ...(w.templateFile ? { GENESIS_FILE: w.templateFile } : {}),
    ...(w.bornOwner ? { WORLD_OWNER_ID: w.bornOwner } : {}), ...env } };
}
