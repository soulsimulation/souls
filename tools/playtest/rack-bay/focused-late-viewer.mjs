// Focused current-page review: ordinary commands own all movement. This helper
// only binds an existing build and opens the recorder after a completed Take.
import {createHash} from 'node:crypto';
import {readFileSync,realpathSync,mkdirSync,writeFileSync} from 'node:fs';
import {resolve,relative,isAbsolute,join} from 'node:path';

const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
export function verifyFiles(directory,files) {
  if(!files||!Object.keys(files).length)throw Error('artifact pins missing');
  const root=realpathSync(directory);
  for(const [name,value]of Object.entries(files)) {
    if(isAbsolute(name)||name.split(/[\\/]/).includes('..'))throw Error('artifact path invalid');
    const file=realpathSync(resolve(root,name)),rel=relative(root,file);
    if(isAbsolute(rel)||rel==='..'||rel.startsWith('../'))throw Error('artifact path escaped');
    const expected=typeof value==='string'?value:value?.sha256;
    if(!/^[a-f0-9]{64}$/.test(expected??'')||sha(readFileSync(file))!==expected)throw Error('artifact changed: '+name);
  }
}

const accepted=answer=>answer?.ok===true&&answer.phase!=='refused'&&!answer.code;
export async function captureLateViewer({take,put,capture,options={},pause=ms=>new Promise(r=>setTimeout(r,ms))}) {
  if(!accepted(await take()))throw Error('Take refused');
  let finish,actions,failure;
  const until=new Promise(resolve=>{finish=resolve;});
  const sidecar=await capture({...options,speed:1,until,onPlay(){
    if(actions)return;
    actions=(async()=>{await pause(2000);if(!accepted(await put()))throw Error('Put refused');await pause(2000);})()
      .catch(error=>{failure=error;}).finally(finish);
  }});
  if(!actions)throw Error('recording never started');
  await actions;if(failure)throw failure;
  return sidecar;
}

// The production launcher's supported webDir binding selects the already built
// page. The caller supplies the existing native world, client and switch APIs;
// no client packaging, native build or page source rewrite is performed here.
export async function openCurrentPage({openLauncher,v2Switch,world,dir,webDir,marsWebDir,
  clientDir,port,manifest,manifestSha256,sourceHead,appearance}) {
  const bytes=readFileSync(manifest);
  if(sha(bytes)!==manifestSha256)throw Error('page manifest changed');
  const pin=JSON.parse(bytes);
  if(pin.sourceHead!==sourceHead)throw Error('page source mismatch');
  verifyFiles(webDir,pin.files);
  const dataDir=join(dir,'launcher'),binding=join(dir,'binding.json');
  mkdirSync(dataDir,{recursive:true});
  writeFileSync(join(dataDir,'worlds.json'),JSON.stringify({schema:'world-launcher-registry/1',legacyBases:[],
    worlds:[{slug:world.world,name:'Late viewer review',template:'empty',createdAt:1,owner:'capture-owner'}]}));
  // Leave stream unset: v2Switch retains the native route already in routes.json.
  const switched=v2Switch({binding,slug:world.world,
    routes:join(world.dir,'routes.json'),client:clientDir,staticDir:join(dir,'static'),unit:false});
  if(appearance){
    const value=JSON.parse(readFileSync(binding));value.appearance=appearance;
    writeFileSync(binding,JSON.stringify(value));
  }
  const launcher=await openLauncher({port,dataDir,webDir,marsWebDir,cutoverBindingFile:binding,
    devAuth:true,eager:0,base:'/',range:[port+100,port+120],log:()=>{}});
  return {launcher,binding,route:switched.route,check:()=>verifyFiles(webDir,pin.files)};
}
