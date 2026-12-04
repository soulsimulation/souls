import {realpathSync} from 'node:fs';
import {resolve, relative, isAbsolute} from 'node:path';

// Check both the requested name and its resolved destination before opening it.
// This function never reads file contents, including for rejected inputs.
export function planInputPath(root, input) {
  const deny = () => { throw new Error('plan input must be a non-private kind entry or ignored local plan'); };
  const allowed = path => {
    const local = relative(root, path), parts = local.split('/');
    if (isAbsolute(local) || local.startsWith('..') ||
        !['content/kinds/', '.local/'].some(prefix => local.startsWith(prefix)) ||
        parts.some(part => part === '_private' || part === 'strangers-conference-tests' ||
          /credentials?|^\.env(?:\.|$)|^deploy\.env$/i.test(part))) deny();
  };
  if (typeof input !== 'string' || !input) deny();
  const requested = resolve(root, input);
  allowed(requested);
  const resolved = realpathSync(requested);
  allowed(resolved);
  return resolved;
}
