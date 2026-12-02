// #5239 bench (WIP, removed before the PR is ready): writes main's origin and page reader, and #5666's origin (its
// head with main merged in), at the commits given, into a new folder as three new files, so the benches can run them
// beside this branch. Reads git; deletes nothing.
//   node main-copies.mjs <main's full commit> <#5666's full commit> <new folder>
import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const [main, earlier, out] = process.argv.slice(2);
const root = fileURLToPath(new URL('../../../', import.meta.url));
const show = (commit, path) => execFileSync('git', ['-C', root, 'show', `${commit}:${path}`], { encoding: 'utf8', maxBuffer: 1 << 26 });
mkdirSync(out);
writeFileSync(join(out, 'worker-main.ts'), show(main, 'apps/web/src/v2-engine/source/worker.ts'), { flag: 'wx' });
// Their own imports are found beside this branch's origin: none of them differ.
const here = (text) => text.replace(/from '\.\//g, `from '${join(root, 'v2/tools/origin')}/`);
writeFileSync(join(out, 'origin-main.mjs'), here(show(main, 'v2/tools/origin/origin.mjs')), { flag: 'wx' });
writeFileSync(join(out, 'origin-5666.mjs'), here(show(earlier, 'v2/tools/origin/origin.mjs')), { flag: 'wx' });
console.log(`wrote ${out}/worker-main.ts, origin-main.mjs and origin-5666.mjs`);
