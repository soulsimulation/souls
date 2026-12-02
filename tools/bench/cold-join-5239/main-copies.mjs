// #5239 bench (WIP, removed before the PR is ready): writes main's origin and page reader, at the commit given, into a
// new folder as two new files, so the benches can run main beside this branch. Reads git; deletes nothing.
//   node main-copies.mjs <full commit> <new folder>
import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const [commit, out] = process.argv.slice(2);
const root = fileURLToPath(new URL('../../../', import.meta.url));
const show = (path) => execFileSync('git', ['-C', root, 'show', `${commit}:${path}`], { encoding: 'utf8', maxBuffer: 1 << 26 });
mkdirSync(out);
writeFileSync(join(out, 'worker-main.ts'), show('apps/web/src/v2-engine/source/worker.ts'), { flag: 'wx' });
// Its own imports are found beside this branch's origin: none of them differ from main's.
const origin = show('v2/tools/origin/origin.mjs').replace(/from '\.\//g, `from '${join(root, 'v2/tools/origin')}/`);
writeFileSync(join(out, 'origin-main.mjs'), origin, { flag: 'wx' });
console.log(`wrote ${out}/worker-main.ts and origin-main.mjs`);
