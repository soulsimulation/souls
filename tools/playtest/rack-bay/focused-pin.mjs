// Explicit local artifact manifest, checked before startup and after observation.
// The manifest is retained locally; its source identities come from the artifact owners.
import {readFileSync, realpathSync, readdirSync, lstatSync} from 'node:fs';
import {resolve, relative, isAbsolute, join} from 'node:path';
import {createHash} from 'node:crypto';
import {localOutputPath} from './input-path.mjs';
export const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
const forbidden = name => name.split(/[\\/]/).some(p => /^(?:_private|strangers-conference-tests|Library|chiefvault|chief_local|\.walkie|\.souls)$/i.test(p) || /credentials?|^\.env(?:\.|$)|^deploy\.env$/i.test(p));
export function focusedPin(root, file, artifacts) {
  const bytes = readFileSync(localOutputPath(root, file)), pin = JSON.parse(bytes);
  if (pin.format !== 'rack-focused-artifacts/1' || !/^[a-f0-9]{40}$/.test(pin.engineHead) ||
      !/^[a-f0-9]{40}$/.test(pin.rendererHead)) throw Error('focused artifact source pin missing');
  // Only the explicitly named checkout's public source/build surfaces are readable.
  const raw = resolve(pin.checkout);
  if (forbidden(raw))
    throw Error('focused checkout forbidden');
  const checkout = realpathSync(raw);
  if (forbidden(checkout)) throw Error('focused checkout forbidden');
  const publicFile = name => {
    if (forbidden(name) || name.split('/').includes('..')) throw Error('focused public artifact path forbidden');
    if (!['apps/web/dist/', 'v2/web/dist/', 'mars/viewer/dist/client/', 'content/kinds/'].some(p => name.startsWith(p)))
      throw Error('focused public artifact path invalid');
    const file = realpathSync(resolve(checkout, name)), rel = relative(checkout, file);
    if (isAbsolute(rel) || rel.startsWith('..') || forbidden(file))
      throw Error('focused public artifact escaped checkout');
    return file;
  };
  const check = () => {
    const enumerate = base => {
      if (forbidden(base)) throw Error('focused renderer path forbidden');
      const directory = resolve(checkout, base);
      if (lstatSync(directory).isSymbolicLink()) throw Error('focused renderer symlink unsupported');
      const actual = realpathSync(directory), rel = relative(checkout, actual);
      if (forbidden(actual) || isAbsolute(rel) || rel.startsWith('..')) throw Error('focused renderer path forbidden');
      return readdirSync(directory, {withFileTypes: true}).flatMap(e => {
        const name = base + '/' + e.name;
        if (forbidden(name)) throw Error('focused renderer path forbidden');
        if (e.isSymbolicLink()) throw Error('focused renderer symlink unsupported');
        return e.isDirectory() ? enumerate(name) : [name];
      });
    };
    for (const base of ['apps/web/dist', 'v2/web/dist', 'mars/viewer/dist/client', 'content/kinds'])
      for (const name of enumerate(base)) if (!pin.renderer?.[name]) throw Error('focused renderer manifest incomplete');
    if (!pin.renderer?.['content/kinds/construction/deck_bay.json']) throw Error('focused plan source pin missing');
    for (const group of ['engine', 'replica', 'renderer']) {
      const rows = pin[group];
      if (!rows || !Object.keys(rows).length) throw Error('focused artifact group missing');
      for (const [name, expected] of Object.entries(rows)) {
        if (!/^[a-f0-9]{64}$/.test(expected)) throw Error('focused artifact digest missing');
        const path = group === 'renderer' ? publicFile(name) : localOutputPath(root, join(group === 'engine' ? artifacts.bin : artifacts.pkg, name));
        if (sha256(readFileSync(path)) !== expected) throw Error('focused artifact changed');
      }
    }
    for (const name of ['worldd', 'gatewayd', 'directoryd', 'testworld', 'assets-check', 'register-world'])
      if (!pin.engine[name]) throw Error('focused engine artifact missing');
    for (const name of ['replica.js', 'replica_bg.wasm']) if (!pin.replica[name]) throw Error('focused replica artifact missing');
    for (const name of ['apps/web/dist/index.html', 'v2/web/dist/index.html', 'mars/viewer/dist/client/modular/humanoid/kit.json'])
      if (!pin.renderer[name]) throw Error('focused renderer artifact missing');
    const entry = readFileSync(localOutputPath(root, pin.frame.file));
    if (sha256(entry) !== pin.frame.sha256 || pin.frame.sourceHead !== pin.engineHead)
      throw Error('focused owner entry does not match engine provenance');
    return JSON.parse(entry);
  };
  return {checkout, frame: check(), check, manifest: bytes, manifestHash: sha256(bytes)};
}
