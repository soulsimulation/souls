import {realpathSync, lstatSync, mkdirSync} from 'node:fs';
import {resolve, relative, isAbsolute, dirname, basename, join} from 'node:path';

// Check both the requested name and its resolved destination before opening it.
// This function never reads file contents, including for rejected inputs.
export function planInputPath(root, input) {
  const deny = () => { throw new Error('plan input must be a non-private kind entry or ignored local plan'); };
  const allowed = path => {
    const local = relative(root, path), parts = local.split('/');
    if (isAbsolute(local) || local.startsWith('..') ||
        !['content/kinds/', '.local/'].some(prefix => local.startsWith(prefix)) ||
        parts.some(part => part.toLowerCase() === '_private' || part.toLowerCase() === 'strangers-conference-tests' ||
          /credentials?|^\.env(?:\.|$)|^deploy\.env$/i.test(part))) deny();
  };
  if (typeof input !== 'string' || !input) deny();
  const requested = resolve(root, input);
  allowed(requested);
  const resolved = realpathSync(requested);
  allowed(resolved);
  return resolved;
}

// Outputs may not exist yet. Resolve the nearest existing ancestor so a link
// cannot move a newly created child outside the ignored runtime directory.
export function localOutputPath(root, output) {
  const deny = () => { throw new Error('runtime output must stay in non-private ignored local storage'); };
  root = realpathSync(root);
  const allowed = path => {
    const local = relative(root, path), parts = local.split('/');
    if (!local.startsWith('.local/') || isAbsolute(local) ||
        parts.some(part => part.toLowerCase() === '_private' || part.toLowerCase() === 'strangers-conference-tests' ||
          /credentials?|^\.env(?:\.|$)|^deploy\.env$/i.test(part))) deny();
  };
  if (typeof output !== 'string' || !output) deny();
  const requested = resolve(root, output);
  allowed(requested);
  let ancestor = requested;
  const suffix = [];
  for (;;) {
    try { ancestor = realpathSync(ancestor); break; }
    catch (error) {
      if (error.code !== 'ENOENT') deny();
      try { if (lstatSync(ancestor).isSymbolicLink()) deny(); }
      catch (missing) { if (missing.code !== 'ENOENT') throw missing; }
      suffix.unshift(basename(ancestor));
      ancestor = dirname(ancestor);
    }
  }
  const resolved = join(ancestor, ...suffix);
  allowed(resolved);
  return resolved;
}

export function localRuntime(root, output) {
  const dir = localOutputPath(root, output);
  const env = {BRAIN_MODE: 'fake'};
  for (const [key, child] of [['DATA_DIR', 'data'], ['TMPDIR', 'tmp'], ['SOULS_HOME', 'home']]) {
    env[key] = localOutputPath(root, join(dir, child));
    mkdirSync(env[key], {recursive: true});
  }
  return {dir, env};
}
