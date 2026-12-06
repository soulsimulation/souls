import {accessSync, constants, statSync} from 'node:fs';
import {join} from 'node:path';
import {localOutputPath} from './input-path.mjs';

// Read-only validation. Startup must never fall back to compiling an artifact.
export function prebuiltArtifacts(root, {bin, pkg}) {
  try {
    bin = localOutputPath(root, bin);
    pkg = localOutputPath(root, pkg);
    const check = (path, mode) => {
      path = localOutputPath(root, path);
      if (!statSync(path).isFile()) throw new Error('not a file');
      accessSync(path, mode);
    };
    for (const name of ['worldd', 'gatewayd', 'directoryd', 'testworld', 'assets-check']) check(join(bin, name), constants.R_OK | constants.X_OK);
    for (const name of ['replica.js', 'replica_bg.wasm']) check(join(pkg, name), constants.R_OK);
    return {bin, pkg, pinnedArtifacts: true};
  } catch { throw new Error('prebuilt engine and replica artifacts are required in ignored local storage'); }
}
