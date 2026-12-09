// The code hatch in Node (Engine v2 F8, #2823), the runtime a Soul's daemon runs in: replica's WASM build runs the
// world's 1,000 chess-move cases, at the kit's budget and over it, and must give the world's table byte for byte (same
// verdicts, same counted steps, the same named refusal). World-side, beside hatch.browser.mjs: it reads only this
// checkout's WASM build (target/wasm-load/pkg) and the cases the world's test wrote (target/tmp/hatch), no client code
// (#7364: it was under v2/client/src, the old client copy). Run: node v2/web/src/hatch/hatch.node.mjs
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';

const target = fileURLToPath(new URL('../../../target/', import.meta.url));
const pkg = `${target}wasm-load/pkg/`;
const replica = await import(pathToFileURL(`${pkg}replica.js`).href);
replica.initSync({ module: readFileSync(`${pkg}replica_bg.wasm`) });
const got = replica.hatch_run_cases(readFileSync(`${target}tmp/hatch/run.json`, 'utf8'));
const want = readFileSync(`${target}tmp/hatch/native.txt`, 'utf8');
const rows = got.trim().split('\n').map((l) => l.split(' '));
const yes = rows.filter((w) => w[0] === '20000' && w[2] === '1').length;
const over = rows.filter((w) => w[2] === 'refused' && w[3] === 'hatch-over-budget').length;
const table = createHash('sha256').update(got).digest('hex').slice(0, 16);
console.log(`node (WASM in Node ${process.version}): ${rows.length} rows, ${yes} yes, ${over} hatch-over-budget, table ${table}, ${got === want ? 'equal to' : 'DIFFERENT from'} native`);
if (got !== want) process.exit(1);
