// Build only the isolated account UI fixture; unmounted renderer mesh/entry globs are unnecessary here.
import {createRequire} from 'node:module';
import {readFileSync} from 'node:fs';
const {build}=createRequire(new URL('../../package.json',import.meta.url))('esbuild');
await build({entryPoints:['apps/web/test/account-panel/fixture.tsx','apps/web/src/pairing/card.ts'],outdir:process.argv[2]??'.local/account-panel/browser',bundle:true,format:'esm',splitting:true,jsx:'automatic',platform:'browser',define:{'import.meta.env':'{}','process.env.NODE_ENV':'"production"'},loader:{'.png':'dataurl','.svg':'dataurl','.webp':'dataurl','.glb':'file','.wasm':'file'},plugins:[{name:'unmounted-renderer-globs',setup(b){b.onLoad({filter:/\.tsx?$/},a=>{let contents=readFileSync(a.path,'utf8');if(!contents.includes('import.meta.glob'))return;return{contents:contents.replaceAll(/import\.meta\.glob\([^)]*\)/g,'({})'),loader:a.path.endsWith('.tsx')?'tsx':'ts'};});}}]});
