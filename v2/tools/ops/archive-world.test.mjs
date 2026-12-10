import assert from 'node:assert/strict';
import { test } from 'node:test';
import { mkdtemp, mkdir, writeFile, readFile, rm, lstat } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { createHash } from 'node:crypto';
import { archiveRequest, operator } from './archive-world.mjs';
import { readWorldRoutes } from '../origin/world-routes.mjs';
import { updateWorldRoute } from './proxy/route-config.mjs';

const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const json=async(path,value)=>{await mkdir(resolve(path,'..'),{recursive:true});await writeFile(path,JSON.stringify(value));};
const cbor=value=>{const head=(m,n)=>Buffer.from(n<24?[m*32+n]:[m*32+24,n]);if(typeof value==='number')return head(0,value);if(Buffer.isBuffer(value))return Buffer.concat([head(2,value.length),value]);if(Array.isArray(value))return Buffer.concat([head(4,value.length),...value.map(cbor)]);return Buffer.concat([head(5,value.size),...[...value].flatMap(([k,v])=>[cbor(k),cbor(v)])]);};
async function fixture(){
  const base=resolve('.local');await mkdir(base,{recursive:true});const dir=await mkdtemp(join(base,'w17-archive-'));
  const lineage='1'.repeat(32),scope='2'.repeat(32),founder=`${'3'.repeat(32)}:0`,creator=`${'4'.repeat(32)}:0`,id=`${lineage}-${scope}-0`;
  const binary=Buffer.from('bounded hash-pinned fixture; never executed');const build=`1220${hash(binary)}`;
  const config={format:'souls/placement/1',build,worldsRoot:join(dir,'worlds'),templates:join(dir,'templates'),library:join(dir,'library'),placement:join(dir,'protected'),backup:join(dir,'backup'),worldRoutes:join(dir,'routes/worlds.json'),routesOut:join(dir,'route-output'),portFirst:7500,portLast:7502,directory:'http://localhost:7310',originUpstream:'http://localhost:7320'};
  const world=join(config.worldsRoot,'worlds',id);
  for(const path of [world,join(world,'checkpoints'),join(config.worldsRoot,'builds',build),...['archived','archives','requests'].map(p=>join(config.placement,p))])await mkdir(path,{recursive:true});
  await json(join(world,'world.json'),{name:id,creator:founder.replace(':','-')});await writeFile(join(world,'facts.json'),'public fixture facts');await writeFile(join(world,'log'),'canonical-source-placeholder; focused lifecycle test only');await writeFile(join(world,'checkpoints','ckpt-00000000000000000000'),'checkpoint-placeholder; never replayed');
  await writeFile(join(world,'tokens'),'owned hash fixture');await writeFile(join(config.worldsRoot,'builds',build,'worldd'),binary);
  await json(join(config.placement,'authority.json'),{format:'souls/world-authority/1',worldsRoot:config.worldsRoot,worlds:{garden:{instance:id,lineage,zone:`${scope}:0`,creator:founder,port:7500}}});
  const named=join(config.worldsRoot,'directory/world-name/garden');await mkdir(resolve(named,'..'),{recursive:true});await writeFile(named,cbor(new Map([[1,Buffer.from('garden')],[2,Buffer.from(lineage,'hex')],[3,[Buffer.from(scope,'hex'),0]],[4,[Buffer.from('3'.repeat(32),'hex'),0]],[5,Buffer.from('e'.repeat(32),'hex')]])));
  const route={gateway:'http://127.0.0.1:7500',stream:`/s/w/${id}/views/public/`,history:`/s/w/${id}/history/`,canonical:true};
  await json(config.worldRoutes,{schema:'souls/world-routes/1',worlds:{garden:route,'old-garden':route,other:{gateway:'http://127.0.0.1:7501',stream:'/s/other/',canonical:false}}});
  let phase={world:'garden',lineage,zone:`${scope}:0`,creator,creator_generation:1,generation:1,request:'a'.repeat(64),action:'archive',state:'archiving',build};
  const units=new Set([`worldd@${id}`,`souls-gateway@${id}`]),calls=[];let failProbe=false,failFinish=false,failAfterFinish=false;
  const getState=async(_config,args)=>{
    if(args[0]==='list')return phase.state==='active'?[]:[{...phase}];
    if(args[0]==='request')return args[1]===phase.request?{...phase}:null;
    if(args[0]==='get')return {...phase};
    if(args[0]==='restore'){if(phase.state==='archived')phase={...phase,generation:phase.generation+1,request:'b'.repeat(64),action:'restore',state:'restoring'};return {...phase};}
    if(args[0]==='recover'){assert.equal(args[2],phase.request);phase={...phase,state:'restoring'};return {...phase};}
    assert.equal(args[0],'finish');assert.equal(args[2],phase.request);if(failFinish&&phase.action==='restore')throw Error('fixture-final-cas-offline');phase={...phase,state:phase.action==='archive'?'archived':'active'};if(failAfterFinish&&phase.action==='restore')throw Error('fixture-final-reply-lost');return {...phase};
  };
  const mirror=async()=>{const p=join(config.backup,'archives',id);await mkdir(resolve(p,'..'),{recursive:true});await writeFile(p,await readFile(join(config.placement,'archives',id)));};
  const probe=async()=>{assert.ok(units.has(`worldd@${id}`));assert.ok(units.has(`souls-gateway@${id}`));if(failProbe)throw Error('fixture-probe-offline');};
  const options={getState,mirror,probe,run:async(program,args)=>{
    assert.equal(program,'/usr/bin/systemctl');calls.push([...args]);
    if(args[0]==='stop'){units.delete(args[1]);return;}
    if(args[0]==='show')return `ActiveState=${units.has(args[1])?'active':'inactive'}\nMainPID=${units.has(args[1])?'123':'0'}\n`;
    assert.equal(args[0],'start');
    if(args[1]==='souls-place.service'){await archiveRequest(config,phase.request,options);return;}
    if(args[1]==='souls-routes.service')return;
    assert.ok([`worldd@${id}`,`souls-gateway@${id}`].includes(args[1]));units.add(args[1]);
  }};
  const immutable=Object.fromEntries(await Promise.all(['world.json','facts.json','log','tokens'].map(async name=>[name,hash(await readFile(join(world,name)))])));
  return {config,dir,world,id,options,calls,units,immutable,nextOwnerArchive(){phase={...phase,creator:`${'5'.repeat(32)}:0`,creator_generation:2,generation:1,request:'d'.repeat(64),action:'archive',state:'archiving'};},get phase(){return phase;},set failProbe(value){failProbe=value;},set failFinish(value){failFinish=value;},set failAfterFinish(value){failAfterFinish=value;}};
}
async function unchanged(f){for(const[name,expected]of Object.entries(f.immutable))assert.equal(hash(await readFile(join(f.world,name))),expected,name);}

test('W17 exact current-owner identity stops both units, retains aliases and repeats without deleting data',async()=>{
  const f=await fixture();try{
    const other=readWorldRoutes(f.config.worldRoutes).other;
    assert.equal(await archiveRequest(f.config,f.phase.request,f.options),true);assert.equal(f.phase.state,'archived');assert.equal(f.units.size,0);
    assert.equal((await lstat(join(f.config.placement,'archived',f.id))).mode&0o777,0o640);
    const routes=readWorldRoutes(f.config.worldRoutes);assert.equal(routes.garden.archived,true);assert.equal(routes['old-garden'].archived,true);assert.deepEqual(routes.other,other);
    assert.equal(await archiveRequest(f.config,f.phase.request,f.options),true);await unchanged(f);
    assert.deepEqual(JSON.parse(await readFile(join(f.config.backup,'archives',f.id))),JSON.parse(await readFile(join(f.config.placement,'archives',f.id))));
    const before=f.calls.length;assert.equal(await archiveRequest(f.config,'c'.repeat(64),f.options),false);assert.equal(f.calls.length,before,'stale inbox has no privileged action');
  }finally{await rm(f.dir,{recursive:true,force:true});}
});

test('#7507 a fenced world that is already down archives: a unit that failed and has no process counts as stopped',async()=>{
  const f=await fixture();try{
    await writeFile(join(f.config.placement,'archived',f.id),JSON.stringify({format:'souls/archive-fence/1',instance:f.id,request:f.phase.request,generation:1}));
    // Both units gave up starting (their fence refused them) and `stop` leaves a failed unit failed.
    f.units.clear();const run=f.options.run,shown=[];
    const options={...f.options,run:async(program,args)=>args[0]==='show'?(shown.push(args[1]),'ActiveState=failed\nMainPID=0\n'):run(program,args)};
    assert.equal(await archiveRequest(f.config,f.phase.request,options),true);assert.equal(f.phase.state,'archived');
    assert.deepEqual(shown,[`souls-gateway@${f.id}`,`worldd@${f.id}`]);assert.equal(readWorldRoutes(f.config.worldRoutes).garden.archived,true);await unchanged(f);
  }finally{await rm(f.dir,{recursive:true,force:true});}
});

test('W17 failed restore re-fences and stops both; repeated operator restores exact identity from validated backup',async()=>{
  const f=await fixture();try{
    await archiveRequest(f.config,f.phase.request,f.options);
    await assert.rejects(operator(f.config,['restore','garden'],{...f.options,uid:501}),/root-only/);
    await rm(join(f.config.placement,'archives',f.id));f.failProbe=true;
    await assert.rejects(operator(f.config,['restore','garden'],{...f.options,uid:0}),/probe-offline/);
    assert.equal(f.phase.state,'restoring');assert.equal(f.units.size,0);assert.equal(readWorldRoutes(f.config.worldRoutes).garden.archived,true);
    assert.ok((await lstat(join(f.config.placement,'archived',f.id))).isFile());await unchanged(f);
    f.failProbe=false;f.failFinish=true;
    await assert.rejects(operator(f.config,['restore','garden'],{...f.options,uid:0}),/final-cas-offline/);
    assert.equal(f.phase.state,'restoring');assert.equal(f.units.size,0);assert.equal(readWorldRoutes(f.config.worldRoutes).garden.archived,true);
    f.failFinish=false;f.failAfterFinish=true;
    await assert.rejects(operator(f.config,['restore','garden'],{...f.options,uid:0}),/final-reply-lost/);
    assert.equal(f.phase.state,'restoring');assert.equal(f.units.size,0);assert.equal(readWorldRoutes(f.config.worldRoutes).garden.archived,true);
    f.failAfterFinish=false;assert.deepEqual(await operator(f.config,['restore','garden'],{...f.options,uid:0}),{restored:true,world:'garden'});
    assert.equal(f.phase.state,'active');assert.equal(f.units.size,2);assert.equal(readWorldRoutes(f.config.worldRoutes)['old-garden'].archived,false);
    const calls=f.calls.length;assert.deepEqual(await operator(f.config,['restore','garden'],{...f.options,uid:0}),{restored:true,world:'garden'});assert.equal(f.calls.length,calls);
    await unchanged(f);
    const prior=JSON.parse(await readFile(join(f.config.placement,'archives',f.id)));
    f.nextOwnerArchive();assert.equal(f.phase.generation,prior.generation,'handoff removes the prior active row; operation generation restarts');
    assert.notEqual(f.phase.creator,prior.creator);
    await archiveRequest(f.config,f.phase.request,f.options);
    const current=JSON.parse(await readFile(join(f.config.placement,'archives',f.id)));
    assert.equal(current.creator,f.phase.creator);assert.equal(current.creator_generation,2);assert.equal(current.generation,1);
    assert.equal(f.phase.state,'archived');assert.equal(f.units.size,0);await unchanged(f);
  }finally{await rm(f.dir,{recursive:true,force:true});}
});

test('W17 missing data or occupied address refuses restore before CAS/start and preserves foreign route',async()=>{
  const f=await fixture();try{
    await archiveRequest(f.config,f.phase.request,f.options);const request=f.phase.request;
    await rm(join(f.world,'facts.json'));await assert.rejects(operator(f.config,['restore','garden'],{...f.options,uid:0}),{code:'ENOENT'});
    assert.equal(f.phase.state,'archived');assert.equal(f.phase.request,request);assert.equal(f.units.size,0);
    await writeFile(join(f.world,'facts.json'),'public fixture facts');
    await updateWorldRoute(f.config.worldRoutes,'old-garden',{gateway:'http://127.0.0.1:7502'});
    const foreign=readWorldRoutes(f.config.worldRoutes)['old-garden'];await assert.rejects(operator(f.config,['restore','garden'],{...f.options,uid:0}),/address-occupied/);
    assert.deepEqual(readWorldRoutes(f.config.worldRoutes)['old-garden'],foreign);assert.equal(f.phase.state,'archived');await unchanged(f);
  }finally{await rm(f.dir,{recursive:true,force:true});}
});

test('#1960 B7: on a bucket the archive reads the name record there, never the folder',async()=>{
  const f=await fixture();try{
    const named=join(f.config.worldsRoot,'directory/world-name/garden'),bytes=await readFile(named);await rm(named);
    const keys=[],store={kind:'bucket',get:async key=>{keys.push(key);if(key==='world-name/garden')return bytes;throw Object.assign(Error('absent'),{code:'ENOENT'});}};
    assert.equal(await archiveRequest(f.config,f.phase.request,{...f.options,store}),true);assert.equal(f.phase.state,'archived');
    assert.ok(keys.length>0&&keys.every(k=>k==='world-name/garden'));
    await assert.rejects(archiveRequest(f.config,f.phase.request,f.options),{code:'ENOENT'},'the folder has no record: the folder is not read on a bucket');
  }finally{await rm(f.dir,{recursive:true,force:true});}
});
